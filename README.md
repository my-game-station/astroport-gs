<p align="center">
  <img src="assets/icon.png" width="128" alt="">
</p>

<h1 align="center">AstroPort</h1>

<p align="center"><b>Astro Bot (PS5) as a native Linux game, for MyGS.</b></p>

AstroPort takes your own copy of Astro Bot and turns it into a program that runs on Linux. It is an add-on for
[MyGS](https://github.com/my-game-station/mygs), which installs it, builds the game files and starts the game.

> **Early version.** It has been played very little, and on one PC only. Expect rough edges, and keep a copy of saves
> you care about.

**No game files are included.** You need your own legally obtained copy of the game. There are no game
assets, no PlayStation firmware and no keys here. The patch files (`patches/PPSA21567-*.json`) contain short sequences
of the original program's bytes, only to find the place they change. This is a fan project. It is not connected to
Sony Interactive Entertainment or Team Asobi.

## What you need

| | |
| --- | --- |
| MyGS | 0.54.0 or newer |
| System | Linux on x86-64 |
| Processor | One with AVX2, BMI2 and FMA |
| Graphics card | One with a current Vulkan driver. Only an NVIDIA RTX 3090 has been tried |
| Fonts | Noto Sans and Noto Sans Mono. The build names any that are missing |
| The game | Your own Astro Bot dump (PPSA21567), as a folder. Version 1.019. Version 1.018 is not tested yet |

AstroPort links to your dump and does not copy it, so keep that folder where it is. The game files it builds take
about 1 GB more.

## Install

1. In MyGS, open the **Store** and choose AstroPort.
2. Open Astro Bot's page. It says that it needs your game dump: choose the folder.
3. Press **Build game files** and wait until it is done.
4. Press **Play**.

After an update of AstroPort, build the game files again from the game's page.

## What it can do

- **Resolution** up to 3840x2160, at 30 or 60 FPS, with an ultrawide option (1.019 only).
- **DLSS** on NVIDIA RTX cards. AstroPort does not contain NVIDIA's files: press "Download NVIDIA DLSS files" (59 MB)
  on the game's page. NVIDIA's licence applies to them.
- **Frame generation** (AMD FSR 3), for play on the same PC. It doubles the shown frames, and your screen must refresh
  at least twice as fast as the frame limit.
- **Controllers**, with rumble, and with haptics and adaptive triggers on a DualSense.
- **Fixes and options** for the game itself, listed as its mods in MyGS.

## What was tested

On one PC with an Intel processor and an NVIDIA RTX 3090, with game version 1.019:

- The game starts, loads a level and draws it correctly.
- At 1920x1080 with a 60 FPS limit, that level ran at about 43 FPS once it had settled.
- Earlier builds ran a level for ten minutes, and ran DLSS and frame generation in the game. Nobody has judged their
  picture quality yet.

Not tested in play yet:

- A whole playthrough.
- Controllers: buttons, rumble, haptics, adaptive triggers and motion.
- Sound.
- AMD and Intel graphics cards.
- Game version 1.018.

## Known limits

- This version is new and has been played very little.
- The first level starts late, and it can then freeze for a few seconds.
- At the first start, and after a graphics driver update, shaders are still being built while you play. The game
  stutters until that is done, for about the first minute or two. Later starts reuse them.
- A new frame limit applies at the next start.
- Low latency is off while frame generation is on.
- If you move the dump folder, choose it again on the game's page and build the game files again.

Please report problems in [Issues](https://github.com/my-game-station/astroport-gs/issues), with your graphics card,
the game version and the AstroPort version. Never attach game files.

## How it works

The game's own code runs natively through **AnyPS5**. **KytyPS5**'s renderer, built as a library and loaded into the
same process, draws it with Vulkan. A small Rust library, the bridge, joins the two.

| Folder | What it is |
| --- | --- |
| `engines/kyty` | KytyPS5 without the parts AstroPort does not use, plus our changes ([details](engines/kyty/UPSTREAM.md)) |
| `engines/anyps5` | AnyPS5 without the parts AstroPort does not use, plus our changes ([details](engines/anyps5/UPSTREAM.md)) |
| `bridge` | Starts the renderer inside the game and passes graphics, controller and settings between the two engines |
| `patcher`, `patches` | Small changes to the running game, and the list of settings |
| `adapter`, `myextension.toml` | The MyGS add-on: pages, settings and launch |
| `runner` | Builds the game folder from your dump |
| `scripts`, `tools`, `docs` | Building, releasing and helpers |

## Build it yourself

You need CMake, Ninja, clang, gcc, Rust, Python 3, `nm` and `glslangValidator`. The first build downloads some
libraries.

```bash
scripts/build-engines.sh
cargo build --release --locked --manifest-path patcher/Cargo.toml
cargo build --release --locked --manifest-path adapter/Cargo.toml
cargo build --release --locked --manifest-path runner/Cargo.toml
```

`JOBS=<n>` limits the parallel jobs and `BUILD_DIR=<dir>` changes the output folder. To play without MyGS:

```bash
runner/target/release/astroport-run build --dump <dump folder> --data <data folder> \
  --out <run folder> --install build/install
RUN_DIR=<run folder> scripts/play.sh
```

The start of `scripts/play.sh` lists its options. More: [releases and packages](docs/release.md) and
[how MyGS captures the game](docs/mygs-session.md).

## Thanks

- [KytyPS5](https://github.com/Jetsku/KytyPS5) by Jetsku and contributors, based on
  [Kyty](https://github.com/InoriRus/Kyty) by InoriRus.
- [AnyPS5](https://github.com/boykopovar/AnyPS5) by boykopovar and contributors.
- [AstroHybrid](https://github.com/imnotsharingmyname/pcportastrobot) by faycal, the project that showed that Kyty's
  renderer can run inside an AnyPS5 process. AstroPort is an independent implementation of that idea and shares no
  code with it.

## Licence

GNU General Public License, version 2 only (`GPL-2.0-only`), for our own code and both engines: see [LICENSE](LICENSE).
Third-party libraries keep their own licences, listed in [NOTICE.md](NOTICE.md).

"Astro Bot" and "PlayStation" are trademarks of their owners.
