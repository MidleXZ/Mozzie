cmake_minimum_required(VERSION 3.20)
project(mozzie_fixture LANGUAGES CXX)
add_executable(present present.cc)
target_compile_features(present PRIVATE cxx_std_17)
target_link_libraries(present PRIVATE d3d11 user32)

add_executable(fullscreen fullscreen.cc)
target_compile_features(fullscreen PRIVATE cxx_std_17)
target_link_libraries(fullscreen PRIVATE user32)
