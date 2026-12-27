//! The DLSS download against a server on 127.0.0.1, with the system's curl. Never the real network.
#[allow(dead_code)]
mod common;

use astroport_run::dlss::{download, Source};
use astroport_run::dlss_files::{PinnedFile, FILES, VERSION};
use astroport_run::progress::Progress;
use astroport_run::JobError;
use common::{high_entropy, temp_dir};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const RUNTIME: &str = "rel/libdlss.so.1.2.3";
const LICENCE: &str = "LICENSE.txt";

#[derive(Clone)]
enum Reply {
    Body(Vec<u8>),
    /// The status line and headers of an answer without a body.
    Head(&'static str),
    /// The length of the first number, the bytes, then silence.
    Stall(usize, Vec<u8>),
    /// The length of the first number, the bytes, then the end of the connection.
    Cut(usize, Vec<u8>),
}

/// Answers `replies` by path until the test process ends; the base address and the paths asked for.
fn serve(replies: Vec<(&'static str, Reply)>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            request.read_line(&mut line).unwrap();
            let path = line.split(' ').nth(1).unwrap().to_owned();
            while line.trim() != "" {
                line.clear();
                request.read_line(&mut line).unwrap();
            }
            let reply = replies
                .iter()
                .find(|(name, _)| path.strip_prefix('/') == Some(*name))
                .map_or(Reply::Head("404 Not Found"), |(_, reply)| reply.clone());
            seen.lock().unwrap().push(path);
            let ok = |length: usize| {
                format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n")
            };
            // The client may hang up early, so a failed write is not a failed test.
            let _ = match reply {
                Reply::Body(body) => stream
                    .write_all(ok(body.len()).as_bytes())
                    .and_then(|()| stream.write_all(&body)),
                Reply::Head(status) => stream.write_all(
                    format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .as_bytes(),
                ),
                Reply::Cut(length, body) => stream
                    .write_all(ok(length).as_bytes())
                    .and_then(|()| stream.write_all(&body)),
                Reply::Stall(length, body) => {
                    let _ = stream.write_all(ok(length).as_bytes());
                    let _ = stream.write_all(&body);
                    // Until curl gives up and closes its side.
                    io::copy(&mut request, &mut io::sink()).map(drop)
                }
            };
        }
    });
    (base, asked)
}

struct Fixture {
    data: PathBuf,
    runtime: Vec<u8>,
    files: [PinnedFile; 2],
    lines: Arc<Mutex<Vec<u8>>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.data);
    }
}

struct Lines(Arc<Mutex<Vec<u8>>>);

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn pinned(path: &'static str, content: &[u8]) -> PinnedFile {
    PinnedFile {
        path,
        size: content.len() as u64,
        sha256: Box::leak(format!("{:x}", Sha256::digest(content)).into_boxed_str()),
    }
}

impl Fixture {
    fn new(name: &str) -> Self {
        let runtime = high_entropy(3 * 1024 * 1024 + 5, 7);
        Self {
            data: temp_dir(name),
            files: [pinned(RUNTIME, &runtime), pinned(LICENCE, b"licence\n")],
            runtime,
            lines: Arc::default(),
        }
    }

    fn good(&self) -> Vec<(&'static str, Reply)> {
        vec![
            (RUNTIME, Reply::Body(self.runtime.clone())),
            (LICENCE, Reply::Body(b"licence\n".to_vec())),
        ]
    }

    fn download_with(&self, curl: &str, base_url: &str) -> Result<(), JobError> {
        self.lines.lock().unwrap().clear();
        download(
            &self.data,
            &Source {
                curl,
                base_url,
                version: "1.2.3",
                files: &self.files,
                stall_seconds: 2,
            },
            &mut Progress::to_writer(Box::new(Lines(self.lines.clone()))),
        )
    }

    fn download(&self, base_url: &str) -> Result<(), JobError> {
        // A program another test starts holds a copy of the lock until its exec: try again.
        for _ in 0..50 {
            match self.download_with("curl", base_url) {
                Err(error) if error.category == "conflict" => {
                    thread::sleep(Duration::from_millis(20))
                }
                result => return result,
            }
        }
        self.download_with("curl", base_url)
    }

    fn dir(&self) -> PathBuf {
        self.data.join("dlss/1.2.3")
    }

    fn assert_installed(&self) {
        assert_eq!(names(&self.dir()), [LICENCE, "libdlss.so.1.2.3"]);
        assert!(fs::read(self.dir().join("libdlss.so.1.2.3")).unwrap() == self.runtime);
        assert_eq!(fs::read(self.dir().join(LICENCE)).unwrap(), b"licence\n");
        assert_eq!(names(&self.data.join("dlss")), [".lock", "1.2.3"]);
    }

    /// It failed with `category`, and nothing of it is left.
    fn assert_refused(&self, result: Result<(), JobError>, category: &str, message: &str) {
        let error = result.unwrap_err();
        assert_eq!(
            (error.category, error.message.as_str()),
            (category, message)
        );
        assert_eq!(names(&self.data.join("dlss")), [".lock"]);
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort_unstable();
    names
}

const STOPPED: &str = "The download stopped. Check your internet connection and try again.";
const WRONG: &str = "The downloaded file is not the one AstroPort expects. Nothing was installed.";

#[test]
fn both_files_arrive_with_progress_in_bytes() {
    let f = Fixture::new("dlss-ok");
    let (base, _) = serve(f.good());
    f.download(&base).unwrap();
    f.assert_installed();

    let bytes = f.lines.lock().unwrap();
    let lines: Vec<Value> = std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let total = f.runtime.len() as u64 + 8;
    let mut last = 0;
    for line in &lines {
        assert_eq!(line["step"], 0);
        assert_eq!(line["unit"], "bytes");
        assert_eq!(line["total"], total);
        let done = line["done"].as_u64().unwrap();
        assert!(done >= last, "{line}");
        last = done;
    }
    assert_eq!(last, total);
    assert!(lines.len() >= 5, "{lines:?}");
}

#[test]
fn installed_files_are_not_fetched_again_and_damaged_ones_are() {
    let f = Fixture::new("dlss-again");
    let (base, asked) = serve(f.good());
    f.download(&base).unwrap();
    f.download(&base).unwrap();
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert!(String::from_utf8_lossy(&f.lines.lock().unwrap()).contains("Already installed"));

    // One byte changed, the size kept: only the hash shows it.
    let mut damaged = f.runtime.clone();
    damaged[1000] ^= 1;
    fs::write(f.dir().join("libdlss.so.1.2.3"), damaged).unwrap();
    f.download(&base).unwrap();
    assert_eq!(asked.lock().unwrap().len(), 4);
    f.assert_installed();

    fs::remove_file(f.dir().join(LICENCE)).unwrap();
    f.download(&base).unwrap();
    f.assert_installed();
}

#[test]
fn leftovers_of_an_earlier_attempt_are_replaced() {
    let f = Fixture::new("dlss-leftovers");
    let partial = f.data.join("dlss/.partial/rel");
    fs::create_dir_all(&partial).unwrap();
    fs::write(f.data.join("dlss/.partial/libdlss.so.1.2.3"), b"half").unwrap();
    let (base, _) = serve(f.good());
    f.download(&base).unwrap();
    f.assert_installed();
}

#[test]
fn a_wrong_file_is_refused() {
    let f = Fixture::new("dlss-wrong");
    let mut same_size = f.runtime.clone();
    same_size[0] ^= 1;
    let mut longer = f.runtime.clone();
    longer.push(0);
    for body in [same_size, longer, b"moved".to_vec()] {
        let (base, _) = serve(vec![(RUNTIME, Reply::Body(body))]);
        f.assert_refused(f.download(&base), "integrity", WRONG);
    }
    // The runtime alone never shows: the licence comes with it.
    let (base, _) = serve(vec![
        (RUNTIME, Reply::Body(f.runtime.clone())),
        (LICENCE, Reply::Body(b"another\n".to_vec())),
    ]);
    f.assert_refused(f.download(&base), "integrity", WRONG);
}

#[test]
fn a_redirect_is_not_followed() {
    let f = Fixture::new("dlss-redirect");
    let (base, asked) = serve(vec![
        (RUNTIME, Reply::Head("302 Found\r\nLocation: /elsewhere")),
        ("elsewhere", Reply::Body(f.runtime.clone())),
    ]);
    f.assert_refused(f.download(&base), "integrity", WRONG);
    assert_eq!(*asked.lock().unwrap(), [format!("/{RUNTIME}")]);
}

#[test]
fn network_failures_are_temporary() {
    let f = Fixture::new("dlss-network");
    let (base, _) = serve(vec![]);
    f.assert_refused(
        f.download(&base),
        "temporary",
        "The download server refused the file. Try again later.",
    );

    // A port nobody listens on.
    let closed = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    f.assert_refused(
        f.download(&format!("http://{closed}")),
        "temporary",
        "Cannot reach the download server. Check your internet connection.",
    );

    let half = f.runtime[..100_000].to_vec();
    let (base, _) = serve(vec![(RUNTIME, Reply::Cut(f.runtime.len(), half.clone()))]);
    f.assert_refused(f.download(&base), "temporary", STOPPED);

    let started = Instant::now();
    let (base, _) = serve(vec![(RUNTIME, Reply::Stall(f.runtime.len(), half))]);
    f.assert_refused(f.download(&base), "temporary", STOPPED);
    assert!(started.elapsed() < Duration::from_secs(20));
}

#[test]
fn no_curl_says_what_to_install() {
    let f = Fixture::new("dlss-no-curl");
    f.assert_refused(
        f.download_with("astroport-no-such-curl", "http://127.0.0.1:1"),
        "unsupported",
        "This download needs curl. Install curl and try again.",
    );
}

#[test]
fn a_second_download_at_the_same_time_is_refused() {
    let f = Fixture::new("dlss-lock");
    fs::create_dir(f.data.join("dlss")).unwrap();
    let lock = File::create(f.data.join("dlss/.lock")).unwrap();
    lock.lock().unwrap();
    f.assert_refused(
        f.download("http://127.0.0.1:1"),
        "conflict",
        "The DLSS files are already being downloaded.",
    );
}

/// The real command with a stand-in for curl that sends a little and waits. MyGS cancels a job with
/// SIGTERM to its process group.
#[test]
fn a_cancelled_job_leaves_nothing_visible() {
    let f = Fixture::new("dlss-cancel");
    let bin = f.data.join("bin");
    fs::create_dir(&bin).unwrap();
    let curl = bin.join("curl");
    fs::write(&curl, "#!/bin/sh\nprintf part\nexec sleep 30\n").unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let mut child = Command::new(env!("CARGO_BIN_EXE_astroport-run"))
        .args(["dlss", "--data"])
        .arg(&f.data)
        .env("PATH", path)
        .env_remove("MYGS_JOB_PROGRESS_FD")
        .stdout(Stdio::piped())
        .process_group(0)
        .spawn()
        .unwrap();
    let part = f.data.join("dlss/.partial").join(FILES[0].name());
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::metadata(&part).map_or(0, |metadata| metadata.len()) == 0 {
        assert!(Instant::now() < deadline, "the download did not start");
        thread::sleep(Duration::from_millis(20));
    }
    let group = format!("-{}", child.id());
    assert!(Command::new("kill")
        .args(["-TERM", "--", &group])
        .status()
        .unwrap()
        .success());
    assert!(!child.wait().unwrap().success());
    let mut output = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut output)
        .unwrap();
    assert!(!output.contains("outcome"), "{output}");
    assert!(!f.data.join("dlss").join(VERSION).exists());
}
