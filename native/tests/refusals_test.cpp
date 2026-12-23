// A broken or unsupported module gives a message and no artifact.
// @spec FR-35, NFR-2
#include "support.h"

#include "llvm/ADT/SmallVector.h"
#include "llvm/ADT/StringRef.h"

/// Expects the status, no artifact, and an error that contains `named`.
static void refuses(const md_request &wrong, md_status status,
                    std::string_view named) {
  md_output *output = nullptr;
  const md_status got = md_compile(&wrong, &output);
  if (got != status)
    std::fprintf(stderr, "status %d in place of %d for %s\n", got, status,
                 std::string(named).c_str());
  CHECK(got == status);
  CHECK(output);
  CHECK(md_output_artifact(output).len == 0);

  bool found = false;
  llvm::SmallVector<llvm::StringRef> lines;
  const std::string all(text(md_output_diagnostics(output)));
  llvm::StringRef(all).split(lines, '\n', -1, /*KeepEmpty=*/false);
  CHECK(!lines.empty());
  for (llvm::StringRef line : lines) {
    auto parsed = llvm::json::parse(line);
    CHECK(static_cast<bool>(parsed));
    const auto *diagnostic = parsed->getAsObject();
    CHECK(diagnostic);
    CHECK(diagnostic->getInteger("schema") == 1);
    CHECK(diagnostic->getString("kind") == llvm::StringRef("diagnostic"));
    CHECK(diagnostic->getString("code") == llvm::StringRef("M6005"));
    CHECK(diagnostic->getString("severity") == llvm::StringRef("error"));
    const auto message = diagnostic->getString("message");
    CHECK(message && !message->empty());
    found |= message->contains(named);
  }
  if (!found)
    std::fprintf(stderr, "no message names %s:\n%s\n",
                 std::string(named).c_str(), all.c_str());
  CHECK(found);
  md_output_release(output);
}

static void refuses_module(const std::string &module, std::string_view named) {
  refuses(request(module), MD_INVALID_IR, named);
}

/// One function with this text as its only block.
static std::string body(std::string_view operations,
                        std::string_view attributes = "") {
  return module_with(
      std::string(R"("llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<i32 (ptr)>, linkage = #llvm.linkage<internal>, sym_name = "f#0", visibility_ = 0 : i64}> ({
  ^entry(%p: !llvm.ptr):
)") + std::string(operations) +
      "}) {" + std::string(attributes) + "} : () -> ()\n");
}

int main() {
  refuses_module("this is no module", "this");
  refuses_module("", "module");
  refuses_module(body("\"medusa.unknown\"() : () -> ()\n"), "medusa.unknown");
  refuses_module(body("\"llvm.return\"(%q) : (i32) -> ()\n"), "undeclared");

  const std::string load =
      "%v = \"llvm.load\"(%p) <{ordering = 0 : i64}> {";
  const std::string rest =
      "} : (!llvm.ptr) -> i32\n\"llvm.return\"(%v) : (i32) -> ()\n";
  refuses_module(body(load + "medusa.idd = \"f#0/a0\"" + rest), "medusa.idd");
  refuses_module(body(load + "medusa.id = 7 : i32" + rest), "medusa.id");
  refuses_module(body(load + rest, "medusa.modes = \"standard\""), "medusa.modes");

  // The access is announced, but no operation carries its ID.
  refuses_module(body(R"("medusa.access"() <{id = "f#0/a0", region = "v[]", kind = "read", guards = []}> : () -> ()
)" + load + rest),
                 "f#0/a0");
  // An operation carries an ID that nothing announced.
  refuses_module(body(load + "medusa.id = \"f#0/a1\"" + rest), "f#0/a1");

  refuses_module("\"builtin.module\"() ({\n^body:\n}) : () -> ()\n", "medusa.contract");
  refuses_module("\"builtin.module\"() ({\n^body:\n}) {medusa.contract = {entries = "
                 "[\"start\"], capabilities = [\"x86-64-v2\"]}} : () -> ()\n",
                 "start");

  const std::string valid = module_with("");
  md_request other = request(valid);
  other.triple = view("nvptx64-nvidia-cuda");
  refuses(other, MD_UNSUPPORTED, "nvptx64-nvidia-cuda");
  other = request(valid);
  other.triple = view("no-such-machine");
  refuses(other, MD_UNSUPPORTED, "no-such-machine");
  other = request(valid);
  other.cpu = view("x86-64-v9");
  refuses(other, MD_UNSUPPORTED, "x86-64-v9");
  other = request(valid);
  other.optimize = 4;
  refuses(other, MD_UNSUPPORTED, "4");

  // Nothing is left behind: a valid module still compiles.
  const md_request good = request(valid);
  md_output *output = nullptr;
  CHECK(md_compile(&good, &output) == MD_OK);
  CHECK(md_output_artifact(output).len > 0);
  md_output_release(output);
  md_output_release(nullptr);
  return 0;
}
