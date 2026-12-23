// Lowers Medusa operations and preserves their IDs on LLVM instructions.
#include "dialect.h"

#include "mlir/Bytecode/BytecodeOpInterface.h"
#include "mlir/Dialect/LLVMIR/LLVMDialect.h"
#include "mlir/IR/Builders.h"
#include "mlir/IR/BuiltinOps.h"
#include "mlir/IR/OpImplementation.h"
#include "mlir/Target/LLVMIR/LLVMTranslationInterface.h"
#include "mlir/Target/LLVMIR/ModuleTranslation.h"

#include "llvm/IR/IRBuilder.h"
#include "llvm/IR/Module.h"

#include "MedusaDialect.cpp.inc"

#define GET_OP_CLASSES
#include "MedusaOps.h.inc"

#define GET_OP_CLASSES
#include "MedusaOps.cpp.inc"

namespace medusa {
namespace {

mlir::LogicalResult verifyContract(mlir::ModuleOp module) {
  const auto contract = module->getAttrOfType<mlir::DictionaryAttr>(contractAttribute);
  if (!contract)
    return module.emitOpError("requires a medusa.contract dictionary");
  const auto entries = contract.getAs<mlir::ArrayAttr>("entries");
  const auto capabilities = contract.getAs<mlir::ArrayAttr>("capabilities");
  const auto isString = [](mlir::Attribute field) { return mlir::isa<mlir::StringAttr>(field); };
  if (!entries || !capabilities || !llvm::all_of(entries, isString) ||
      !llvm::all_of(capabilities, isString))
    return module.emitOpError("medusa.contract entries and capabilities must be string arrays");
  for (const auto entry : entries) {
    const auto name = mlir::cast<mlir::StringAttr>(entry).getValue();
    auto function = module.lookupSymbol<mlir::LLVM::LLVMFuncOp>(name);
    if (!function || function.isExternal())
      return module.emitOpError("medusa.contract entry is not a defined function: ") << name;
  }
  return mlir::success();
}

mlir::LogicalResult verifyMedusaAttributes(mlir::Operation *op) {
  for (const auto attribute : op->getAttrs()) {
    const auto name = attribute.getName().strref();
    if (!name.starts_with("medusa."))
      continue;
    if (name == contractAttribute && mlir::isa<mlir::ModuleOp>(op) && !op->getParentOp())
      continue;
    const auto value = mlir::dyn_cast<mlir::StringAttr>(attribute.getValue());
    if (name == modeAttribute && value && mlir::isa<mlir::LLVM::LLVMFuncOp>(op))
      continue;
    if (name == idAttribute && value && !value.getValue().empty() &&
        mlir::isa<mlir::LLVM::LoadOp, mlir::LLVM::StoreOp, mlir::LLVM::CallOp>(op))
      continue;
    return op->emitOpError("unexpected or malformed attribute ") << name;
  }
  return mlir::success();
}

mlir::LogicalResult matchAccesses(mlir::Block &block, AccessSites &sites) {
  llvm::StringMap<Access> pending;
  for (auto &op : block) {
    if (auto access = mlir::dyn_cast<Access>(op)) {
      const auto id = access.getId();
      if (id.empty() || access.getRegion().empty() ||
          (access.getKind() != "read" && access.getKind() != "write"))
        return access.emitOpError("invalid access ID, region or kind: ") << id;
      if (!pending.try_emplace(id, access).second)
        return access.emitOpError("already has an unmatched access for ") << id;
    } else if (auto id = op.getAttrOfType<mlir::StringAttr>(idAttribute)) {
      const auto mark = pending.find(id.getValue());
      if (mark == pending.end())
        return op.emitOpError("medusa.id has no preceding access in this block: ") << id.getValue();
      auto access = mark->second;
      const auto [site, inserted] = sites.try_emplace(
          id.getValue(), AccessSite{access.getRegion().str(), access.getKind().str()});
      if (!inserted &&
          (site->second.region != access.getRegion() || site->second.kind != access.getKind()))
        return access.emitOpError("access copies disagree on region or kind: ") << id.getValue();
      pending.erase(mark);
    }
  }
  if (!pending.empty())
    return pending.begin()->second.emitOpError("no operation carries medusa.id ")
           << pending.begin()->first();
  return mlir::success();
}

mlir::LogicalResult emitTrap(Trap trap, llvm::IRBuilderBase &builder,
                             mlir::LLVM::ModuleTranslation &translation) {
  const auto kinds = trap.getKinds();
  if (kinds.size() != 2 || kinds[0] != 0 || kinds[1] != 0)
    return trap.emitOpError("requires two i64 kinds");

  auto &module = *builder.GetInsertBlock()->getModule();
  auto *pointer = builder.getPtrTy();
  auto *word = builder.getInt32Ty();
  auto *longWord = builder.getInt64Ty();
  auto *placeType = llvm::StructType::get(pointer, pointer, pointer, word, word);
  const auto globalString = [&](llvm::StringRef text) {
    return builder.CreateGlobalString(text, "", 0, &module);
  };
  auto *checkText = globalString(trap.getCheck());
  auto *operationText = globalString(trap.getText());
  auto *fileText = globalString(trap.getFile());
  auto *location = new llvm::GlobalVariable(
      module, placeType, true, llvm::GlobalValue::PrivateLinkage,
      llvm::ConstantStruct::get(placeType, checkText, operationText, fileText,
                                builder.getInt32(trap.getLine()),
                                builder.getInt32(trap.getColumn())),
      ".medusa.place");

  auto *valueType = llvm::StructType::get(word, longWord, longWord);
  auto *valuesType = llvm::ArrayType::get(valueType, 2);
  auto *values = builder.CreateAlloca(valuesType);
  for (const auto [i, operand] : llvm::enumerate(trap->getOperands())) {
    auto *item = builder.CreateInBoundsGEP(
        valuesType, values, {builder.getInt32(0), builder.getInt32(i)});
    auto *value = llvm::Constant::getNullValue(valueType);
    auto *withBits = builder.CreateInsertValue(value, translation.lookupValue(operand), 1);
    builder.CreateStore(withBits, item);
  }

  auto *trapType = llvm::FunctionType::get(builder.getVoidTy(),
                                         {pointer, pointer, longWord}, false);
  auto *call = builder.CreateCall(module.getOrInsertFunction("md_rt_trap", trapType),
                                  {location, values, builder.getInt64(2)});
  call->setDoesNotReturn();
  builder.CreateUnreachable();
  return mlir::success();
}

// Carries Medusa's remaining operation and attributes into LLVM IR.
class Translation final : public mlir::LLVMTranslationDialectInterface {
public:
  using LLVMTranslationDialectInterface::LLVMTranslationDialectInterface;

  mlir::LogicalResult convertOperation(
      mlir::Operation *op, llvm::IRBuilderBase &builder,
      mlir::LLVM::ModuleTranslation &translation) const override {
    if (auto trap = mlir::dyn_cast<Trap>(op))
      return emitTrap(trap, builder, translation);
    return op->emitOpError("was not lowered before LLVM translation");
  }

  mlir::LogicalResult amendOperation(
      mlir::Operation *op, llvm::ArrayRef<llvm::Instruction *> instructions,
      mlir::NamedAttribute attribute,
      mlir::LLVM::ModuleTranslation &translation) const override {
    const auto name = attribute.getName().strref();
    if (name == idAttribute) {
      const auto id = mlir::dyn_cast<mlir::StringAttr>(attribute.getValue());
      if (!id || instructions.size() != 1)
        return op->emitOpError("cannot translate medusa.id to one instruction");
      auto &context = translation.getLLVMContext();
      instructions.front()->setMetadata(
          idAttribute, llvm::MDNode::get(context, llvm::MDString::get(context, id.getValue())));
    } else if (name == modeAttribute) {
      const auto mode = mlir::dyn_cast<mlir::StringAttr>(attribute.getValue());
      auto function = mlir::dyn_cast<mlir::LLVM::LLVMFuncOp>(op);
      if (!mode || !function)
        return op->emitOpError("medusa.mode requires a string on llvm.func");
      translation.lookupFunction(function.getName())->addFnAttr(name, mode.getValue());
    }
    return mlir::success();
  }
};

} // namespace

void MedusaDialect::initialize() {
  addOperations<
#define GET_OP_LIST
#include "MedusaOps.cpp.inc"
      >();
  addInterfaces<Translation>();
}

mlir::LogicalResult lower(mlir::ModuleOp module, AccessSites &sites) {
  if (mlir::failed(verifyContract(module)))
    return mlir::failure();
  llvm::SmallVector<Guard> guards;
  llvm::SmallVector<Access> accesses;
  const auto checked = module.walk([&](mlir::Operation *op) {
    if (mlir::failed(verifyMedusaAttributes(op)))
      return mlir::WalkResult::interrupt();
    if (mlir::isa<Guard, Access, Trap>(op) &&
        !mlir::isa_and_nonnull<mlir::LLVM::LLVMFuncOp>(op->getParentOp())) {
      op->emitOpError("requires an llvm.func body");
      return mlir::WalkResult::interrupt();
    }
    if (auto guard = mlir::dyn_cast<Guard>(op)) {
      if (guard.getId().empty()) {
        op->emitOpError("guard ID must not be empty");
        return mlir::WalkResult::interrupt();
      }
      guards.push_back(guard);
    } else if (auto access = mlir::dyn_cast<Access>(op)) {
      accesses.push_back(access);
    }
    return mlir::WalkResult::advance();
  });
  if (checked.wasInterrupted() ||
      module.walk([&](mlir::Block *block) {
        return mlir::failed(matchAccesses(*block, sites)) ? mlir::WalkResult::interrupt()
                                                        : mlir::WalkResult::advance();
      }).wasInterrupted())
    return mlir::failure();

  for (auto access : accesses)
    access.erase();
  for (auto guard : guards) {
    mlir::OpBuilder builder(guard);
    auto branch = mlir::LLVM::CondBrOp::create(
        builder, guard.getLoc(), guard.getCondition(), guard.getSuccess(),
        mlir::ValueRange{}, guard.getFailure(), mlir::ValueRange{});
    branch->setAttr(idAttribute, guard.getIdAttr());
    guard.erase();
  }
  return mlir::success();
}

} // namespace medusa
