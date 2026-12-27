use crate::layout::{
    cache_files, ensure_dir, find_fonts, install_libs, link_app0, link_fonts, link_pipeline_cache,
    link_saves, pipeline_cache, place_outputs, FORWARDERS,
};
use crate::progress::{Progress, STEPS};
use crate::unwrap::unwrap_file;
use crate::version::detect;
use crate::JobError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct BuildArgs {
    pub dump: PathBuf,
    /// The extension's data folder: saves and compiled shaders stay there.
    pub data: PathBuf,
    pub install: PathBuf,
    /// The build folder MyGS made in its game location; the build writes only here.
    pub out: PathBuf,
    /// From MyGS's device facts, for example `AuthenticAMD`; empty when unknown.
    pub cpu_vendor: String,
}

#[derive(Serialize, Deserialize)]
pub struct Record {
    pub format: u32,
    pub version: String,
    pub content_version: String,
    pub eboot_sha256: String,
    pub release: String,
    pub to_intel: bool,
    pub dump: String,
}

pub(crate) fn is_prx(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "prx")
}

/// Written by the engine build: one line per export, "index NID library function".
const EXPORTS: &str = "lib/astroport-exports.txt";

/// NIDs the game imports from the three graphics libraries that no forwarder exports
///. `registry` is a file the relinker wrote; a `#` suffix of a NID is not part of it.
/// Which of the three libraries exports a NID does not matter: the loader resolves symbols by
/// name alone, and Kyty files some NIDs under another library than the game imports them from.
pub fn missing_imports(registry: &str, exports: &str) -> Result<Vec<String>, serde_json::Error> {
    #[derive(Deserialize)]
    struct Import {
        nid: String,
        library: String,
    }
    let forwarded = |library: &str| {
        FORWARDERS
            .iter()
            .any(|name| name.strip_suffix(".prx") == Some(library))
    };
    let exported: HashSet<&str> = exports
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(' ').skip(1);
            let nid = fields.next()?;
            forwarded(fields.next()?).then_some(nid)
        })
        .collect();
    let mut missing = BTreeSet::new();
    for import in serde_json::from_str::<Vec<Import>>(registry)? {
        let nid = import.nid.split('#').next().unwrap_or_default();
        if let Some(library) = import
            .library
            .strip_suffix(".prx")
            .filter(|library| forwarded(library))
        {
            if !exported.contains(nid) {
                missing.insert(format!("{nid} ({library})"));
            }
        }
    }
    Ok(missing.into_iter().collect())
}

/// Every `AstroBot*.registry.json` of the run folder against the installed export list.
fn check_imports(install: &Path, run: &Path) -> Result<(), JobError> {
    let exports = fs::read_to_string(install.join(EXPORTS))?;
    let mut missing = BTreeSet::new();
    for entry in fs::read_dir(run)? {
        let path = entry?.path();
        if path.to_string_lossy().ends_with(".registry.json") {
            let found =
                missing_imports(&fs::read_to_string(&path)?, &exports).map_err(|error| {
                    JobError {
                        category: "internal",
                        message: format!("{}: {error}", path.display()),
                    }
                })?;
            missing.extend(found);
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    Err(JobError {
        category: "unsupported",
        message: format!(
            "This game version uses graphics functions the renderer does not have: {}.",
            missing.into_iter().collect::<Vec<_>>().join(", ")
        ),
    })
}

/// Every library the relinked game and its modules link must be in the run folder's `libs`, or the
/// loader stops the game before its first line. The relinker lists them in this file.
fn check_libraries(run: &Path) -> Result<(), JobError> {
    let path = run.join("AstroBot.needed.json");
    let mut missing: Vec<String> =
        serde_json::from_slice(&fs::read(&path)?).map_err(|error| JobError {
            category: "internal",
            message: format!("{}: {error}", path.display()),
        })?;
    missing.retain(|name| !run.join("libs").join(name).is_file());
    if missing.is_empty() {
        return Ok(());
    }
    Err(JobError {
        category: "unsupported",
        message: format!(
            "This game version needs system libraries AstroPort does not have: {}.",
            missing.join(", ")
        ),
    })
}

/// Only an AMD CPU runs the game's code as compiled; an unknown vendor converts, which is safe.
pub fn needs_to_intel(cpu_vendor: &str) -> bool {
    cpu_vendor != "AuthenticAMD"
}

pub fn relink(
    relinker: &Path,
    input_elf: &Path,
    out_dir: &Path,
    to_intel: bool,
    log: &Path,
) -> Result<(), JobError> {
    let output = out_dir.join("AstroBot");
    remove_file_if_present(log)?;
    let log_file = File::create_new(log)?;
    let mut command = Command::new(relinker);
    if to_intel {
        command.arg("--to-intel");
    }
    let result = command
        .arg("--registry")
        .arg(input_elf)
        .arg(&output)
        .stdout(log_file.try_clone()?)
        .stderr(log_file)
        .status();
    if result.is_ok_and(|status| status.success()) && is_regular_file(&output) {
        Ok(())
    } else {
        Err(JobError {
            category: "internal",
            message: format!(
                "Converting the game for Linux failed (see {}).",
                log.display()
            ),
        })
    }
}

pub fn build(
    args: &BuildArgs,
    font_roots: &[PathBuf],
    progress: &mut Progress,
) -> Result<Record, JobError> {
    let detected = detect(&args.dump, &args.install.join("patches/versions.json"))?;
    let fonts = find_fonts(font_roots)?;
    let dump = args.dump.canonicalize()?;
    let run = args.out.clone();
    check_output_dir(&run, &dump)?;
    check_output_dir(&args.data.join("saves"), &dump)?;
    ensure_dir(&run)?;
    let record_path = run.join("build.json");
    remove_file_if_present(&record_path)?;
    let stage = run.join(".stage");
    ignore_missing(fs::remove_dir_all(&stage))?;
    let input = stage.join("in");
    let output = stage.join("out");
    let input_modules = input.join("sce_module");
    fs::create_dir_all(&input_modules)?;
    fs::create_dir(&output)?;
    progress.step(0, 1, 1, "steps", &format!("Version {}", detected.version));

    let dump_modules = args.dump.join("sce_module");
    let modules = module_names(&dump_modules)?;
    let total = modules.len() as u64 + 1;
    let input_elf = input.join("eboot.elf");
    unwrap_file(&args.dump.join("eboot.bin"), &input_elf)?;
    progress.step(1, 1, total, "files", "eboot.bin");
    for (index, name) in modules.iter().enumerate() {
        unwrap_file(&dump_modules.join(name), &input_modules.join(name))?;
        progress.step(1, index as u64 + 2, total, "files", &name.to_string_lossy());
    }

    progress.step(2, 0, 1, "steps", STEPS[2]);
    let to_intel = needs_to_intel(&args.cpu_vendor);
    relink(
        &args.install.join("anyps5/relinker"),
        &input_elf,
        &output,
        to_intel,
        &run.join("relink.log"),
    )?;
    for name in &modules {
        let mut guest = name.clone();
        guest.push(".guest.prx");
        if !is_regular_file(&output.join("app0/sce_module").join(guest)) {
            return Err(JobError {
                category: "internal",
                message: format!(
                    "Converting the game for Linux did not produce a guest module for {}.",
                    name.to_string_lossy()
                ),
            });
        }
    }

    progress.step(3, 0, 1, "steps", STEPS[3]);
    link_app0(&args.dump, &run)?;
    place_outputs(&output, &run)?;
    check_imports(&args.install, &run)?;
    install_libs(&args.install, &run)?;
    check_libraries(&run)?;
    link_fonts(&fonts, &run)?;
    link_saves(&args.data, &run)?;
    link_pipeline_cache(&args.data, &run)?;
    fs::set_permissions(run.join("AstroBot"), fs::Permissions::from_mode(0o755))?;
    fs::remove_dir_all(&stage)?;

    progress.step(4, 0, 1, "steps", STEPS[4]);
    let record = Record {
        format: 1,
        version: detected.version,
        content_version: detected.content_version,
        eboot_sha256: detected.eboot_sha256,
        release: installed_release(&args.install)?,
        to_intel,
        dump: dump.to_string_lossy().into_owned(),
    };
    let temp = run.join(".build.json.astroport-tmp");
    remove_file_if_present(&temp)?;
    let file = File::create_new(&temp)?;
    serde_json::to_writer(file, &record).map_err(io::Error::other)?;
    fs::rename(temp, record_path)?;
    Ok(record)
}

/// Remove what protocol 2 built in the data folder (`generated`) and the compiled shaders; MyGS
/// removes its own build folders. Saves stay.
pub fn clean(data: &Path) -> io::Result<()> {
    let generated = data.join("generated");
    match fs::symlink_metadata(&generated) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(generated)?,
        Ok(_) => fs::remove_file(generated)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    // The folder stays: the player can go back to a build that links to it.
    for file in cache_files(&pipeline_cache(data))? {
        fs::remove_file(file)?;
    }
    Ok(())
}

fn module_names(dir: &Path) -> io::Result<Vec<OsString>> {
    let mut names = Vec::new();
    match fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry?;
                let path = entry.path();
                if is_prx(&path) && path.is_file() {
                    names.push(entry.file_name());
                }
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    names.sort_unstable();
    Ok(names)
}

/// The release in the installed manifest, written to build.json and compared by the adapter.
pub fn installed_release(install: &Path) -> Result<String, JobError> {
    let path = install.join("myextension.toml");
    let manifest = fs::read_to_string(&path)?;
    manifest
        .lines()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == "version")
        .and_then(|(_, value)| value.trim_start().strip_prefix('"'))
        .and_then(|value| value.split_once('"'))
        .map(|(version, _)| version.to_owned())
        .ok_or_else(|| JobError {
            category: "internal",
            message: format!("Missing release version in {}.", path.display()),
        })
}

fn check_output_dir(dir: &Path, dump: &Path) -> Result<(), JobError> {
    let dir = std::path::absolute(dir)?;
    // Check the nearest existing parent before creating any missing directories.
    for parent in dir.ancestors() {
        match parent.canonicalize() {
            Ok(path) if path.starts_with(dump) || (parent == dir && dump.starts_with(&path)) => {
                return Err(JobError {
                    category: "conflict",
                    message: format!(
                        "{} overlaps the game dump at {}.",
                        dir.display(),
                        dump.display()
                    ),
                });
            }
            Ok(_) => break,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

fn is_regular_file(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|metadata| metadata.is_file())
}

fn remove_file_if_present(path: &Path) -> io::Result<()> {
    ignore_missing(fs::remove_file(path))
}

pub(crate) fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}
