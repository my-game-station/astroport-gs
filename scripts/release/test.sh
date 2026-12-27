#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/../.." && pwd)"
passed=0
failed=0

ok() {
  printf 'ok %s\n' "$1"
  passed=$((passed + 1))
}

bad() {
  printf 'FAIL: %s: %s\n' "$1" "$2" >&2
  failed=$((failed + 1))
}

expect_fail() {
  local case_name=$1 message=$2
  shift 2
  if "$@" >"$T/stdout" 2>"$T/stderr"; then
    bad "$case_name" 'command succeeded'
    return 1
  fi
  if ! grep -qF -- "$message" "$T/stderr"; then
    bad "$case_name" "expected stderr to contain '$message'; got $(head -n 1 "$T/stderr")"
    return 1
  fi
}

stage_tests() {
  local root="$T/root" plain="$T/plain"
  local stage="$root/scripts/release/stage.sh"
  local renderer="$root/build/kyty/libkyty_renderer.so"
  local bridge="$root/build/libs/libastroport_bridge.so"
  local adapter="$root/adapter/target/release/astroport-adapter"
  local runner="$root/runner/target/release/astroport-run"
  local file layout_error='' licence_error='' plain_error sections
  local -a system_modules
  local -a layout=(
    myextension.toml bin/astroport-adapter bin/astroport-run
    lib/libastro_patcher.so lib/libkyty_renderer.so lib/libastroport_bridge.so lib/astroport-exports.txt
    lib/libSceAgc.prx lib/libSceAgcDriver.prx lib/libSceVideoOut.prx
    anyps5/relinker anyps5/libs/libSystemA.prx anyps5/libs/libSystemB.prx
    anyps5/libs/libAstroportHost.prx
    presets/u59-preset.json presets/u59-preset.PPSA21567.json PipelineLists/PPSA21567.kyplst
    patches/PPSA21567-1019.json patches/settings.json patches/versions.json assets/icon.png
  )
  local -a licences=(
    LICENSE NOTICE.md kyty/LICENSE kyty/LICENSES/Kyty-MIT.txt
    anyps5/LICENSE anyps5/3rdparty/zstd/COPYING
    kyty/fetched/{zydis,zydis/dependencies/zycore}/LICENSE
    kyty/fetched/xbyak/COPYRIGHT rust/crate-a-1.0.0/LICENSE-MIT
  )

  mkdir -p -- "$(dirname "$stage")"
  if [[ -f "$ROOT/scripts/release/stage.sh" ]]; then
    install -m 0755 -- "$ROOT/scripts/release/stage.sh" "$stage"
  fi
  for file in myextension.toml assets/icon.png patches/{PPSA21567-1019,settings,versions}.json \
      build/anyps5/core/libs/libs/{libSystemA,libSystemB,libAstroportHost}.prx \
      build/fwd/{libSceAgcDriver.prx,libSceVideoOut.prx,astroport-exports.txt} \
      engines/kyty/tools/{u59-preset,u59-preset.PPSA21567}.json \
      engines/kyty/tools/PipelineLists/PPSA21567.kyplst \
      engines/kyty/{LICENSE,LICENSES/Kyty-MIT.txt} \
      engines/anyps5/{LICENSE,3rdparty/zstd/COPYING} LICENSE NOTICE.md \
      engines/kyty/3rdparty/{patches/a.patch,fmt/LICENSE} \
      build/kyty/_deps/{zydis-src,zydis-src/dependencies/zycore}/LICENSE \
      build/kyty/_deps/{fidelityfx_sdk-src/LICENSE.txt,opus-src/COPYING,xbyak-src/COPYRIGHT} \
      build/kyty/_deps/{zarchive_source-src,zstd-src}/LICENSE \
      cargo/registry/src/index/crate-a-1.0.0/LICENSE-MIT; do
    mkdir -p -- "$(dirname "$root/$file")"
    printf 'fixture\n' >"$root/$file"
  done
  printf 'linked forwarder fixture\n' >"$root/linked-forwarder"
  ln -s ../../linked-forwarder "$root/build/fwd/libSceAgc.prx"
  mkdir -p -- "$(dirname "$renderer")" "$(dirname "$bridge")" "$(dirname "$adapter")" "$(dirname "$runner")" \
    "$root/patcher/target/release" "$root/build/anyps5/core/relinker"
  printf '#!/usr/bin/env bash\nexit 0\n' >"$root/build/anyps5/core/relinker/relinker"
  chmod 0755 "$root/build/anyps5/core/relinker/relinker"
  # Stands in for `cargo tree`: our own package, then one crate.
  mkdir -p -- "$root/fake-bin"
  printf '#!/usr/bin/env bash\nprintf "ours v0.1.0 (/src/ours)\\ncrate-a v1.0.0\\n"\n' >"$root/fake-bin/cargo"
  chmod 0755 "$root/fake-bin/cargo"
  local -x PATH="$root/fake-bin:$PATH" CARGO_HOME="$root/cargo"

  printf 'void fixture(void) {}\n' >"$T/plain.c"
  printf 'int main(void) { return 0; }\n' >"$T/main.c"
  TMPDIR="$T" timeout --foreground -k 2 30 cc -g -shared -o "$renderer" "$T/plain.c"
  TMPDIR="$T" timeout --foreground -k 2 30 cc -g -shared -o "$bridge" "$T/plain.c"
  TMPDIR="$T" timeout --foreground -k 2 30 cc -g -shared -o "$root/patcher/target/release/libastro_patcher.so" "$T/plain.c"
  TMPDIR="$T" timeout --foreground -k 2 30 cc -g -o "$adapter" "$T/main.c"
  TMPDIR="$T" timeout --foreground -k 2 30 cc -g -o "$runner" "$T/main.c"
  chmod 0755 "$adapter" "$runner"

  # What releases before the download left in a developer's build folder stays out of the package.
  mkdir -p -- "$root/build/release/dlss-sdk/lib/Linux_x86_64/rel"
  printf 'fixture\n' >"$root/build/release/dlss-sdk/lib/Linux_x86_64/rel/libnvidia-ngx-dlss.so.310.9.16"
  printf 'fixture\n' >"$root/build/release/dlss-sdk/LICENSE.txt"
  if ! "$stage" "$plain" >"$T/stdout" 2>"$T/stderr"; then
    plain_error=$(head -n 1 "$T/stderr")
    for file in layout 'no dlss' 'stripped output' 'links copied' modes; do
      bad "stage: $file" "$plain_error"
    done
  else
    for file in "${layout[@]}"; do
      if [[ ! -f "$plain/$file" ]]; then
        layout_error="missing $file"
        break
      fi
    done
    system_modules=("$plain/anyps5/libs/"*.prx)
    if [[ -n $layout_error ]]; then
      bad 'stage: layout' "$layout_error"
    elif (( ${#system_modules[@]} != 3 )) || [[ -e "$plain/shims" ]] ||
        [[ $(tail -n 1 "$T/stdout") != "staged $plain: 2 system libraries" ]]; then
      bad 'stage: layout' 'unexpected system libraries or summary'
    else
      ok 'stage: layout'
    fi

    for file in "${licences[@]}"; do
      if [[ ! -f "$plain/licenses/$file" ]]; then
        licence_error="missing licenses/$file"
        break
      fi
    done
    if [[ -n $licence_error ]]; then
      bad 'stage: no dlss' "$licence_error"
    elif [[ -n $(find "$plain" -iname '*nvidia*' -print -quit) ]]; then
      bad 'stage: no dlss' 'unexpected NVIDIA files'
    else
      ok 'stage: no dlss'
    fi

    if sections=$(readelf -S -- "$plain/lib/libkyty_renderer.so" "$plain/lib/libastroport_bridge.so" "$plain/bin/astroport-adapter" 2>"$T/stderr") &&
        [[ $sections != *'.debug_info'* ]]; then
      ok 'stage: stripped output'
    else
      bad 'stage: stripped output' 'staged ELF files are unreadable or contain .debug_info'
    fi
    if [[ -z $(find "$plain" -type l -print -quit) && -f "$plain/lib/libSceAgc.prx" ]] &&
        cmp -s -- "$root/linked-forwarder" "$plain/lib/libSceAgc.prx"; then
      ok 'stage: links copied'
    else
      bad 'stage: links copied' 'unexpected symlink or forwarder content'
    fi
    if [[ $(stat -c %a -- "$plain/bin/astroport-adapter" "$plain/bin/astroport-run" "$plain/anyps5/relinker") == $'755\n755\n755' &&
        $(stat -c %a -- "$plain/lib/libkyty_renderer.so" "$plain/patches/"*.json) == $'644\n644\n644\n644' ]]; then
      ok 'stage: modes'
    else
      bad 'stage: modes' 'unexpected executable or data file mode'
    fi
  fi

  mv -- "$runner" "$T/runner"
  if expect_fail 'stage: missing runner' 'missing runner/target/release/astroport-run (build the astroport-run crate in runner/)' \
      "$stage" "$T/missing-runner"; then
    ok 'stage: missing runner'
  fi
  mv -- "$T/runner" "$runner"
  mv -- "$adapter" "$T/adapter"
  if expect_fail 'stage: missing adapter' 'missing adapter/target/release/astroport-adapter (build the astroport-adapter crate in adapter/)' \
      "$stage" "$T/missing-adapter"; then
    ok 'stage: missing adapter'
  fi
  mv -- "$T/adapter" "$adapter"

  local library
  for library in 'build/kyty/_deps/xbyak-src/COPYRIGHT|missing build/kyty/_deps/xbyak-src/COPYRIGHT' \
      'engines/kyty/3rdparty/fmt/LICENSE|engines/kyty/3rdparty/fmt has no licence text' \
      'cargo/registry/src/index/crate-a-1.0.0/LICENSE-MIT|no licence text for the crate crate-a-1.0.0'; do
    file=${library%%|*}
    mv -- "$root/$file" "$T/licence"
    if expect_fail "stage: no licence $file" "${library#*|}" "$stage" "$T/no-licence"; then
      ok "stage: no licence $file"
    fi
    mv -- "$T/licence" "$root/$file"
  done
  mkdir -- "$root/build/kyty/_deps/newlib-src"
  if expect_fail 'stage: new library' 'fetches newlib, but stage.sh names no licence text' \
      "$stage" "$T/new-library"; then
    ok 'stage: new library'
  fi
  rmdir -- "$root/build/kyty/_deps/newlib-src"

  mkdir -- "$T/not-empty"
  touch -- "$T/not-empty/marker"
  if expect_fail 'stage: not empty' 'is not empty' \
      "$stage" "$T/not-empty"; then
    ok 'stage: not empty'
  fi
}

make_stage() {
  local stage=$1 file
  for file in myextension.toml bin/{astroport-adapter,astroport-run} \
      lib/{libastro_patcher.so,libkyty_renderer.so,libastroport_bridge.so,astroport-exports.txt} \
      lib/{libSceAgc,libSceAgcDriver,libSceVideoOut}.prx \
      anyps5/{relinker,libs/libAstroportHost.prx,libs/libSystemA.prx} \
      presets/{u59-preset,u59-preset.PPSA21567}.json PipelineLists/PPSA21567.kyplst \
      patches/{PPSA21567-1018,PPSA21567-1019,settings,versions}.json \
      assets/{icon.png,logo.png,badge.svg} licenses/{LICENSE,NOTICE.md} \
      licenses/kyty/fetched/{fidelityfx_sdk/LICENSE.txt,opus/COPYING} \
      licenses/kyty/fetched/{xbyak/COPYRIGHT,zarchive_source/LICENSE} \
      licenses/kyty/fetched/{zstd/LICENSE,zydis/LICENSE,zydis/dependencies/zycore/LICENSE}; do
    mkdir -p -- "$(dirname "$stage/$file")"
    printf 'fixture\n' >"$stage/$file"
  done
  chmod 0755 "$stage"/bin/{astroport-adapter,astroport-run} "$stage/anyps5/relinker"
  cat >"$stage/myextension.toml" <<'EOF'
id = "astroport"
version = "0.1.0-testing.1"
protocol = 3
roles = ["launcher"]
adapter = "bin/astroport-adapter"

[assets]
icon = "assets/icon.png"
logo = "assets/logo.png"
badge = "assets/badge.svg"
EOF
}

package_tests() {
  local package="$ROOT/scripts/release/package.sh" stage="$T/package-stage"
  local out="$T/package-out" other="$T/package-other" extracted="$T/extracted"
  local asset=astroport-0.1.0-testing.1-linux-x86_64.tar.zst
  local manifest="$stage/myextension.toml" checksum members
  local -a pack=(env TMPDIR="$T" SOURCE_DATE_EPOCH=0 "$package" "$stage")
  make_stage "$stage"

  if ! "${pack[@]}" "$out" >"$T/stdout" 2>"$T/stderr"; then
    bad 'package: ok' "$(head -n 1 "$T/stderr")"
  elif [[ $(cat "$T/stdout") != "$out/$asset"$'\n'"$out/$asset.sha256" ]]; then
    bad 'package: ok' 'unexpected output paths'
  elif ! (cd "$out" && sha256sum -c "$asset.sha256") >"$T/stdout" 2>"$T/stderr" ||
      ! read -r checksum _ <"$out/$asset.sha256" || [[ ! $checksum =~ ^[0-9a-f]{64}$ ]]; then
    bad 'package: ok' 'invalid checksum'
  elif ! members=$(tar -I zstd -tf "$out/$asset" 2>"$T/stderr") ||
      ! grep -qxF './myextension.toml' <<<"$members" || grep -Eq '^/|\.\.' <<<"$members"; then
    bad 'package: ok' 'unexpected archive members'
  else
    ok 'package: ok'
  fi

  touch -m -d @1234567890 -- "$stage/lib/libkyty_renderer.so"
  if "${pack[@]}" "$other" >"$T/stdout" 2>"$T/stderr" &&
      [[ ${checksum:-} =~ ^[0-9a-f]{64}$ ]] &&
      [[ $(cut -d ' ' -f 1 "$other/$asset.sha256") == "$checksum" ]]; then
    ok 'package: deterministic'
  else
    bad 'package: deterministic' 'could not reproduce the archive checksum'
  fi

  mkdir -- "$extracted"
  if tar -I zstd -xf "$out/$asset" -C "$extracted" 2>"$T/stderr" &&
      [[ -x "$extracted/bin/astroport-adapter" && -x "$extracted/bin/astroport-run" &&
         -x "$extracted/anyps5/relinker" ]]; then
    ok 'package: modes'
  else
    bad 'package: modes' 'could not extract all three executables'
  fi

  if expect_fail 'package: no overwrite' 'already exists' "${pack[@]}" "$out"; then
    if [[ -n ${checksum:-} && $(cat "$out/$asset.sha256") == "$checksum  $asset" ]] &&
        (cd "$out" && sha256sum -c "$asset.sha256") >"$T/stdout" 2>"$T/stderr"; then
      ok 'package: no overwrite'
    else
      bad 'package: no overwrite' 'original output was changed'
    fi
  fi

  local invalid="$T/package-invalid"
  ln -s /etc/hostname "$stage/lib/x"
  if expect_fail 'package: absolute link' 'absolute link' "${pack[@]}" "$invalid"; then
    ok 'package: absolute link'
  fi
  rm -- "$stage/lib/x"

  touch -- "$T/outside"
  ln -s ../../outside "$stage/lib/x"
  if expect_fail 'package: escaping link' 'escapes the package' "${pack[@]}" "$invalid"; then
    ok 'package: escaping link'
  fi
  rm -- "$stage/lib/x"

  mkfifo -- "$stage/x"
  if expect_fail 'package: fifo' 'special files' "${pack[@]}" "$invalid"; then
    ok 'package: fifo'
  fi
  rm -- "$stage/x"

  mv -- "$stage/anyps5/relinker" "$T/package-relinker"
  if expect_fail 'package: missing relinker' 'missing anyps5/relinker' "${pack[@]}" "$invalid"; then
    ok 'package: missing relinker'
  fi
  mv -- "$T/package-relinker" "$stage/anyps5/relinker"

  mv -- "$stage/PipelineLists/PPSA21567.kyplst" "$T/package-list"
  if expect_fail 'package: no shader list' 'missing PipelineLists/PPSA21567.kyplst' "${pack[@]}" "$invalid"; then
    ok 'package: no shader list'
  fi
  mv -- "$T/package-list" "$stage/PipelineLists/PPSA21567.kyplst"

  mv -- "$stage/anyps5/libs/libAstroportHost.prx" "$T/package-module"
  if expect_fail 'package: no host library' 'missing anyps5/libs/libAstroportHost.prx' "${pack[@]}" "$invalid"; then
    ok 'package: no host library'
  fi
  mv -- "$T/package-module" "$stage/anyps5/libs/libAstroportHost.prx"

  truncate -s 2097153 -- "$stage/assets/icon.png"
  if expect_fail 'package: big asset' 'larger than 2 MiB' "${pack[@]}" "$invalid"; then
    ok 'package: big asset'
  fi
  printf 'fixture\n' >"$stage/assets/icon.png"

  rm -- "$stage/assets/logo.png"
  ln -s icon.png "$stage/assets/logo.png"
  if expect_fail 'package: asset link' 'is not a regular file' "${pack[@]}" "$invalid"; then
    ok 'package: asset link'
  fi
  rm -- "$stage/assets/logo.png"
  printf 'fixture\n' >"$stage/assets/logo.png"

  chmod 0644 "$stage/bin/astroport-adapter"
  if expect_fail 'package: adapter not executable' 'is not an executable file' "${pack[@]}" "$invalid"; then
    ok 'package: adapter not executable'
  fi
  chmod 0755 "$stage/bin/astroport-adapter"

  cp -- "$manifest" "$T/package-manifest"
  sed 's/^id = .*/id = "kytyps5"/' "$T/package-manifest" >"$manifest"
  if expect_fail 'package: wrong id' 'manifest id is "kytyps5", not "astroport"' "${pack[@]}" "$invalid"; then
    ok 'package: wrong id'
  fi
  sed 's/^version = .*/version = "1.0"/' "$T/package-manifest" >"$manifest"
  if expect_fail 'package: bad version' 'version "1.0" is neither X.Y.Z nor X.Y.Z-testing.N' "${pack[@]}" "$invalid"; then
    ok 'package: bad version'
  fi
  sed 's/^protocol = .*/protocol = 1/' "$T/package-manifest" >"$manifest"
  if expect_fail 'package: old protocol' 'manifest protocol is "1", not 3 (this release speaks MyGS protocol 3)' \
      "${pack[@]}" "$invalid"; then
    ok 'package: old protocol'
  fi
}

preflight_tests() {
  local repo="$T/repo" file scenario case_name check expected head
  local -a git_fixture=(git -c core.hooksPath=/dev/null -c user.name=t -c user.email=t@example.invalid)

  mkdir -p -- "$repo"/{scripts,adapter,runner}
  if [[ -f "$ROOT/scripts/build-release.sh" ]]; then
    install -m 0755 -- "$ROOT/scripts/build-release.sh" "$repo/scripts/build-release.sh"
  fi
  printf 'version = "0.1.0-testing.1"\n' >"$repo/myextension.toml"
  for file in {adapter,runner}/{Cargo.toml,Cargo.lock}; do
    printf 'fixture\n' >"$repo/$file"
  done
  git init -q -- "$repo"
  git -C "$repo" add .
  "${git_fixture[@]}" -C "$repo" commit --quiet --no-gpg-sign -m 'Release fixture'
  git -C "$repo" tag --no-sign v0.1.0-testing.1
  head=$(git -C "$repo" rev-parse HEAD)

  for scenario in testing stable untagged dirty 'no runner crate' 'no adapter lock' 'bad version' 'no manifest'; do
    cp -a -- "$repo" "$T/$scenario"
    local copy="$T/$scenario"
    case_name="preflight: $scenario"
    check="$copy/scripts/build-release.sh"
    case $scenario in
      testing)
        expected="release v0.1.0-testing.1: channel testing, asset astroport-0.1.0-testing.1-linux-x86_64.tar.zst, commit $head"
        ;;
      stable)
        printf 'version = "0.2.0"\n' >"$copy/myextension.toml"
        "${git_fixture[@]}" -C "$copy" commit --quiet --no-gpg-sign -am 'Stable version'
        git -C "$copy" tag --no-sign v0.2.0
        expected="release v0.2.0: channel stable, asset astroport-0.2.0-linux-x86_64.tar.zst, commit $(git -C "$copy" rev-parse HEAD)"
        ;;
      untagged)
        git -C "$copy" tag -d v0.1.0-testing.1 >/dev/null
        expected='HEAD is not tagged v0.1.0-testing.1'
        ;;
      dirty)
        touch -- "$copy/x"
        expected='uncommitted changes'
        ;;
      'no runner crate')
        git -C "$copy" rm -qr -- runner
        "${git_fixture[@]}" -C "$copy" commit --quiet --no-gpg-sign -m 'Remove runner'
        expected='runner/Cargo.toml not found: the release needs the astroport-run crate'
        ;;
      'no adapter lock')
        git -C "$copy" rm -q -- adapter/Cargo.lock
        "${git_fixture[@]}" -C "$copy" commit --quiet --no-gpg-sign -m 'Remove adapter lock'
        expected='adapter/Cargo.lock not found'
        ;;
      'bad version')
        printf 'version = "1.0"\n' >"$copy/myextension.toml"
        expected='is neither X.Y.Z nor X.Y.Z-testing.N'
        ;;
      'no manifest')
        git -C "$copy" rm -q -- myextension.toml
        "${git_fixture[@]}" -C "$copy" commit --quiet --no-gpg-sign -m 'Remove manifest'
        expected='myextension.toml not found'
        ;;
    esac

    case $scenario in
      testing|stable)
        if ! "$check" --check >"$T/stdout" 2>"$T/stderr"; then
          bad "$case_name" "$(head -n 1 "$T/stderr")"
        elif [[ $(head -n 1 "$T/stdout") != "$expected" ]]; then
          bad "$case_name" 'unexpected release summary'
        else
          ok "$case_name"
        fi
        ;;
      *)
        if expect_fail "$case_name" "$expected" "$check" --check; then
          ok "$case_name"
        fi
        ;;
    esac
  done
}

# The renderer's LTO and PGO switches, up to the configure: a stub cmake records its arguments and fails.
engines_tests() {
  local args="$T/cmake-args" case_name want
  mkdir -- "$T/stub"
  printf '#!/bin/sh\nprintf "%%s\\n" "$@" >"%s"\nexit 1\n' "$args" >"$T/stub/cmake"
  printf '#!/bin/sh\n' >"$T/stub/ld.lld"
  chmod 0755 "$T/stub"/*
  printf 'fixture\n' >"$T/x.profdata"

  engines() {
    rm -f -- "$args"
    ! env -u LTO -u PGO -u JOBS "PATH=$T/stub:$PATH" "BUILD_DIR=$T/engines" "$@" \
      "$ROOT/scripts/build-engines.sh" >"$T/stdout" 2>&1
  }
  configured() {
    case_name="engines: $1" want=$2
    shift 2
    if engines "$@" && [[ $(grep -E '^-DKYTY_(EMULATOR_IPO|THINLTO|PGO)' "$args" | tr '\n' ' ') == "$want " ]]; then
      ok "$case_name"
    else
      bad "$case_name" "expected $want; got $(tr '\n' ' ' <"$args")"
    fi
  }
  configured default '-DKYTY_EMULATOR_IPO=OFF -DKYTY_THINLTO_JOBS= -DKYTY_PGO_GENERATE=OFF -DKYTY_PGO_USE:FILEPATH='
  if grep -qxF -e '-DKYTY_CP_DIAGNOSTICS=OFF' "$args" && grep -qxF -e '-DKYTY_MARCH=x86-64-v3' "$args"; then
    ok 'engines: release flags'
  else
    bad 'engines: release flags' "$(tr '\n' ' ' <"$args")"
  fi
  configured lto '-DKYTY_EMULATOR_IPO=ON -DKYTY_THINLTO_JOBS=2 -DKYTY_PGO_GENERATE=OFF -DKYTY_PGO_USE:FILEPATH=' \
    LTO=1 JOBS=2
  configured 'pgo gen' '-DKYTY_EMULATOR_IPO=OFF -DKYTY_THINLTO_JOBS= -DKYTY_PGO_GENERATE=ON -DKYTY_PGO_USE:FILEPATH=' \
    PGO=gen
  configured 'pgo use' "-DKYTY_EMULATOR_IPO=ON -DKYTY_THINLTO_JOBS= -DKYTY_PGO_GENERATE=OFF -DKYTY_PGO_USE:FILEPATH=$T/x.profdata" \
    LTO=1 "PGO=$T/x.profdata"

  if engines "PGO=$T/none.profdata" && [[ ! -e $args ]] &&
      grep -qF "FAIL: PGO=$T/none.profdata: no such profile file" "$T/stdout"; then
    ok 'engines: missing profile'
  else
    bad 'engines: missing profile' "$(head -n 1 "$T/stdout")"
  fi
}

case ${1:-} in
  ''|stage|package|preflight|engines) ;;
  *) printf 'FAIL: unknown release test group %s\n' "$1" >&2; exit 1 ;;
esac

mkdir -p -- "$ROOT/build"
T=$(mktemp -d "$ROOT/build/release-test.XXXXXXXX")
trap 'rm -rf -- "$T"' EXIT
case ${1:-} in
  stage) stage_tests ;;
  package) package_tests ;;
  preflight) preflight_tests ;;
  engines) engines_tests ;;
  '') stage_tests; package_tests; preflight_tests; engines_tests ;;
esac

if (( failed > 0 )); then
  exit 1
fi
printf 'release tests OK: %s\n' "$passed"
