// Runs the MLIR-to-LLVM object pipeline with one context per request.
#include "compiler.h"

#include "dialect.h"
#include "evidence.h"
#include "hooks.h"

#include "mlir/Dialect/LLVMIR/LLVMDialect.h"
#include "mlir/Dialect/LLVMIR/Transforms/Passes.h"
#include "mlir/IR/AsmState.h"
#include "mlir/IR/BuiltinOps.h"
#include "mlir/IR/Diagnostics.h"
#include "mlir/IR/Verifier.h"
#include "mlir/Parser/Parser.h"
#include "mlir/Pass/PassManager.h"
#include "mlir/Target/LLVMIR/Dialect/Builtin/BuiltinToLLVMIRTranslation.h"
#include "mlir/Target/LLVMIR/Dialect/LLVMIR/LLVMToLLVMIRTranslation.h"
#include "mlir/Target/LLVMIR/Export.h"

#include "llvm/ADT/Any.h"
#include "llvm/IR/LegacyPassManager.h"
#include "llvm/IR/Module.h"
#include "llvm/MC/TargetRegistry.h"
#include "llvm/Passes/PassBuilder.h"
#include "llvm/Support/TargetSelect.h"
#include "llvm/Target/TargetMachine.h"
#include "llvm/Transforms/Utils/ModuleUtils.h"

namespace medusa {
namespace {

llvm::StringRef bytes(md_view view) {
  return {reinterpret_cast<const char *>(view.data), view.len};
}

bool valid(md_view view) { return view.data || view.len == 0; }

void progress(const md_request &request, const llvm::Twine &step) {
  if (!request.progress)
    return;
  llvm::SmallString<64> storage;
  const auto text = step.toStringRef(storage);
  request.progress(request.user,
                    {reinterpret_cast<const uint8_t *>(text.data()), text.size()});
}

void announceFunction(const md_request &request, llvm::StringRef name) {
  progress(request, "function " + name);
  afterFunctionAnnouncement(name);
}

md_status fail(md_output &output, md_status status, llvm::StringRef reason) {
  llvm::raw_string_ostream diagnostics(output.diagnostics);
  diagnostics << llvm::json::Value(llvm::json::Object{
      {"schema", 1}, {"kind", "diagnostic"}, {"code", "M6005"}, {"severity", "error"},
      {"message", reason}, {"cause", nullptr}, {"span", nullptr},
      {"related", llvm::json::Array{}}, {"help", llvm::json::Array{}}})
              << '\n';
  return status;
}

md_status invalidIR(md_output &output, llvm::StringRef reason) {
  return output.diagnostics.empty() ? fail(output, MD_INVALID_IR, reason)
                                    : MD_INVALID_IR;
}

void prepareTarget() {
  static const bool initialized = [] {
    LLVMInitializeX86TargetInfo();
    LLVMInitializeX86Target();
    LLVMInitializeX86TargetMC();
    LLVMInitializeX86AsmPrinter();
    return true;
  }();
  (void)initialized;
}

bool requireRuntimeVersion(llvm::Module &module) {
  constexpr llvm::StringLiteral name("md_rt_version_1");
  auto *type = llvm::Type::getInt8Ty(module.getContext());
  auto *existing = module.getNamedValue(name);
  auto *symbol = llvm::dyn_cast_if_present<llvm::GlobalVariable>(existing);
  if (existing && (!symbol || !symbol->isDeclaration() || !symbol->isConstant() ||
                   symbol->getValueType() != type || !symbol->hasExternalLinkage()))
    return false;
  if (!symbol)
    symbol = new llvm::GlobalVariable(module, type, true,
                                      llvm::GlobalValue::ExternalLinkage, nullptr, name);
  // Retain a section with a real relocation, even when the linker discards unused code.
  auto *reference = new llvm::GlobalVariable(
      module, symbol->getType(), true, llvm::GlobalValue::InternalLinkage, symbol,
      ".medusa.runtime_version");
  llvm::appendToUsed(module, {reference});
  return true;
}

void optimize(llvm::Module &module, llvm::TargetMachine &target,
              const md_request &request) {
  if (request.optimize == 0)
    return;
  llvm::PassInstrumentationCallbacks progressCallbacks;
  progressCallbacks.registerBeforeNonSkippedPassCallback(
      [&](llvm::StringRef, llvm::Any ir) {
        if (const auto *function = llvm::any_cast<const llvm::Function *>(&ir))
          announceFunction(request, (*function)->getName());
      });
  llvm::PassBuilder builder(&target, llvm::PipelineTuningOptions{}, std::nullopt,
                            &progressCallbacks);
  llvm::LoopAnalysisManager loops;
  llvm::FunctionAnalysisManager functions;
  llvm::CGSCCAnalysisManager sccs;
  llvm::ModuleAnalysisManager modules;
  builder.registerLoopAnalyses(loops);
  builder.registerFunctionAnalyses(functions);
  builder.registerCGSCCAnalyses(sccs);
  builder.registerModuleAnalyses(modules);
  builder.crossRegisterProxies(loops, functions, sccs, modules);
  const llvm::OptimizationLevel levels[] = {llvm::OptimizationLevel::O1,
                                            llvm::OptimizationLevel::O2,
                                            llvm::OptimizationLevel::O3};
  auto pipeline = builder.buildPerModuleDefaultPipeline(levels[request.optimize - 1]);
  pipeline.run(module, modules);
}

// Codegen uses the legacy pass manager, independently of the optimizer above.
class AnnounceFunction final : public llvm::FunctionPass {
public:
  static char ID;
  explicit AnnounceFunction(const md_request &request)
      : FunctionPass(ID), request(request) {}

  bool runOnFunction(llvm::Function &function) override {
    announceFunction(request, function.getName());
    return false;
  }

  void getAnalysisUsage(llvm::AnalysisUsage &usage) const override {
    usage.setPreservesAll();
  }

private:
  const md_request &request;
};
char AnnounceFunction::ID = 0;

} // namespace

md_status compile(const md_request &request, md_output &output) {
  if (!valid(request.triple) || !valid(request.cpu))
    return fail(output, MD_UNSUPPORTED, "target or CPU view has no data");
  if (!valid(request.module) || request.module.len == 0)
    return fail(output, MD_INVALID_IR, "missing MLIR module");
  const auto tripleName = bytes(request.triple);
  const auto cpu = bytes(request.cpu);
  if (tripleName != "x86_64-unknown-linux-gnu")
    return fail(output, MD_UNSUPPORTED, ("unsupported target: " + tripleName).str());
  if (cpu != "x86-64-v2")
    return fail(output, MD_UNSUPPORTED, ("unsupported CPU: " + cpu).str());
  if (request.optimize > 3)
    return fail(output, MD_UNSUPPORTED,
                "unsupported optimization level: " + std::to_string(request.optimize));
  if (request.debug_info > 1)
    return fail(output, MD_UNSUPPORTED,
                "unsupported debug setting: " + std::to_string(request.debug_info));

  prepareTarget();
  const llvm::Triple triple(tripleName);
  std::string error;
  const auto *target = llvm::TargetRegistry::lookupTarget(triple, error);
  if (!target)
    return fail(output, MD_FAILED, error);
  std::unique_ptr<llvm::TargetMachine> machine(target->createTargetMachine(
      triple, cpu, "", llvm::TargetOptions{}, llvm::Reloc::PIC_, std::nullopt,
      static_cast<llvm::CodeGenOptLevel>(request.optimize)));
  if (!machine)
    return fail(output, MD_FAILED, "cannot create x86-64 target machine");

  mlir::DialectRegistry registry;
  registry.insert<MedusaDialect>();
  mlir::registerBuiltinDialectTranslation(registry);
  mlir::registerLLVMDialectTranslation(registry);
  mlir::MLIRContext context(registry, mlir::MLIRContext::Threading::DISABLED);
  mlir::ScopedDiagnosticHandler diagnostics(&context, [&](mlir::Diagnostic &diagnostic) {
    if (diagnostic.getSeverity() != mlir::DiagnosticSeverity::Error)
      return;
    std::string message;
    llvm::raw_string_ostream stream(message);
    diagnostic.getLocation().print(stream);
    stream << ": ";
    diagnostic.print(stream);
    fail(output, MD_INVALID_IR, message);
  });
  auto source = mlir::parseSourceString<mlir::ModuleOp>(bytes(request.module),
                                                       mlir::ParserConfig(&context));
  if (!source)
    return invalidIR(output, "could not parse MLIR module");

  progress(request, "pass convert");
  AccessSites sites;
  if (mlir::failed(lower(*source, sites)) || mlir::failed(mlir::verify(*source)))
    return invalidIR(output, "could not lower MLIR module");
  source->getOperation()->setAttr(
      "llvm.target_triple", mlir::StringAttr::get(&context, tripleName));
  source->getOperation()->setAttr("llvm.data_layout", mlir::StringAttr::get(
      &context, machine->createDataLayout().getStringRepresentation()));
  if (request.debug_info) {
    mlir::PassManager debug(&context);
    debug.addPass(mlir::LLVM::createDIScopeForLLVMFuncOpPass());
    if (mlir::failed(debug.run(*source)))
      return invalidIR(output, "could not add debug scopes to MLIR module");
  }

  progress(request, "pass translate");
  llvm::LLVMContext llvmContext;
  auto module = mlir::translateModuleToLLVMIR(source->getOperation(), llvmContext, "medusa");
  if (!module)
    return invalidIR(output, "module could not be translated to LLVM IR");
  beforeEvidence(*module);
  auto metadata = evidence(*module, cpu, sites);
  if (!metadata)
    return fail(output, MD_INVALID_IR, llvm::toString(metadata.takeError()));
  // The JSON contains borrowed strings pointing into the unoptimized module.
  std::string serialized;
  llvm::raw_string_ostream(serialized) << llvm::json::Value(std::move(*metadata));
  if (!requireRuntimeVersion(*module))
    return fail(output, MD_INVALID_IR, "md_rt_version_1 must be an external i8 constant");

  progress(request, "pass optimize");
  optimize(*module, *machine, request);
  progress(request, "pass emit");
  llvm::SmallVector<char> artifact;
  llvm::raw_svector_ostream object(artifact);
  llvm::legacy::PassManager emit;
  emit.add(new AnnounceFunction(request));
  if (machine->addPassesToEmitFile(emit, object, nullptr, llvm::CodeGenFileType::ObjectFile))
    return fail(output, MD_FAILED, "target cannot emit an object");
  emit.run(*module);

  output.artifact.assign(artifact.begin(), artifact.end());
  output.metadata = std::move(serialized);
  return MD_OK;
}

} // namespace medusa
