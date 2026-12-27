#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/../.." && pwd)"

fail() {
  printf 'FAIL: %s\n' "$*" >&2
  exit 1
}

[[ $# -eq 1 && -n $1 ]] || fail 'usage: stage.sh <stage-dir>'
stage=$1
shopt -s dotglob globstar nullglob

if [[ -e "$stage" || -L "$stage" ]]; then
  [[ -d "$stage" && ! -L "$stage" ]] || fail "$stage is not a directory"
  entries=("$stage"/*)
  (( ${#entries[@]} == 0 )) || fail "$stage is not empty"
fi

# BUILD_DIR as for scripts/build-engines.sh (default build), inside the repository.
B=$(realpath -m --relative-to="$ROOT" -- "$ROOT/${BUILD_DIR:-build}")
[[ $B != ../* && $B != .. ]] || fail "BUILD_DIR must be inside the repository"
engine_hint="run scripts/build-engines.sh (BUILD_DIR=$B)"
licence_hint='restore repository licence files'
fetched=$B/kyty/_deps
anyps5=$B/anyps5/core
system_libs="$anyps5/libs/libs"

sources=()
destinations=()
modes=()
crate_texts=()
crate_destinations=()
add_file() {
  local source=$1 destination=$2 mode=$3 hint=$4
  [[ -f "$ROOT/$source" ]] || fail "missing $source ($hint)"
  sources+=("$source")
  destinations+=("$destination")
  modes+=("$mode")
}

add_file adapter/target/release/astroport-adapter bin/astroport-adapter 0755 \
  'build the astroport-adapter crate in adapter/'
add_file runner/target/release/astroport-run bin/astroport-run 0755 \
  'build the astroport-run crate in runner/'
add_file myextension.toml myextension.toml 0644 'restore the repository files'
[[ -d "$ROOT/assets" ]] || fail 'missing assets/'
for file in "$ROOT"/assets/**/*; do
  [[ -d "$file" ]] && continue
  relpath=${file#"$ROOT/"}
  add_file "$relpath" "$relpath" 0644 'restore the repository files'
done
for file in patches/settings.json patches/versions.json; do
  [[ -f "$ROOT/$file" ]] || fail "missing $file"
done
for file in "$ROOT"/patches/*.json; do
  relpath=${file#"$ROOT/"}
  add_file "$relpath" "$relpath" 0644 'restore the repository files'
done

add_file patcher/target/release/libastro_patcher.so lib/libastro_patcher.so 0644 \
  'cargo build --release --manifest-path patcher/Cargo.toml'
# The install tree astroport-run reads: lib/ holds the renderer, the
# bridge and the three forwarders; anyps5/libs holds AnyPS5's libraries.
add_file $B/kyty/libkyty_renderer.so lib/libkyty_renderer.so 0644 "$engine_hint"
add_file $B/libs/libastroport_bridge.so lib/libastroport_bridge.so 0644 "$engine_hint"
for name in libSceAgc.prx libSceAgcDriver.prx libSceVideoOut.prx astroport-exports.txt; do
  add_file "$B/fwd/$name" "lib/$name" 0644 "$engine_hint"
done
add_file "$anyps5/relinker/relinker" anyps5/relinker 0755 "$engine_hint"
add_file "$system_libs/libAstroportHost.prx" anyps5/libs/libAstroportHost.prx 0644 "$engine_hint"
system_count=0
for file in "$ROOT/$system_libs"/*.prx; do
  name=${file##*/}
  [[ $name == libAstroportHost.prx ]] && continue
  add_file "$system_libs/$name" "anyps5/libs/$name" 0644 "$engine_hint"
  system_count=$((system_count + 1))
done
(( system_count > 0 )) || fail "missing $system_libs/*.prx ($engine_hint)"

for name in u59-preset.json u59-preset.PPSA21567.json; do
  add_file "engines/kyty/tools/$name" "presets/$name" 0644 'restore repository presets'
done
add_file engines/kyty/tools/PipelineLists/PPSA21567.kyplst PipelineLists/PPSA21567.kyplst 0644 \
  'restore the repository shader list'

for file in LICENSE NOTICE.md; do
  add_file "$file" "licenses/$file" 0644 "$licence_hint"
done
for engine in kyty anyps5; do
  add_file "engines/$engine/LICENSE" "licenses/$engine/LICENSE" 0644 "$licence_hint"
  for library in "$ROOT/engines/$engine"/3rdparty/*/; do
    name=$(basename -- "$library")
    [[ $name == patches ]] && continue # build patches
    [[ -n $(find -L "$library" -maxdepth 1 -type f \
      \( -iname 'licen[cs]e*' -o -iname 'copying*' -o -iname 'copyright*' \) -print -quit) ]] \
      || fail "engines/$engine/3rdparty/$name has no licence text"
  done
  for file in "$ROOT/engines/$engine"/LICENSES/**/*; do
    [[ -f "$file" ]] || continue
    relpath=${file#"$ROOT/engines/"}
    add_file "engines/$relpath" "licenses/$relpath" 0644 "$licence_hint"
  done
  for file in "$ROOT/engines/$engine"/3rdparty/*/*; do
    [[ -f "$file" ]] || continue
    name=${file##*/}
    case "${name,,}" in
      licen[cs]e*|copying*|copyright*)
        relpath=${file#"$ROOT/engines/"}
        add_file "engines/$relpath" "licenses/$relpath" 0644 "$licence_hint"
        ;;
    esac
  done
done

# Kyty downloads these when it is configured and links them; some bring a library of their own.
fetched_licences=(
  fidelityfx_sdk-src/LICENSE.txt
  opus-src/COPYING
  xbyak-src/COPYRIGHT
  zarchive_source-src/LICENSE
  zstd-src/LICENSE
  zydis-src/LICENSE zydis-src/dependencies/zycore/LICENSE
)
for file in "${fetched_licences[@]}"; do
  add_file "$fetched/$file" "licenses/kyty/fetched/${file/-src/}" 0644 "$engine_hint"
done
for library in "$ROOT/$fetched"/*-src/; do
  name=$(basename -- "$library")
  [[ " ${fetched_licences[*]}" == *" $name/"* ]] \
    || fail "the build fetches ${name%-src}, but stage.sh names no licence text for it"
done

# The Rust crates linked into our programs (procedural macros only run at build time).
for package in bridge patcher adapter runner; do
  crates=$(cd "$ROOT" && cargo tree --offline --locked -e normal,no-proc-macro --prefix none -f '{p}' \
    --target x86_64-unknown-linux-gnu --manifest-path "$package/Cargo.toml") \
    || fail "could not list the crates of $package"
  while read -r name version source; do
    [[ $source == \(/* ]] && continue
    crate="$name-${version#v}"
    texts=("${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$crate"/{LICENSE,LICENCE,COPYING,COPYRIGHT,UNLICENSE}*)
    (( ${#texts[@]} )) || fail "no licence text for the crate $crate"
    for file in "${texts[@]}"; do
      crate_texts+=("$file")
      crate_destinations+=("licenses/rust/$crate/${file##*/}")
    done
  done <<<"$crates"
done

for i in "${!sources[@]}"; do
  install -D -m "${modes[i]}" -- "$ROOT/${sources[i]}" "$stage/${destinations[i]}" 2>/dev/null \
    || fail "could not stage ${sources[i]} in $stage"
done
for i in "${!crate_texts[@]}"; do
  install -D -m 0644 -- "${crate_texts[i]}" "$stage/${crate_destinations[i]}" 2>/dev/null \
    || fail "could not stage ${crate_texts[i]} in $stage"
done
for file in "$stage"/bin/* "$stage"/lib/{libastro_patcher,libkyty_renderer,libastroport_bridge}.so; do
  strip --strip-unneeded -- "$file" 2>/dev/null || fail "could not strip $file"
done

printf 'staged %s: %s system libraries\n' "$stage" "$system_count"
