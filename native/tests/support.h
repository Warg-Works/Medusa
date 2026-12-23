// What the tests of the native library share: checks, requests and modules as text.
#pragma once

#include "medusa_backend.h"

#include "llvm/Support/JSON.h"

#include <cstdio>
#include <cstdlib>
#include <string>
#include <string_view>

#define CHECK(condition)                                                       \
  do {                                                                         \
    if (!(condition)) {                                                        \
      std::fprintf(stderr, "%s:%d: failed: %s\n", __FILE__, __LINE__,          \
                   #condition);                                                \
      std::exit(1);                                                            \
    }                                                                          \
  } while (false)

inline md_view view(std::string_view text) {
  return {reinterpret_cast<const uint8_t *>(text.data()), text.size()};
}

inline std::string_view text(md_view view) {
  return {reinterpret_cast<const char *>(view.data), view.len};
}

/// A valid request for the Linux target. The module must outlive the call.
inline md_request request(std::string_view module) {
  md_request result{};
  result.struct_size = sizeof(md_request);
  result.abi_version = MD_ABI_VERSION;
  result.ir_version = MD_IR_VERSION;
  result.triple = view("x86_64-unknown-linux-gnu");
  result.cpu = view("x86-64-v2");
  result.module = view(module);
  return result;
}

/// Parses the metadata, or ends the test.
inline llvm::json::Object metadata(const md_output *output) {
  auto parsed = llvm::json::parse(text(md_output_metadata(output)));
  if (!parsed) {
    std::fprintf(stderr, "metadata are not JSON: %s\n",
                 llvm::toString(parsed.takeError()).c_str());
    std::exit(1);
  }
  CHECK(parsed->getAsObject());
  return *parsed->getAsObject();
}

/// Puts the functions of a test into a module with its contract and an entry.
inline std::string module_with(std::string_view functions) {
  return std::string(R"("builtin.module"() ({
  "llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<i32 (i32, ptr)>, linkage = #llvm.linkage<external>, sym_name = "main", visibility_ = 0 : i64}> ({
  ^entry(%count: i32, %values: !llvm.ptr):
    "llvm.return"(%count) : (i32) -> ()
  }) {medusa.mode = "standard"} : () -> ()
)") + std::string(functions) +
         R"(}) {medusa.contract = {entries = ["main"], capabilities = ["x86-64-v2"]}} : () -> ()
)";
}
