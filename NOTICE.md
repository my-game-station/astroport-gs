# Notices

## 1. AstroPort

The port's own code (`bridge/`, `patcher/`, `adapter/`, `runner/`, `tools/`, `scripts/`, `patches/`) and both
engines, including our changes to them, are licensed under the GNU General Public License, version 2 only
(`GPL-2.0-only`). See [LICENSE](LICENSE).

No game files are included. The patch files `patches/PPSA21567-1018.json` and `patches/PPSA21567-1019.json` contain short
sequences of the original program's bytes, only to find the place they change. Those bytes belong to the game's owners
and are not covered by the licence above.

`runner/src/unwrap.rs` is a Rust port of AnyPS5's `tools/unwrap_self.py` (GPL-2.0-only, boykopovar/AnyPS5
contributors).

## 2. Engines

Each engine is the upstream tree at the base below, plus this project's own changes, which its
`UPSTREAM.md` lists. Both leave out what AstroPort does not use.

| Engine | Upstream and authors | Licence files | Base | Details |
|---|---|---|---|---|
| `engines/kyty` | [Jetsku/KytyPS5](https://github.com/Jetsku/KytyPS5) by Jetsku and contributors, based on Kyty by InoriRus | `engines/kyty/LICENSE` (GPL-2.0-only), `engines/kyty/LICENSES/Kyty-MIT.txt` (Kyty's original MIT notice) | `dd9f9901`, tag `u59-windows-20261118-int22` | [UPSTREAM.md](engines/kyty/UPSTREAM.md) |
| `engines/anyps5` | [boykopovar/AnyPS5](https://github.com/boykopovar/AnyPS5) by boykopovar and contributors | `engines/anyps5/LICENSE` (GPL-2.0-only) | `319621ba2e` | [UPSTREAM.md](engines/anyps5/UPSTREAM.md) |

## 3. Third-party libraries

Each library keeps its own licence, at the path given. The folder `engines/kyty/3rdparty/patches` holds build patches, not a library.
`engines/anyps5/3rdparty/ffmpeg-core` is a symlink to Kyty's copy below.

### engines/kyty/3rdparty

- cpuinfo (vendored copy, no upstream pin recorded): `engines/kyty/3rdparty/cpuinfo/LICENSE`
- ffmpeg-core (https://github.com/KytyPS5/ext-ffmpeg-core), used by AnyPS5 only: `engines/kyty/3rdparty/ffmpeg-core/copyright`
- fmt (https://github.com/fmtlib/fmt): `engines/kyty/3rdparty/fmt/LICENSE`
- imgui (https://github.com/ocornut/imgui): `engines/kyty/3rdparty/imgui/LICENSE.txt`
- magic_enum (https://github.com/Neargye/magic_enum): `engines/kyty/3rdparty/magic_enum/LICENSE`
- nlohmann_json (https://github.com/nlohmann/json): `engines/kyty/3rdparty/nlohmann_json/LICENSE.MIT`
- SDL3 (https://github.com/libsdl-org/SDL): `engines/kyty/3rdparty/SDL3/LICENSE.txt`
- spdlog (https://github.com/gabime/spdlog): `engines/kyty/3rdparty/spdlog/LICENSE`
- SPIRV-Headers (https://github.com/KhronosGroup/SPIRV-Headers): `engines/kyty/3rdparty/SPIRV-Headers/LICENSE`
- SPIRV-Tools (https://github.com/KhronosGroup/SPIRV-Tools): `engines/kyty/3rdparty/SPIRV-Tools/LICENSE`
- stb (https://github.com/nothings/stb, vendored copy): `engines/kyty/3rdparty/stb/LICENSE`
- tracy (https://github.com/wolfpld/tracy): `engines/kyty/3rdparty/tracy/LICENSE`
- Vulkan-Headers (https://github.com/KhronosGroup/Vulkan-Headers): `engines/kyty/3rdparty/Vulkan-Headers/LICENSE.md`
- VulkanMemoryAllocator (https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator): `engines/kyty/3rdparty/VulkanMemoryAllocator/LICENSE.txt`
- winpthread: licence only, `engines/kyty/3rdparty/winpthread/COPYING`. Not built on Linux (clang-cl only).
- xxHash (https://github.com/Cyan4973/xxHash): `engines/kyty/3rdparty/xxHash/LICENSE`

### engines/anyps5/3rdparty

- freetype (https://github.com/freetype/freetype): `engines/anyps5/3rdparty/freetype/LICENSE.TXT`
- LibAtrac9 (https://github.com/shadps4-emu/ext-LibAtrac9): `engines/anyps5/3rdparty/LibAtrac9/LICENSE`
- libjpeg-turbo (https://github.com/libjpeg-turbo/libjpeg-turbo): `engines/anyps5/3rdparty/libjpeg-turbo/LICENSE.md`
- mbedtls (https://github.com/Mbed-TLS/mbedtls): `engines/anyps5/3rdparty/mbedtls/LICENSE`
- mimalloc (https://github.com/microsoft/mimalloc): `engines/anyps5/3rdparty/mimalloc/LICENSE`
- nghttp2 (https://github.com/nghttp2/nghttp2): `engines/anyps5/3rdparty/nghttp2/COPYING`
- SDL2 (https://github.com/libsdl-org/SDL): `engines/anyps5/3rdparty/SDL2/LICENSE.txt`
- stb (https://github.com/nothings/stb, vendored copy): `engines/anyps5/3rdparty/stb/LICENSE`
- ZArchive (https://github.com/Exzap/ZArchive): `engines/anyps5/3rdparty/ZArchive/LICENSE`
- zstd (https://github.com/facebook/zstd): `engines/anyps5/3rdparty/zstd/COPYING`

### Fetched when Kyty is configured

Not in this repository (Kyty's `3rdparty/CMakeLists.txt` names the sources). Release packages carry the licence texts
under `licenses/kyty/fetched/`: opus, xbyak, Zydis with Zycore, zstd, ZArchive
(with `engines/kyty/3rdparty/patches/zarchive-reader.patch`) and AMD's FidelityFX SDK (section 5).

### Rust crates

The programs in `bridge/`, `patcher/`, `adapter/` and `runner/` link the crates in their `Cargo.lock` files. Release packages
carry their licence texts under `licenses/rust/`. The programs also contain the Rust standard library, copyright The Rust
Project Developers, under the MIT licence or the Apache License 2.0; both texts are in `licenses/rust/libc-*/`.

## 4. NVIDIA DLSS

The renderer contains no NVIDIA code and is not built against NVIDIA's SDK; it loads the graphics driver's
NGX library when it runs. DLSS also needs NVIDIA's DLSS runtime (`libnvidia-ngx-dlss.so.310.9.16`), a separate
file under NVIDIA's DLSS SDK licence, which is not a GPL licence. It is in neither this repository nor the
release packages: on NVIDIA GPUs the player can have AstroPort download it, with that licence, from
https://github.com/NVIDIA/DLSS into the extension's data folder.

## 5. AMD FidelityFX SDK

Release packages contain AMD code: `scripts/build-engines.sh` builds the renderer with the CMake option
`KYTY_FSR_FRAMEGEN` (off by default in Kyty itself), which adds FSR 3.1
frame interpolation, optical flow and the Vulkan backend of the FidelityFX SDK 1.1.4
(https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK, tag `v1.1.4`, commit
`c6efa6bf7f2027b3ec94f28578bb5965eabb9e55`), compiled from source together with its GLSL shaders. The SDK is
not in this repository: the build fetches it at configure time and applies
`engines/kyty/3rdparty/patches/fidelityfx-context-size.patch` and `fidelityfx-scratch-align.patch` and `fidelityfx-descriptor-pool.patch`. The licence below ships with
every package inside `licenses/NOTICE.md`. The SDK is under the MIT licence:

> Copyright (C) 2024 Advanced Micro Devices, Inc.
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
> associated documentation files(the "Software"), to deal in the Software without restriction, including
> without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and /or sell
> copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the
> following conditions :
>
> The above copyright notice and this permission notice shall be included in all copies or substantial
> portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT
> LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO
> EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
> IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR
> THE USE OR OTHER DEALINGS IN THE SOFTWARE.

## 6. Also used

lsfg-vk provides frame generation on Linux. It is not bundled.

## 7. Trademarks

"Astro Bot" and "PlayStation" are trademarks of their owners. This is a fan project. It is not affiliated with, endorsed by, or supported by Sony Interactive Entertainment or Team Asobi.
