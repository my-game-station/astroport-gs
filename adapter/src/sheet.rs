use astroport_run::{dlss_files, progress::STEPS};
use serde_json::{json, Value};
use std::path::Path;

// job.plan params {job, game, params, cleanup, resume} and result JobPlan {label, steps, argv, env, cwd, writable, admission (four bools), notify, changes_software, resumable, cleanup}.
// job is the id of the button with job: true that was pressed ("build"); game is the adapter game id.
// hello lists "jobs"; without it the host drops the job button.
// progress "step" is a 0-based index into steps (0..=4), past the end clamped to the last; astroport-run sends 0-based.
// a worker exit without a final outcome or error line fails as internal "The job stopped before it finished."
// argv[0] <build_dir>/AstroBot runs only when MyGS certified it after the job that built that folder.
fn plan(label: &str, steps: Value, argv: Value, cwd: &Path, writable: Value) -> Value {
    json!({
        "label": label,
        "steps": steps,
        "argv": argv,
        "env": {},
        "cwd": cwd,
        "writable": writable,
        "admission": {
            "blocks_launch": true,
            "pauses_while_playing": false,
            "runs_while_playing": false,
            "counts_against_downloads": false
        },
        "notify": {"completed": true, "failed": true},
        "changes_software": true,
        "resumable": false,
        "cleanup": false
    })
}

/// Build or rebuild into `out`, the folder MyGS made for this build in its game location.
pub fn job_plan(
    install: &Path,
    data: &Path,
    dump: &Path,
    out: &Path,
    cpu_vendor: &str,
    rebuild: bool,
) -> Value {
    let mut argv = vec![
        json!(install.join("bin/astroport-run")),
        json!("build"),
        json!("--dump"),
        json!(dump),
        json!("--install"),
        json!(install),
        json!("--data"),
        json!(data),
        json!("--out"),
        json!(out),
    ];
    if !cpu_vendor.is_empty() {
        argv.extend([json!("--cpu-vendor"), json!(cpu_vendor)]);
    }
    let label = if rebuild {
        "Rebuild game files"
    } else {
        "Build game files"
    };
    plan(
        label,
        json!(STEPS),
        argv.into(),
        data,
        json!([out, data.join("saves"), data.join("cache")]),
    )
}

/// Clean: MyGS removes its build folders; the runner removes what protocol 2 built in the data
/// folder (`generated`), which MyGS kept until the adopted build had worked, and the compiled shaders.
pub fn clean_plan(install: &Path, data: &Path) -> Value {
    plan(
        "Clean game files",
        json!(["Remove the game files"]),
        json!([install.join("bin/astroport-run"), "clean", "--data", data]),
        data,
        json!([data.join("generated"), data.join("cache")]),
    )
}

/// The id of the page button and of its job.
pub const DLSS_JOB: &str = "dlss.download";

/// Download NVIDIA's DLSS files into the data folder. Launches go on meanwhile and it goes on during
/// play: the files appear in one rename, and a running game has already chosen. `changes_software`
/// is false because MyGS neither installs nor certifies nor starts them; true would make the job wait
/// for the game to end.
pub fn dlss_plan(install: &Path, data: &Path) -> Value {
    let mut plan = plan(
        "Download NVIDIA DLSS files",
        json!(["Downloading"]),
        json!([install.join("bin/astroport-run"), "dlss", "--data", data]),
        data,
        json!([data.join(dlss_files::FOLDER)]),
    );
    plan["admission"] = json!({
        "blocks_launch": false,
        "pauses_while_playing": false,
        "runs_while_playing": true,
        "counts_against_downloads": true
    });
    plan["changes_software"] = json!(false);
    plan
}

// controller.haptics appears once, in the game overlay with no tab.
// standard is a map key -> Support {level, live, applier, values, min, max, requires, method}; level honoured|override|fixed|unsupported, live a restart word, applier source|mygs.
// upscaling is perf.upscaling, perf.upscaler and perf.render_scale; declared only on NVIDIA RTX with NVIDIA's files downloaded (DLSS), omitted elsewhere. No key says "needs a download": requires knows only play and capture, and unsupported hides the row too.
// render_sizes lists the fixed render patches; MyGS snaps p% of Resolution to the nearest height (ties to the larger), as launch does.
// perf.low_latency reaches launch.plan standard (honoured, applier source); its registry default is "off".
// perf.low_latency accepts a source default; AstroPort runs it on, as play.sh does.
// perf.frame_generation is off|2x|3x|4x with an optional method; a source
// row replaces MyGS's own lsfg row for the key (one row per key), so declaring Kyty's FSR 3 frame generation means MyGS
// no longer injects lsfg for this game. Local play only, as verified; no `default` (not allowed for this key), so "off".
pub fn standard_support(dlss: bool) -> Value {
    let mut standard = json!({
        "display.resolution": {"level": "honoured", "live": "live", "applier": "source"},
        "display.fps": {"level": "honoured", "live": "next_launch", "applier": "source", "values": [30, 60]},
        "perf.low_latency": {"level": "honoured", "live": "next_launch", "applier": "source", "values": ["off", "on"], "default": "on"},
        "perf.frame_generation": {"level": "honoured", "live": "next_launch", "applier": "source", "values": ["off", "2x"], "method": "fsr", "requires": {"play": "local"}}
    });
    if dlss {
        standard["perf.upscaling"] = json!({"level": "honoured", "default": false});
        standard["perf.upscaler"] =
            json!({"level": "honoured", "values": ["dlss"], "method": "dlss"});
        standard["perf.render_scale"] = json!({"level": "honoured", "choices": [
            {"value": 50, "label": "Performance"},
            {"value": 63, "label": "Balanced"},
            {"value": 87, "label": "Quality"}
        ], "default": 63, "render_sizes": ["1920x1080", "2432x1368", "3328x1872", "3840x2160"]});
    }
    standard
}
