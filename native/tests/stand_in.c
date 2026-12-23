/* A native library that reports LLVM_MAJOR and refuses every module, for the tests of medusa. */
#include "medusa_backend.h"

#include <string.h>

struct md_output {
    char unused;
};

static md_output refusal;

static const char DIAGNOSTICS[] =
    "{\"schema\": 1, \"kind\": \"diagnostic\", \"code\": \"M6005\", \"severity\": \"error\", "
    "\"message\": \"the stand-in refuses \\\"pick#0\\\"\", \"cause\": null, \"span\": null, "
    "\"related\": [], \"help\": []}\n";

md_status md_query(md_info *info) {
    if (info->struct_size < sizeof *info)
        return MD_VERSION;
    info->abi_version = MD_ABI_VERSION;
    info->ir_version = MD_IR_VERSION;
    info->llvm_major = LLVM_MAJOR;
    info->llvm_minor = 1;
    info->llvm_patch = 8;
    info->has_x86_64 = 1;
    info->has_nvptx = 0;
    return MD_OK;
}

md_status md_compile(const md_request *request, md_output **output) {
    (void)request;
    *output = &refusal;
    return MD_FAILED;
}

static md_view nothing(void) {
    md_view view = {0, 0};
    return view;
}

md_view md_output_artifact(const md_output *output) {
    (void)output;
    return nothing();
}

md_view md_output_metadata(const md_output *output) {
    (void)output;
    return nothing();
}

md_view md_output_diagnostics(const md_output *output) {
    md_view view = {(const uint8_t *)DIAGNOSTICS, strlen(DIAGNOSTICS)};
    (void)output;
    return view;
}

void md_output_release(md_output *output) { (void)output; }
