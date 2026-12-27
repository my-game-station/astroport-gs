use astroport_run::build::{build, clean, BuildArgs};
use astroport_run::dlss::{download, Source};
use astroport_run::layout::default_font_roots;
use astroport_run::{progress::Progress, JobError};
use std::collections::HashMap;
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: astroport-run build --dump <DIR> --data <DIR> --out <DIR> [--cpu-vendor <VENDOR>] [--install <DIR>] | clean --data <DIR> | dlss --data <DIR>";

/// The command and its flags; `None` for an unknown, repeated, empty or missing one.
fn parse_args(mut args: impl Iterator<Item = String>) -> Option<(String, HashMap<String, String>)> {
    let command = args.next()?;
    let (required, optional): (&[&str], &[&str]) = match command.as_str() {
        "build" => (
            &["--dump", "--data", "--out"],
            &["--cpu-vendor", "--install"],
        ),
        "clean" | "dlss" => (&["--data"], &[]),
        _ => return None,
    };
    let mut flags = HashMap::new();
    while let Some(flag) = args.next() {
        let value = args.next()?;
        if !required.iter().chain(optional).any(|known| *known == flag)
            || value.is_empty()
            || value.starts_with("--")
            || flags.insert(flag, value).is_some()
        {
            return None;
        }
    }
    required
        .iter()
        .all(|flag| flags.contains_key(*flag))
        .then_some((command, flags))
}

fn default_install() -> Result<PathBuf, JobError> {
    let executable = env::current_exe()?;
    executable
        .parent()
        .and_then(|dir| dir.parent())
        .map(PathBuf::from)
        .ok_or_else(|| JobError {
            category: "internal",
            message: "Cannot determine the install folder".into(),
        })
}

fn run(
    command: &str,
    mut flags: HashMap<String, String>,
    progress: &mut Progress,
) -> Result<(), JobError> {
    let mut take = |flag: &str| flags.remove(flag);
    let data = PathBuf::from(take("--data").unwrap_or_default());
    match command {
        "clean" => Ok(clean(&data)?),
        "dlss" => download(&data, &Source::nvidia(), progress),
        _ => {
            let args = BuildArgs {
                dump: take("--dump").unwrap_or_default().into(),
                data,
                install: take("--install").map_or_else(default_install, |dir| Ok(dir.into()))?,
                out: take("--out").unwrap_or_default().into(),
                cpu_vendor: take("--cpu-vendor").unwrap_or_default(),
            };
            build(&args, &default_font_roots(), progress).map(drop)
        }
    }
}

fn main() -> ExitCode {
    let mut progress = Progress::from_env();
    let Some((command, flags)) = parse_args(env::args().skip(1)) else {
        progress.error(&JobError {
            category: "internal",
            message: USAGE.into(),
        });
        return ExitCode::from(2);
    };
    match run(&command, flags, &mut progress) {
        Ok(()) => {
            progress.completed();
            ExitCode::SUCCESS
        }
        Err(error) => {
            progress.error(&error);
            ExitCode::FAILURE
        }
    }
}
