// Collects the LLVM signatures and surviving guard and access IDs.
#include "evidence.h"

#include "llvm/ADT/BitVector.h"
#include "llvm/ADT/DenseMap.h"
#include "llvm/ADT/MapVector.h"
#include "llvm/ADT/PostOrderIterator.h"
#include "llvm/Config/llvm-config.h"
#include "llvm/IR/CFG.h"
#include "llvm/IR/Instructions.h"
#include "llvm/IR/Module.h"

#include <map>
#include <optional>
#include <set>

namespace medusa {
namespace {

llvm::StringRef idOf(const llvm::Instruction &instruction) {
  if (const auto *tag = instruction.getMetadata(idAttribute))
    return llvm::cast<llvm::MDString>(tag->getOperand(0))->getString();
  return {};
}

using GuardSet = std::set<llvm::StringRef>;
using BlockFacts = llvm::DenseMap<const llvm::BasicBlock *, llvm::BitVector>;

// IDs name facts, not particular branch instructions: a copy can prove the same fact.
struct FunctionGuards {
  llvm::MapVector<llvm::StringRef, unsigned> ids;
  BlockFacts atEntry;
};

FunctionGuards analyze(llvm::Function &function, GuardSet &guards) {
  FunctionGuards facts;
  for (const auto &block : function) {
    const auto *branch = llvm::dyn_cast<llvm::CondBrInst>(block.getTerminator());
    if (!branch)
      continue;
    const auto id = idOf(*branch);
    if (id.empty())
      continue;
    guards.insert(id);
    facts.ids.try_emplace(id, facts.ids.size());
  }

  llvm::ReversePostOrderTraversal<llvm::Function *> reachable(&function);
  const auto *entry = &function.getEntryBlock();
  const llvm::BitVector all(facts.ids.size(), true);
  for (const auto *block : reachable)
    facts.atEntry.try_emplace(block, block == entry ? llvm::BitVector(all.size()) : all);

  // Start at the greatest solution except at entry. Each intersection can only
  // remove bits, so loops converge and cannot prove facts on their first turn.
  bool changed;
  do {
    changed = false;
    for (const auto *block : reachable) {
      if (block == entry)
        continue;
      auto held = all;
      for (const auto *predecessor : llvm::predecessors(block)) {
        const auto before = facts.atEntry.find(predecessor);
        if (before == facts.atEntry.end())
          continue;
        auto onEdge = before->second;
        const auto *branch = llvm::dyn_cast<llvm::CondBrInst>(predecessor->getTerminator());
        if (branch && branch->getSuccessor(0) == block && branch->getSuccessor(1) != block) {
          const auto id = facts.ids.find(idOf(*branch));
          if (id != facts.ids.end())
            onEdge.set(id->second);
        }
        held &= onEdge;
      }
      auto &known = facts.atEntry.find(block)->second;
      if (known != held) {
        known = std::move(held);
        changed = true;
      }
    }
  } while (changed);
  return facts;
}

// One listing per observed access ID, with facts intersected over its reachable copies.
struct ObservedAccess {
  llvm::StringRef region;
  llvm::StringRef kind;
  std::optional<GuardSet> held;
};

llvm::StringRef accessKind(const llvm::Instruction &instruction, const AccessSite &site) {
  if (llvm::isa<llvm::LoadInst>(instruction))
    return "read";
  if (llvm::isa<llvm::StoreInst>(instruction))
    return "write";
  if (llvm::isa<llvm::CallInst>(instruction))
    return site.kind;
  return {};
}

void intersect(GuardSet &held, const GuardSet &next) {
  for (auto it = held.begin(); it != held.end();) {
    if (next.count(*it))
      ++it;
    else
      it = held.erase(it);
  }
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

llvm::Expected<llvm::json::Object> evidence(llvm::Module &module,
                                            llvm::StringRef cpu,
                                            const AccessSites &sites) {
  llvm::json::Array entries;
  GuardSet guards;
  std::map<llvm::StringRef, ObservedAccess> accesses;
  for (auto &function : module) {
    if (function.isDeclaration())
      continue;
    if (!function.hasLocalLinkage()) {
      auto mode = function.getFnAttribute(modeAttribute);
      entries.push_back(llvm::json::Object{
          {"symbol", function.getName()}, {"signature", signature(function)},
          {"mode", mode.isValid() ? mode.getValueAsString() : llvm::StringRef()}});
    }
    const auto facts = analyze(function, guards);
    for (const auto &block : function) {
      const auto reachable = facts.atEntry.find(&block);
      GuardSet held;
      if (reachable != facts.atEntry.end())
        for (const auto &[id, bit] : facts.ids)
          if (reachable->second.test(bit))
            held.insert(id);
      for (const auto &instruction : block) {
        const auto id = idOf(instruction);
        const auto site = sites.find(id);
        if (site == sites.end())
          continue;
        const auto kind = accessKind(instruction, site->second);
        if (kind.empty())
          continue;
        auto [access, inserted] = accesses.try_emplace(
            id, ObservedAccess{site->second.region, kind, std::nullopt});
        if (!inserted && access->second.kind != kind)
          return llvm::createStringError("translated copies disagree on access kind: %s",
                                         id.str().c_str());
        if (reachable == facts.atEntry.end())
          continue;
        auto &acrossCopies = access->second.held;
        if (acrossCopies)
          intersect(*acrossCopies, held);
        else
          acrossCopies = held;
      }
    }
  }
  llvm::json::Array accessList;
  for (const auto &[id, access] : accesses)
    accessList.push_back(llvm::json::Object{
        {"id", id}, {"region", access.region}, {"kind", access.kind},
        // Keep an unreachable access's ID, but do not claim any guard for it.
        {"guards", access.held ? llvm::json::Array(*access.held) : llvm::json::Array{}}});
  return llvm::json::Object{
      {"schema", 1},
      {"kind", "object"},
      {"triple", module.getTargetTriple().str()},
      {"llvm", std::to_string(LLVM_VERSION_MAJOR) + "." + std::to_string(LLVM_VERSION_MINOR) +
                   "." + std::to_string(LLVM_VERSION_PATCH)},
      {"entries", std::move(entries)},
      {"capabilities", llvm::json::Array{cpu}},
      {"guards", llvm::json::Array(guards)},
      {"accesses", std::move(accessList)},
      {"bindings", llvm::json::Array{}}};
}

} // namespace medusa
