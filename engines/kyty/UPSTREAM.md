# Upstream and provenance of engines/kyty

## 1. Upstream

KytyPS5 by Jetsku: https://github.com/Jetsku/KytyPS5 (GPL-2.0-only). It is based on
Kyty by InoriRus (MIT; the licence text is `LICENSES/Kyty-MIT.txt`).

## 2. Base

The base is `dd9f9901` (full hash `dd9f9901dbafc5419a8f8e98b8bda0eb80492b2c`), which is the tag
`u59-windows-20261118-int22` and also Jetsku `main` on 2026-11-21:

```
$ git ls-remote origin refs/heads/main refs/tags/u59-windows-20261118-int22
dd9f9901dbafc5419a8f8e98b8bda0eb80492b2c	refs/heads/main
dd9f9901dbafc5419a8f8e98b8bda0eb80492b2c	refs/tags/u59-windows-20261118-int22
$ git rev-list --count 744705ee..dd9f9901
1210
```

It contains 1210 commits on top of the int21 release `744705ee`
(tag `u59-windows-20261024-int21`). Authors of those commits:

```
$ git shortlog -sn --no-merges 744705ee..dd9f9901
   705	Jetsku
   290	nmzik
    18	Claxten
    13	Senaxx
     8	TheCruZ
     6	Nawid3333
     6	sniperspy60
     5	Artyom Zabroda
     5	Mr. Big Britches
     5	Çağatay Güçlü
     4	Ettore Sartori
     4	superkeka
     3	Chai T
     2	Fadil
     1	4wgycvn84p-afk
     1	Andre Michi
     1	Axcxiii
     1	Claude
     1	Devran Cosmo Uenal
     1	Erlou
     1	Felipe
     1	Henrique Reis Neves
     1	KairosMakki
     1	LloydNicholson
     1	Luiz Henrique
     1	M4
     1	Mac
     1	Matus Riedl
     1	MrFr3di
     1	NeySlim
     1	Phr3d13
     1	Pixeluted
     1	Tikhon Ulyanov
     1	bigjjmoneyman
     1	gallexme
     1	herrMirto
     1	lukintore
     1	mcm
     1	shadowbeat070
     1	Алексей Изилянов
```

## 3. Carried changes

The tree is the base, unmodified, plus the changes below. All of them were written by the AstroPort
project.

- **Renderer as a library.** The CMake target `kyty_renderer` builds the renderer's sources
  into `libkyty_renderer.so`, which exports one symbol. `src/embed/` holds its C function table
  (`kytyEmbed.h`, `kytyEmbed.cpp`), the version script, and `embedOptions.h`, the header-only options that
  the hooks in upstream files read. In the tests every option has its default and the hooks
  do nothing.
- **ThinLTO and profiles for the library.** `CMakeLists.txt`: `KYTY_EMULATOR_IPO` also covers `kyty_renderer`
  (linked with lld, `KYTY_THINLTO_JOBS` threads). `kytyEmbed.cpp`: a `KYTY_PGO_GENERATE` build writes its
  profile in `flush`, because the host ends with `_Exit`. Both are off by default.
- **Present gate.** `videoOut.cpp`: the present thread asks the embedding host before each flip and reports
  each present, so that the host can limit the frame rate.
- **Window.** `window.cpp`: a fixed window title, the host's frame limit in the session socket's live
  output, a live change of the window size, and a Wayland surface at the display's real resolution.
- **NVIDIA low-latency mode.** `lowLatency.h`, `lowLatency.cpp` (VK_NV_low_latency2 with
  VK_KHR_present_id), with hooks in `vulkanWindow.cpp`, `swapchain.cpp` and `videoOut.cpp`; the seam wraps
  the AGC flip and submit exports instead of editing them.
- **Controllers.** `controller.cpp`: the pad in use becomes player 1, by preferred pad family when one is
  set; a button press does not take player 1 from a pad used within the last 1.5 s; rumble strength
  scale, and a minimum strength for Switch pads.
- **CPU core for the command processor on Linux.** `cpuPlacement.h`, `cpuPlacement.cpp`:
  `KYTY_CPU_RESERVE` reads the processors from sysfs and places threads with `sched_setaffinity`;
  `tests/CpuPlacementTests.cpp`.
- **DualSense.** `dualSenseBluetooth.cpp`, `dualSenseHaptics.cpp`: a pad of unknown connection counts as
  wireless, the only Bluetooth DualSense is used when its address is unknown, the speaker is unmuted and
  plays both channels as mono, and a switch keeps motor rumble reports off.
- **FSR frame generation (build option `KYTY_FSR_FRAMEGEN`, off by default).** In
  `src/graphics/presentation/window/`: `frameGen.h`, `frameGen.cpp` (the capture ring and the generator),
  `frameGenLogic.h` (pacing, display gate, continuity), `ffxBlobs.h`, `ffxBlobs.cpp`, `ffxReflect.h` (the
  SDK's shaders and their binding lists) and `ffxCompat.h` (force-included into the SDK's sources); hooks
  in `swapchain.cpp`, `vulkanWindow.cpp`, `upscalePass.h` and `upscalePass.cpp`; `tests/FrameGenTests.cpp`;
  the fetch and the library `kyty_ffx` in `3rdparty/CMakeLists.txt`, with
  `3rdparty/patches/fidelityfx-context-size.patch`, `fidelityfx-scratch-align.patch` and
  `fidelityfx-descriptor-pool.patch`; the shaders, the option and the test in
  `CMakeLists.txt`. With the option off none of it is compiled and the hooks do nothing.
- **DLSS frame time.** `dlss.cpp`, `dlss.h`, `renderPssr.cpp`: each evaluation passes the time since the
  context's last one (1 to 100 ms; 16.7 ms when the history is reset) instead of leaving NGX at 0.
- **Video memory full.** `imageMemoryPressure.h`, `streamBuffer.cpp`, `vma.cpp`: a device-local buffer takes
  the images' steps (video memory, release of retained objects, video memory again without the budget
  limit, only then system memory). `descriptorHeap.cpp`: a refused descriptor pool is retried once after
  that release.
- **Upload DMA on a compute queue.** `deviceCompat.h`, `uploadDma.h`, `uploadDma.cpp`, `vulkanWindow.cpp`:
  `KYTY_UPLOAD_DMA_COMPUTE=1` (off by default, untested on AMD) takes the upload queue from a compute
  family other than the graphics one when the device has no transfer-only family.
- **Build on Linux with clang.** One line or a few each in `src/common/CMakeLists.txt`, `hleWaitStats.h`,
  `descriptors.cpp`, `ProgramCodec.cpp` and `ResourceTracking.cpp`.
- **MyGS session socket client.** `src/streaming/`, `tests/SessionSocketTests.cpp`, with its CMake wiring and
  a frame counter in `window.cpp`. The embedded renderer uses protocol 2 for metrics and live
  settings. Streamscope captures the SDL Vulkan window. See [MyGS integration](../../docs/mygs-session.md).
- **Qt launcher removed.** `src/launcher`, its six `tests/Launcher*Tests.cpp` and its CMake wiring are not
  in the tree.

## 4. Files changed against the base

For GPL-2.0 section 2a, as of 2026-11-25. None of these files carries a licence header, so no
"Modified by" line was added to any file.

The list is taken against repository commit `0c140c49`, at which this tree was the base plus the last
three items of section 3 (session socket client, launcher removal, and the `ResourceTracking.cpp` line),
which it therefore does not show.

```
$ cd engines/kyty && git diff --relative --stat=200 0c140c49 -- . ':!UPSTREAM.md'
 CMakeLists.txt                                          |  12 +++++
 src/common/CMakeLists.txt                               |   2 +-
 src/common/hleWaitStats.h                               |   4 +-
 src/embed/embedOptions.h                                |  69 ++++++++++++++++++++++++++++
 src/embed/kytyEmbed.cpp                                 | 335 ++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++
 src/embed/kytyEmbed.h                                   |  80 +++++++++++++++++++++++++++++++++
 src/embed/kytyEmbed.map                                 |   1 +
 src/graphics/host_gpu/renderer/pipeline/descriptors.cpp |   2 +-
 src/graphics/presentation/videoOut.cpp                  |  52 +++++++++++++++++++--
 src/graphics/presentation/window/lowLatency.cpp         | 275 +++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++
 src/graphics/presentation/window/lowLatency.h           |  43 ++++++++++++++++++
 src/graphics/presentation/window/swapchain.cpp          |   7 ++-
 src/graphics/presentation/window/vulkanWindow.cpp       |  10 +++++
 src/graphics/presentation/window/window.cpp             |  26 +++++++----
 src/graphics/shader/recompiler/ir/ProgramCodec.cpp      |   2 +-
 src/libs/controller.cpp                                 | 108 ++++++++++++++++++++++++++++++++++++++++++--
 src/libs/dualSenseBluetooth.cpp                         |  25 ++++++++---
 src/libs/dualSenseHaptics.cpp                           |  26 +++++++++--
 18 files changed, 1049 insertions(+), 30 deletions(-)
```

## 5. Snapshot

The upstream tree at the base `dd9f9901`, plus these submodules at their pinned commits:

| Path | URL | Commit |
|------|-----|--------|
| 3rdparty/SDL3 | https://github.com/libsdl-org/SDL.git | `fa2c02bb6e21974a89ea9824bc53c9932abe5f9c` |
| 3rdparty/SPIRV-Headers | https://github.com/KhronosGroup/SPIRV-Headers.git | `01e0577914a75a2569c846778c2f93aa8e6feddd` |
| 3rdparty/SPIRV-Tools | https://github.com/KhronosGroup/SPIRV-Tools.git | `7f2d9ee926f98fc77a3ed1e1e0f113b8c9c49458` |
| 3rdparty/Vulkan-Headers | https://github.com/KhronosGroup/Vulkan-Headers.git | `2fa203425eb4af9dfc6b03f97ef72b0b5bcb8350` |
| 3rdparty/VulkanMemoryAllocator | https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator.git | `a1d434708c217b2a6c7b365f1fe41fa03a562e59` |
| 3rdparty/ffmpeg-core | https://github.com/KytyPS5/ext-ffmpeg-core.git | `9ac4cfd195f192ed8b08566f49c28dbb48d08341` |
| 3rdparty/fmt | https://github.com/fmtlib/fmt.git | `11ddbcb7898d2d3445d431a54814367b21dee6ad` |
| 3rdparty/imgui | https://github.com/ocornut/imgui.git | `f1cc2ae15e53a861a874c3034aae6798fde194ab` |
| 3rdparty/magic_enum | https://github.com/Neargye/magic_enum.git | `1384769c66bd16ec9bb1353f45fe8ec8ccc12dbd` |
| 3rdparty/nlohmann_json | https://github.com/nlohmann/json.git | `272411c5e6ea45919af7673524e74e60c62116df` |
| 3rdparty/spdlog | https://github.com/gabime/spdlog.git | `8671ca4d492c8ee1cdfd3dd88afb9f88dd268178` |
| 3rdparty/tracy | https://github.com/wolfpld/tracy.git | `30997d5ca6bb632cc10807a1da8a6d3de0aeeb3c` |
| 3rdparty/xxHash | https://github.com/Cyan4973/xxHash.git | `e573d4d2aaeaba0f3e5a0a9a54144a1f2b4b56e7` |

Changed in this snapshot: `3rdparty/ffmpeg-core/CMakeLists.txt` no longer runs `git rev-parse` to find
the ext-ffmpeg-core release to download. The snapshot has no `.git` there, so it sets
`FFMPEG_GIT_SHA` to the pinned `9ac4cfd195f1`.

## 6. Left out

Pruned from the snapshot (licence files are kept at every root, including inside pruned paths):

- Repository meta: `.github`, `.coderabbit.yaml`, `.pre-commit-config.yaml`, `.gitmodules`, and every `.github/`, `.gitignore`, `.gitmodules` at any depth.
- `tools/pgo` (Windows PGO profiles, used only with `KYTY_PGO_USE`) and `docs/screenshots`.
- `3rdparty/winpthread` (clang-cl only; only its `COPYING` is kept).
- `3rdparty/SDL3/{test,examples,docs,Xcode,VisualC,VisualC-GDK,android-project}`
- `3rdparty/Vulkan-Headers/{registry,tests}`
- `3rdparty/SPIRV-Tools/kokoro`, and everything in `3rdparty/SPIRV-Tools/test/` except `CMakeLists.txt`
- `3rdparty/tracy/{profiler,examples,manual,capture,csvexport,import,update,server}`
- `3rdparty/nlohmann_json/{docs,tests}`, `3rdparty/imgui/{examples,docs}`, `3rdparty/xxHash/{tests,fuzz,doc}`, `3rdparty/fmt/doc, 3rdparty/fmt/test except test/gtest (the CMake build compiles its gtest)`, `3rdparty/spdlog/{tests,example,bench}`
- Restored because they are licence files: `3rdparty/winpthread/COPYING` and the `LICENSE`, `COPYING`, `license.md` files under the pruned `test`, `doc`, `docs`, `examples` folders.
- Every `*.dll *.exe *.lib *.profdata *.prx *.sprx *.elf *.log` and `eboot.bin`.

## 7. Fetched at configure time

CMake downloads these (`3rdparty/CMakeLists.txt`), so configuring needs network access:
opus `ddbe4838`, xbyak `44a72f36`, zydis `120e0e70`, zstd `f8745da6`,
ZArchive `d2c71773` (with `3rdparty/patches/zarchive-reader.patch`).

Only with `-DKYTY_FSR_FRAMEGEN=ON`: AMD FidelityFX SDK, tag `v1.1.4`, checked to be commit
`c6efa6bf7f2027b3ec94f28578bb5965eabb9e55` (https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK,
MIT, `LICENSE.txt` at its root), with `3rdparty/patches/fidelityfx-context-size.patch` and
`fidelityfx-scratch-align.patch` and `fidelityfx-descriptor-pool.patch`. Seven of its
source files and eighteen of its GLSL shaders are built; none of its build files, tools or binaries is
used.

## 8. Removed

Cut by the AstroPort project because the embedded renderer never uses it. It is all in the upstream
history at the base (section 2) and at the pinned commits (section 5).

- Vendored files no build opens, found from the dependency records of a finished build: the other platforms'
  code in `3rdparty/SDL3/src` and `SDL3/build-scripts`; `ffmpeg-core/{include,triplets,tests,scripts}` (its
  CMake file downloads the package with the headers; AnyPS5 uses it through a symlink);
  `SPIRV-Tools/{utils/vscode,tools/sva,android_test,source/fuzz,source/wasm}`;
  `SPIRV-Headers/{tools,tests,include/spirv/1.0,1.1,1.2}` except `1.2/GLSL.std.450.h`; the raii, shared,
  video and module files of `Vulkan-Headers/include/vulkan`; `VulkanMemoryAllocator/{docs,src,tools,bin}`;
  `nlohmann_json/{single_include,tools}`; `tracy/{tests,python,doc,extra,dtl,getopt,icon,merge,monitor}`;
  `magic_enum/{test,doc,example,module}`; `imgui/misc` and all imgui backends but Vulkan;
  `spdlog/include/spdlog/fmt/bundled`; `cpuinfo/src/{arm,mach,emscripten}`.
- `docs/`: the change catalogue, release notes and the U59 change list; the Nix files; `tools/amd-test-kit`,
  `Sample-GameRam.ps1`, the Windows shader list exporter; the title presets and shader lists of other games,
  and the preset test that read them.
- The stand-alone emulator (target `kyty_emulator`, `main.cpp`, `emulator.cpp`, `src/updater`) and the
  system libraries only it registered: audio, AJM, NGS2, video decoding, fonts, dialogs, save data,
  trophies, network exports, users and so on in `src/libs`, `loader/loadExec.cpp`,
  `loader/additionalContent.cpp` and their helpers in `src/common`, with their tests. AnyPS5 provides these
  libraries. The Windows and macOS platform files that only the emulator used.
- PS VR2 and OpenXR support (`openxrHeadset`, `vrInput.h`, `libHmd2`, `padVr`): the switch that enabled it
  was set only by the emulator. The headset video-out port still opens and shows blank; it takes no buffers.
- The on-screen keyboard, system dialogs, trophy pop-up, splash screen, steering wheel support, JPEG library
  and localization catalogues, with `assets/{localization,sounds,images}` and `stb_image_write.h`,
  `stb_truetype.h`: only the removed libraries could open them. `systemOverlay.cpp` keeps the performance
  overlay (F2) and the touch-pad cursor.
- `3rdparty/LibAtrac9`, the SPIRV-Tools optimizer and its sibling libraries, tools, tests and examples
  (`source/{opt,reduce,link,lint,diff,fuzz}`, `tools`, `test`, `examples`, with the `add_subdirectory` lines
  in its two CMake files), and the Noto Sans download. FFmpeg is no longer linked; `3rdparty/ffmpeg-core`
  stays for AnyPS5.
- The GPU operation profiler (`gpuOpProfiler`, `KYTY_GPU_OP_*`), its counters in the hang trace and
  `tools/hangtrace`; both shipped presets had it off.
- The graphics pipeline library path (`pipelineLibrary.cpp`, `KYTY_PIPELINE_LIBRARY`), an experiment no
  preset turned on. `GraphicsPipelineSnapshot` moved to `pipelineSnapshot.h`.
- Developer diagnostics no preset turns on: RenderDoc and Nsight Aftermath hooks, the pass census and Vulkan
  debug labels, the thread sampler, read-fault diagnosis, and the image, pass, draw and frame dumps
  (`KYTY_TRACE_PASS_CENSUS`, `KYTY_CP_SAMPLER`, `KYTY_READ_FAULT_DIAG`, `KYTY_PASS_DUMP`,
  `KYTY_DUMP_CS_IMAGES`, `KYTY_DRAW_PEEK`, `KYTY_FRAME_DUMP`).
- The statistics and watch switches `KYTY_WATCH_RANGE`, `KYTY_WATCH_WRITERS`, `KYTY_CP_FAULT_WRITERS`,
  `KYTY_VRAM_STATS` and `KYTY_BUFFER_LOOKUP_STATS`.
- GPU breadcrumbs, NVIDIA checkpoints and the address binding report (`KYTY_DEVICE_FAULT_DIAGNOSTICS`,
  `KYTY_GPU_BREADCRUMBS`, `KYTY_ADDRESS_BINDING_REPORT`). A lost device still prints the driver fault report
  (`KYTY_DEVICE_FAULT_EXT`, set by the presets).
- GPU execution timing (`KYTY_GPU_TIMING`, `KYTY_GPU_SPAN_LOG`) with its hang trace, pace log and profiler
  columns. The timestamp calibration `KYTY_EOP_TIMESTAMPS=gpu` needs moved to `eopTimestamps.cpp`.
- Driver pipeline feedback and statistics (`KYTY_PIPELINE_FEEDBACK`, `KYTY_PIPELINE_STATS`,
  `pipeline_stats_tool`). `KYTY_EMPTY_FS` moved to `emptyFragment.cpp`.
- The command stream repetition trace (`KYTY_CP_REPEAT_TRACE`).
- Commit statistics of the command processor (`KYTY_CP_COMMIT_STATS`) with their change classes, and
  `KYTY_BINDING_SAME_STATS`.
- The fault map, the wait attribution and the slow-PC simulation of `faultCost.cpp` (`KYTY_FAULT_MAP`,
  `KYTY_WAIT_ATTRIB`, `KYTY_SIM_*`). The startup benchmark, the live cost log and the slow level stay.
- The command processor time ledger (`KYTY_CP_GAP_STATS`).
- Hardware ray tracing and its BVH dump tools (`KYTY_RT_HW*`, `KYTY_RT_DUMP_BVH`); ray tracing runs in software.
- Shader call expansion, splitting and partitions (`KYTY_SHADER_CALLS*`, `KYTY_CALL_*`). Loops over calls stay.
- Bindless images (`KYTY_BINDLESS*` and its limits). Two reserved zero bytes stay in the encoded image
  specialization, so shipped pipeline lists still decode.
- Live guest pages, access tags and in-place buffer reads (`KYTY_BDA_LIVE_PAGES`, `KYTY_BDA_ACCESS_TAGS`,
  `KYTY_INPLACE*`), draws encoded ahead (`KYTY_SPEC_SEGMENTS`), the cross-frame texture set store
  (`KYTY_XFRAME_REUSE*`), texture-delta draw runs (`KYTY_DRAW_RUN_TEXDELTA`), one-packet resolved draws
  (`KYTY_EMIT_SPLIT*`), per-draw traces and statistics, and fixes written for other games.
- Recompiler options no shipped setting turns on: float handling, wave and lane masks, two host subgroups per
  wave64 workgroup, half-wave sharing, formatted loads and stores through computed buffers, grouped scalar
  loads, coherent memory ordering, control-flow block copies, and small image, sampler and buffer rules.
