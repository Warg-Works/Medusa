// Changes the fixed test program only in the integration-test backend.
#include "hooks.h"

#ifdef MEDUSA_BACKEND_TESTING
#include "dialect.h"

#include "llvm/ADT/STLExtras.h"
#include "llvm/IR/Instructions.h"
#include "llvm/IR/Module.h"

#include <cstdlib>

namespace medusa {
namespace {

bool hasId(const llvm::Instruction &instruction, llvm::StringRef id) {
  const auto *node = instruction.getMetadata(idAttribute);
  return node && llvm::cast<llvm::MDString>(node->getOperand(0))->getString() == id;
}

} // namespace

void beforeEvidence(llvm::Module &module) {
  const auto *value = std::getenv("MEDUSA_TEST_FAULT");
  if (!value)
    return;
  llvm::StringRef id(value);
  const bool drop = id.consume_front("drop-guard:");
  if (!drop && !id.consume_front("detach-access:"))
    return;

  for (auto &function : module) {
    for (auto &block : function) {
      auto *branch = llvm::dyn_cast<llvm::CondBrInst>(block.getTerminator());
      if (!branch || !branch->getMetadata(idAttribute))
        continue;
      auto *success = branch->getSuccessor(0);
      auto *failure = branch->getSuccessor(1);
      if (success == failure)
        continue;
      if (drop && hasId(*branch, id)) {
        failure->removePredecessor(&block);
        llvm::UncondBrInst::Create(success, branch->getIterator());
        branch->eraseFromParent();
      } else if (!drop && success->phis().empty() &&
                 llvm::any_of(*success, [&](const auto &op) { return hasId(op, id); })) {
        // In the fixed program the access is in the guard's immediate success block.
        failure->removePredecessor(&block);
        branch->setSuccessor(1, success);
      }
    }
  }
}

} // namespace medusa
#else
void medusa::beforeEvidence(llvm::Module &) {}
#endif
