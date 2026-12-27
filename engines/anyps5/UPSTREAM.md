# Upstream and provenance of engines/anyps5

## 1. Upstream

AnyPS5 by boykopovar: https://github.com/boykopovar/AnyPS5 (GPL-2.0-only).

## 2. Base

The base is `319621ba2e` (full hash `319621ba2e578bd053b0baba2877fe70520e0737`, committed 2026-10-29),
a commit on upstream `main`.

## 3. Carried changes

The tree is the base plus the changes below, minus what section 7 lists. They were written by the AstroPort
project; where a change follows a later upstream commit, the bullet names it. With no external renderer installed, the upstream paths run.

- **External renderer switch.** `libkernel`: `ExternalRenderer.hpp`, `ExternalRenderer.cpp`, a table of
  function pointers that another library in the process may install. While one is installed, the direct
  memory exports (`DirectMemory/Export.cpp`) forward to it, and APR file reads (`Apr.cpp`) take the staged
  copy.
- **Host module.** `core/libs/prx/libAstroportHost/`: one C table through which the renderer's side hands
  over address space, GPU events and controller input, fetches controller output, asks for process exit
  and registers a shutdown callback.
- **libScePad.** Keeps the raw trigger effect commands for the host module; behind
  `APS5_PAD_TRIGGER_EFFECT_STATE`, `scePadGetTriggerEffectState` derives each trigger's state from its
  effect and travel (`PadTriggerEffect.hpp`).
- **libSceAudioOut.** Controller audio and haptic channels play through the installed renderer
  (`APS5_PAD_VIBRATION_VIA_HOST`), at the gain the renderer's side reports, handed over by a worker queue;
  `MSS_CONTROLLER_AUDIO_SINK` names the controller sound card; `APS5_PAD_VIBRATION_DUMP` writes the mixed
  haptic channels to a file.
- **libSceSaveData.native.** Behind `APS5_SAVEDATA_TRANSFER_AS_MOUNT`, `sceSaveDataTransferringMount`
  mounts a regular save.
- **libSceAudioPropagation.** A source's input is rendered into the bed's first channel; path calculation
  without rays succeeds; non-empty audio paths are accepted and ignored.
- **libSceAvPlayer.** Tells the installed renderer when a player starts and stops showing video.
- **libc.** Lookup of files in an archived `app0`, and read-only stdio streams on archived files
  (`ArchiveStream.hpp`, `ArchiveStream.cpp`).
- **libkernel event queues.** Every thread waiting on an event queue is woken when an event fires.
- **libSceContentExport.** The `sceContentExportFromData` and `sceContentExportFromFile` calls check the
  session and the pointers, empty the output path and return `0x809D3001` instead of aborting, so the
  game's own "not saved" path runs.
- **libkernel kernel semaphores.** `sceKernelSignalSema` hands its tokens to the queued waiters, in arrival
  or priority order, before anyone else can take them, and wakes only those. After upstream a580845203,
  0a353f80ef, 53b1246630, 8f36e90ed4 and 3a831bd61f.
- **libkernel pthread semaphores.** `scePthreadSemDestroy` no longer frees the object under a poster or a
  waiter; waiters return. After upstream ff9a68aed4 and ebc37bba7e, without the waiter count, and a waiter
  that was already posted keeps its token.
- **libkernel guest floating-point mode.** Created guest threads start with the console's MXCSR `0x9fc0`
  (flush-to-zero, denormals-are-zero); the host value comes back when the guest entry is left. After
  upstream 36bb2af5af. The Linux entry stub the relinker writes does the same for the main thread, so it
  takes effect with the next build of the game. After upstream 96d942d264.
- **libSceFont.** Horizontal writing steps stay on one baseline and report the glyph's own width and height
  (upstream `410e3b8b21`, test from `35f854562e`).
- **Tests and notes.** Cases under `core/libs/tests/` and `libSceAudioOut/tests/` for the above, rows in
  `docs/dev/ENVIRONMENT.md` and the notes below.

### Known limits of these changes

What is a model or was not measured on a console, one note per behaviour (some also describe the upstream code around it):

- [event_add, event_delete](core/libs/prx/libAstroportHost/Export.cpp) (libAstroportHost) - a zero or unknown event queue and an unknown event kind return `0x80020009` (`SCE_KERNEL_ERROR_EBADF`). `sceAgcDriverAddEqEvent` and `sceVideoOutAddFlipEvent` of upstream throw for the same input; the host table is called from outside AnyPS5 and no exception may cross it. The console's result is not measured.
- [flip events](core/libs/prx/libAstroportHost/Export.cpp) (libAstroportHost) - the event data is the payload of the external renderer, unchanged; no counter or time stamp is added as `libSceVideoOut` does. Every flip registration receives every flip, whatever video-out handle it was registered with. Vblank events are not modelled.
- [sceSystemServiceGetHdrToneMapLuminance](core/libs/prx/libSceSystemService/Export.cpp) (libSceSystemService) - the display is always reported as SDR (100 / 100 / 0 nits); the external renderer is not asked.
- [controller audio through an external renderer](core/libs/prx/libSceAudioOut/src/AudioOut2Context.cpp) (libSceAudioOut) - when an external renderer is installed, AudioOut2 hands the stereo speaker and haptic pairs of the pad mix, and `sceAudioOutOutput(s)` the grains of pad speaker and vibration ports, to one worker thread that calls the renderer's pad audio entry (at most 32 grains wait, the oldest is dropped). Whether the renderer took a grain is known only after the call, so each kind follows the answer to its previous grain: until the renderer accepts, speaker audio stays in the main mix and haptics on the controller sound card or the derived rumble, one grain plays on both paths when the renderer starts to accept, and one grain is lost when it stops. Haptic samples are multiplied by the renderer's gain (0..4, 1 when not finite) and clipped at full scale. With the controller sound card open only the haptic pair goes to the renderer (`APS5_PAD_VIBRATION_VIA_HOST=0` keeps it on the sound card). `MSS_CONTROLLER_AUDIO_SINK` (old name `AGS_CONTROLLER_AUDIO_SINK`), when set and not empty, replaces the name match for the controller sound card by that exact device name. The worker thread is never stopped.
- [libSceAudioPropagation](core/libs/prx/libSceAudioPropagation/Export.cpp) lacks acoustic propagation: attributes have no effect, sources expose 36 initially empty, invalid path slots and no rays, rendering clears the output bed and writes the source input (attribute 4) once into its first channel without path contributions, and allocated CPU work memory is mostly unused. `sceAudioPropagationSystemSetRays` and `sceAudioPropagationSourceSetAudioPaths` validate the handle and pointer, then succeed and ignore non-empty lists, reporting the first one on stderr; `sceAudioPropagationSourceCalculateAudioPaths` returns the initial native validation errors, then succeeds without writing any path, as propagation is not implemented. Room, portal, source and material handles are tracked, but destruction after their system is destroyed silently succeeds without native lifetime semantics being confirmed. Occlusion, reflections and reverb are absent.
- [libSceAudioPropagation](core/libs/prx/libSceAudioPropagation/Export.cpp): system options use a recovered 56-byte record; the field at byte 24 and final eight bytes remain semantically unresolved. CPU memory requirements and option limits are recovered; GPU memory queries throw because their platform-specific runtime condition is unresolved. Descriptor validation, ray ownership and path generation are unimplemented. Native rendering accepts multiple mutable records; the host accepts public formats 0/1/2/4/5 (4/9/16/8/8 float channels), clears the output bed, copies the source input to channel 0 without path contributions and clears the returned channel count; non-format-2 behavior remains unverified on a console. Frame capacity and source-count limits follow the recovered options. Other formats throw; native validation precedence remains unimplemented.
- [Video shown notification](core/libs/prx/libSceAvPlayer/src/Player.cpp) (libSceAvPlayer) - with an external renderer installed, `ExternalRenderer.videoActive` is told 1 when the first player hands out a video frame while playing and 0 when the last such player pauses, stops, reaches the end of the stream, fails or is closed. A title that keeps a player playing but stops asking for frames leaves the notification on until one of those happens; a player that plays audio only never sets it.
- [Content export sessions](core/libs/prx/libSceContentExport/Export.cpp): the host has no media library, so the `sceContentExportFromData` and `sceContentExportFromFile` calls check the session and the pointers, empty the output path and return `0x809D3001` without invoking data callbacks or writing a file. The error names (canceled, `0x809D3016` for invalid arguments) and the choice of required pointers are not measured on a console. Session allocation does not reproduce guest allocator calls, worker creation or their failure paths. `sceContentExportGetProgress` goes through `NotImplemented_nid_no_patch` because an idle session returns either zero or an invalid-state error according to the caller's SDK compatibility mode, which is not available here. Initialization and session lookup still throw for some invalid inputs instead of reproducing the console's error precedence and legacy SDK behavior. Session IDs now use the lowest free slot in 0–9; exhaustion, termination with live sessions and cancellation before an export return the confirmed errors.
- [Font writing steps](core/libs/prx/libSceFont/src/Text.cpp): every supported writing form (`0x10`, `0x11`, `0x12`) is horizontal, so a step's `advanceY` and the pen's vertical movement are zero and the step's `GlyphMetrics` keep the glyph's own width and height. Upstream bases the zero advance on steps measured on PS4 11.00 firmware; the step's width and height are not measured there.
- [scePadGetTriggerEffectState](core/libs/prx/libScePad/include/PadTriggerEffect.hpp) (libScePad) - with `APS5_PAD_TRIGGER_EFFECT_STATE=1` the state of each trigger is derived from the 56-byte command of `scePadSetTriggerEffect` and the trigger's travel (0..255, 255 for a digital press): pressed means travel of at least 8, the position is the travel in ten equal zones, and the states are 0 off, 1 and 2 feedback standby and active, 3 to 5 weapon standby, pulling and fired, 6 and 7 vibration standby and active. Feedback, slope and multi-position feedback are active when pressed at or past the start zone with a non-zero strength; weapon is pulling from its start zone and fired from its end zone; the vibration modes are active when pressed with non-zero amplitude and frequency. The threshold, the zone split and the rules are a model, not measured on a console, so it is off by default; without the variable both triggers report off.
- [sceSaveDataTransferringMount](core/libs/prx/libSceSaveData.native/Export.cpp) (libSceSaveData.native) - with `APS5_SAVEDATA_TRANSFER_AS_MOUNT` set to anything but `0`, a request that names a directory is answered by a regular mount of that directory (create when missing, read-write) instead of `NOT_FOUND`. A console has no transfer data to mount for a title that never ran on a PS4, and what it answers then is not measured; some builds of PPSA21567 mount their first save through this call and cannot create it on `NOT_FOUND`. The title id and the fingerprint are ignored. `sceSaveDataTransferringMountPs4` is unchanged.
- [app0.zar](core/libs/prx/libc/src/AppArchive.cpp) (libc) - a [ZArchive](https://github.com/Exzap/ZArchive) beside `app0/` is a read-only layer under it: a path missing from `app0/` is looked up in the archive, case-insensitively. It is not a console format; titles ship their files in a PFS image. A request for a missing `.odx` file is answered by the archive's `.odxb` file of the same name unless anything on disk has either name; that `.odxb` is the packed form of `.odx` is taken from packed dumps, not from a console, and an archive whose only root entry is an `app0` directory is refused. Resolving an archive-only path through any other call than the stdio open calls and the archive-aware libkernel ones throws, so `stat`, `access` and the rest do not read the archive, and `opendir` of a directory that exists in both places, `app0/` included, throws instead of missing its entries. Through the libkernel calls a damaged compressed block throws instead of returning `EIO`
- [app0.zar streams](core/libs/prx/libc/src/ArchiveStream.cpp) (libc) - `fopen`, `freopen` and `fdopen` give read-only streams over archived files: unbuffered with one pushed-back byte, sharing the descriptor's position; writes fail with `EBADF`, a damaged compressed block gives `EIO`, and the `_unlocked` forms read the stream's kind without its lock. Still throwing on such a stream: every stdio call that needs the host stream, wide scanning, full or line buffering, `ftell` or `fflush` with a byte pushed back at position 0 (the console's result is unknown), and in `fscanf` positional arguments, `%m`, wide conversions, descending scanset ranges, numeric fields over 4096 bytes and floating-point conversions under a locale whose decimal point is not `.`. `fscanf` numbers are converted by the host C library, so rounding and overflow follow the host
- [sceKernelWaitSema and sceKernelSignalSema](core/libs/prx/libkernel/Semaphore/src/Semaphore.cpp) (libkernel) queue waiters in arrival order, or with attribute 0x02 by the priority the waiting thread has when it starts to wait, lower values first and equal ones in arrival order. A signal hands its tokens to them in that order and stops at the first one that needs more than is left; when that one times out, the waiter behind it stays queued until the next signal. Upstream measured both on a PS5 (firmware 13.590.001). A wait or poll that finds enough tokens takes them without queueing. The console's order for waiters of different priorities, and a wait that finds enough tokens while others are queued, are unverified.
- [scePthreadSemDestroy](core/libs/prx/libkernel/Pthread/src/Sem.cpp) (libkernel) succeeds while threads wait on the semaphore. A waiter that was already posted still takes its token; the others return `EINVAL` from `scePthreadSemWait` (not measured) and `ETIMEDOUT` at once from `scePthreadSemTimedwait` (upstream measured the code on a PS5, firmware 11.60, not the time).
- [Guest MXCSR](core/libs/prx/libkernel/Pthread/src/Thread.cpp) (libkernel) - created threads start with `0x9fc0` (flush-to-zero, denormals-are-zero, all exceptions masked), as upstream measured in a PS5 payload process (firmware 12.70), and keep it through the thread destructors; the main thread gets it from the Linux entry stub, so only in a newly relinked executable. Host threads created from a guest thread inherit it on Linux. A handler run by `sceKernelRaiseException` starts with the host's `0x1f80`, because Linux resets the FPU state for a signal handler; the interrupted thread's value comes back afterwards.
- [sceKernelMapNamedFlexibleMemoryInternal](core/libs/prx/libkernel/DirectMemory/Export.cpp) (libkernel) - with an external renderer installed it reaches the renderer through `sceKernelMapNamedFlexibleMemory`. The other memory exports that are not forwarded (`sceKernelMmap`, `sceKernelReleaseFlexibleMemory`, `sceKernelReserveVirtualRange`, `sceKernelMtypeprotect`, `sceKernelBatchMap`) print one line the first time they are called on renderer memory and then run libkernel's own implementation.

## 4. Files changed against the base

For GPL-2.0 section 2a, as of 2026-11-25. No changed file carries a licence header, so no
"Modified by" line was added to any file.

The list is taken against repository commit `0c140c49`, at which this tree was the base plus three of the
fixes in section 3, which it therefore shows only where they were changed again: the first two audio
propagation items (`libSceAudioPropagation/AudioPropagation.hpp`, `Export.cpp`,
`core/libs/tests/GuestAudioPropagation.cpp`) and the event queue wake-up (`libkernel/Equeue/Equeue.cpp`,
`core/libs/tests/GuestEqueueEvents.cpp`).

It was made before the removals of section 7, so some paths are gone. `git log -- engines/anyps5` has every later change.

```
$ cd engines/anyps5 && git diff --relative --stat=200 0c140c49 -- . ':!UPSTREAM.md'
 core/libs/prx/libAstroportHost/CMakeLists.txt            |  17 ++++++
 core/libs/prx/libAstroportHost/Export.cpp                | 254 +++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++
 core/libs/prx/libAstroportHost/libAstroportHost.hpp      |  58 ++++++++++++++++++
 core/libs/prx/libSceAudioOut/CMakeLists.txt              |   6 ++
 core/libs/prx/libSceAudioOut/src/AudioOut.cpp            |  30 ++++++++--
 core/libs/prx/libSceAudioOut/src/AudioOut2Context.cpp    |  45 +++++++++++++-
 core/libs/prx/libSceAudioOut/src/AudioOut2Internal.hpp   |   1 +
 core/libs/prx/libSceAudioOut/src/AudioOut2PadMix.cpp     |  51 ++++++++++++++++
 core/libs/prx/libSceAudioOut/src/AudioOut2PadMix.hpp     |  37 ++++++++++++
 core/libs/prx/libSceAudioOut/src/AudioOut2Port.cpp       |   2 +-
 core/libs/prx/libSceAudioOut/tests/AudioOut2PadMix.cpp   |  89 ++++++++++++++++++++++++++++
 core/libs/prx/libSceAudioOut/tests/AudioOut2Renderer.cpp | 178 +++++++++++++++++++++++++++++++++++++++++++++++++++++++
 core/libs/prx/libSceAudioPropagation/Export.cpp          |  41 ++++++++-----
 core/libs/prx/libSceAvPlayer/CMakeLists.txt              |   9 ++-
 core/libs/prx/libSceAvPlayer/include/AvPlayer.hpp        |   2 +
 core/libs/prx/libSceAvPlayer/src/Player.cpp              |  30 +++++++++-
 core/libs/prx/libScePad/Export.cpp                       |   9 +++
 core/libs/prx/libScePad/include/PadState.hpp             |   4 ++
 core/libs/prx/libScePad/include/PadTriggerEffect.hpp     |  27 +++++++++
 core/libs/prx/libScePad/src/PadState.cpp                 |  18 ++++++
 core/libs/prx/libSceSaveData.native/Export.cpp           |  17 +++++-
 core/libs/prx/libc/CMakeLists.txt                        |   3 +-
 core/libs/prx/libc/include/ArchiveStream.hpp             |  60 +++++++++++++++++++
 core/libs/prx/libc/include/FileStream.hpp                |  34 +++++++++++
 core/libs/prx/libc/src/AppArchive.cpp                    |  32 ++++++++--
 core/libs/prx/libc/src/ArchiveStream.cpp                 | 394 ++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++
 core/libs/prx/libc/src/FileAndHeap.cpp                   |  66 +++++++++++++++++++--
 core/libs/prx/libc/src/Formatting.cpp                    |  59 +++++++++++++------
 core/libs/prx/libc/src/ScanningWide.cpp                  |   3 +
 core/libs/prx/libc/src/StandardStreams.cpp               |  16 ++++-
 core/libs/prx/libc/src/StreamPurge.cpp                   |   2 +
 core/libs/prx/libkernel/Apr/src/Apr.cpp                  |  18 +++---
 core/libs/prx/libkernel/CMakeLists.txt                   |  13 ++++
 core/libs/prx/libkernel/DirectMemory/Export.cpp          |  31 ++++++++++
 core/libs/prx/libkernel/System/src/ExternalRenderer.cpp  |  18 ++++++
 core/libs/prx/libkernel/include/ExternalRenderer.hpp     |  39 ++++++++++++
 core/libs/tests/GuestAppArchive.cpp                      |  65 +++++++++++++++++++-
 core/libs/tests/GuestAppArchiveStdio.cpp                 | 413 +++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++
 core/libs/tests/GuestAstroportHost.cpp                   | 436 +++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++
 core/libs/tests/GuestAudioPropagation.cpp                |  57 +++++++++++++++---
 core/libs/tests/GuestAvPlayer.cpp                        |  80 +++++++++++++++++++++++++
 core/libs/tests/GuestKernelAppArchive.cpp                |   2 +-
 core/libs/tests/GuestPad.cpp                             |  62 ++++++++++++++++++++
 core/libs/tests/GuestSaveDataMountStatus.cpp             |  38 ++++++++++++
 docs/dev/ENVIRONMENT.md                                  |   5 ++
 docs/dev/debt/libAstroportHost.md                        |   7 +++
 docs/dev/debt/libSceAudioOut.md                          |   1 +
 docs/dev/debt/libSceAudioPropagation.md                  |   4 +-
 docs/dev/debt/libSceAvPlayer.md                          |   1 +
 docs/dev/debt/libScePad.md                               |   1 +
 docs/dev/debt/libSceSaveData.native.md                   |   1 +
 docs/dev/debt/libc.md                                    |   3 +-
 docs/dev/debt/libkernel.md                               |   1 +
 53 files changed, 2810 insertions(+), 80 deletions(-)
```

## 5. Snapshot

The upstream tree at the base `319621ba2e`, plus its submodules at their pinned commits. Those
still in this tree:

| Path | URL | Commit |
|------|-----|--------|
| 3rdparty/ffmpeg-core | https://github.com/KytyPS5/ext-ffmpeg-core.git | `9ac4cfd195f192ed8b08566f49c28dbb48d08341` |
| 3rdparty/freetype | https://github.com/freetype/freetype.git | `42608f77f20749dd6ddc9e0536788eaad70ea4b5` |
| 3rdparty/LibAtrac9 | https://github.com/shadps4-emu/ext-LibAtrac9.git | `946e05a9212976626a9f5e52f29c0a7202871f29` |
| 3rdparty/libjpeg-turbo | https://github.com/libjpeg-turbo/libjpeg-turbo.git | `c85e6b905bf237038faa936dab160ebfc5da0344` |
| 3rdparty/mbedtls | https://github.com/Mbed-TLS/mbedtls.git | `068ff080b369adfac81509f9b57b2afabaf82dc5` |
| 3rdparty/mbedtls/framework | https://github.com/Mbed-TLS/mbedtls-framework | `dde0c4a0e448a0552f18817dcea633bb851fd288` |
| 3rdparty/mimalloc | https://github.com/microsoft/mimalloc.git | `f8401befa675adb13b98decababd7fdc59572477` |
| 3rdparty/nghttp2 | https://github.com/nghttp2/nghttp2.git | `85e300c79fb6dbcfa9c1013215c8710c1c2cd3d2` |
| 3rdparty/SDL2 | https://github.com/libsdl-org/SDL.git | `4b69833bc54abf3dd3288d4aa7afbba527775e5b` |
| 3rdparty/stb | https://github.com/nothings/stb.git | `2c980bb59875b0d32144a71867fbdebb2f77cd20` |
| 3rdparty/ZArchive | https://github.com/Exzap/ZArchive.git | `965b66c8d67b6b7e30fd63b3b75aa91a99ff303b` |
| 3rdparty/zstd | https://github.com/facebook/zstd.git | `f8745da6ff1ad1e7bab384bd1f9d742439278e99` |

Changed in this snapshot: `3rdparty/ffmpeg-core` is a symlink to Kyty's copy
(`../../kyty/3rdparty/ffmpeg-core`), which is the same commit (`9ac4cfd1`).

## 6. Left out

Pruned from the snapshot (licence files are kept at every root, including inside pruned paths):

- Repository meta: `.github`, `.gitmodules`, and every `.github/`, `.gitignore`, `.gitmodules` at any depth.
- Unused on Linux: `3rdparty/mimalloc` (Windows only; only its licence is kept).
- `3rdparty/mbedtls/{tests,docs}`
- `3rdparty/freetype/{docs,tests}`, `3rdparty/libjpeg-turbo/testimages` (`doc` is kept: the install step of libjpeg-turbo reads `doc/*.txt`; only `doc/change.log` is dropped as a `*.log` file), `3rdparty/zstd/{tests,contrib,doc}`
- Every `*.dll *.exe *.lib *.profdata *.prx *.sprx *.elf *.log` and `eboot.bin`.

## 7. Removed

AstroPort runs one game on Linux, with Kyty's renderer. What that never uses is deleted from this tree. When merging
upstream: a conflict "deleted by us" in one of these places is resolved by keeping the deletion, and new files that
upstream adds under them are dropped too; the text says where a merge needs more care.

- **Upstream's tooling and documents**: `tools/` except `unwrap_self.py`, `nid_names.py` (used by
  `core/libs/tests/test_public_headers.py`) and their tests; `demo/`; `docs/` except `docs/dev/ENVIRONMENT.md`;
  `CONTRIBUTING.md`; `core/relinker/{wasm,fuzz}` and their CMake options. Upstream's notes about a library are in its
  `docs/dev/debt/`; ours are in section 3.
- **Parts of vendored libraries that never build** (update the library from its own upstream, then delete the same parts again):
  - `nghttp2`: only `lib/`, `cmake/` and the root files its CMake reads stay; the `CMakeLists.txt` lines that added the deleted folders (`third-party`, `src`, `examples`, `tests`, `integration-tests`, `doc`, `contrib`, `bpf`) are gone.
  - `mbedtls`: `programs`, `visualc`, `configs`, `doxygen`, `ChangeLog.d` and all of `framework` and `scripts` except what its CMake runs (`scripts/config.py`) are gone.
  - `stb`: only `stb_image.h`, `stb_image_write.h` and `LICENSE` stay.
  - `zstd`: `programs`, `examples`, `zlibWrapper`, the old-format decoders in `lib/legacy`, and every build system but `build/cmake` are gone.
  - `freetype`: `builds` except `builds/{cmake,unix}`, `devel`, `objs`, `subprojects`, `src/{gxvalid,otvalid,tools,dlg}` and the make, autoconf and meson files are gone (`builds/unix/configure.raw` stays: its CMake reads the version from it).
  - `SDL2`: only the audio subsystem is built (`SDL_VIDEO`, `SDL_JOYSTICK`, `SDL_HIDAPI`, X11, Wayland and Vulkan are off in the root `CMakeLists.txt`), for `libSceAudioOut` and `libSceAudioIn`. Gone are the platform folders of `src/{video,render,joystick,haptic,sensor,hidapi,core}` that Linux without a window does not compile, the audio drivers of other systems, `src/test`, `test`, `visualtest`, `Xcode`, `android-project-ant`, `build-scripts`, `wayland-protocols` and the autoconf files. The `.c` and `.h` files directly in those `src` folders stay: SDL's CMake and event code use them (also `src/joystick/hidapi/SDL_hidapi{_nintendo,joystick_c}.h`).
- **`core/libs/prx/libSceJobManager`** and its tests: the game does not link it. Its row in `libSceSysmodule/ModuleTable.hpp` stays, like the row of every other removed library: `sceSysmoduleLoadModule`, `IsLoaded` and `UnloadModule` answer from that table and never open a file.
- **AnyPS5's own graphics**: `core/libs/prx/{libSceAgc,libSceAgcDriver,libSceVideoOut}`, `core/shader` and their tests in `core/libs/tests`. The game gets those three libraries from `bridge/`, which forwards to Kyty. An upstream change to another library that includes one of their headers needs a look: take what it needs into that library. Tests that fed keyboard, mouse and text events through `libSceVideoOut` have small translators of their own (`KeyboardInput.hpp`, `MouseInput.hpp`, `core/libs/tests/ImeTextInput.hpp`).
- **Vendored libraries that only the graphics code used**: `3rdparty/{glslang,SPIRV-Tools,SPIRV-Headers,Vulkan-Headers,VulkanMemoryAllocator}`, with `cmake/SystemDeps.cmake` and the options `ANYPS5_ENABLE_SPIRV_TOOLS` and `ANYPS5_USE_SYSTEM_DEPS`.
- **Write tracking of guest memory for the removed graphics driver** (`libc`'s `GuestWriteWatch`, with its calls in `libkernel/DirectMemory`, `GuestArena` and `libSceFiber`): Kyty tracks writes itself. The macOS branches that used it went too. Upstream calls to `GuestWriteWatch…` in a merge are dropped.
- **Callbacks the graphics driver set in `libc`** and nobody calls now: `GuestAllocations` generation, invalidator, pin waiter, GPU-map observer and the two extra lease calls; `GuestArena` access observer and shared backing; the end flush and exit drain in `Shutdown.hpp`; `NotImplementedCalls`. `GuestAllocationsSetUnmapObserver` and `GuestArenaSetHostReadHook` stay, because tests use them to check living code.
- **Libraries the game never loads**: every folder of `core/libs/prx` but the 71 in `scripts/prx-targets.txt`, their
  tests, and the vendored libraries only they used (`3rdparty/{vgmstream,opus,vorbis,ogg,libusb-cmake,jxrlib}`), also
  `3rdparty/tracy` with `APS5_ENABLE_TRACY`. The list is what the relinked 1.019 game and its two guest modules reach
  through `DT_NEEDED`, plus the libraries it opens by module id and the plain name of every `.native` or `-module`
  library. A library that comes back needs its folder and its line in `scripts/prx-targets.txt`. Two pieces moved out of
  removed folders: the `atrac9` target with its patch and tests to `libSceAudiodec` (from `libSceAjm.native`), and
  `OutlineBorders.cpp` to `libSceFreeTypeOt` (from `libSceFreeType`). Tests of `libkernel` and `libc` that linked
  `libkernel_sys` or `libScePosixForWebKit` for a few calls lost those calls.

## 8. Fetched at configure time

None.
