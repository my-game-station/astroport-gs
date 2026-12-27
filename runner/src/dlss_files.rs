//! NVIDIA's DLSS runtime, which AstroPort never ships: the player downloads it from NVIDIA. The one
//! place that holds its version, address, sizes and hashes. The adapter uses it too.
use std::{
    fs,
    path::{Path, PathBuf},
};

/// A folder of its own per version in `<data>/dlss`: NGX gets the folder, not the file name.
pub const FOLDER: &str = "dlss";
pub const VERSION: &str = "310.9.16";
/// NVIDIA's repository at the commit of its tag v310.9.16.
pub const BASE_URL: &str =
    "https://raw.githubusercontent.com/NVIDIA/DLSS/9981c6350dc58c0ce21f024fd65e31e851c31689";
/// The same licence as a page to read.
pub const LICENCE_PAGE: &str = "https://github.com/NVIDIA/DLSS/blob/v310.9.16/LICENSE.txt";

pub struct PinnedFile {
    /// Below `BASE_URL`; the file keeps its own name on disk.
    pub path: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

impl PinnedFile {
    pub fn name(&self) -> &'static str {
        self.path.rsplit('/').next().unwrap_or(self.path)
    }
}

pub const FILES: [PinnedFile; 2] = [
    PinnedFile {
        path: "lib/Linux_x86_64/rel/libnvidia-ngx-dlss.so.310.9.16",
        size: 59_481_944,
        sha256: "30982c937afed85c96b8d313323de9a650a2eec6de1bb0f714b21750f4ce98f6",
    },
    PinnedFile {
        path: "LICENSE.txt",
        size: 26_620,
        sha256: "d4216e39ebef5f9b50a6712ebb37beeb5379862a67733a9999c651f21592aaf0",
    },
];

/// The folder of this version when both files are there with their full size. Cheap, for every page
/// and launch; only the download checks the hashes, and NVIDIA's driver checks the runtime's signature.
pub fn installed(data: &Path) -> Option<PathBuf> {
    let dir = data.join(FOLDER).join(VERSION);
    FILES
        .iter()
        .all(|file| {
            fs::metadata(dir.join(file.name()))
                .is_ok_and(|metadata| metadata.is_file() && metadata.len() == file.size)
        })
        .then_some(dir)
}
