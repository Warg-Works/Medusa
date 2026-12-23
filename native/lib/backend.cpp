// Exposes the native compiler through the versioned C ABI.
#include "compiler.h"

#include "llvm/Config/llvm-config.h"

#include <cstring>
#include <memory>

namespace {

// An allocation failure or a throwing callback still gets a complete refusal.
md_output internalError{
    {}, {},
    "{\"schema\":1,\"kind\":\"diagnostic\",\"code\":\"M6005\",\"severity\":\"error\","
    "\"message\":\"internal failure in md_compile\",\"cause\":null,\"span\":null,"
    "\"related\":[],\"help\":[]}\n"};

// An older caller may supply only the prefix, without md_request alignment.
uint32_t read_prefix(const void *address, size_t offset) {
  uint32_t value;
  std::memcpy(&value, static_cast<const unsigned char *>(address) + offset,
              sizeof(value));
  return value;
}

md_view view(const std::string &bytes) {
  return {reinterpret_cast<const uint8_t *>(bytes.data()), bytes.size()};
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

md_status md_compile(const md_request *request, md_output **output) {
  if (!request) {
    if (output)
      *output = &internalError;
    return MD_INTERNAL;
  }
  if (read_prefix(request, offsetof(md_request, struct_size)) < sizeof(md_request))
    return MD_VERSION;
  if (read_prefix(request, offsetof(md_request, abi_version)) != MD_ABI_VERSION ||
      read_prefix(request, offsetof(md_request, ir_version)) != MD_IR_VERSION)
    return MD_VERSION;

  if (!output)
    return MD_INTERNAL;
  *output = nullptr;
  try {
    auto result = std::make_unique<md_output>();
    const auto status = medusa::compile(*request, *result);
    *output = result.release();
    return status;
  } catch (...) {
    *output = &internalError;
    return MD_INTERNAL;
  }
}

md_view md_output_artifact(const md_output *output) {
  return output ? view(output->artifact) : md_view{};
}

md_view md_output_metadata(const md_output *output) {
  return output ? view(output->metadata) : md_view{};
}

md_view md_output_diagnostics(const md_output *output) {
  return output ? view(output->diagnostics) : md_view{};
}

void md_output_release(md_output *output) {
  if (output != &internalError)
    delete output;
}
