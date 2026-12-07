# Spike: FFmpeg (T0.3)

## Managed source
BtbN FFmpeg-Builds, LGPL builds of n8.1.4, tag `autobuild-2026-12-03-12-48`. Pinned URL, size and
SHA-256 live in `crates/audio/src/managed/manifest.rs`. The linux64 archive was verified (size and
SHA-256), extracts to `ffmpeg-n8.1.4-linux64-lgpl-8.1/bin/{ffmpeg,ffprobe,ffplay}`, and includes the
`aac` and `libmp3lame` encoders. linuxarm64 and win64 `bin_dir` values follow the same pattern but
are not verified here (R4 covers Windows).

## Encoding
- MP3: 64 kbps CBR via libmp3lame. AAC: 64 kbps, `-f ipod`. Durations match the sample counts.
- 268 s of speech: MP3 64k 2.15 MB, MP3 128k 4.29 MB, AAC 64k 2.44 MB, AAC 96k 2.66 MB. ID3 tags work.

## M4B build
- Concat demuxer with stream copy plus an ffmetadata chapter file and cover works: about 0.06 s for
  5 chapters, about 1 s for 1,000 chapters.
- Total duration is about 46 ms above the sum of parts over 5 files (AAC priming). A `bin_data`
  chapter stream appears.
- Chapter titles containing `= ; # \` and newlines escape correctly; Unicode and emoji are fine.

## Mixed sample rates
A stream-copy concat of mixed rates silently produces WRONG output (header rate of the first file,
duration about 3.31 s instead of about 4.5 s); a re-encoding concat throws decode errors. Fallback:
re-encode only the mismatched m4a individually (`-ar 22050 -ac 1 -c:a aac -b:a 64k -f ipod`) and then
stream-copy. Detect with `ffprobe -show_entries stream=sample_rate,channels`.

## Gain
Piper output is peak-normalised to 0 dB, so `volume=+6dB` clips about 1.9% of samples. Appending
`alimiter=limit=0.95:level=disabled` removes the clipping. Any gain above 0 dB needs the limiter.

## Open
ADR-005 listening tests (bitrate and quality choice) need a human.
