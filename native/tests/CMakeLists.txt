# The header has to be valid C11, not only what the compiler accepts by default.
set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)

# One program for each test of the native library, against its header alone.
function(add_backend_test name)
    add_executable(${name}_test ${name}_test.cpp ${ARGN})
    target_compile_features(${name}_test PRIVATE cxx_std_17)
    target_include_directories(${name}_test PRIVATE ../include)
    target_include_directories(${name}_test SYSTEM PRIVATE ${LLVM_INCLUDE_DIRS})
    target_link_libraries(${name}_test PRIVATE medusa_backend LLVM)
    add_test(NAME ${name} COMMAND ${name}_test)
endfunction()

add_backend_test(versions header_c11.c)
add_backend_test(compile)
add_backend_test(refusals)
add_backend_test(guards)

# Two libraries that stand in for the native one in the tests of the program medusa.
foreach(kind other_llvm refusing)
    add_library(${kind} SHARED stand_in.c)
    target_include_directories(${kind} PRIVATE ../include)
endforeach()
target_compile_definitions(other_llvm PRIVATE LLVM_MAJOR=22)
target_compile_definitions(refusing PRIVATE LLVM_MAJOR=23)

set_source_files_properties(header_c11.c stand_in.c PROPERTIES COMPILE_OPTIONS "-Wall;-Wextra;-pedantic-errors")
