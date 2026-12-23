// Private checkpoints shared by the ordinary backend and the test backend.
#pragma once

namespace llvm {
class Module;
}

namespace medusa {

void beforeEvidence(llvm::Module &module);

} // namespace medusa
