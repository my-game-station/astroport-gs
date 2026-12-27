#!/bin/bash
# Astro Bot, native Linux PC port: AnyPS5 runs the relinked game, Kyty's renderer draws it, our
# bridge (libastroport_bridge.so) joins the two. Developer launch script: it takes the product's
# variables and patches from patches/settings.json, with the adapter's defaults (adapter/src/launch.rs).
#   RUN_DIR=<path>        the run folder (required; built by astroport-run from your own dump)
#   INSTALL=<path>        the install tree (default $BUILD_DIR/install of scripts/build-engines.sh)
#   FPS_LIMIT=30|60|...   game frame cap (default 30, for frame generation 30 -> 60)
#   LEVEL=<name>          start in a level (e.g. underwater_aerial_garden), for tests
#   VERSION=1019          game version (patches/PPSA21567-<VERSION>.json)
#   CHEATS=0              without the game patches (patcher)
#   EXE=AstroBotTrace     the build that counts system-library calls (APS5_TRACE_CALLS, APS5_TRACE_CALLS_FILE)
#   HAPTICS=2.5           controller haptic strength (1.0 = as the game sends it, max 4)
#   WIDTH, HEIGHT         output size (default 3840x2160)
#   RENDER=1080p|1368p|1872p|2160p   render size (default: nearest to HEIGHT; to 63 % of it with DLSS_DIR)
#   DETAIL=high|medium|low           model detail (default medium)
#   TEXTURES=sharp|balanced|soft     texture sharpness (default soft)
#   ULTRAWIDE=1           21:9 render aspect (patch "Ultrawide") at 3440x1440
#   RAY_TRACING=1         the game's original lighting; the product's default from 16 GB of video memory
#   TITLE_PRESET=0        without int22's Astro Bot preset; PRESET=0 without any speed preset
#   DLSS_DIR=<folder>     DLSS upscaling with NVIDIA's runtime from this folder: astroport-run dlss --data <data>
#                         downloads it to <data>/dlss/<version>
#   STATIC_TLS=0          without the glibc static TLS tunable (starts only with CHEATS=0)
#   LOG=<file>|-          log file (default <run folder>/last.log); "-" leaves the output alone
# Also FULLSCREEN, LOW_LATENCY, RUMBLE and DUALSENSE_RUMBLE. Any engine or bridge variable that is
# already set wins (scripts/smoke.sh sets ASTROPORT_FULLSCREEN=0; KYTY_PIPELINE_LIST=0 is no shader list).
N="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.." && pwd)"   # repository root
VERSION=${VERSION:-1019}
R="$(realpath "${RUN_DIR:?RUN_DIR must name the run folder (run-<version>)}")"
I="$(cd "$N" && realpath -e "${INSTALL:-${BUILD_DIR:-build}/install}")" || exit 1
if [ -n "${DLSS_DIR:-}" ]; then
  ASTROPORT_DLSS_DIR="$(realpath -e "$DLSS_DIR")" || exit 1
  export ASTROPORT_DLSS_DIR
fi
cd "$R" || exit 1

unset LD_AUDIT
variables=$(python3 -I - "$I" "$R" <<'PY'
import json, os, shlex, sys
install, run = sys.argv[1:]
env = os.environ.get
def expand(text): return text.replace("{run}", run).replace("{install}", install)
product = json.load(open(install + "/patches/settings.json"))
settings, patches = product["settings"], product["patches"]

fps = env("ASTROPORT_FPS_LIMIT") or env("FPS_LIMIT") or "30"
dlss = bool(env("DLSS_DIR"))
height = int(env("ASTROPORT_HEIGHT") or env("HEIGHT") or 2160) * (63 if dlss else 100) // 100
sizes = sorted((int(value[:-1]) for value in settings["graphics.render"]["values"]), reverse=True)
def switch(on): return "true" if on else "false"
chosen = {
    "display.fps": "30" if fps == "30" else "60",
    "graphics.render": env("RENDER") or "%dp" % min(sizes, key=lambda size: abs(size - height)),
    "graphics.lighting": "original" if env("RAY_TRACING") == "1" else "fast",
    "graphics.detail": env("DETAIL") or "medium",
    "graphics.textures": env("TEXTURES") or "soft",
    "graphics.ultrawide": switch(env("ULTRAWIDE") == "1"),
    "graphics.dlss": switch(dlss),
    "game.skip_intro": "true",
    "controller.rumble": "true",
    "perf.low_latency": "on",
    "perf.frame_generation": "off",
    "fullscreen": "true",
}

# The adapter's order: later ones win.
values = {"ASTROPORT_WIDTH": "3840", "ASTROPORT_HEIGHT": "2160", "APS5_PAD_VIBRATION_GAIN": "2.5", "ANYPS5_LANGUAGE": "1"}
values.update((key, expand(value)) for key, value in product["fixed_env"].items())
presets = product["presets"][:1 if env("TITLE_PRESET") == "0" else None]
for path in [] if env("PRESET") == "0" else presets:
    preset = json.load(open(expand(path)))
    values.update((key, value) for key, value in preset.items() if key[0] != "_" and isinstance(value, str))
values.pop("KYTY_PIPELINE_LIST_PREPARE", None)
on = {entry["id"] for entry in product["advanced"] if entry["default"]}
for key, setting in settings.items():
    choice = setting["values"][chosen[key]]
    on.update(choice.get("on", []))
    values.update(choice.get("env", {}))
if fps not in ("30", "60"):  # a cap the product does not offer; without a patch of its own the game has no cap
    on = {patch for patch in on if not patch.startswith("cap.")} | ({"cap." + fps} & patches.keys())
values["ASTROPORT_FPS_LIMIT"] = fps
for short, name in {"WIDTH": "ASTROPORT_WIDTH", "HEIGHT": "ASTROPORT_HEIGHT", "FULLSCREEN": "ASTROPORT_FULLSCREEN",
                    "LOW_LATENCY": "ASTROPORT_LOW_LATENCY", "RUMBLE": "ASTROPORT_RUMBLE_SCALE",
                    "DUALSENSE_RUMBLE": "ASTROPORT_DS_RUMBLE", "HAPTICS": "APS5_PAD_VIBRATION_GAIN",
                    "EXE": "ASTRO_PATCH_PROCESS"}.items():
    if env(short): values[name] = env(short)
values = {name: value for name, value in values.items() if name not in os.environ}

# These add to what is set. A patch asked for by name is not skipped.
asked = [part.strip().lower() for part in (env("ASTRO_PATCH_ENABLE") or "").split(",") if part.strip()]
off = [name for patch, name in patches.items() if patch not in on and not any(part in name or name in part for part in asked)]
def joined(name, parts, separator=","): return separator.join(filter(None, [env(name), *parts]))
values["ASTRO_PATCH_ENABLE"] = joined("ASTRO_PATCH_ENABLE", sorted(patches[patch] for patch in on))
values["ASTRO_PATCH_SKIP"] = joined("ASTRO_PATCH_SKIP", sorted(off))
tunables = [] if env("STATIC_TLS") == "0" else [product["fixed_env"]["GLIBC_TUNABLES"]]
values["GLIBC_TUNABLES"] = joined("GLIBC_TUNABLES", tunables, ":")
for name, value in values.items(): print("export %s=%s" % (name, shlex.quote(value)))
PY
) || { echo "play: cannot make the environment from $I" >&2; exit 1; }
eval "$variables"

# Without a patch file the game runs unpatched.
export ASTRO_PATCHES="${ASTRO_PATCHES:-$I/patches/PPSA21567-$VERSION.json}"
[ "${CHEATS:-1}" = 1 ] && [ -f "$ASTRO_PATCHES" ] || unset LD_AUDIT ASTRO_PATCHES

# Start in a level (tests): a private args file, the dump's own stays untouched.
# A dump without args.txt gets one only for LEVEL=.
if [ -f "$R/app0/args.txt" ] || [ -f "$R/app0/args.txt.dump" ]; then
  [ -f "$R/app0/args.txt.dump" ] || cp "$R/app0/args.txt" "$R/app0/args.txt.dump"
  if [ -n "$LEVEL" ]; then
    printf '%s -lvl %s\n' "$(tr -d '\r\n' < "$R/app0/args.txt.dump")" "$LEVEL" > "$R/app0/args.txt"
  else
    cp "$R/app0/args.txt.dump" "$R/app0/args.txt"
  fi
elif [ -n "$LEVEL" ]; then
  echo "play: LEVEL needs $R/app0/args.txt, which this dump does not have" >&2; exit 1
fi

[ "${LOG:=$R/last.log}" = - ] || exec > "$LOG" 2>&1
exec ./${EXE:-AstroBot} "$@"
