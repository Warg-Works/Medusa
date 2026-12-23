/* C11 interface to the Medusa native compiler. */
#ifndef MEDUSA_BACKEND_H
#define MEDUSA_BACKEND_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define MD_ABI_VERSION 1u
#define MD_IR_VERSION 1u

/* Borrowed bytes whose lifetime is set by the call that provides them. */
typedef struct {
  const uint8_t *data;
  size_t len;
} md_view;

/* Library-owned result, released by md_output_release. */
typedef struct md_output md_output;

/* Stable numeric status codes shared by callers and the library. */
typedef enum {
  MD_OK = 0,
  MD_VERSION = 1,
  MD_UNSUPPORTED = 2,
  MD_INVALID_IR = 3,
  MD_FAILED = 4,
  MD_INTERNAL = 5
} md_status;

/* Library versions and available compilation targets. */
typedef struct {
  uint32_t struct_size;
  uint32_t abi_version, ir_version;
  uint32_t llvm_major, llvm_minor, llvm_patch;
  uint32_t has_x86_64, has_nvptx;
} md_info;

/* Caller-owned compilation settings and generic MLIR text. */
typedef struct {
  uint32_t struct_size;
  uint32_t abi_version, ir_version;
  md_view triple;
  md_view cpu;
  uint32_t optimize;
  uint32_t debug_info;
  md_view module;
  void (*progress)(void *user, md_view step);
  void *user;
} md_request;

md_status md_query(md_info *info);
md_status md_compile(const md_request *request, md_output **output);
md_view md_output_artifact(const md_output *output);
md_view md_output_metadata(const md_output *output);
md_view md_output_diagnostics(const md_output *output);
void md_output_release(md_output *output);

#ifdef __cplusplus
}
#endif

#endif
