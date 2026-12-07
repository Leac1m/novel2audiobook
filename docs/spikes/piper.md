# Spike T0.2: Piper

**Date:** 2026-12-07. **Host:** Linux x86_64, 8 cores. **Voice used:** `en_US-lessac-low`
(16 kHz, 1 speaker). Windows and aarch64 binaries were downloaded and checksummed
but **not executed** (no such host); R4 must validate Windows.

## Pinned assets (legacy `rhasspy/piper` 2023.11.14-2)

Recorded in `crates/tts/src/managed/manifest.rs`.

| Platform | File | Bytes | SHA-256 |
|---|---|---|---|
| linux x86_64 | `piper_linux_x86_64.tar.gz` | 26,460,462 | `a50cb45f…25992` |
| linux aarch64 | `piper_linux_aarch64.tar.gz` | 26,004,717 | `fea0fd2d…eb88eb` |
| windows x86_64 | `piper_windows_amd64.zip` | 22,477,236 | `f3c58906…efcea` |

(Full digests are in the manifest.) Each archive extracts to a top-level `piper/`.
Linux contents: `piper`, `libpiper_phonemize.so*`, `libonnxruntime.so*`,
`libespeak-ng.so*`, `espeak-ng-data/`, `libtashkeel_model.ort`, `espeak-ng`,
`piper_phonemize`. Windows has `piper.exe` and `onnxruntime.dll`. Unpacked size on
Linux: 52 MB. Downloads from GitHub were slow and stalled at times, so the fetch
layer needs resume or retry and a stall timeout.

## Legacy CLI (verified on Linux)

* **Run from any cwd, no environment variables.** The binary finds its sibling
  `.so` files (rpath) and `espeak-ng-data/` relative to its own path. Running it
  from `/` with absolute paths worked. No `LD_LIBRARY_PATH` or `--espeak_data` needed.
  Keep the extracted directory intact.
* `piper -m <model.onnx> --output_raw -q` reads **one utterance per stdin line**
  and writes **raw s16le mono PCM** to stdout. The rate is `audio.sample_rate`
  in `<model>.onnx.json` (16000 for `-low`, 22050 for most medium voices).
  `-c` defaults to `<model>.json`.
* `--length_scale N` (N<1 is faster; 0.5 gave 84,736 bytes vs 124,672 at 1.0,
  so speed = 1/length_scale). `--sentence_silence S` adds S seconds after each
  sentence (1.0 raised the output from 124,672 to 198,400 bytes). `-s ID`
  selects a speaker; on a single-speaker model it is accepted without error.
* **Empty line:** `One.\n\nTwo.\n` produced 62,208 bytes against 48,128 for
  `One.\nTwo.\n`, so an empty line adds about 0.44 s at 16 kHz. We should not
  rely on it. Insert explicit silence in the PCM stream for scene breaks.
* `-q` removes the log lines on stderr. Without it, stderr carries `[info]`
  lines including `Real-time factor: …`.
* **Failure modes:** a missing or corrupt model **aborts with exit code 134
  (SIGABRT)** and prints `terminate called after throwing an instance of
  'std::runtime_error'  what():  Model file doesn't exist` or `…'Ort::Exception'
  what(): Load model from … failed:Protobuf parsing failed.` Treat any nonzero
  exit, including signals, as a crash, and classify by the stderr tail. The adapter
  should check that the files exist and parse before spawning, so it can report
  `VoiceMissing` and `VoiceIncompatible` itself.
* Real-time factor: 40 lines (284 s of audio) took 11.4 s wall, **RTF ≈ 0.04**
  on this machine with a low voice. Medium and high voices will be slower, so
  ETA defaults must be measured per voice (the first chapters calibrate).

## Modern CLI (`piper-tts` 1.9.0 from PyPI, `piper1-gpl`)

Installed into a throwaway venv (`python -m venv`); the wheel was verified
against the PyPI SHA-256 before install. It provides both `python -m piper` and a
`venv/bin/piper` launcher (a script bound to that venv's interpreter). Custom mode
can point at the launcher.

* Flags are hyphenated (`--output-raw`, `--length-scale`, `--sentence-silence`,
  `--noise-w-scale`) **and the legacy underscore spellings are accepted as
  aliases**, so `-m M --output_raw --length_scale X --sentence_silence Y -s N`
  works unchanged on both dialects. Stdin is read line by line the same way.
  Raw output is s16le mono at the voice rate.
* New: `--volume`, `--no-normalize`, `--cuda`, `--data-dir`, `-i/--input-file`,
  `-d/--output-dir`. `-f -` writes a WAV to stdout. `-V` prints `piper 1.9.0`.
* **Failure modes:** a missing model gives a Python `ValueError: Unable to find
  voice: …` and **exit 1**; a corrupt model raises `InvalidProtobuf` with exit 1.
* RTF ≈ 0.04 on the same text (10.4 s for 268 s of audio).
* Empty line adds less silence than the legacy build (40,960 vs 37,376 bytes
  with and without the blank line, about 0.11 s), another reason not to rely on it.

### Dialect detection

Run `<exe> --help` once (and cache by path and mtime). **Modern** if the text contains
`--output-raw` (hyphenated) or `--volume`; **Legacy** if it contains `--output_raw`
and not `--volume`. Because modern accepts the legacy spellings, the adapter
can emit **one argument vector for both**. Dialect only matters for: exit-code
and stderr parsing, the optional `--volume`/`--no-normalize` flags, and verbosity (`-q`
is accepted without error by the modern launcher but is not in its `--help`, so
do not depend on it; read stderr only on failure).
Volume stays in our own audio pipeline, so we never use `--volume`.

## Voice catalog

* `https://huggingface.co/rhasspy/piper-voices/resolve/main/voices.json`:
  263,243 bytes, **190 voices**, a JSON object keyed by voice key
  (`en_US-lessac-low`). Each entry: `key`, `name`, `language {code, family,
  region, name_native, name_english, country_english}`, `quality`
  (`x_low|low|medium|high`), `num_speakers`, `speaker_id_map`, `files`
  (path → `{size_bytes, md5_digest}`), `aliases`.
* File layout under the repo root: `<family>/<code>/<name>/<quality>/<key>.onnx`,
  `….onnx.json`, and `MODEL_CARD`. Download URL is the root URL plus the
  path from `files`. The lessac-low model is 63,201,294 bytes and its MD5
  matched the catalog (`31883a75…`).
* **Preview samples:** `https://rhasspy.github.io/piper-samples/samples/<family>/<code>/<name>/<quality>/speaker_<n>.mp3`
  returned 200 (the `.ogg` variant 404s). The pattern looks stable but is an
  unversioned third-party page, so treat previews as best-effort.

## Architecture changes

§6.2 is updated: the dialect rules above, abort/exit-code handling, no environment
setup, and the empty-line behaviour. No change to ADR-002.

## Open items

* Execute the Windows build (R4). The CRT and `CREATE_NO_WINDOW` behaviour are untested.
* aarch64 was downloaded and hashed only.
* Modern managed mode would need a venv and is out of scope for V1 (ADR-002).
