//! A streaming WAV writer for mono signed 16-bit PCM. The header is patched on `finish`.

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::error::{AudioError, Result, io_err};

const HEADER: u64 = 44;

pub struct WavWriter {
    file: File,
    path: PathBuf,
    sample_rate: u32,
    channels: u16,
    data_bytes: u64,
}

impl WavWriter {
    pub fn create(path: &Path, sample_rate: u32, channels: u16) -> Result<Self> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).map_err(|e| io_err(p, &e))?;
        }
        let mut file = File::create(path).map_err(|e| io_err(path, &e))?;
        file.write_all(&[0u8; HEADER as usize])
            .map_err(|e| io_err(path, &e))?;
        Ok(Self {
            file,
            path: path.to_path_buf(),
            sample_rate,
            channels,
            data_bytes: 0,
        })
    }

    pub fn write(&mut self, s16le: &[u8]) -> Result<()> {
        if self.data_bytes + s16le.len() as u64 > u64::from(u32::MAX) - HEADER {
            return Err(AudioError::Io {
                path: self.path.clone(),
                message: "the chapter is too long for a WAV file".into(),
            });
        }
        self.file
            .write_all(s16le)
            .map_err(|e| io_err(&self.path, &e))?;
        self.data_bytes += s16le.len() as u64;
        Ok(())
    }

    pub fn samples(&self) -> u64 {
        self.data_bytes / 2 / u64::from(self.channels.max(1))
    }

    pub fn duration_secs(&self) -> f64 {
        self.samples() as f64 / f64::from(self.sample_rate.max(1))
    }

    /// Patch the header and flush. Returns the number of samples per channel.
    pub fn finish(mut self) -> Result<u64> {
        let data = self.data_bytes as u32;
        let block = self.channels * 2;
        let mut h = Vec::with_capacity(HEADER as usize);
        h.extend_from_slice(b"RIFF");
        h.extend_from_slice(&(36 + data).to_le_bytes());
        h.extend_from_slice(b"WAVEfmt ");
        h.extend_from_slice(&16u32.to_le_bytes());
        h.extend_from_slice(&1u16.to_le_bytes());
        h.extend_from_slice(&self.channels.to_le_bytes());
        h.extend_from_slice(&self.sample_rate.to_le_bytes());
        h.extend_from_slice(&(self.sample_rate * u32::from(block)).to_le_bytes());
        h.extend_from_slice(&block.to_le_bytes());
        h.extend_from_slice(&16u16.to_le_bytes());
        h.extend_from_slice(b"data");
        h.extend_from_slice(&data.to_le_bytes());
        self.file
            .seek(SeekFrom::Start(0))
            .map_err(|e| io_err(&self.path, &e))?;
        self.file
            .write_all(&h)
            .map_err(|e| io_err(&self.path, &e))?;
        self.file.flush().map_err(|e| io_err(&self.path, &e))?;
        Ok(self.samples())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_matches_the_testkit_reference_wav() {
        let pcm = n2a_testkit::tone::sine_s16(22_050, 440.0, 0.5, 0.5);
        let d = tempfile::tempdir().expect("dir");
        let p = d.path().join("sub/a.wav");
        let mut w = WavWriter::create(&p, 22_050, 1).expect("create");
        for chunk in pcm.chunks(1000) {
            w.write(chunk).expect("write");
        }
        assert!((w.duration_secs() - 0.5).abs() < 0.001);
        assert_eq!(w.finish().expect("finish") as usize * 2, pcm.len());
        assert_eq!(
            std::fs::read(&p).expect("read"),
            n2a_testkit::tone::wav_from_s16_mono(22_050, &pcm)
        );
    }

    #[test]
    fn an_empty_wav_is_still_valid() {
        let d = tempfile::tempdir().expect("dir");
        let p = d.path().join("e.wav");
        assert_eq!(
            WavWriter::create(&p, 16_000, 1)
                .expect("create")
                .finish()
                .expect("finish"),
            0
        );
        assert_eq!(
            std::fs::read(&p).expect("read"),
            n2a_testkit::tone::wav_from_s16_mono(16_000, &[])
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
mod disk_full_tests {
    use super::*;
    use n2a_core::ErrorCode;

    /// `/dev/full` fails every write with ENOSPC, which is what a full disk does.
    #[test]
    fn a_full_disk_is_reported_as_disk_full() {
        let d = tempfile::tempdir().expect("dir");
        let link = d.path().join("chapter.wav");
        std::os::unix::fs::symlink("/dev/full", &link).expect("link");
        // The header write already fails.
        let e = WavWriter::create(&link, 22_050, 1)
            .err()
            .expect("must fail");
        assert_eq!(e.code(), ErrorCode::DiskFull, "{e}");
    }
}
