//! Running FFmpeg and FFprobe: direct spawn (never a shell), no console window on Windows,
//! stderr tail captured, kill on cancel.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use n2a_fetch::CancelToken;

use crate::error::{AudioError, Result};

const STDERR_TAIL: usize = 8 * 1024;
const POLL: Duration = Duration::from_millis(25);

pub(crate) fn command(exe: &Path) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut c = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

pub struct Output {
    pub stdout: Vec<u8>,
}

/// Run to completion. Output is captured; a nonzero exit is `FfmpegFailed` with the stderr tail.
pub(crate) fn run(mut cmd: Command, cancel: &CancelToken) -> Result<Output> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // A freshly written executable can briefly be "text file busy" on Linux while another
    // thread forks, so that one error is retried.
    let mut attempt = 0;
    let mut child = loop {
        match cmd.spawn() {
            Ok(c) => break c,
            Err(e) if e.raw_os_error() == Some(26) && attempt < 10 => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(AudioError::FfmpegMissing);
            }
            Err(e) => {
                return Err(AudioError::BadRuntime(format!(
                    "FFmpeg could not be started: {e}"
                )));
            }
        }
    };
    let mut out = child.stdout.take();
    let mut err = child.stderr.take();
    let t_out = std::thread::spawn(move || {
        let mut v = Vec::new();
        if let Some(o) = out.as_mut() {
            let _ = o.read_to_end(&mut v);
        }
        v
    });
    let t_err = std::thread::spawn(move || {
        let mut v = Vec::new();
        if let Some(e) = err.as_mut() {
            let mut chunk = [0u8; 4096];
            while let Ok(n) = e.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                v.extend_from_slice(&chunk[..n]);
                if v.len() > STDERR_TAIL * 2 {
                    v.drain(..v.len() - STDERR_TAIL);
                }
            }
        }
        let start = v.len().saturating_sub(STDERR_TAIL);
        String::from_utf8_lossy(&v[start..]).into_owned()
    });
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                if cancel.is_cancelled() {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = t_out.join();
                    let _ = t_err.join();
                    return Err(AudioError::Cancelled);
                }
                std::thread::sleep(POLL);
            }
            Err(e) => return Err(AudioError::BadRuntime(e.to_string())),
        }
    };
    let stdout = t_out.join().unwrap_or_default();
    let stderr = t_err.join().unwrap_or_default();
    if status.success() {
        Ok(Output { stdout })
    } else {
        Err(AudioError::FfmpegFailed {
            code: status.code(),
            stderr_tail: stderr,
        })
    }
}
