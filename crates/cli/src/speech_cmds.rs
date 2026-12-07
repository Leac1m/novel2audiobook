//! `n2a runtime`, `n2a ffmpeg`, `n2a voices` and `n2a synth`.

use std::io::Write;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use n2a_app::analyze::{analyze_path, prepared_section};
use n2a_app::audio::CancelToken;
use n2a_app::fetch::Progress;
use n2a_app::library::Library;
use n2a_app::speech::{PiperMode, Speech};
use n2a_app::tts::catalog::Query;
use n2a_app::tts::managed::RuntimeStatus;

#[derive(Subcommand)]
pub enum RuntimeCmd {
    /// Show the speech engine's state.
    Status,
    /// Download and install the managed Piper.
    Install,
    /// Use your own Piper executable instead of the managed one.
    Use { exe: PathBuf },
    /// Go back to the managed Piper.
    UseManaged,
    /// Remove the managed Piper.
    Uninstall,
}

#[derive(Subcommand)]
pub enum FfmpegCmd {
    Status,
    /// Download and install the managed FFmpeg.
    Install,
    /// Use your own ffmpeg executable (ffprobe must sit next to it).
    Use {
        exe: PathBuf,
    },
    /// Forget the custom choice.
    UseDefault,
}

#[derive(Subcommand)]
pub enum VoicesCmd {
    /// List installed voices (managed and from custom folders).
    List,
    /// Search the catalog.
    Search {
        text: Option<String>,
        #[arg(long)]
        lang: Option<String>,
        #[arg(long)]
        quality: Option<String>,
        #[arg(long)]
        multi_speaker: bool,
    },
    /// Download a voice from the catalog.
    Install { key: String },
    /// Delete a managed voice.
    Remove { key: String },
    /// Speak a sample sentence and print the MP3 path.
    Sample { key: String },
    /// Look for voices in an extra folder (remembered).
    AddDir { dir: PathBuf },
    /// Re-download the catalog if it changed.
    Refresh,
}

fn progress_printer(label: &'static str) -> impl FnMut(Progress) {
    let mut last = 0u64;
    move |p: Progress| {
        let pct = p
            .total
            .filter(|t| *t > 0)
            .map(|t| p.downloaded * 100 / t)
            .unwrap_or(0);
        if pct != last || p.downloaded == 0 {
            last = pct;
            eprint!("\r{label}: {pct:>3}% ({} MB)", p.downloaded / 1_000_000);
            let _ = std::io::stderr().flush();
        }
    }
}

fn mb(n: u64) -> String {
    format!("{:.1} MB", n as f64 / 1_000_000.0)
}

pub fn runtime(lib: &Library, cmd: RuntimeCmd) -> Result<()> {
    let sp = Speech::new(lib.store());
    match cmd {
        RuntimeCmd::Status => {
            match sp.piper_mode()? {
                PiperMode::Managed => match sp.managed_status()? {
                    RuntimeStatus::NotInstalled => {
                        println!("managed Piper: not installed (run `n2a runtime install`)")
                    }
                    RuntimeStatus::Installed { version, exe } => {
                        println!("managed Piper {version}: {}", exe.display())
                    }
                    RuntimeStatus::Broken { version, reason } => {
                        println!("managed Piper {version} is broken: {reason}")
                    }
                },
                PiperMode::Custom { exe } => println!("custom Piper: {}", exe.display()),
            }
            let h = sp.runtime_health();
            println!(
                "health: {} ({}) {}",
                if h.ok { "ok" } else { "NOT READY" },
                h.code,
                h.message
            );
        }
        RuntimeCmd::Install => {
            let exe = sp.install_runtime(
                &CancelToken::new(),
                &mut progress_printer("downloading Piper"),
            )?;
            eprintln!();
            sp.set_piper_mode(&PiperMode::Managed)?;
            println!("installed: {}", exe.display());
        }
        RuntimeCmd::Use { exe } => {
            sp.set_piper_mode(&PiperMode::Custom { exe: exe.clone() })?;
            println!("using {}", exe.display());
        }
        RuntimeCmd::UseManaged => {
            sp.set_piper_mode(&PiperMode::Managed)?;
            println!("using the managed Piper");
        }
        RuntimeCmd::Uninstall => {
            sp.uninstall_runtime()?;
            println!("removed the managed Piper");
        }
    }
    Ok(())
}

pub fn ffmpeg(lib: &Library, cmd: FfmpegCmd) -> Result<()> {
    let sp = Speech::new(lib.store());
    match cmd {
        FfmpegCmd::Status => match sp.ffmpeg() {
            Ok((ff, origin)) => {
                println!("{:?}: {}\n{}", origin, ff.ffmpeg.display(), ff.version()?)
            }
            Err(e) => println!("NOT READY ({}): {e}", e.code().as_str()),
        },
        FfmpegCmd::Install => {
            let bin = sp.install_ffmpeg(
                &CancelToken::new(),
                &mut progress_printer("downloading FFmpeg"),
            )?;
            eprintln!();
            println!("installed: {}", bin.display());
        }
        FfmpegCmd::Use { exe } => {
            sp.set_ffmpeg_custom(Some(&exe))?;
            println!("using {}", exe.display());
        }
        FfmpegCmd::UseDefault => {
            sp.set_ffmpeg_custom(None)?;
            println!("using PATH or the managed copy");
        }
    }
    Ok(())
}

pub fn voices(lib: &Library, cmd: VoicesCmd) -> Result<()> {
    let sp = Speech::new(lib.store());
    match cmd {
        VoicesCmd::List => {
            let list = sp.installed_voices()?;
            if list.is_empty() {
                println!("no voices installed (try `n2a voices search english`)");
            }
            let last = sp.last_voice()?;
            for v in list {
                let state = match &v.compat {
                    Ok(i) => format!("{} Hz, {} speaker(s)", i.sample_rate, i.num_speakers),
                    Err(why) => format!("NOT USABLE: {why}"),
                };
                let star = if last.as_deref() == Some(&v.key) {
                    "*"
                } else {
                    " "
                };
                println!(
                    "{star} {:<34} {:<8} {state}",
                    v.key,
                    if v.managed { "managed" } else { "custom" }
                );
            }
        }
        VoicesCmd::Search {
            text,
            lang,
            quality,
            multi_speaker,
        } => {
            let q = Query {
                text: text.unwrap_or_default(),
                family: lang,
                quality,
                multi_speaker: multi_speaker.then_some(true),
            };
            let found = sp.search_catalog(&q);
            let installed: Vec<String> =
                sp.installed_voices()?.into_iter().map(|v| v.key).collect();
            for v in &found {
                let mark = if installed.contains(&v.key) {
                    "installed"
                } else {
                    ""
                };
                println!(
                    "{:<34} {:<18} {:<7} {:>9} {mark}",
                    v.key,
                    v.language.name_english,
                    v.quality,
                    mb(v.download_size())
                );
            }
            println!("{} voice(s)", found.len());
        }
        VoicesCmd::Install { key } => {
            if let Some(card) = sp.catalog().get(&key).and_then(|v| v.model_card_url()) {
                eprintln!("licence and details for this voice: {card}");
            }
            let v = sp.install_voice(
                &key,
                &CancelToken::new(),
                &mut progress_printer("downloading voice"),
            )?;
            eprintln!();
            println!("installed {}", v.key);
        }
        VoicesCmd::Remove { key } => {
            if sp.remove_voice(&key)? {
                println!("removed {key}")
            } else {
                println!("{key} was not installed")
            }
        }
        VoicesCmd::Sample { key } => {
            let p = sp.voice_sample(&key, &CancelToken::new())?;
            println!("{}", p.display());
        }
        VoicesCmd::AddDir { dir } => {
            let mut dirs = sp.custom_voice_dirs()?;
            if !dirs.contains(&dir) {
                dirs.push(dir.clone());
            }
            sp.set_custom_voice_dirs(&dirs)?;
            println!("looking for voices in {}", dir.display());
        }
        VoicesCmd::Refresh => println!("{:?}", sp.refresh_catalog()?),
    }
    Ok(())
}

/// Speak the first part of a section through the full pipeline and print the MP3 path.
pub fn synth(
    lib: &Library,
    epub: PathBuf,
    section: usize,
    chars: usize,
    voice: Option<String>,
    no_title: bool,
) -> Result<()> {
    let sp = Speech::new(lib.store());
    let key = match voice.or(sp.last_voice()?) {
        Some(k) => k,
        None => match sp
            .installed_voices()?
            .into_iter()
            .find(|v| v.compat.is_ok())
        {
            Some(v) => v.key,
            None => bail!("no voice is installed; run `n2a voices install <key>`"),
        },
    };
    let a = analyze_path(&epub).with_context(|| format!("could not read {}", epub.display()))?;
    let Some((title, text)) = prepared_section(&a, section, !no_title) else {
        bail!(
            "there is no section {section}; the book has {}",
            a.detection.map.sections.len()
        );
    };
    let name = format!("test-{section}-{key}");
    let path = sp.generate_test(&name, &key, &text, &title, chars, &CancelToken::new())?;
    println!("{}", path.display());
    Ok(())
}
