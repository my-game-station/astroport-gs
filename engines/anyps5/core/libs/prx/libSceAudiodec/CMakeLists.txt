enable_language(C)

set(LIBATRAC9_DIR ${CMAKE_SOURCE_DIR}/3rdparty/LibAtrac9/C/src)
set(LIBATRAC9_PATCHED_DIR ${CMAKE_CURRENT_BINARY_DIR}/atrac9)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${LIBATRAC9_DIR}/unpack.c ${LIBATRAC9_DIR}/bit_reader.c ${LIBATRAC9_DIR}/decinit.c ${LIBATRAC9_DIR}/utility.c)
include(${CMAKE_CURRENT_SOURCE_DIR}/PatchLibAtrac9.cmake)
add_library(atrac9 STATIC EXCLUDE_FROM_ALL
        ${LIBATRAC9_DIR}/band_extension.c
        ${LIBATRAC9_DIR}/bit_allocation.c
        ${LIBATRAC9_PATCHED_DIR}/bit_reader.c
        ${LIBATRAC9_PATCHED_DIR}/decinit.c
        ${LIBATRAC9_DIR}/decoder.c
        ${LIBATRAC9_DIR}/huffCodes.c
        ${LIBATRAC9_DIR}/imdct.c
        ${LIBATRAC9_DIR}/libatrac9.c
        ${LIBATRAC9_DIR}/quantization.c
        ${LIBATRAC9_DIR}/scale_factors.c
        ${LIBATRAC9_DIR}/tables.c
        ${LIBATRAC9_PATCHED_DIR}/unpack.c
        ${LIBATRAC9_PATCHED_DIR}/utility.c
)
target_include_directories(atrac9 PRIVATE ${LIBATRAC9_DIR})
set_target_properties(atrac9 PROPERTIES POSITION_INDEPENDENT_CODE ON)

include(${CMAKE_CURRENT_SOURCE_DIR}/AudiodecLibrary.cmake)
add_sce_audiodec_library(libSceAudiodec)

if(BUILD_TESTING)
    add_test_executable(atrac9_gradient_tests tests/Atrac9Gradient.c ${LIBATRAC9_DIR}/bit_reader.c)
    target_include_directories(atrac9_gradient_tests PRIVATE ${LIBATRAC9_PATCHED_DIR} ${LIBATRAC9_DIR})
    target_link_libraries(atrac9_gradient_tests PRIVATE atrac9)
    if(NOT WIN32)
        target_link_libraries(atrac9_gradient_tests PRIVATE m)
    endif()
    target_compile_options(atrac9_gradient_tests PRIVATE -ffunction-sections -fdata-sections)
    if(APPLE)
        target_link_options(atrac9_gradient_tests PRIVATE LINKER:-dead_strip)
    else()
        target_link_options(atrac9_gradient_tests PRIVATE LINKER:--gc-sections)
    endif()
    add_test(NAME atrac9_gradient COMMAND atrac9_gradient_tests)

    add_test_executable(atrac9_config_data_tests tests/Atrac9ConfigData.c)
    target_include_directories(atrac9_config_data_tests PRIVATE ${LIBATRAC9_DIR})
    target_link_libraries(atrac9_config_data_tests PRIVATE atrac9)
    if(NOT WIN32)
        target_link_libraries(atrac9_config_data_tests PRIVATE m)
    endif()
    add_test(NAME atrac9_config_data COMMAND atrac9_config_data_tests)

    add_test_executable(guest_audiodec_tests ${LIBS_INCLUDE_DIR}/tests/GuestAudiodec.cpp)
    target_include_directories(guest_audiodec_tests PRIVATE ${LIBS_INCLUDE_DIR})
    target_link_libraries(guest_audiodec_tests PRIVATE libSceAudiodec libc)
    configure_windows_unwind(guest_audiodec_tests)
    add_test(NAME guest_audiodec COMMAND guest_audiodec_tests)
    if(WIN32)
        set_tests_properties(guest_audiodec PROPERTIES ENVIRONMENT_MODIFICATION
            "PATH=path_list_prepend:$<TARGET_FILE_DIR:libSceAudiodec>")
    endif()
endif()
