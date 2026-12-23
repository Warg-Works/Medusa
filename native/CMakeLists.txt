# Find the pinned Fedora SDK and compile an independent native link smoke test.
cmake_minimum_required(VERSION 3.29)
project(MedusaNative LANGUAGES C CXX)

find_package(ZLIB REQUIRED)
find_package(LLVM 23.1 REQUIRED CONFIG)
if(NOT LLVM_VERSION_MAJOR EQUAL 23 OR NOT LLVM_VERSION_MINOR EQUAL 1)
    message(FATAL_ERROR "Medusa needs LLVM 23.1; found ${LLVM_PACKAGE_VERSION}")
endif()
find_package(MLIR REQUIRED CONFIG HINTS "${LLVM_CMAKE_DIR}/../mlir")
message(STATUS "Medusa native SDK: LLVM ${LLVM_PACKAGE_VERSION}, MLIR at ${MLIR_DIR}")

# tools/dev.py links the shared libraries from here to where medusa looks for them.
set(CMAKE_LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/lib")

enable_testing()
add_executable(native_sdk_smoke sdk_smoke.cpp)
target_compile_features(native_sdk_smoke PRIVATE cxx_std_17)
target_include_directories(native_sdk_smoke SYSTEM PRIVATE ${LLVM_INCLUDE_DIRS} ${MLIR_INCLUDE_DIRS})
# Fedora's MLIR links the LLVM shared library. Adding static LLVMCore would
# register some LLVM command-line options a second time at process start.
target_link_libraries(native_sdk_smoke PRIVATE MLIR LLVM)
add_test(NAME native_sdk_smoke COMMAND native_sdk_smoke)
add_subdirectory(lib)
add_subdirectory(tests)
