cmake_minimum_required(VERSION 3.20)
project(Pedalboard LANGUAGES C)
option(TRACE_RATE "Log sample rates in debug builds" OFF)

if(DEFINED ENV{PEDALBOARD_SDK})
  find_path(SDK_DIR pedal.h HINTS "$ENV{PEDALBOARD_SDK}" DOC [=[Pedalboard SDK headers]=])
endif()

function(add_filter name)
  add_library(${name} MODULE "filters/${name}.c")
  if(SDK_DIR)
    target_include_directories(${name} PRIVATE "${SDK_DIR}")
  endif()
  if(TRACE_RATE)
    target_compile_definitions(${name} PRIVATE
      $<$<CONFIG:Debug>:TRACE_RATE>)
  endif()
  install(TARGETS ${name} LIBRARY DESTINATION "lib/${PROJECT_NAME}")
endfunction()

foreach(filter IN ITEMS echo tremolo)
  add_filter(${filter})
endforeach()
