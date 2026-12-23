// Another ABI or IR version is refused before anything else is read.
// @spec FR-35 (ABI01)
#include "support.h"

#include <cstddef>
#include <cstring>
#include <sys/mman.h>
#include <unistd.h>

extern "C" md_status query_from_c(md_info *info);

/// Copies the first bytes of a request to the end of a page. Reading any byte
/// after them ends the test with a signal.
static const md_request *cut_off(const md_request &full, size_t bytes) {
  const size_t page = static_cast<size_t>(sysconf(_SC_PAGESIZE));
  void *memory = mmap(nullptr, 2 * page, PROT_READ | PROT_WRITE,
                      MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
  CHECK(memory != MAP_FAILED);
  CHECK(mprotect(static_cast<char *>(memory) + page, page, PROT_NONE) == 0);
  // The fields up to ir_version are 4 bytes each, so the start stays aligned
  // well enough for them.
  char *start = static_cast<char *>(memory) + page - bytes;
  std::memcpy(start, &full, bytes);
  return reinterpret_cast<const md_request *>(start);
}

static void refuses(const md_request &wrong) {
  const size_t versions = offsetof(md_request, ir_version) + sizeof(uint32_t);
  char marker;
  auto *untouched = reinterpret_cast<md_output *>(&marker);
  md_output *output = untouched;
  CHECK(md_compile(cut_off(wrong, versions), &output) == MD_VERSION);
  CHECK(output == untouched);
}

int main() {
  md_info info{};
  info.struct_size = sizeof(md_info);
  CHECK(query_from_c(&info) == MD_OK);
  CHECK(info.abi_version == 1 && info.ir_version == 1);
  CHECK(info.llvm_major == 23 && info.llvm_minor == 1);
  CHECK(info.has_x86_64 == 1);
  CHECK(info.has_nvptx == 0);

  md_info small{};
  small.struct_size = 4;
  small.abi_version = 77;
  CHECK(md_query(&small) == MD_VERSION);
  CHECK(small.abi_version == 77);

  for (uint32_t other : {0u, 2u, 0xffffffffu}) {
    md_request abi = request("");
    abi.abi_version = other;
    refuses(abi);

    md_request ir = request("");
    ir.ir_version = other;
    refuses(ir);
  }

  md_request short_request = request("");
  short_request.struct_size = sizeof(md_request) - 1;
  refuses(short_request);
  return 0;
}
