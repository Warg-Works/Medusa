// Native compilation result storage and request implementation behind the C ABI.
#pragma once

#include "medusa_backend.h"

#include <string>

// All byte views returned by the C ABI borrow from this result.
struct md_output {
  std::string artifact;
  std::string metadata;
  std::string diagnostics;
};

namespace medusa {

md_status compile(const md_request &request, md_output &output);

} // namespace medusa
