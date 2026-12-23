cmake_minimum_required(VERSION 3.20)
project(mozzie_native LANGUAGES CXX)

add_library(mozzie_native_impl STATIC src/native.cc src/monitor.cc src/trace.cc)
target_compile_definitions(mozzie_native_impl PRIVATE UNICODE _UNICODE NOMINMAX WIN32_LEAN_AND_MEAN _WIN32_WINNT=0x0A00)
# Match cxx-build's /MD runtime in both Cargo profiles.
set_property(TARGET mozzie_native_impl PROPERTY MSVC_RUNTIME_LIBRARY MultiThreadedDLL)
target_compile_features(mozzie_native_impl PRIVATE cxx_std_17)
target_compile_options(mozzie_native_impl PRIVATE /EHsc /W4)
target_include_directories(mozzie_native_impl PRIVATE include "${CXXBRIDGE_INCLUDE}")
install(TARGETS mozzie_native_impl ARCHIVE DESTINATION lib)
