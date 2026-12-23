/* The header has to be valid C11, since it is the contract with other languages. */
#include "medusa_backend.h"

_Static_assert(sizeof(((md_request *)0)->struct_size) == 4, "struct_size is a uint32_t");
_Static_assert(MD_OK == 0 && MD_VERSION == 1 && MD_UNSUPPORTED == 2 && MD_INVALID_IR == 3 &&
                   MD_FAILED == 4 && MD_INTERNAL == 5,
               "the statuses are part of the contract");

md_status query_from_c(md_info *info) { return md_query(info); }
