use astroport_run::version::{display_version, sha256_file};
pub use astroport_run::version::{load_versions, VersionEntry, Versions};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub enum Detected {
    NotSet,
    NotFound,
    Unsupported {
        dump: PathBuf,
        version: String,
        message: String,
    },
    Supported {
        dump: PathBuf,
        entry: VersionEntry,
        eboot_sha256: String,
    },
}

fn dump_params(folder: &Path, title_id: &str) -> Option<Value> {
    let param_path = folder.join("sce_sys/param.json");
    if !folder.join("eboot.bin").is_file() || !param_path.is_file() {
        return None;
    }
    let params: Value = serde_json::from_slice(&fs::read(param_path).ok()?).ok()?;
    (params["titleId"].as_str() == Some(title_id)).then_some(params)
}

pub fn find_dump(folder: &Path, title_id: &str) -> Option<(PathBuf, Value)> {
    if let Some(params) = dump_params(folder, title_id) {
        return Some((folder.to_owned(), params));
    }

    let mut children: Vec<_> = fs::read_dir(folder).ok()?.filter_map(Result::ok).collect();
    children.sort_by_key(|child| child.file_name());
    children.into_iter().find_map(|child| {
        let path = child.path();
        let params = dump_params(&path, title_id)?;
        Some((path, params))
    })
}

#[derive(Serialize, Deserialize)]
struct CachedHash {
    len: u64,
    modified: SystemTime,
    digest: String,
}

/// The hashes of the dumps seen so far, kept in the data folder: MyGS stops an idle adapter, and
/// eboot.bin is 259 MB. The build job hashes the file itself.
#[derive(Default)]
pub struct HashCache {
    file: PathBuf,
    entries: HashMap<PathBuf, CachedHash>,
}

impl HashCache {
    pub fn load(data: &Path) -> HashCache {
        let file = data.join("eboot-hashes.json");
        let entries = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        HashCache { file, entries }
    }

    pub fn sha256(&mut self, path: &Path) -> io::Result<String> {
        let metadata = fs::metadata(path)?;
        let len = metadata.len();
        let modified = metadata.modified()?;
        if let Some(entry) = self.entries.get(path) {
            if entry.len == len && entry.modified == modified {
                return Ok(entry.digest.clone());
            }
        }

        let digest = sha256_file(path)?;
        self.entries.insert(
            path.to_owned(),
            CachedHash {
                len,
                modified,
                digest: digest.clone(),
            },
        );
        // Without the file the next start only hashes again; a torn one does not parse.
        if let Ok(bytes) = serde_json::to_vec(&self.entries) {
            let _ = fs::write(&self.file, bytes);
        }
        Ok(digest)
    }
}

pub fn detect(folder: Option<&Path>, v: &Versions, cache: &mut HashCache) -> Detected {
    let Some(folder) = folder.filter(|path| !path.as_os_str().is_empty()) else {
        return Detected::NotSet;
    };
    let Some((dump, params)) = find_dump(folder, &v.title_id) else {
        return Detected::NotFound;
    };
    let Some(content_version) = params["contentVersion"].as_str() else {
        return Detected::NotFound;
    };
    let Ok(eboot_sha256) = cache.sha256(&dump.join("eboot.bin")) else {
        return Detected::NotFound;
    };

    match v.find(content_version, &eboot_sha256) {
        Ok(entry) => Detected::Supported {
            dump,
            entry: entry.clone(),
            eboot_sha256,
        },
        Err(message) => Detected::Unsupported {
            dump,
            version: display_version(content_version),
            message,
        },
    }
}

#[derive(Deserialize)]
struct BuildRecord {
    format: u32,
    version: String,
    eboot_sha256: String,
    release: String,
}

/// The build in the folder MyGS gives (protocol 3): "built" for this dump and release, "stale"
/// when another release built it (it still runs until rebuilt), else "missing". MyGS certifies
/// the executable itself.
pub fn build_state(
    dir: Option<&Path>,
    version: &str,
    eboot_sha256: &str,
    release: &str,
) -> &'static str {
    let Some(dir) = dir else { return "missing" };
    // MyGS requires a regular game file without following a symlink.
    if !fs::symlink_metadata(dir.join("AstroBot")).is_ok_and(|metadata| metadata.is_file()) {
        return "missing";
    }
    // app0 links into the dump the build was made from; after a move those links lead nowhere.
    if !dir.join("app0/eboot.bin").is_file() {
        return "missing";
    }
    let Some(record) = fs::read(dir.join("build.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<BuildRecord>(&bytes).ok())
    else {
        return "missing";
    };
    if record.format != 1 || record.version != version || record.eboot_sha256 != eboot_sha256 {
        "missing"
    } else if record.release != release {
        "stale"
    } else {
        "built"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{fs::File, os::unix::fs::symlink, time::Duration};
    use tempfile::tempdir;

    const PATCHES_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../patches");
    const TITLE_ID: &str = "PPSA21567";
    const FIXTURE_HASH: &str = "f16d05ec6b29248d2c61adb1e9263f78e4f7bace1b955014a2d17872cfe4064d";

    pub(super) fn repo() -> Versions {
        load_versions(&Path::new(PATCHES_DIR).join("versions.json")).unwrap()
    }

    fn write_dump(folder: &Path, eboot: &[u8], param: &str) {
        fs::create_dir_all(folder.join("sce_sys")).unwrap();
        fs::write(folder.join("eboot.bin"), eboot).unwrap();
        fs::write(folder.join("sce_sys/param.json"), param).unwrap();
    }

    #[test]
    fn repo_versions_file() {
        let v = repo();
        assert_eq!(v.title_id, TITLE_ID);
        assert_eq!(v.versions[0].eboot_sha256, None);
        assert_eq!(
            v.versions[1].eboot_sha256.as_deref(),
            Some("e88e19a688289e1ea557a6100b9b7d89fb3041875a7aa8471b361bfedf59fa86")
        );
        for entry in &v.versions {
            assert!(Path::new(PATCHES_DIR).join(&entry.patches).is_file());
        }
    }

    #[test]
    fn finds_dump_in_child_folder() {
        let parent = tempdir().unwrap();
        let child = parent.path().join("PPSA21567-app");
        let param = json!({"titleId": TITLE_ID, "contentVersion": "01.019.000"});
        for folder in [parent.path().join("Z-app"), child.clone()] {
            write_dump(&folder, b"fixture", &param.to_string());
        }
        assert_eq!(
            find_dump(parent.path(), TITLE_ID),
            Some((child, param.clone()))
        );

        write_dump(parent.path(), b"fixture", &param.to_string());
        assert_eq!(
            find_dump(parent.path(), TITLE_ID),
            Some((parent.path().to_owned(), param))
        );
    }

    #[test]
    fn foreign_or_broken_param_json_is_not_found() {
        let folder = tempdir().unwrap();
        let v = repo();
        let mut cache = HashCache::default();
        for param in [
            r#"{"titleId":"PPSA00001","contentVersion":"01.019.000"}"#,
            "{not json",
            r#"{"titleId":"PPSA21567"}"#,
        ] {
            write_dump(folder.path(), b"fixture", param);
            assert!(matches!(
                detect(Some(folder.path()), &v, &mut cache),
                Detected::NotFound
            ));
        }
    }

    #[test]
    fn version_only_entry_matches_any_hash() {
        let folder = tempdir().unwrap();
        write_dump(
            folder.path(),
            b"fixture",
            r#"{"titleId":"PPSA21567","contentVersion":"01.018.000"}"#,
        );
        assert!(matches!(
            detect(Some(folder.path()), &repo(), &mut HashCache::default()),
            Detected::Supported { dump, entry, eboot_sha256 }
                if dump == folder.path() && entry.version == "1.018" && eboot_sha256 == FIXTURE_HASH
        ));
    }

    #[test]
    fn hash_must_match_when_listed() {
        let folder = tempdir().unwrap();
        let mut v = repo();
        v.versions[1].eboot_sha256 = Some(FIXTURE_HASH.to_owned());
        let mut cache = HashCache::default();
        let param = r#"{"titleId":"PPSA21567","contentVersion":"01.019.000"}"#;
        write_dump(folder.path(), b"fixture", param);
        assert!(matches!(
            detect(Some(folder.path()), &v, &mut cache),
            Detected::Supported { entry, eboot_sha256, .. }
                if entry.version == "1.019" && eboot_sha256 == FIXTURE_HASH
        ));
        write_dump(folder.path(), b"other", param);
        assert!(matches!(
            detect(Some(folder.path()), &v, &mut cache),
            Detected::Unsupported { dump, version, message }
                if dump == folder.path() && version == "1.019"
                    && message == "This copy of version 1.019 is not supported. AstroPort runs 1.018 and 1.019."
        ));
    }

    #[test]
    fn hashes_outlive_the_adapter_until_the_file_changes() {
        let data = tempdir().unwrap();
        let eboot = data.path().join("eboot.bin");
        let write = |bytes: &[u8], modified: SystemTime| {
            fs::write(&eboot, bytes).unwrap();
            let file = File::options().write(true).open(&eboot).unwrap();
            file.set_modified(modified).unwrap();
        };
        let hash = || HashCache::load(data.path()).sha256(&eboot).unwrap();
        let first = SystemTime::UNIX_EPOCH + Duration::new(1_700_000_000, 123_456_789);
        write(b"fixture", first);
        assert_eq!(hash(), FIXTURE_HASH);
        // Same size and time: the answer comes from the saved hash, without reading the file.
        write(b"changed", first);
        assert_eq!(hash(), FIXTURE_HASH);
        write(b"changed", first + Duration::from_secs(1));
        let changed = hash();
        assert_ne!(changed, FIXTURE_HASH);

        // A damaged file is ignored.
        fs::write(data.path().join("eboot-hashes.json"), "{\"").unwrap();
        assert_eq!(hash(), changed);
    }

    #[test]
    fn other_version_unsupported() {
        let folder = tempdir().unwrap();
        write_dump(
            folder.path(),
            b"fixture",
            r#"{"titleId":"PPSA21567","contentVersion":"01.020.000"}"#,
        );
        assert!(matches!(
            detect(Some(folder.path()), &repo(), &mut HashCache::default()),
            Detected::Unsupported { version, message, .. }
                if version == "1.020"
                    && message == "Version 1.020 is not supported. AstroPort runs 1.018 and 1.019."
        ));
    }

    #[test]
    fn not_set() {
        let v = repo();
        let mut cache = HashCache::default();
        for folder in [None, Some(Path::new(""))] {
            assert!(matches!(detect(folder, &v, &mut cache), Detected::NotSet));
        }
    }

    #[test]
    fn build_state_needs_a_matching_record() {
        let dir = tempdir().unwrap();
        let run = dir.path().join("1.019-0a1b2c3d");
        let state = || build_state(Some(&run), "1.019", "h", "0.1.0");
        assert_eq!(build_state(None, "1.019", "h", "0.1.0"), "missing");
        assert_eq!(state(), "missing");

        fs::create_dir_all(run.join("app0")).unwrap();
        let dump_eboot = dir.path().join("eboot.bin");
        fs::write(&dump_eboot, b"fixture").unwrap();
        symlink(&dump_eboot, run.join("app0/eboot.bin")).unwrap();
        let game = run.join("AstroBot");
        let record = run.join("build.json");
        fs::write(&game, b"fixture").unwrap();
        fs::write(&record, "{broken").unwrap();
        assert_eq!(state(), "missing");

        let mut valid =
            json!({"format": 1, "version": "1.019", "eboot_sha256": "h", "release": "0.1.0"});
        fs::write(&record, valid.to_string()).unwrap();
        assert_eq!(state(), "built");
        valid["content_version"] = json!("01.019.000");
        valid["inputs_sha256"] = json!("inputs");
        valid["to_intel"] = json!(false);
        valid["dump"] = json!(dir.path());
        fs::write(&record, valid.to_string()).unwrap();
        assert_eq!(state(), "built");

        for (key, value, want) in [
            ("format", json!(2), "missing"),
            ("release", json!("0.0.9"), "stale"),
            ("eboot_sha256", json!("other"), "missing"),
            ("version", json!("1.018"), "missing"),
        ] {
            let mut changed = valid.clone();
            changed[key] = value;
            fs::write(&record, changed.to_string()).unwrap();
            assert_eq!(state(), want, "{key}");
        }

        fs::write(&record, valid.to_string()).unwrap();
        let target = run.join("stub");
        fs::rename(&game, &target).unwrap();
        symlink(&target, &game).unwrap();
        assert_eq!(state(), "missing");

        fs::rename(&target, &game).unwrap();
        assert_eq!(state(), "built");
        fs::rename(&dump_eboot, dir.path().join("moved.bin")).unwrap();
        assert_eq!(state(), "missing");
    }
}

#[cfg(test)]
#[test]
#[ignore]
fn owner_dump_is_1019() {
    // Opt-in read-only check. The private src-1019 has no sce_sys directory.
    let d = std::env::var("ASTROPORT_TEST_DUMP").expect("set ASTROPORT_TEST_DUMP");
    assert!(matches!(
        detect(Some(Path::new(&d)), &tests::repo(), &mut HashCache::default()),
        Detected::Supported { ref entry, .. } if entry.version == "1.019"
    ));
}
