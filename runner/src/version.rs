use crate::JobError;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::Path;

#[derive(Debug)]
pub struct Detected {
    pub version: String,
    pub content_version: String,
    pub eboot_sha256: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Param {
    title_id: String,
    content_version: String,
}

/// patches/versions.json: the game versions AstroPort runs. The adapter uses it through this crate.
#[derive(Deserialize)]
pub struct Versions {
    pub title_id: String,
    pub versions: Vec<VersionEntry>,
}

#[derive(Deserialize, Clone)]
pub struct VersionEntry {
    pub version: String,
    pub content_version: String,
    pub eboot_sha256: Option<String>,
    pub patches: String,
}

pub fn load_versions(path: &Path) -> Result<Versions, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Cannot parse {}: {error}", path.display()))
}

impl Versions {
    /// The entry of this game version and eboot.bin, else why AstroPort does not run them.
    pub fn find(&self, content_version: &str, eboot_sha256: &str) -> Result<&VersionEntry, String> {
        let mut known = false;
        for entry in &self.versions {
            if entry.content_version == content_version {
                known = true;
                let expected = entry.eboot_sha256.as_deref();
                if expected.is_none_or(|expected| expected == eboot_sha256) {
                    return Ok(entry);
                }
            }
        }
        let labels: Vec<_> = self.versions.iter().map(|e| e.version.as_str()).collect();
        Err(format!(
            "{} {} is not supported. AstroPort runs {}.",
            if known {
                "This copy of version"
            } else {
                "Version"
            },
            display_version(content_version),
            labels.join(" and ")
        ))
    }
}

/// `01.019.000` as `1.019`; anything else unchanged.
pub fn display_version(content_version: &str) -> String {
    match content_version.as_bytes() {
        [a, b, b'.', c, d, e, b'.', f, g, h]
            if [a, b, c, d, e, f, g, h].into_iter().all(u8::is_ascii_digit) =>
        {
            let display = &content_version[..6];
            display.strip_prefix('0').unwrap_or(display).to_owned()
        }
        _ => content_version.to_owned(),
    }
}

pub fn detect(dump: &Path, versions_json: &Path) -> Result<Detected, JobError> {
    let eboot_path = dump.join("eboot.bin");
    let param_path = dump.join("sce_sys/param.json");
    if !eboot_path.is_file() || !param_path.is_file() {
        return Err(JobError {
            category: "integrity",
            message: format!(
                "No Astro Bot game files in {}: eboot.bin and sce_sys/param.json are needed.",
                dump.display()
            ),
        });
    }

    let param: Param =
        serde_json::from_slice(&fs::read(&param_path)?).map_err(|error| JobError {
            category: "integrity",
            message: format!("Invalid {}: {error}", param_path.display()),
        })?;
    let versions = load_versions(versions_json).map_err(|message| JobError {
        category: "internal",
        message,
    })?;
    if param.title_id != versions.title_id {
        return Err(JobError {
            category: "integrity",
            message: format!(
                "{} holds {}, not Astro Bot (PPSA21567).",
                dump.display(),
                param.title_id
            ),
        });
    }

    let eboot_sha256 = sha256_file(&eboot_path)?;
    let entry = versions
        .find(&param.content_version, &eboot_sha256)
        .map_err(|message| JobError {
            category: "unsupported",
            message,
        })?;
    Ok(Detected {
        version: entry.version.clone(),
        content_version: param.content_version,
        eboot_sha256,
    })
}

pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = BufReader::with_capacity(1024 * 1024, File::open(path)?);
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}
