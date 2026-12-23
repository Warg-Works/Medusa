// Collects the LLVM signatures and surviving guard and access IDs.
#include "evidence.h"

#include "llvm/Config/llvm-config.h"
#include "llvm/IR/Dominators.h"
#include "llvm/IR/Instructions.h"
#include "llvm/IR/Module.h"

#include <set>

namespace medusa {
namespace {

llvm::StringRef idOf(const llvm::Instruction &instruction) {
  if (const auto *tag = instruction.getMetadata(idAttribute))
    return llvm::cast<llvm::MDString>(tag->getOperand(0))->getString();
  return {};
}

std::string signature(const llvm::Function &function) {
  std::string text;
  llvm::raw_string_ostream out(text);
  out << "(";
  llvm::interleaveComma(function.args(), out,
                        [&](const llvm::Argument &arg) { arg.getType()->print(out); });
  if (function.isVarArg())
    out << (function.arg_empty() ? "..." : ", ...");
  out << ") -> ";
  function.getReturnType()->print(out);
  return text;
}

} // namespace

llvm::json::Object evidence(llvm::Module &module, llvm::StringRef cpu,
                            const AccessSites &sites) {
  llvm::json::Array entries, accesses;
  std::set<llvm::StringRef> guards;
  for (auto &function : module) {
    if (function.isDeclaration())
      continue;
    if (!function.hasLocalLinkage()) {
      auto mode = function.getFnAttribute(modeAttribute);
      entries.push_back(llvm::json::Object{
          {"symbol", function.getName()}, {"signature", signature(function)},
          {"mode", mode.isValid() ? mode.getValueAsString() : llvm::StringRef()}});
    }
    llvm::SmallVector<std::pair<llvm::StringRef, llvm::BasicBlockEdge>> successEdges;
    for (const auto &block : function) {
      const auto *branch = llvm::dyn_cast<llvm::CondBrInst>(block.getTerminator());
      if (!branch || idOf(*branch).empty())
        continue;
      const auto id = idOf(*branch);
      guards.insert(id);
      if (branch->getSuccessor(0) != branch->getSuccessor(1))
        successEdges.emplace_back(id, llvm::BasicBlockEdge(&block, branch->getSuccessor(0)));
    }
    llvm::DominatorTree dominators(function);
    for (const auto &block : function) {
      if (!dominators.isReachableFromEntry(&block))
        continue;
      for (const auto &instruction : block) {
        const auto id = idOf(instruction);
        const auto site = sites.find(id);
        if (site == sites.end() || instruction.isTerminator())
          continue;
        std::set<llvm::StringRef> held;
        for (const auto &[guard, edge] : successEdges)
          if (dominators.dominates(edge, &block))
            held.insert(guard);
        llvm::StringRef kind = site->second.kind;
        if (llvm::isa<llvm::LoadInst>(instruction))
          kind = "read";
        else if (llvm::isa<llvm::StoreInst>(instruction))
          kind = "write";
        accesses.push_back(llvm::json::Object{{"id", id}, {"region", site->second.region},
                                              {"kind", kind}, {"guards", llvm::json::Array(held)}});
      }
    }
  }
  return llvm::json::Object{
      {"schema", 1},
      {"kind", "object"},
      {"triple", module.getTargetTriple().str()},
      {"llvm", std::to_string(LLVM_VERSION_MAJOR) + "." + std::to_string(LLVM_VERSION_MINOR) +
                   "." + std::to_string(LLVM_VERSION_PATCH)},
      {"entries", std::move(entries)},
      {"capabilities", llvm::json::Array{cpu}},
      {"guards", llvm::json::Array(guards)},
      {"accesses", std::move(accesses)},
      {"bindings", llvm::json::Array{}}};
}

} // namespace medusa
