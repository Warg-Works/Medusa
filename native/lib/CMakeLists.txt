# Build the native C ABI for production and integration tests.
add_library(medusa_backend_objects OBJECT backend.cpp)
target_compile_features(medusa_backend_objects PRIVATE cxx_std_17)
target_include_directories(medusa_backend_objects PRIVATE ../include)
target_include_directories(medusa_backend_objects SYSTEM PRIVATE ${LLVM_INCLUDE_DIRS})
set_target_properties(medusa_backend_objects PROPERTIES POSITION_INDEPENDENT_CODE ON)

foreach(backend medusa_backend medusa_backend_testing)
    add_library(${backend} SHARED)
    target_link_libraries(${backend} PRIVATE medusa_backend_objects)
endforeach()
