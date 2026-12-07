//! `fake-piper`: a stand-in for the Piper CLI (legacy flags) used by job and adapter tests.

use std::io::{BufRead, Write};
use std::process::ExitCode;
use std::time::Duration;

use n2a_testkit::fake_piper::{
    HELP_TEXT, LineOutcome, line_outcome, parse_args, sample_rate, to_wav,
};

fn main() -> ExitCode {
    let opts = match parse_args(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("fake-piper: {e}");
            return ExitCode::from(2);
        }
    };
    if opts.help {
        print!("{HELP_TEXT}");
        return ExitCode::SUCCESS;
    }
    let Some(model) = opts.model.clone() else {
        eprintln!("fake-piper: --model is required");
        return ExitCode::from(2);
    };
    if !std::path::Path::new(&model).exists() {
        // The real legacy binary aborts here.
        eprintln!(
            "terminate called after throwing an instance of 'std::runtime_error'\n  what():  Model file doesn't exist"
        );
        std::process::abort();
    }
    let config_path = opts
        .config
        .clone()
        .unwrap_or_else(|| format!("{model}.json"));
    let config = std::fs::read_to_string(config_path).ok();
    let rate = sample_rate(config.as_deref());
    let slow_ms = std::env::var("FAKE_PIPER_SLOW_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2000);

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut all = Vec::new();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        match line_outcome(&line, &opts, rate, slow_ms) {
            LineOutcome::Audio(a) => emit(&opts, &mut out, &mut all, &a),
            LineOutcome::Slow(ms, a) => {
                std::thread::sleep(Duration::from_millis(ms));
                emit(&opts, &mut out, &mut all, &a);
            }
            LineOutcome::Fail(msg) => {
                eprintln!("{msg}");
                return ExitCode::from(1);
            }
            LineOutcome::Crash => std::process::abort(),
        }
    }
    if let Some(path) = &opts.output_file {
        let wav = to_wav(rate, &all);
        if path == "-" {
            let _ = out.write_all(&wav);
        } else if let Err(e) = std::fs::write(path, wav) {
            eprintln!("fake-piper: cannot write {path}: {e}");
            return ExitCode::from(1);
        }
    }
    let _ = out.flush();
    ExitCode::SUCCESS
}

fn emit(
    opts: &n2a_testkit::fake_piper::Options,
    out: &mut impl Write,
    all: &mut Vec<u8>,
    pcm: &[u8],
) {
    if opts.output_raw {
        let _ = out.write_all(pcm);
        let _ = out.flush();
    } else {
        all.extend_from_slice(pcm);
    }
}
