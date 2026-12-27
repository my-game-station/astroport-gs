set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)

add_subdirectory(cpuinfo)

include(FetchContent)

# The Bluetooth DualSense transports speaker audio as fixed-size Opus packets.
set(kyty_build_testing_saved "${BUILD_TESTING}")
set(BUILD_TESTING OFF)
set(OPUS_BUILD_PROGRAMS OFF CACHE BOOL "" FORCE)
set(OPUS_INSTALL_CMAKE_CONFIG_MODULE OFF CACHE BOOL "" FORCE)
if(MSVC AND CMAKE_C_COMPILER_ID STREQUAL "Clang")
	# Opus assumes MSVC accepts SSE4.1 intrinsics without per-file flags, but
	# clang-cl rejects them in its baseline x64 files. Its AVX2 dispatch also
	# depends on the SSE4.1 declarations, so retain the x64 SSE2 baseline only.
	set(OPUS_X86_MAY_HAVE_SSE4_1 OFF CACHE BOOL "" FORCE)
	set(OPUS_X86_MAY_HAVE_AVX2 OFF CACHE BOOL "" FORCE)
endif()
FetchContent_Declare(opus
	GIT_REPOSITORY https://github.com/xiph/opus.git
	GIT_TAG ddbe48383984d56acd9e1ab6a090c54ca6b735a6
	GIT_SHALLOW FALSE)
FetchContent_MakeAvailable(opus)
set(BUILD_TESTING "${kyty_build_testing_saved}")
install(FILES "${opus_SOURCE_DIR}/COPYING" DESTINATION "licenses/opus")

# The guest instruction patcher needs a decoder/encoder and a small
# trampoline assembler. Pin the same revisions used by shadPS4's implementation.
set(XBYAK_BUILD_TESTS OFF CACHE BOOL "" FORCE)
FetchContent_Declare(
	xbyak
	GIT_REPOSITORY https://github.com/herumi/xbyak.git
	GIT_TAG 44a72f369268f7d552650891b296693e91db86bb
	GIT_SHALLOW FALSE
)

set(ZYDIS_BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
set(ZYDIS_BUILD_TOOLS OFF CACHE BOOL "" FORCE)
set(ZYDIS_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(ZYDIS_BUILD_DOXYGEN OFF CACHE BOOL "" FORCE)
FetchContent_Declare(
	zydis
	GIT_REPOSITORY https://github.com/zyantific/zydis.git
	GIT_TAG 120e0e705f8e3b507dc49377ac2879979f0d545c
	GIT_SUBMODULES_RECURSE TRUE
	GIT_SHALLOW FALSE
)

FetchContent_MakeAvailable(xbyak zydis)
target_compile_definitions(xbyak INTERFACE XBYAK_NO_EXCEPTION)

# ZArchive provides random-access reads for compressed game dumps. Build only
# the reader/writer library and its zstd dependency; the command-line tool is
# not part of KytyPS5's runtime distribution.
set(ZSTD_BUILD_PROGRAMS OFF CACHE BOOL "" FORCE)
set(ZSTD_BUILD_SHARED OFF CACHE BOOL "" FORCE)
set(ZSTD_BUILD_STATIC ON CACHE BOOL "" FORCE)
set(ZSTD_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(ZSTD_LEGACY_SUPPORT OFF CACHE BOOL "" FORCE)
set(ZSTD_MULTITHREAD_SUPPORT OFF CACHE BOOL "" FORCE)
FetchContent_Declare(
	zstd
	GIT_REPOSITORY https://github.com/facebook/zstd.git
	GIT_TAG f8745da6ff1ad1e7bab384bd1f9d742439278e99
	GIT_SHALLOW FALSE
	SOURCE_SUBDIR build/cmake
)
FetchContent_Declare(
	zarchive_source
	GIT_REPOSITORY https://github.com/Exzap/ZArchive.git
	GIT_TAG d2c717730092c7bf8cbb033b12fd4001b7c4d932
	GIT_SHALLOW FALSE
	# Fetched and patched once: a later configure would apply the patch again, and fail on it.
	UPDATE_DISCONNECTED TRUE
	PATCH_COMMAND "${GIT_EXECUTABLE}" apply --ignore-whitespace
		"${CMAKE_CURRENT_SOURCE_DIR}/patches/zarchive-reader.patch"
	SOURCE_SUBDIR kyty-library-only
)
FetchContent_MakeAvailable(zstd zarchive_source)

# Keep the fetched libraries' install rules out of the package.
foreach(kyty_dir "${opus_SOURCE_DIR}" "${xbyak_SOURCE_DIR}" "${zydis_SOURCE_DIR}"
		"${zstd_SOURCE_DIR}/build/cmake")
	set_property(DIRECTORY "${kyty_dir}" PROPERTY EXCLUDE_FROM_ALL TRUE)
endforeach()

add_library(zarchive STATIC
	"${zarchive_source_SOURCE_DIR}/src/zarchivereader.cpp"
	"${zarchive_source_SOURCE_DIR}/src/zarchivewriter.cpp"
	"${zarchive_source_SOURCE_DIR}/src/sha_256.c"
)
add_library(ZArchive::zarchive ALIAS zarchive)
target_include_directories(zarchive SYSTEM PUBLIC "${zarchive_source_SOURCE_DIR}/include")
target_include_directories(zarchive PRIVATE "${zstd_SOURCE_DIR}/lib")
target_link_libraries(zarchive PRIVATE libzstd_static)
target_compile_features(zarchive PRIVATE cxx_std_20)
if(MSVC)
	target_compile_options(zarchive PRIVATE /W0)
else()
	target_compile_options(zarchive PRIVATE -w)
endif()

set(SDL_SHARED OFF CACHE BOOL "" FORCE)
if(APPLE)
	# SDL's built-in iconv fallback does not support CP932.
	set(SDL_SYSTEM_ICONV ON CACHE BOOL "Use system iconv for CP932 conversion" FORCE)
endif()
add_subdirectory(SDL3)

add_library(Vulkan-Headers INTERFACE)
add_library(Vulkan::Headers ALIAS Vulkan-Headers)
target_include_directories(Vulkan-Headers INTERFACE
	"${CMAKE_CURRENT_SOURCE_DIR}/Vulkan-Headers/include"
)

add_library(imgui STATIC
	imgui/imgui.cpp
	imgui/imgui_draw.cpp
	imgui/imgui_tables.cpp
	imgui/imgui_widgets.cpp
	imgui/backends/imgui_impl_vulkan.cpp
)
target_include_directories(imgui PUBLIC
	"${CMAKE_CURRENT_SOURCE_DIR}/imgui"
	"${CMAKE_CURRENT_SOURCE_DIR}/imgui/backends"
)
target_compile_definitions(imgui PRIVATE IMGUI_IMPL_VULKAN_NO_PROTOTYPES)
target_link_libraries(imgui PUBLIC Vulkan::Headers)
if(MSVC)
	target_compile_options(imgui PRIVATE /W0)
else()
	target_compile_options(imgui PRIVATE -w)
endif()

# KYTY_FSR_FRAMEGEN: AMD FidelityFX SDK 1.1.4 (MIT) for FSR frame generation in the presenter
# (src/graphics/presentation/window/frameGen.h). Seven of its source files are compiled, into
# kyty_ffx: frame interpolation, optical flow, the Vulkan backend and their helpers. Its CMake
# files, tools, swapchain proxy, shader accessors and prebuilt binaries are not used (SOURCE_SUBDIR
# names a folder that does not exist), and its GLSL is built by the top-level CMakeLists.txt.
if(KYTY_FSR_FRAMEGEN)
	if(NOT LINUX)
		message(FATAL_ERROR "KYTY_FSR_FRAMEGEN is Linux-only")
	endif()
	# A tag, because a shallow clone cannot name a commit; the commit is checked below.
	set(KYTY_FFX_SDK_COMMIT c6efa6bf7f2027b3ec94f28578bb5965eabb9e55)
	FetchContent_Declare(
		fidelityfx_sdk
		GIT_REPOSITORY https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK.git
		GIT_TAG v1.1.4
		GIT_SHALLOW TRUE
		# Fetched and patched once, as ZArchive above.
		UPDATE_DISCONNECTED TRUE
		# The contexts' fixed size assumes a 16-bit wchar_t; the Vulkan backend's scratch arrays are
		# only 4-byte aligned, and clang writes them with aligned SSE stores (a crash at the first context);
		# its descriptor pool left out the storage buffers (poolSizeCount 5 of 6).
		PATCH_COMMAND "${GIT_EXECUTABLE}" apply --ignore-whitespace
			"${CMAKE_CURRENT_SOURCE_DIR}/patches/fidelityfx-context-size.patch"
			"${CMAKE_CURRENT_SOURCE_DIR}/patches/fidelityfx-scratch-align.patch"
			"${CMAKE_CURRENT_SOURCE_DIR}/patches/fidelityfx-descriptor-pool.patch"
		SOURCE_SUBDIR kyty-none
	)
	FetchContent_MakeAvailable(fidelityfx_sdk)
	execute_process(COMMAND "${GIT_EXECUTABLE}" rev-parse HEAD
		WORKING_DIRECTORY "${fidelityfx_sdk_SOURCE_DIR}"
		OUTPUT_VARIABLE kyty_ffx_sdk_head OUTPUT_STRIP_TRAILING_WHITESPACE)
	if(NOT kyty_ffx_sdk_head STREQUAL KYTY_FFX_SDK_COMMIT)
		message(FATAL_ERROR "FidelityFX SDK: tag v1.1.4 is at ${kyty_ffx_sdk_head}, expected ${KYTY_FFX_SDK_COMMIT}")
	endif()
	set(kyty_ffx_sdk "${fidelityfx_sdk_SOURCE_DIR}/sdk")
	add_library(kyty_ffx STATIC
		"${kyty_ffx_sdk}/src/backends/vk/ffx_vk.cpp"
		"${kyty_ffx_sdk}/src/components/frameinterpolation/ffx_frameinterpolation.cpp"
		"${kyty_ffx_sdk}/src/components/opticalflow/ffx_opticalflow.cpp"
		"${kyty_ffx_sdk}/src/shared/ffx_assert.cpp"
		"${kyty_ffx_sdk}/src/shared/ffx_message.cpp"
		"${kyty_ffx_sdk}/src/shared/ffx_object_management.cpp"
		"${kyty_ffx_sdk}/src/shared/ffx_breadcrumbs_list.cpp"
	)
	target_include_directories(kyty_ffx SYSTEM PUBLIC "${kyty_ffx_sdk}/include")
	target_include_directories(kyty_ffx PRIVATE
		"${kyty_ffx_sdk}/src/shared"
		"${kyty_ffx_sdk}/src/components"
		"${kyty_ffx_sdk}/src/backends/shared"
	)
	target_link_libraries(kyty_ffx PUBLIC Vulkan::Headers)
	target_compile_features(kyty_ffx PRIVATE cxx_std_20)
	set_target_properties(kyty_ffx PROPERTIES POSITION_INDEPENDENT_CODE ON)
	# ffxCompat.h: the MSVC names the sources use outside their Windows blocks.
	target_compile_options(kyty_ffx PRIVATE -w -include
		"${CMAKE_CURRENT_SOURCE_DIR}/../src/graphics/presentation/window/ffxCompat.h")
	install(FILES "${fidelityfx_sdk_SOURCE_DIR}/LICENSE.txt" DESTINATION "licenses/fidelityfx-sdk")
	set(KYTY_FFX_SDK_DIR "${kyty_ffx_sdk}" PARENT_SCOPE)
endif()

set(SPIRV_SKIP_TESTS ON CACHE BOOL "" FORCE)
set(SPIRV_SKIP_EXECUTABLES ON CACHE BOOL "" FORCE)
set(SKIP_SPIRV_TOOLS_INSTALL ON CACHE BOOL "" FORCE)
set(SPIRV_WERROR OFF CACHE BOOL "" FORCE)
set(SPIRV-Headers_SOURCE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/SPIRV-Headers" CACHE PATH "" FORCE)
add_subdirectory(SPIRV-Tools)

add_library(spirv-tools ALIAS SPIRV-Tools-static)

add_subdirectory(xxHash/build/cmake)

set(FMT_DOC OFF CACHE BOOL "" FORCE)
set(FMT_INSTALL OFF CACHE BOOL "" FORCE)
set(FMT_MODULE OFF CACHE BOOL "" FORCE)
set(FMT_TEST OFF CACHE BOOL "" FORCE)
add_subdirectory(fmt EXCLUDE_FROM_ALL)

set(JSON_BuildTests OFF CACHE BOOL "" FORCE)
set(JSON_Install OFF CACHE BOOL "" FORCE)
add_subdirectory(nlohmann_json EXCLUDE_FROM_ALL)

set(SPDLOG_BUILD_ALL OFF CACHE BOOL "" FORCE)
set(SPDLOG_BUILD_EXAMPLE OFF CACHE BOOL "" FORCE)
set(SPDLOG_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(SPDLOG_BUILD_BENCH OFF CACHE BOOL "" FORCE)
set(SPDLOG_BUILD_WARNINGS OFF CACHE BOOL "" FORCE)
set(SPDLOG_INSTALL OFF CACHE BOOL "" FORCE)
set(SPDLOG_FMT_EXTERNAL ON CACHE BOOL "" FORCE)
set(SPDLOG_NO_EXCEPTIONS ON CACHE BOOL "" FORCE)
if(WIN32)
	set(SPDLOG_WCHAR_FILENAMES ON CACHE BOOL "" FORCE)
endif()
add_subdirectory(spdlog EXCLUDE_FROM_ALL)

set(TRACY_STATIC ON CACHE BOOL "" FORCE)
set(TRACY_ENABLE ON CACHE BOOL "" FORCE)
set(TRACY_NO_CRASH_HANDLER ON CACHE BOOL "" FORCE)
set(TRACY_ON_DEMAND ON CACHE BOOL "" FORCE)
set(TRACY_DELAYED_INIT ON CACHE BOOL "" FORCE)
set(TRACY_MANUAL_LIFETIME ON CACHE BOOL "" FORCE)
add_subdirectory(tracy EXCLUDE_FROM_ALL)
if (TARGET TracyClient)
	if (MSVC)
		target_compile_options(TracyClient PRIVATE /WX-)
	endif()
	if (CLANG)
		target_compile_options(TracyClient PRIVATE
			-Wno-error
			-Wno-braced-scalar-init
			-Wno-format
			-Wno-unused-variable
		)
	endif()
endif()

if (CLANG AND MSVC)
add_subdirectory(winpthread)
endif()
