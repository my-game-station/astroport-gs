#!/bin/bash
# Build everything that runs in the game process: Kyty's renderer
# (libkyty_renderer.so), AnyPS5 (system libraries, libAstroportHost.prx, relinker), the bridge and
# the three forwarders. Needs network on a fresh configure (Kyty downloads its 3rdparty deps).
# Installs nothing into any run folder; "$BUILD_DIR/install" is the install tree astroport-run reads
# (--install), made of links into the build folder.
#   BUILD_DIR=<dir>   output folder, relative to the repository root or absolute (default: build)
#   JOBS=<n>          parallel compile jobs (default: ninja's and cargo's own)
#   LTO=1             libkyty_renderer.so with ThinLTO (needs lld; JOBS also limits its link threads)
#   PGO=gen           libkyty_renderer.so that records a profile; PGO=<file.profdata> optimises with
#                     one (docs/release.md, "Optimised renderer")
set -e
N="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.." && pwd)"   # repository root
cd "$N"
B=$(realpath -m "${BUILD_DIR:-build}")
mkdir -p "$B/libs" "$B/fwd"
J=${JOBS:+-j$JOBS}   # passed on the command line: xargs would not see a shell function

# run <log> <cmd...>: output to the log; on failure show the first ten error lines and stop
run() {
  local log=$1; shift
  "$@" >> "$log" 2>&1 || { grep -E 'error:|FAILED' "$log" | head -10; echo "FAIL: $* (see $log)"; exit 1; }
}
fail() { echo "FAIL: $*"; exit 1; }

IPO=OFF PGO_GEN=OFF PGO_USE=
if [ "${LTO:-0}" != 0 ]; then
  command -v ld.lld > /dev/null || fail "LTO=1 needs lld (ld.lld is not on PATH)"
  IPO=ON
fi
case "${PGO:-}" in
  '') ;;
  gen) PGO_GEN=ON ;;
  *) [ -f "$PGO" ] || fail "PGO=$PGO: no such profile file (use PGO=gen, or a file made by llvm-profdata merge)"
     PGO_USE=$(realpath "$PGO") ;;
esac

: > "$B/kyty.log"
# -fPIC through the flags, not CMAKE_POSITION_INDEPENDENT_CODE: it also reaches Kyty's 3rdparty builds.
# LTO and PGO are always passed: CMake's cache would keep those of an earlier run.
# KYTY_MARCH: the adapter refuses a CPU below this level before the game starts (adapter/src/device.rs).
# KYTY_FSR_FRAMEGEN: FSR 3 frame generation, run only with ASTROPORT_FSR_FG=1.
run "$B/kyty.log" cmake -S engines/kyty -B "$B/kyty" -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo -DCMAKE_C_COMPILER=clang -DCMAKE_CXX_COMPILER=clang++ -DCMAKE_CXX_FLAGS=-fPIC -DKYTY_FSR_FRAMEGEN=ON -DKYTY_CP_DIAGNOSTICS=OFF -DKYTY_MARCH=x86-64-v3 \
  -DKYTY_EMULATOR_IPO=$IPO -DKYTY_THINLTO_JOBS="${JOBS:-}" -DKYTY_PGO_GENERATE=$PGO_GEN -DKYTY_PGO_USE:FILEPATH="$PGO_USE"
run "$B/kyty.log" ninja $J -C "$B/kyty" kyty_renderer

: > "$B/anyps5.log"
run "$B/anyps5.log" cmake -S engines/anyps5 -B "$B/anyps5" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_COMPILER=gcc -DCMAKE_CXX_COMPILER=g++
run "$B/anyps5.log" xargs -a scripts/prx-targets.txt ninja $J -C "$B/anyps5"
run "$B/anyps5.log" ninja $J -C "$B/anyps5" relinker

: > "$B/bridge.log"
P="$B/anyps5/core/libs/libs"   # AnyPS5's libraries
ln -sf ../kyty/libkyty_renderer.so ../anyps5/core/libs/libs/libAstroportHost.prx "$B/libs/"
ASTROPORT_ENGINE_LIBS="$B/libs" run "$B/bridge.log" cargo build $J --release --locked --manifest-path bridge/Cargo.toml
cp bridge/target/release/libastroport_bridge.so "$B/libs/"   # the bridge has no soname: link it by file name
BRIDGE="$B/libs/libastroport_bridge.so"
run "$B/bridge.log" bridge/target/release/nidgen engines/kyty/src/libs "$B/fwd"
FORWARDERS=()
for l in libSceAgc libSceAgcDriver libSceVideoOut; do
  run "$B/bridge.log" cc -shared -nostdlib -Wl,-z,now -Wl,-soname,$l.prx -Wl,-rpath,'$ORIGIN' \
    -o "$B/fwd/$l.prx" "$B/fwd/$l.S" -L"$B/libs" -l:libastroport_bridge.so
  FORWARDERS+=("$B/fwd/$l.prx")
done

defined() { nm -D --defined-only "$@" | awk 'NF > 1 { print $NF }' | sort -u; }
undefined() { nm -D --undefined-only "$@" | awk 'NF > 1 { print $NF }' | sort -u; }

# 1. The renderer exports one symbol: nothing of its SDL3 and C++ can meet the host's.
exported=$(defined "$B/kyty/libkyty_renderer.so" | tr '\n' ' ')
[ "$exported" = "kyty_embed_api " ] || fail "libkyty_renderer.so must export only kyty_embed_api, exports: ${exported:0:300}"

# Its thread-locals are static TLS (-ftls-model=initial-exec), which has to fit what patches/settings.json reserves.
tls=$(LC_ALL=C readelf -lW "$B/kyty/libkyty_renderer.so" | awk '$1 == "TLS" { print $6 }')
reserved=$(sed -n 's/.*optional_static_tls=\(0x[0-9a-fA-F]*\).*/\1/p' patches/settings.json)
(( ${tls:?no TLS segment} < ${reserved:?no static TLS tunable} )) || fail "libkyty_renderer.so needs $tls bytes of static TLS, patches/settings.json reserves $reserved"

# 2. The package takes every .prx found here, so drop those an older build folder still holds, and
# check that each .prx one of ours needs is built or a forwarder: a missing one would stop the game at start.
for f in "$P"/*.prx; do
  grep -qxF "core/libs/libs/${f##*/}" scripts/prx-targets.txt || rm -f "$f"
done
missing=$(comm -23 <(LC_ALL=C readelf -d "$P"/*.prx | sed -n 's/.*(NEEDED).*\[\(.*\.prx\)\]/\1/p' | sort -u) \
                   <(basename -a "$P"/*.prx "${FORWARDERS[@]}" | sort -u) | tr '\n' ' ')
[ -z "$missing" ] || fail "AnyPS5's libraries need libraries that are not built: $missing"

# 3. The forwarders and the bridge were generated from the same export table.
entry=$(defined "$BRIDGE" | grep '^astroport_entry_' | tr '\n' ' ')
for f in "${FORWARDERS[@]}"; do
  wanted=$(undefined "$f" | grep '^astroport_entry_' | tr '\n' ' ')
  [ -n "$entry" ] && [ "$wanted" = "$entry" ] || fail "$f imports '$wanted', the bridge defines '$entry'"
done

test -x "$B/anyps5/core/relinker/relinker" || fail "missing $B/anyps5/core/relinker/relinker"
n=$(find "$P" -maxdepth 1 -name '*.prx' | wc -l)
[ "$n" -gt 0 ] || fail "missing $P/*.prx"

I="$B/install"
mkdir -p "$I/lib" "$I/anyps5" "$I/bin" "$I/presets" "$I/PipelineLists"
ln -sfn "$B/kyty/libkyty_renderer.so" "$BRIDGE" "${FORWARDERS[@]}" "$B/fwd/astroport-exports.txt" "$I/lib/"
ln -sfn "$P" "$I/anyps5/libs"
ln -sfn "$B/anyps5/core/relinker/relinker" "$I/anyps5/relinker"
ln -sfn "$N/patches" "$N/assets" "$N/myextension.toml" "$I/"
# What patches/settings.json and the adapter name through {install}. The three crates are built
# after this script (myextension.toml), so these links dangle until then.
# shortcut: the adapter finds its install folder from its real path, so run through the link
# bin/astroport-adapter it looks in adapter/target; an install MyGS can launch is made by
# scripts/release/stage.sh, which copies.
ln -sfn "$N/patcher/target/release/libastro_patcher.so" "$I/lib/"
ln -sfn "$N/adapter/target/release/astroport-adapter" "$N/runner/target/release/astroport-run" "$I/bin/"
ln -sfn "$N/engines/kyty/tools/u59-preset.json" "$N/engines/kyty/tools/u59-preset.PPSA21567.json" "$I/presets/"
ln -sfn "$N/engines/kyty/tools/PipelineLists/PPSA21567.kyplst" "$I/PipelineLists/"
echo "engines built: libkyty_renderer.so, $n system libraries, relinker, bridge ($entry), 3 forwarders; install tree $I"
