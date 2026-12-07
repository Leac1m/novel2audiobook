use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use md5::Md5;
use sha2::{Digest, Sha256};

use crate::{FetchError, Result, io};

/// A cheap cancellation flag shared with the caller.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub downloaded: u64,
    /// From the server, or the expected size if the server did not say.
    pub total: Option<u64>,
}

/// Digests the finished file must match. Anything left `None` is not checked.
#[derive(Debug, Clone, Default)]
pub struct Checksums {
    pub sha256: Option<String>,
    pub md5: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct DownloadOptions {
    pub checksums: Checksums,
    /// Permit plain http to a loopback address (for tests); everything else must be https.
    pub allow_loopback_http: bool,
}

fn url_allowed(url: &str, allow_loopback_http: bool) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    allow_loopback_http
        && ["http://127.0.0.1", "http://localhost", "http://[::1]"]
            .iter()
            .any(|p| {
                url.strip_prefix(p)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']))
            })
}

/// The result of a conditional GET.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    NotModified,
    Body {
        bytes: Vec<u8>,
        etag: Option<String>,
    },
}

/// GET a small document, sending `If-None-Match` when an ETag is known. `max_bytes` caps
/// the body.
pub fn get_if_changed(
    url: &str,
    etag: Option<&str>,
    max_bytes: u64,
    allow_loopback_http: bool,
) -> Result<Fetched> {
    if !url_allowed(url, allow_loopback_http) {
        return Err(FetchError::InsecureUrl(url.to_string()));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .build()
        .into();
    let mut req = agent.get(url);
    if let Some(e) = etag {
        req = req.header("If-None-Match", e);
    }
    let resp = req.call().map_err(|e| FetchError::Network(e.to_string()))?;
    match resp.status().as_u16() {
        304 => Ok(Fetched::NotModified),
        200 => {
            let new_etag = resp
                .headers()
                .get("etag")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);
            let mut bytes = Vec::new();
            resp.into_body()
                .into_reader()
                .take(max_bytes + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| FetchError::Network(e.to_string()))?;
            if bytes.len() as u64 > max_bytes {
                return Err(FetchError::TooLarge(bytes.len() as u64));
            }
            Ok(Fetched::Body {
                bytes,
                etag: new_etag,
            })
        }
        other => Err(FetchError::Status(other)),
    }
}

/// How many times a stalled download is resumed before giving up.
const MAX_RETRIES: u32 = 8;

fn part_path(dest: &Path) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// Download `url` to `dest`. Data goes to `<dest>.part` and is renamed only after every
/// configured check passes, so a partial or corrupt file never looks complete. A failed
/// download removes its `.part` file.
pub fn download(
    url: &str,
    dest: &Path,
    opts: &DownloadOptions,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<()> {
    if !url_allowed(url, opts.allow_loopback_http) {
        return Err(FetchError::InsecureUrl(url.to_string()));
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io(parent, e))?;
    }
    let part = part_path(dest);
    // A stalled or dropped connection is retried, resuming from the bytes already on disk.
    let _ = std::fs::remove_file(&part);
    let mut attempt = 0;
    let result = loop {
        match fetch_to(url, &part, opts, cancel, on_progress) {
            Err(FetchError::Network(m)) if attempt < MAX_RETRIES && !cancel.is_cancelled() => {
                attempt += 1;
                let _ = m;
                if !cfg!(test) {
                    std::thread::sleep(std::time::Duration::from_secs(u64::from(attempt.min(5))));
                }
            }
            other => break other,
        }
    };
    match result {
        Ok(()) => std::fs::rename(&part, dest).map_err(|e| {
            let _ = std::fs::remove_file(&part);
            io(dest, e)
        }),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

fn fetch_to(
    url: &str,
    part: &Path,
    opts: &DownloadOptions,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<()> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(None)
        .timeout_connect(Some(std::time::Duration::from_secs(20)))
        .timeout_recv_body(Some(std::time::Duration::from_secs(60)))
        .build()
        .into();
    let mut sha = Sha256::new();
    let mut md5 = Md5::new();
    let mut done = 0u64;
    // Bytes kept from an earlier attempt are hashed again and the download continues after them.
    let have = std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    let mut req = agent.get(url);
    if have > 0 {
        req = req.header("Range", format!("bytes={have}-"));
    }
    let resp = req.call().map_err(|e| FetchError::Network(e.to_string()))?;
    let status = resp.status().as_u16();
    let resumed = status == 206 && have > 0;
    if status != 200 && !resumed {
        return Err(FetchError::Status(status));
    }
    let mut file = if resumed {
        let mut f = File::open(part).map_err(|e| io(part, e))?;
        let mut b = vec![0u8; 64 * 1024];
        loop {
            let n = f.read(&mut b).map_err(|e| io(part, e))?;
            if n == 0 {
                break;
            }
            sha.update(&b[..n]);
            md5.update(&b[..n]);
            done += n as u64;
        }
        std::fs::OpenOptions::new()
            .append(true)
            .open(part)
            .map_err(|e| io(part, e))?
    } else {
        File::create(part).map_err(|e| io(part, e))?
    };
    let remaining = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    let total = remaining.map(|r| r + done).or(opts.checksums.size);
    if let (Some(t), Some(expected)) = (total, opts.checksums.size)
        && t != expected
    {
        return Err(FetchError::ChecksumMismatch {
            what: "size",
            expected: expected.to_string(),
            actual: t.to_string(),
        });
    }
    // Never accept more than the expected size (or 2 GiB when unknown).
    let cap = opts.checksums.size.unwrap_or(2 << 30);
    let mut body = resp.into_body().into_reader();
    let mut buf = vec![0u8; 64 * 1024];
    on_progress(Progress {
        downloaded: done,
        total,
    });
    loop {
        if cancel.is_cancelled() {
            return Err(FetchError::Cancelled);
        }
        let n = body
            .read(&mut buf)
            .map_err(|e| FetchError::Network(e.to_string()))?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > cap {
            return Err(FetchError::TooLarge(done));
        }
        file.write_all(&buf[..n]).map_err(|e| io(part, e))?;
        sha.update(&buf[..n]);
        md5.update(&buf[..n]);
        on_progress(Progress {
            downloaded: done,
            total,
        });
    }
    file.flush().map_err(|e| io(part, e))?;
    drop(file);
    if let Some(expected) = opts.checksums.size
        && done != expected
    {
        return Err(FetchError::ChecksumMismatch {
            what: "size",
            expected: expected.to_string(),
            actual: done.to_string(),
        });
    }
    check(
        "sha256",
        opts.checksums.sha256.as_deref(),
        &hex(&sha.finalize()),
    )?;
    check("md5", opts.checksums.md5.as_deref(), &hex(&md5.finalize()))?;
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn check(what: &'static str, expected: Option<&str>, actual: &str) -> Result<()> {
    match expected {
        Some(e) if !e.eq_ignore_ascii_case(actual) => Err(FetchError::ChecksumMismatch {
            what,
            expected: e.to_ascii_lowercase(),
            actual: actual.to_string(),
        }),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// Serve `body` once with the given status line; returns the URL.
    fn serve(status: &'static str, body: Vec<u8>, slow: bool) -> String {
        let l = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = l.local_addr().expect("addr").port();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = l.accept() {
                let mut r = BufReader::new(s.try_clone().expect("clone"));
                let mut line = String::new();
                while r.read_line(&mut line).map(|n| n > 2).unwrap_or(false) {
                    line.clear();
                }
                let _ = write!(
                    s,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                for chunk in body.chunks(8192) {
                    if s.write_all(chunk).is_err() {
                        return;
                    }
                    if slow {
                        std::thread::sleep(std::time::Duration::from_millis(40));
                    }
                }
            }
        });
        format!("http://127.0.0.1:{port}/file.bin")
    }

    fn opts(sha: Option<&str>) -> DownloadOptions {
        DownloadOptions {
            checksums: Checksums {
                sha256: sha.map(str::to_string),
                ..Checksums::default()
            },
            allow_loopback_http: true,
        }
    }

    fn sha_of(b: &[u8]) -> String {
        hex(&Sha256::digest(b))
    }

    #[test]
    fn downloads_verifies_and_reports_progress() {
        let body = vec![7u8; 200_000];
        let url = serve("200 OK", body.clone(), false);
        let d = tempfile::tempdir().expect("dir");
        let dest = d.path().join("sub/a.bin");
        let mut last = None;
        let o = DownloadOptions {
            checksums: Checksums {
                sha256: Some(sha_of(&body)),
                md5: Some(hex(&Md5::digest(&body))),
                size: Some(body.len() as u64),
            },
            allow_loopback_http: true,
        };
        download(&url, &dest, &o, &CancelToken::new(), &mut |p| {
            last = Some(p)
        })
        .expect("download");
        assert_eq!(std::fs::read(&dest).expect("read"), body);
        assert_eq!(
            last,
            Some(Progress {
                downloaded: 200_000,
                total: Some(200_000)
            })
        );
        assert!(!part_path(&dest).exists());
    }

    /// First connection sends half the body and drops; later ones honour Range.
    fn serve_flaky(body: Vec<u8>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = l.local_addr().expect("addr").port();
        std::thread::spawn(move || {
            for (n, conn) in l.incoming().enumerate() {
                let Ok(mut s) = conn else { return };
                let mut r = BufReader::new(s.try_clone().expect("clone"));
                let mut range = 0usize;
                let mut line = String::new();
                while r.read_line(&mut line).map(|n| n > 2).unwrap_or(false) {
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        range = v.trim().trim_end_matches('-').parse().unwrap_or(0);
                    }
                    line.clear();
                }
                let rest = &body[range..];
                let head = if range > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        rest.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        rest.len()
                    )
                };
                let _ = s.write_all(head.as_bytes());
                let send = if n == 0 { rest.len() / 2 } else { rest.len() };
                let _ = s.write_all(&rest[..send]);
            }
        });
        format!("http://127.0.0.1:{port}/file.bin")
    }

    #[test]
    fn a_dropped_connection_resumes_where_it_stopped() {
        let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let url = serve_flaky(body.clone());
        let d = tempfile::tempdir().expect("dir");
        let dest = d.path().join("a.bin");
        let mut last = 0;
        download(
            &url,
            &dest,
            &opts(Some(&sha_of(&body))),
            &CancelToken::new(),
            &mut |p| last = p.downloaded,
        )
        .expect("resumed download");
        assert_eq!(std::fs::read(&dest).expect("read"), body);
        assert_eq!(last, body.len() as u64);
        assert!(!part_path(&dest).exists());
    }

    #[test]
    fn a_corrupted_download_is_rejected_and_leaves_nothing() {
        let url = serve("200 OK", b"tampered contents".to_vec(), false);
        let d = tempfile::tempdir().expect("dir");
        let dest = d.path().join("a.bin");
        let wrong = sha_of(b"the real contents");
        let err = download(
            &url,
            &dest,
            &opts(Some(&wrong)),
            &CancelToken::new(),
            &mut |_| {},
        )
        .expect_err("mismatch");
        assert!(
            matches!(err, FetchError::ChecksumMismatch { what: "sha256", .. }),
            "{err:?}"
        );
        assert!(!dest.exists() && !part_path(&dest).exists());
    }

    #[test]
    fn size_and_md5_mismatches_are_rejected() {
        let d = tempfile::tempdir().expect("dir");
        let url = serve("200 OK", b"abc".to_vec(), false);
        let o = DownloadOptions {
            checksums: Checksums {
                size: Some(10),
                ..Checksums::default()
            },
            allow_loopback_http: true,
        };
        assert!(matches!(
            download(
                &url,
                &d.path().join("a"),
                &o,
                &CancelToken::new(),
                &mut |_| {}
            ),
            Err(FetchError::ChecksumMismatch { what: "size", .. })
        ));
        let url = serve("200 OK", b"abc".to_vec(), false);
        let o = DownloadOptions {
            checksums: Checksums {
                md5: Some("0".repeat(32)),
                ..Checksums::default()
            },
            allow_loopback_http: true,
        };
        assert!(matches!(
            download(
                &url,
                &d.path().join("b"),
                &o,
                &CancelToken::new(),
                &mut |_| {}
            ),
            Err(FetchError::ChecksumMismatch { what: "md5", .. })
        ));
    }

    #[test]
    fn http_errors_and_insecure_urls_are_refused() {
        let d = tempfile::tempdir().expect("dir");
        let url = serve("404 Not Found", b"nope".to_vec(), false);
        assert!(matches!(
            download(
                &url,
                &d.path().join("a"),
                &opts(None),
                &CancelToken::new(),
                &mut |_| {}
            ),
            Err(FetchError::Status(404))
        ));
        let no = DownloadOptions::default();
        assert!(matches!(
            download(
                "http://127.0.0.1:1/x",
                &d.path().join("b"),
                &no,
                &CancelToken::new(),
                &mut |_| {}
            ),
            Err(FetchError::InsecureUrl(_))
        ));
        assert!(matches!(
            download(
                "http://example.com/x",
                &d.path().join("c"),
                &opts(None),
                &CancelToken::new(),
                &mut |_| {}
            ),
            Err(FetchError::InsecureUrl(_))
        ));
        assert!(!url_allowed("http://127.0.0.1.evil.com/x", true));
        assert!(url_allowed("https://huggingface.co/x", false));
    }

    #[test]
    fn cancelling_stops_the_download_and_removes_the_part_file() {
        let url = serve("200 OK", vec![1u8; 400_000], true);
        let d = tempfile::tempdir().expect("dir");
        let dest = d.path().join("a.bin");
        let cancel = CancelToken::new();
        let c = cancel.clone();
        let mut calls = 0;
        let err = download(&url, &dest, &opts(None), &cancel, &mut |_| {
            calls += 1;
            if calls == 3 {
                c.cancel();
            }
        })
        .expect_err("cancelled");
        assert!(matches!(err, FetchError::Cancelled), "{err:?}");
        assert!(!dest.exists() && !part_path(&dest).exists());
    }

    #[test]
    fn conditional_get_returns_body_with_etag_or_not_modified() {
        let l = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = l.local_addr().expect("addr").port();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut s, _)) = l.accept() else { return };
                let mut r = BufReader::new(s.try_clone().expect("clone"));
                let (mut line, mut inm) = (String::new(), false);
                while r.read_line(&mut line).map(|n| n > 2).unwrap_or(false) {
                    inm |= line
                        .to_ascii_lowercase()
                        .starts_with("if-none-match: \"v1\"");
                    line.clear();
                }
                let _ = if inm {
                    write!(s, "HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n")
                } else {
                    write!(
                        s,
                        "HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi"
                    )
                };
            }
        });
        let url = format!("http://127.0.0.1:{port}/voices.json");
        let first = get_if_changed(&url, None, 100, true).expect("first");
        assert_eq!(
            first,
            Fetched::Body {
                bytes: b"hi".to_vec(),
                etag: Some("\"v1\"".into())
            }
        );
        assert_eq!(
            get_if_changed(&url, Some("\"v1\""), 100, true).expect("second"),
            Fetched::NotModified
        );
        assert!(matches!(
            get_if_changed(&url, None, 100, false),
            Err(FetchError::InsecureUrl(_))
        ));
    }

    #[test]
    fn a_connection_failure_is_a_network_error() {
        let d = tempfile::tempdir().expect("dir");
        let l = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = l.local_addr().expect("addr").port();
        drop(l);
        let err = download(
            &format!("http://127.0.0.1:{port}/x"),
            &d.path().join("a"),
            &opts(None),
            &CancelToken::new(),
            &mut |_| {},
        )
        .expect_err("refused");
        assert!(matches!(err, FetchError::Network(_)), "{err:?}");
    }
}
