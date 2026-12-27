# KytyPS5 renderer for AstroPort

This folder is [Jetsku/KytyPS5](https://github.com/Jetsku/KytyPS5), a PlayStation 5 translation layer, cut
down to its renderer. AstroPort builds one library from it, `libkyty_renderer.so` (CMake target
`kyty_renderer`, C interface in `src/embed/kytyEmbed.h`), with `scripts/build-engines.sh`. The stand-alone
emulator, its launcher and its other system libraries are not here.

- [UPSTREAM.md](UPSTREAM.md): the upstream commit, its authors, what AstroPort changed and what it removed
- [docs/EXPERIMENTAL.md](docs/EXPERIMENTAL.md): upstream's notes on the switches (`KYTY_*`)

KytyPS5 is not affiliated with Sony Interactive Entertainment or PlayStation.

## License

KytyPS5 is licensed under the [GNU General Public License version 2](LICENSE) (`GPL-2.0-only`). It is based
on the original [Kyty](https://github.com/InoriRus/Kyty), which was released under the MIT License. Kyty's
original copyright and license notice are preserved in [`LICENSES/Kyty-MIT.txt`](LICENSES/Kyty-MIT.txt).
Third-party components remain subject to the licenses included with those components.

## Special Thanks

- [InoriRus/Kyty](https://github.com/InoriRus/Kyty) — KytyPS5 is based on a heavily modified version
  of the original Kyty project.
- [shadps4-emu/shadPS4](https://github.com/shadps4-emu/shadPS4) — reference for understanding PS4
  memory behavior, GPU resource aliasing, cache coherency,
  and the AVPlayer implementation.
