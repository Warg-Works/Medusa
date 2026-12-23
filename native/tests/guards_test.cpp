// An access lists exactly the guards that hold on every path to it, and every ID arrives.
// @spec FR-35 (ABI02)
#include "support.h"

#include <map>
#include <set>
#include <vector>

using Guards = std::set<std::string>;

/// What the metadata say about one access.
struct Access {
  std::string region, kind;
  Guards guards;
};

/// One function `name` with these blocks. The first block sees %p, %i, %c and %d.
static std::string function(std::string_view name, std::string_view blocks) {
  return R"("llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<void (ptr, i64, i1, i1)>, linkage = #llvm.linkage<internal>, sym_name = ")" +
         std::string(name) + R"(", visibility_ = 0 : i64}> ({
  ^entry(%p: !llvm.ptr, %i: i64, %c: i1, %d: i1):
)" + std::string(blocks) +
         "}) {medusa.mode = \"standard\"} : () -> ()\n";
}

static std::string guard(std::string_view id, std::string_view success,
                         std::string_view failure) {
  return "\"medusa.guard\"(%c)[^" + std::string(success) + ", ^" +
         std::string(failure) + "] <{id = \"" + std::string(id) +
         "\"}> : (i1) -> ()\n";
}

static std::string jump(std::string_view target) {
  return "\"llvm.br\"()[^" + std::string(target) + "] : () -> ()\n";
}

/// An ordinary branch, which is no guard.
static std::string either(std::string_view one, std::string_view other) {
  return "\"llvm.cond_br\"(%d)[^" + std::string(one) + ", ^" +
         std::string(other) +
         "] <{operandSegmentSizes = array<i32: 1, 0, 0>}> : (i1) -> ()\n";
}

/// Announces an access. The guards named here are always wrong, because the
/// library has to find the true ones itself.
static std::string announce(std::string_view id, std::string_view region,
                            std::string_view kind) {
  return "\"medusa.access\"() <{id = \"" + std::string(id) +
         "\", region = \"" + std::string(region) + "\", kind = \"" +
         std::string(kind) + "\", guards = [\"f#0/g77\"]}> : () -> ()\n";
}

/// A read with its announcement. Each needs its own name for the value.
static std::string read(std::string_view id, std::string_view value = "v") {
  return announce(id, "v[]", "read") + "%" + std::string(value) +
         " = \"llvm.load\"(%p) <{ordering = 0 : i64}> {medusa.id = \"" +
         std::string(id) + "\"} : (!llvm.ptr) -> i32\n";
}

static const std::string RETURN = "\"llvm.return\"() : () -> ()\n";
static const std::string TRAP =
    R"("medusa.trap"(%i, %i) <{check = "index {} is out of range for length {}", text = "v[i]", file = "f.dusa", line = 1 : i32, column = 1 : i32, kinds = array<i32: 0, 0>}> : (i64, i64) -> ()
)";
static const std::string BAD = "^bad:\n" + TRAP;

static std::string string(const llvm::json::Object &object,
                          llvm::StringRef key) {
  const auto value = object.getString(key);
  CHECK(value);
  return value->str();
}

static Guards strings(const llvm::json::Object &object, llvm::StringRef key) {
  const auto *values = object.getArray(key);
  CHECK(values);
  Guards result;
  for (const auto &value : *values) {
    CHECK(value.getAsString());
    // No ID stands twice in a list.
    CHECK(result.insert(value.getAsString()->str()).second);
  }
  return result;
}

static std::map<std::string, Access> compile(const std::string &functions,
                                             uint32_t optimize,
                                             const Guards &all_guards) {
  const std::string module = module_with(functions);
  md_request wanted = request(module);
  wanted.optimize = optimize;
  md_output *output = nullptr;
  const md_status status = md_compile(&wanted, &output);
  if (status != MD_OK && output)
    std::fprintf(stderr, "%s\n",
                 std::string(text(md_output_diagnostics(output))).c_str());
  CHECK(status == MD_OK);
  const auto found = metadata(output);
  md_output_release(output);

  CHECK(strings(found, "guards") == all_guards);
  std::map<std::string, Access> result;
  const auto *accesses = found.getArray("accesses");
  CHECK(accesses);
  for (const auto &value : *accesses) {
    const auto *access = value.getAsObject();
    CHECK(access);
    const bool added =
        result
            .insert({string(*access, "id"),
                     {string(*access, "region"), string(*access, "kind"),
                      strings(*access, "guards")}})
            .second;
    CHECK(added); // copies count once
  }
  return result;
}

/// Compiles the functions and expects these guards, in every access and no other.
static void expect(const char *name, const std::string &functions,
                   const Guards &all_guards,
                   const std::map<std::string, Guards> &wanted) {
  for (uint32_t optimize : {0u, 3u}) {
    std::fprintf(stderr, "%s, optimize %u\n", name, optimize);
    const auto found = compile(functions, optimize, all_guards);
    CHECK(found.size() == wanted.size());
    for (const auto &[id, guards] : wanted) {
      CHECK(found.count(id) == 1);
      CHECK(found.at(id).guards == guards);
      CHECK(found.at(id).region == "v[]" && found.at(id).kind == "read");
    }
  }
}

static void paths() {
  expect("a guard, then the access",
         function("f#0", guard("f#0/g0", "ok", "bad") + "^ok:\n" +
                             read("f#0/a0") + RETURN + BAD),
         {"f#0/g0"}, {{"f#0/a0", {"f#0/g0"}}});

  expect("two guards in a row",
         function("f#0", guard("f#0/g0", "next", "bad") + "^next:\n" +
                             guard("f#0/g1", "ok", "bad") + "^ok:\n" +
                             read("f#0/a0") + RETURN + BAD),
         {"f#0/g0", "f#0/g1"}, {{"f#0/a0", {"f#0/g0", "f#0/g1"}}});

  expect("an access on the failure edge",
         function("f#0", guard("f#0/g0", "ok", "bad") + "^ok:\n" + RETURN +
                             "^bad:\n" + read("f#0/a0") + TRAP),
         {"f#0/g0"}, {{"f#0/a0", {}}});

  expect("an access before its guard in one block",
         function("f#0", read("f#0/a0") + guard("f#0/g0", "ok", "bad") +
                             "^ok:\n" + RETURN + BAD),
         {"f#0/g0"}, {{"f#0/a0", {}}});

  expect("a guard on one of two joining paths",
         function("f#0", either("checked", "join") + "^checked:\n" +
                             guard("f#0/g0", "join", "bad") + "^join:\n" +
                             read("f#0/a0") + RETURN + BAD),
         {"f#0/g0"}, {{"f#0/a0", {}}});

  // The same with the paths in the other order, so that neither is preferred.
  expect("a failure that leads on to the access",
         function("f#0", guard("f#0/g0", "join", "other") + "^other:\n" +
                             jump("join") + "^join:\n" + read("f#0/a0") +
                             RETURN),
         {"f#0/g0"}, {{"f#0/a0", {}}});

  expect("a copy of one guard on both paths",
         function("f#0", either("left", "right") + "^left:\n" +
                             guard("f#0/g0", "join", "bad") + "^right:\n" +
                             guard("f#0/g0", "join", "bad") + "^join:\n" +
                             read("f#0/a0") + RETURN + BAD),
         {"f#0/g0"}, {{"f#0/a0", {"f#0/g0"}}});

  expect("two copies of an access under different guards",
         function("f#0", guard("f#0/g0", "split", "bad") + "^split:\n" +
                             either("left", "right") + "^left:\n" +
                             guard("f#0/g1", "one", "bad") + "^one:\n" +
                             read("f#0/a0", "v") + RETURN + "^right:\n" +
                             guard("f#0/g2", "two", "bad") + "^two:\n" +
                             read("f#0/a0", "w") + RETURN + BAD),
         {"f#0/g0", "f#0/g1", "f#0/g2"}, {{"f#0/a0", {"f#0/g0"}}});

  // The guard inside the loop holds only from the second round on. The one
  // before the loop holds in every round.
  expect("an access in a loop before a guard of the loop",
         function("f#0", guard("f#0/g0", "loop", "bad") + "^loop:\n" +
                             read("f#0/a0") +
                             guard("f#0/g1", "again", "bad") + "^again:\n" +
                             read("f#0/a1", "w") + either("loop", "end") +
                             "^end:\n" + RETURN + BAD),
         {"f#0/g0", "f#0/g1"},
         {{"f#0/a0", {"f#0/g0"}}, {"f#0/a1", {"f#0/g0", "f#0/g1"}}});

  expect("a guard with one block as both targets",
         function("f#0", guard("f#0/g0", "ok", "ok") + "^ok:\n" +
                             read("f#0/a0") + RETURN),
         {"f#0/g0"}, {{"f#0/a0", {}}});

  expect("a block that cannot be reached before the access",
         function("f#0", guard("f#0/g0", "ok", "bad") + "^dead:\n" +
                             jump("ok") + "^ok:\n" + read("f#0/a0") + RETURN +
                             BAD),
         {"f#0/g0"}, {{"f#0/a0", {"f#0/g0"}}});

  const std::string call =
      R"("llvm.call"(%p, %i, %c, %d) <{CConv = #llvm.cconv<ccc>, TailCallKind = #llvm.tailcallkind<none>, callee = @"f#0", fastmathFlags = #llvm.fastmath<none>, op_bundle_sizes = array<i32>, operandSegmentSizes = array<i32: 4, 0>}> : (!llvm.ptr, i64, i1, i1) -> ()
)";
  expect("a guard in the caller only",
         function("f#0", read("f#0/a0") + RETURN) +
             function("g#0", guard("g#0/g0", "ok", "bad") + "^ok:\n" + call +
                                 RETURN + BAD),
         {"g#0/g0"}, {{"f#0/a0", {}}});
}

/// Guard, load, store and call are the four operations that carry an ID. The
/// kind of a load and a store comes from the instruction, not from its mark.
static void operations() {
  const std::string body =
      guard("f#0/g0", "ok", "bad") + "^ok:\n" +
      announce("f#0/a0", "first[]", "write") +
      "%v = \"llvm.load\"(%p) <{ordering = 0 : i64}> {medusa.id = "
      "\"f#0/a0\"} : (!llvm.ptr) -> i32\n" +
      announce("f#0/a1", "second[]", "read") +
      "\"llvm.store\"(%v, %p) <{ordering = 0 : i64}> {medusa.id = "
      "\"f#0/a1\"} : (i32, !llvm.ptr) -> ()\n" +
      announce("f#0/a2", "third[]", "write") +
      R"("llvm.call"(%p) <{CConv = #llvm.cconv<ccc>, TailCallKind = #llvm.tailcallkind<none>, callee = @"fill#0", fastmathFlags = #llvm.fastmath<none>, op_bundle_sizes = array<i32>, operandSegmentSizes = array<i32: 1, 0>}> {medusa.id = "f#0/a2"} : (!llvm.ptr) -> ()
)" + announce("f#0/a3", "fourth[]", "read") +
      R"("llvm.call"(%p) <{CConv = #llvm.cconv<ccc>, TailCallKind = #llvm.tailcallkind<none>, callee = @"fill#0", fastmathFlags = #llvm.fastmath<none>, op_bundle_sizes = array<i32>, operandSegmentSizes = array<i32: 1, 0>}> {medusa.id = "f#0/a3"} : (!llvm.ptr) -> ()
)" + RETURN + BAD;
  const std::string fill =
      R"("llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<void (ptr)>, linkage = #llvm.linkage<internal>, sym_name = "fill#0", visibility_ = 0 : i64}> ({
  ^entry(%p: !llvm.ptr):
    "llvm.return"() : () -> ()
  }) {medusa.mode = "standard"} : () -> ()
)";
  const std::map<std::string, std::pair<std::string, std::string>> wanted = {
      {"f#0/a0", {"first[]", "read"}},
      {"f#0/a1", {"second[]", "write"}},
      {"f#0/a2", {"third[]", "write"}},
      {"f#0/a3", {"fourth[]", "read"}}};
  for (uint32_t optimize : {0u, 3u}) {
    const auto found =
        compile(fill + function("f#0", body), optimize, {"f#0/g0"});
    CHECK(found.size() == wanted.size());
    for (const auto &[id, access] : wanted) {
      CHECK(found.count(id) == 1);
      CHECK(found.at(id).region == access.first);
      CHECK(found.at(id).kind == access.second);
      CHECK(found.at(id).guards == Guards{"f#0/g0"});
    }
  }
}

int main() {
  paths();
  operations();
  return 0;
}
