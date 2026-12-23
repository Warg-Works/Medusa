// Checks the C ABI version prefix before touching a compilation request.
#include "medusa_backend.h"

#include "llvm/Config/llvm-config.h"

#include <cstring>

namespace {

// An older caller may supply only the prefix, without md_request alignment.
uint32_t read_prefix(const void *address, size_t offset) {
  uint32_t value;
  std::memcpy(&value, static_cast<const unsigned char *>(address) + offset,
              sizeof(value));
  return value;
}

} // namespace

md_status md_query(md_info *info) {
  if (!info)
    return MD_INTERNAL;
  if (read_prefix(info, offsetof(md_info, struct_size)) < sizeof(md_info))
    return MD_VERSION;

  info->abi_version = MD_ABI_VERSION;
  info->ir_version = MD_IR_VERSION;
  info->llvm_major = LLVM_VERSION_MAJOR;
  info->llvm_minor = LLVM_VERSION_MINOR;
  info->llvm_patch = LLVM_VERSION_PATCH;
  info->has_x86_64 = 1;
  info->has_nvptx = 0;
  return MD_OK;
}

md_status md_compile(const md_request *request, md_output **) {
  if (!request)
    return MD_INTERNAL;
  if (read_prefix(request, offsetof(md_request, struct_size)) < sizeof(md_request))
    return MD_VERSION;
  if (read_prefix(request, offsetof(md_request, abi_version)) != MD_ABI_VERSION ||
      read_prefix(request, offsetof(md_request, ir_version)) != MD_IR_VERSION)
    return MD_VERSION;

  return MD_INTERNAL;
}
