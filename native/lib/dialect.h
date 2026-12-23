// Private dialect interface and access declarations carried across lowering.
#pragma once

#include "mlir/IR/Dialect.h"

#include "llvm/ADT/StringMap.h"

#include <string>

#include "MedusaDialect.h.inc"

namespace mlir {
class ModuleOp;
}

namespace medusa {

// Region and call access kind from an erased access marker, keyed by ID.
struct AccessSite {
  std::string region;
  std::string kind;
};
using AccessSites = llvm::StringMap<AccessSite>;

inline constexpr char idAttribute[] = "medusa.id";
inline constexpr char modeAttribute[] = "medusa.mode";
inline constexpr char contractAttribute[] = "medusa.contract";

mlir::LogicalResult lower(mlir::ModuleOp module, AccessSites &sites);

} // namespace medusa
