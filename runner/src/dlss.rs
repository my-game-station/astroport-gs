//! Downloads NVIDIA's DLSS runtime and its licence into the data folder, on the player's request.
//!
//! The transfer is the system's curl: it brings TLS and the certificates, and a Rust HTTPS client
//! would add a large dependency tree for this one download. It writes to a pipe, so this side counts
//! the bytes, hashes them and sees a full disk.
use crate::build::ignore_missing;
use crate::dlss_files::{PinnedFile, BASE_URL, FILES, FOLDER, VERSION};
use crate::progress::Progress;
use crate::version::sha256_file;
use crate::JobError;
use sha2::{Digest, Sha256};
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

/// What to download; the tests point it at a server of their own.
pub struct Source<'a> {
    pub curl: &'a str,
    pub base_url: &'a str,
    pub version: &'a str,
    pub files: &'a [PinnedFile],
    /// Give up after this long below 1 KiB/s.
    pub stall_seconds: u32,
}

impl Source<'static> {
    pub fn nvidia() -> Self {
        Self {
            curl: "curl",
            base_url: BASE_URL,
            version: VERSION,
            files: &FILES,
            stall_seconds: 30,
        }
    }
}

/// `<data>/dlss/<version>` appears in one rename, once every file in it is verified and on disk.
pub fn download(data: &Path, source: &Source, progress: &mut Progress) -> Result<(), JobError> {
    let root = data.join(FOLDER);
    fs::create_dir_all(&root).map_err(disk)?;
    // The button is on two pages, so two jobs can meet here.
    let lock = File::create(root.join(".lock")).map_err(disk)?;
    lock.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => JobError {
            category: "conflict",
            message: "The DLSS files are already being downloaded.".into(),
        },
        TryLockError::Error(error) => disk(error),
    })?;

    let target = root.join(source.version);
    let total: u64 = source.files.iter().map(|file| file.size).sum();
    if source.files.iter().all(|file| verified(&target, file)) {
        progress.step(0, total, total, "bytes", "Already installed");
        return Ok(());
    }

    // A cancelled download leaves this folder behind; the next one starts over.
    let partial = root.join(".partial");
    ignore_missing(fs::remove_dir_all(&partial)).map_err(disk)?;
    let result = fetch_all(source, &partial, total, progress)
        .and_then(|()| publish(&root, &partial, &target).map_err(disk));
    if result.is_err() {
        let _ = fs::remove_dir_all(&partial);
    }
    result
}

fn verified(dir: &Path, file: &PinnedFile) -> bool {
    let path = dir.join(file.name());
    fs::metadata(&path).is_ok_and(|metadata| metadata.is_file() && metadata.len() == file.size)
        && sha256_file(&path).is_ok_and(|hash| hash == file.sha256)
}

fn fetch_all(
    source: &Source,
    partial: &Path,
    total: u64,
    progress: &mut Progress,
) -> Result<(), JobError> {
    fs::create_dir(partial).map_err(disk)?;
    let mut done = 0u64;
    for file in source.files {
        fetch(source, file, partial, |bytes| {
            progress.step(0, done + bytes, total, "bytes", file.name());
        })?;
        done += file.size;
    }
    Ok(())
}

fn publish(root: &Path, partial: &Path, target: &Path) -> io::Result<()> {
    File::open(partial)?.sync_all()?;
    // Damaged files of this version; a game that still has them open keeps its copy.
    ignore_missing(fs::remove_dir_all(target))?;
    fs::rename(partial, target)?;
    File::open(root)?.sync_all()
}

fn fetch(
    source: &Source,
    file: &PinnedFile,
    dir: &Path,
    report: impl FnMut(u64),
) -> Result<(), JobError> {
    let mut child = Command::new(source.curl)
        // -q first: the user's .curlrc must not change this. Without --location curl follows no
        // redirect, so it talks only to the host in the https address.
        .args(["-q", "--silent", "--show-error", "--fail"])
        .args([
            "--connect-timeout",
            "20",
            "--speed-limit",
            "1024",
            "--speed-time",
        ])
        .arg(source.stall_seconds.to_string())
        .arg("--url")
        .arg(format!("{}/{}", source.base_url, file.path))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => JobError {
                category: "unsupported",
                message: "This download needs curl. Install curl and try again.".into(),
            },
            _ => JobError {
                category: "internal",
                message: format!("Cannot start curl: {error}"),
            },
        })?;
    let mut body = child.stdout.take().expect("piped stdout");
    let stored = store(&mut body, file, &dir.join(file.name()), report);
    if stored.is_err() {
        let _ = child.kill();
    }
    drop(body);
    let status = child.wait()?;
    let hash = stored?;
    if !status.success() {
        return Err(transfer_error(status.code()));
    }
    // A short body has another hash too.
    if hash != file.sha256 {
        return Err(wrong_file());
    }
    Ok(())
}

/// Write the body to `path` and on to the disk; its SHA-256.
fn store(
    body: &mut impl Read,
    file: &PinnedFile,
    path: &Path,
    mut report: impl FnMut(u64),
) -> Result<String, JobError> {
    const REPORT_EVERY: u64 = 1024 * 1024;
    let mut out = File::create_new(path).map_err(disk)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let (mut size, mut reported) = (0u64, 0u64);
    report(0);
    loop {
        let count = match body.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if count == 0 {
            break;
        }
        size += count as u64;
        if size > file.size {
            return Err(wrong_file());
        }
        out.write_all(&buffer[..count]).map_err(disk)?;
        hash.update(&buffer[..count]);
        if size - reported >= REPORT_EVERY || size == file.size {
            reported = size;
            report(size);
        }
    }
    out.sync_all().map_err(disk)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn wrong_file() -> JobError {
    JobError {
        category: "integrity",
        message: "The downloaded file is not the one AstroPort expects. Nothing was installed."
            .into(),
    }
}

/// curl's exit code in the player's words; its own message is in the log.
fn transfer_error(code: Option<i32>) -> JobError {
    let message = match code {
        Some(5..=7) => "Cannot reach the download server. Check your internet connection.",
        Some(22) => "The download server refused the file. Try again later.",
        _ => "The download stopped. Check your internet connection and try again.",
    };
    JobError {
        category: "temporary",
        message: message.into(),
    }
}

fn disk(error: io::Error) -> JobError {
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => JobError {
            category: "storage",
            message: "Not enough free disk space for the DLSS files.".into(),
        },
        _ => error.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pins_are_https_and_name_one_version() {
        assert!(BASE_URL.starts_with("https://raw.githubusercontent.com/NVIDIA/DLSS/"));
        assert_eq!(FILES[0].name(), format!("libnvidia-ngx-dlss.so.{VERSION}"));
        assert!(crate::dlss_files::LICENCE_PAGE.contains(&format!("/v{VERSION}/")));
        for file in &FILES {
            assert_eq!(file.sha256.len(), 64, "{}", file.path);
        }
    }

    #[test]
    fn a_full_disk_says_so() {
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::QuotaExceeded] {
            let error = disk(kind.into());
            assert_eq!(error.category, "storage");
            assert_eq!(
                error.message,
                "Not enough free disk space for the DLSS files."
            );
        }
    }
}
