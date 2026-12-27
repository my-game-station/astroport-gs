# AstroPort releases

## Channels

Stable uses `vX.Y.Z` tags and GitHub releases. Testing uses `vX.Y.Z-testing.N` tags and GitHub pre-releases. The channel blocks in `myextension.toml` are:

```toml
[[channels]]
id = "stable"
name = "Stable"
tag = '^v\d+\.\d+\.\d+$'
prerelease = false
default = true

[[channels]]
id = "testing"
name = "Testing"
tag = '^v\d+\.\d+\.\d+-testing\.\d+$'
prerelease = true
```

## Cutting a release

Set `version` in `myextension.toml`, commit it, and run these commands from the repository root with the manifest version for `<version>`.

```sh
git tag v<version>
scripts/build-release.sh --check
scripts/build-release.sh
```

The build needs a reachable Podman or Docker engine. Set `ASTROPORT_CONTAINER` to `podman` or `docker` to choose one. `ASTROPORT_CONTAINER_ARGS` adds options to the build container's `run`, for example `--memory 9g --cpuset-cpus 0-5` to cap it on a shared machine. By default the script uses Podman if it is on `PATH` and Docker otherwise. The archive and checksum are in `build/release/out/v<version>/`.

Use `--prerelease` for a testing version.

MyGS's Store installs from the stable channel, so players need at least one stable release.

```sh
git push origin v<version>
gh release create v<version> [--prerelease] --notes-file <notes> \
  build/release/out/v<version>/astroport-<version>-linux-x86_64.tar.zst \
  build/release/out/v<version>/astroport-<version>-linux-x86_64.tar.zst.sha256
```

## DLSS runtime

The package contains no NVIDIA file. On an NVIDIA RTX GPU the player starts the download ("Download NVIDIA DLSS files" on the game's page), and `astroport-run dlss --data <DIR>` puts the runtime and NVIDIA's licence into `<DIR>/dlss/<version>/`. `runner/src/dlss_files.rs` holds the version, address, sizes and SHA-256 hashes, for the adapter too. To update the runtime, change them there together; players then see the download button again.

## Source build

In a fresh checkout, the `[install.source]` commands build and stage AstroPort. Run them from the repository root and substitute your staging directory for `{stage}`.

```sh
scripts/build-engines.sh
cargo build --release --locked --manifest-path patcher/Cargo.toml
cargo build --release --locked --manifest-path adapter/Cargo.toml
cargo build --release --locked --manifest-path runner/Cargo.toml
scripts/release/stage.sh "{stage}"
```

The renderer contains no NVIDIA code and needs no SDK at build time: it loads the driver's NGX library when it runs. For DLSS outside MyGS, run `astroport-run dlss --data <DIR>` and start `scripts/play.sh` with `DLSS_DIR=<DIR>/dlss/<version>`.

## Optimised renderer

Every build targets x86-64-v3 (`KYTY_MARCH`), so the package needs a processor with AVX2, BMI2 and FMA; the adapter refuses older ones, as AnyPS5 always did. It also leaves out per-draw statistics: `KYTY_IMG_STATS` needs a build with `-DKYTY_CP_DIAGNOSTICS=ON`.

The variables below are optional. They change `libkyty_renderer.so` only.

- `LTO=1 scripts/build-engines.sh` links it with ThinLTO. `JOBS=<n>` also limits the link threads, and with them the link's memory.
- Profile-guided optimisation takes three steps. Use a separate `BUILD_DIR` for the first:

```sh
BUILD_DIR=build-pgo PGO=gen scripts/build-engines.sh
# Make game files from that build (build-pgo/install), then play:
RUN_DIR=<run folder> LLVM_PROFILE_FILE=<dir>/astro-%p.profraw INSTALL=build-pgo/install scripts/play.sh
llvm-profdata merge -o <dir>/astro-1.profdata <dir>/astro-*.profraw
PGO=<dir>/astro-1.profdata scripts/build-engines.sh
```

The recording build writes its profile when the game ends normally: the window closed, or SIGINT or SIGTERM. A crash or SIGKILL loses it. Without `LLVM_PROFILE_FILE` it is `default.profraw` in the run folder. The recording build is slow and is never for a release.

A profile only fits the clang major version that recorded it: record with clang 18 (and its `llvm-profdata-18`) for the release container, not with a newer clang on the PC. Code that changed since the recording is built without its profile. Give each new profile a new file name, because the build does not notice new contents under an old one. Profiles stay out of the repository; `scripts/check-repo.sh` rejects a tracked `*.profdata`.

The release build takes both through the container options:

```sh
ASTROPORT_CONTAINER_ARGS="-e LTO=1 -v <dir>/astro-1.profdata:/work/astro-1.profdata:ro -e PGO=/work/astro-1.profdata" scripts/build-release.sh
```

## Package layout

`stage.sh` copies files (no links) into the layout that `astroport-run --install` and `patches/settings.json` (`{install}`) read:

| Path | Contents |
|---|---|
| `bin/` | `astroport-adapter`, `astroport-run` |
| `lib/` | `libkyty_renderer.so`, `libastroport_bridge.so`, the forwarders `libSceAgc.prx`, `libSceAgcDriver.prx`, `libSceVideoOut.prx`, `astroport-exports.txt` and `libastro_patcher.so` |
| `anyps5/` | `relinker`, and `libs/` with AnyPS5's system libraries and `libAstroportHost.prx` |
| `PipelineLists/` | The Astro Bot shader list (keys and hashes, no game code). `KYTY_PIPELINE_LIST` names it, so the renderer builds the listed shaders and pipelines in the background from the first start; without the file it logs one line and compiles during play |
| `presets/`, `patches/`, `assets/` | Kyty presets, patch and settings files, extension images |
| `licenses/` | Licences of the port, both engines and their third-party code |

`scripts/build-engines.sh` writes the same layout, without `licenses/`, as links under `build/install` for development; `bin/astroport-adapter` there is not launchable by MyGS, because the adapter finds its install folder from its real path. `scripts/release/test.sh` checks the scripts against fixtures and builds nothing.

## Release notes template

For a testing version, use the title `# AstroPort <version> (testing)`.

```markdown
# AstroPort <version>

Needs MyGS 0.54.0 or newer. Supported game versions: 1.019 (PPSA21567), and 1.018 (less tested).

- **Changes:** ...
- **Known issues:** ...
- **After installing, updating or rolling back:** build the game files again from the game page; MyGS refuses to launch game files built before the install.
- **DLSS:** on NVIDIA RTX GPUs only. The package does not contain NVIDIA's runtime; "Download NVIDIA DLSS files" on the game's page gets it from NVIDIA (59 MB, NVIDIA's licence applies). If you used DLSS in an older version, download the files once after updating; until then the game renders at full resolution and runs slower.
- **Source:** https://github.com/my-game-station/astroport-gs/tree/v<version> (GPL-2.0-only). Licences are in `licenses/` inside the package.
- **Checksum:** astroport-<version>-linux-x86_64.tar.zst.sha256
```
