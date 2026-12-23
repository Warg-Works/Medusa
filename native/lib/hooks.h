// Private checkpoints shared by the ordinary backend and the test backend.
#pragma once

namespace llvm {
class Module;
class StringRef;
}

namespace medusa {

void beforeEvidence(llvm::Module &module);
void afterFunctionAnnouncement(const llvm::StringRef &name);

} // namespace medusa
