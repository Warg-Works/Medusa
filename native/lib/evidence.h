// Reads object metadata from the translated LLVM module before optimization.
#pragma once

#include "dialect.h"

#include "llvm/Support/JSON.h"

namespace llvm {
class Module;
}

namespace medusa {

llvm::Expected<llvm::json::Object> evidence(llvm::Module &module,
                                            llvm::StringRef cpu,
                                            const AccessSites &sites);

} // namespace medusa
