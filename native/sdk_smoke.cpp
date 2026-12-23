// Exercise the installed MLIR and LLVM libraries independently of Rust lowering.
#include "llvm/IR/DerivedTypes.h"
#include "llvm/IR/LLVMContext.h"
#include "mlir/IR/BuiltinTypes.h"

int main() {
  llvm::LLVMContext llvm_context;
  mlir::MLIRContext mlir_context;
  const auto *llvm_type = llvm::IntegerType::get(llvm_context, 64);
  const auto mlir_type = mlir::IntegerType::get(&mlir_context, 64);
  return llvm_type->getBitWidth() == 64 && mlir_type.getWidth() == 64 ? 0 : 1;
}
