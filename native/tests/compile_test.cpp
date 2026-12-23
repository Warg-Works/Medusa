// A valid module becomes an object with its metadata, and its steps are announced.
// @spec FR-35
#include "support.h"

#include "llvm/BinaryFormat/ELF.h"
#include "llvm/Object/ELFObjectFile.h"
#include "llvm/Support/MemoryBuffer.h"

#include <algorithm>
#include <set>
#include <thread>
#include <vector>

/// The thin program of M1 with index 1, written by hand.
static const char THIN[] = R"("builtin.module"() ({
  "llvm.mlir.global"() <{addr_space = 0 : i32, constant, global_type = !llvm.array<3 x i32>, linkage = #llvm.linkage<internal>, sym_name = "numbers", value = dense<[7, 42, 9]> : tensor<3xi32>, visibility_ = 0 : i64}> ({}) : () -> () loc("thin.dusa":5:18)
  "llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<i32 (i32, ptr, ptr)>, linkage = #llvm.linkage<external>, sym_name = "md_rt_main", visibility_ = 0 : i64}> ({}) : () -> () loc("thin.dusa":4:1)
  "llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<i32 (ptr, i64)>, linkage = #llvm.linkage<internal>, sym_name = "pick#0", visibility_ = 0 : i64}> ({
  ^entry(%values: !llvm.ptr, %index: i64):
    %length = "llvm.mlir.constant"() <{value = 3 : i64}> : () -> i64 loc("thin.dusa":2:12)
    %inside = "llvm.icmp"(%index, %length) <{predicate = 6 : i64}> : (i64, i64) -> i1 loc("thin.dusa":2:12)
    "medusa.guard"(%inside)[^ok, ^bad] <{id = "pick#0/g0"}> : (i1) -> () loc("thin.dusa":2:12)
  ^ok:
    "medusa.access"() <{id = "pick#0/a0", region = "values[]", kind = "read", guards = ["pick#0/g0"]}> : () -> () loc("thin.dusa":2:12)
    %place = "llvm.getelementptr"(%values, %index) <{elem_type = i32, noWrapFlags = 0 : i32, rawConstantIndices = array<i32: -2147483648>}> : (!llvm.ptr, i64) -> !llvm.ptr loc("thin.dusa":2:12)
    %value = "llvm.load"(%place) <{ordering = 0 : i64}> {medusa.id = "pick#0/a0"} : (!llvm.ptr) -> i32 loc("thin.dusa":2:12)
    "llvm.return"(%value) : (i32) -> () loc("thin.dusa":2:5)
  ^bad:
    "medusa.trap"(%index, %length) <{check = "index {} is out of range for length {}", text = "values[index]", file = "thin.dusa", line = 2 : i32, column = 12 : i32, kinds = array<i32: 0, 0>}> : (i64, i64) -> () loc("thin.dusa":2:12)
  }) {medusa.mode = "standard"} : () -> () loc("thin.dusa":1:1)
  "llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<i32 ()>, linkage = #llvm.linkage<internal>, sym_name = "main#0", visibility_ = 0 : i64}> ({
    %values = "llvm.mlir.addressof"() <{global_name = @numbers}> : () -> !llvm.ptr loc("thin.dusa":5:18)
    %index = "llvm.mlir.constant"() <{value = 1 : i64}> : () -> i64 loc("thin.dusa":5:30)
    %value = "llvm.call"(%values, %index) <{CConv = #llvm.cconv<ccc>, TailCallKind = #llvm.tailcallkind<none>, callee = @"pick#0", fastmathFlags = #llvm.fastmath<none>, op_bundle_sizes = array<i32>, operandSegmentSizes = array<i32: 2, 0>}> : (!llvm.ptr, i64) -> i32 loc("thin.dusa":5:13)
    "llvm.return"(%value) : (i32) -> () loc("thin.dusa":7:5)
  }) {medusa.mode = "standard"} : () -> () loc("thin.dusa":4:1)
  "llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<i32 (i32, ptr)>, linkage = #llvm.linkage<external>, sym_name = "main", visibility_ = 0 : i64}> ({
  ^entry(%count: i32, %arguments: !llvm.ptr):
    %entry = "llvm.mlir.addressof"() <{global_name = @"main#0"}> : () -> !llvm.ptr loc("thin.dusa":4:1)
    %status = "llvm.call"(%count, %arguments, %entry) <{CConv = #llvm.cconv<ccc>, TailCallKind = #llvm.tailcallkind<none>, callee = @md_rt_main, fastmathFlags = #llvm.fastmath<none>, op_bundle_sizes = array<i32>, operandSegmentSizes = array<i32: 3, 0>}> : (i32, !llvm.ptr, !llvm.ptr) -> i32 loc("thin.dusa":4:1)
    "llvm.return"(%status) : (i32) -> () loc("thin.dusa":4:1)
  }) {medusa.mode = "standard"} : () -> () loc("thin.dusa":4:1)
}) {medusa.contract = {entries = ["main"], capabilities = ["x86-64-v2"]}} : () -> ()
)";

static void check_metadata(const md_output *output) {
  md_info info{};
  info.struct_size = sizeof(md_info);
  CHECK(md_query(&info) == MD_OK);
  const std::string version = std::to_string(info.llvm_major) + "." +
                              std::to_string(info.llvm_minor) + "." +
                              std::to_string(info.llvm_patch);
  auto expected = llvm::json::parse(R"({
    "schema": 1, "kind": "object", "triple": "x86_64-unknown-linux-gnu", "llvm": ")" +
                                    version + R"(",
    "entries": [{"symbol": "main", "signature": "(i32, ptr) -> i32", "mode": "standard"}],
    "capabilities": ["x86-64-v2"],
    "guards": ["pick#0/g0"],
    "accesses": [{"id": "pick#0/a0", "region": "values[]", "kind": "read", "guards": ["pick#0/g0"]}],
    "bindings": []
  })");
  CHECK(static_cast<bool>(expected));
  CHECK(llvm::json::Value(metadata(output)) == *expected);
}

static void check_object(md_view artifact, bool debug_info) {
  auto buffer = llvm::MemoryBuffer::getMemBufferCopy(text(artifact));
  auto parsed = llvm::object::ObjectFile::createObjectFile(*buffer);
  CHECK(static_cast<bool>(parsed));
  const auto *object =
      llvm::dyn_cast<llvm::object::ELF64LEObjectFile>(parsed->get());
  CHECK(object);
  const auto &header = object->getELFFile().getHeader();
  CHECK(header.e_type == llvm::ELF::ET_REL);
  CHECK(header.e_machine == llvm::ELF::EM_X86_64);

  std::set<std::string> defined, needed;
  for (const auto &symbol : object->symbols()) {
    const auto flags = llvm::cantFail(symbol.getFlags());
    if (!(flags & llvm::object::SymbolRef::SF_Global))
      continue;
    const std::string name = llvm::cantFail(symbol.getName()).str();
    (flags & llvm::object::SymbolRef::SF_Undefined ? needed : defined).insert(name);
  }
  CHECK(defined == std::set<std::string>{"main"});
  CHECK(needed.count("md_rt_main") == 1);

  bool has_debug_info = false;
  for (const auto &section : object->sections())
    has_debug_info |= llvm::cantFail(section.getName()) == ".debug_info";
  CHECK(has_debug_info == debug_info);
  if (debug_info)
    CHECK(text(artifact).find("thin.dusa") != std::string_view::npos);
}

static void check_steps(const std::vector<std::string> &steps) {
  auto at = steps.begin();
  auto optimize = steps.end();
  for (const char *pass : {"pass convert", "pass translate", "pass optimize", "pass emit"}) {
    at = std::find(at, steps.end(), pass);
    CHECK(at != steps.end());
    if (std::string_view(pass) == "pass optimize")
      optimize = at;
  }
  for (const char *function : {"function pick#0", "function main#0", "function main"})
    CHECK(std::find(optimize, steps.end(), function) != steps.end());
}

static void compile(uint32_t optimize, uint32_t debug_info) {
  std::vector<std::string> steps;
  md_request thin = request(THIN);
  thin.optimize = optimize;
  thin.debug_info = debug_info;
  thin.user = &steps;
  thin.progress = [](void *user, md_view step) {
    static_cast<std::vector<std::string> *>(user)->emplace_back(text(step));
  };
  md_output *output = nullptr;
  CHECK(md_compile(&thin, &output) == MD_OK);
  CHECK(output);
  CHECK(text(md_output_diagnostics(output)).empty());
  check_metadata(output);
  check_object(md_output_artifact(output), debug_info != 0);
  check_steps(steps);
  md_output_release(output);
}

int main() {
  for (uint32_t optimize = 0; optimize <= 3; ++optimize)
    for (uint32_t debug_info : {0u, 1u})
      compile(optimize, debug_info);

  // progress may be missing, and an output lives on after a later call.
  const md_request thin = request(THIN);
  md_output *first = nullptr, *second = nullptr;
  CHECK(md_compile(&thin, &first) == MD_OK);
  const std::string before(text(md_output_artifact(first)));
  CHECK(md_compile(&thin, &second) == MD_OK);
  md_output_release(second);
  CHECK(text(md_output_artifact(first)) == before);
  md_output_release(first);

  std::vector<std::thread> threads;
  for (uint32_t thread = 0; thread < 4; ++thread)
    threads.emplace_back(compile, thread, thread % 2);
  for (auto &thread : threads)
    thread.join();
  return 0;
}
