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

/// Print engine events as progress lines.
struct PrintSink;

impl n2a_app::jobs::JobSink for PrintSink {
    fn emit(&self, e: n2a_app::jobs::JobEvent) {
        use n2a_app::jobs::JobEvent;
        match e {
            JobEvent::Progress(p) => {
                let eta = p
                    .eta_seconds
                    .map(|s| format!(", about {} left", human_secs(s)))
                    .unwrap_or_default();
                println!(
                    "[{}/{}] {:>3.0}%{eta}  {}",
                    p.item_index, p.total, p.percent, p.current_title
                );
            }
            JobEvent::JobChanged { status, .. } => {
                println!("conversion is now {}", status.as_str())
            }
            JobEvent::QueuePaused { reason } => println!("PAUSED: {reason}"),
            JobEvent::QueueResumed | JobEvent::ItemChanged { .. } => {}
        }
    }
}

fn human_secs(s: u64) -> String {
    if s >= 3600 {
        format!("{} h {} min", s / 3600, s % 3600 / 60)
    } else if s >= 60 {
        format!("{} min", s / 60)
    } else {
        format!("{s} s")
    }
}

/// Convert a library book (or an EPUB file, imported first) to MP3 chapters.
/// Ctrl-C pauses; running the command again resumes the paused conversion.
pub fn convert(
    lib: &Library,
    book: String,
    range: Option<String>,
    voice: Option<String>,
    out: Option<PathBuf>,
) -> Result<std::process::ExitCode> {
    use n2a_app::convert::{output_dir_for, profile_for, start_engine};
    use n2a_app::core::{ItemStatus, JobStatus, SelectionOp};
    use n2a_app::jobs::{EnqueueRequest, ItemError};
    use n2a_app::library::Edit;
    use std::process::ExitCode;
    use std::sync::Arc;

    let id = if book.to_lowercase().ends_with(".epub") && std::path::Path::new(&book).exists() {
        lib.import_epub(std::path::Path::new(&book))?.book.id
    } else {
        lib.find_book(&book)?
            .with_context(|| format!("no book matches “{book}”"))?
            .id
    };
    if let Some(r) = range {
        let (a, b) = r
            .split_once("..")
            .or_else(|| r.split_once('-'))
            .context("use a range like 3..7")?;
        let op = SelectionOp::Range {
            from_order: a.trim().parse::<u32>()?.saturating_sub(1),
            to_order: b.trim().parse::<u32>()?.saturating_sub(1),
        };
        lib.edit(id, Edit::Select(op))?;
    }
    let opened = lib.open_book(id)?;
    let store = lib.shared_store();
    let engine = start_engine(store.clone(), Arc::new(PrintSink));
    let existing = store
        .jobs_for_book(id)?
        .into_iter()
        .find(|j| j.status.is_active());
    let job_id = match existing {
        Some(j) if j.status == JobStatus::Queued || j.status == JobStatus::Running => j.id,
        Some(j) => {
            engine.resume(j.id)?;
            println!("resuming the earlier conversion");
            j.id
        }
        None => {
            let dir = output_dir_for(&store, &opened.book, out)
                .context("no output folder: pass --out <folder> or choose one in the app")?;
            let profile = profile_for(&store, voice.as_deref())?;
            let preset = n2a_app::speech::Speech::new(&store).preset_name()?;
            let job = engine.enqueue(EnqueueRequest {
                book_id: id,
                map: &opened.map,
                profile,
                preset,
                output_dir: dir.clone(),
            })?;
            println!(
                "converting {} selected chapters into {}",
                opened.map.selected_sections().len(),
                dir.display()
            );
            job.id
        }
    };

    let interrupted = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = interrupted.clone();
    ctrlc::set_handler(move || flag.store(true, std::sync::atomic::Ordering::SeqCst))
        .context("could not install the Ctrl-C handler")?;
    let mut paused_sent = false;
    let status = loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let j = store
            .get_job(job_id)?
            .context("the conversion disappeared")?;
        if interrupted.load(std::sync::atomic::Ordering::SeqCst) && !paused_sent {
            paused_sent = true;
            println!("pausing…");
            let _ = engine.pause(job_id);
        }
        if !matches!(j.status, JobStatus::Queued | JobStatus::Running)
            || engine.queue_paused().is_some() && j.status == JobStatus::Paused
        {
            break j.status;
        }
    };
    engine.shutdown();
    let items = store.list_items(job_id)?;
    let done = items
        .iter()
        .filter(|i| i.status == ItemStatus::Completed)
        .count();
    println!("{done} of {} chapters done", items.len());
    for it in items.iter().filter(|i| i.status == ItemStatus::Failed) {
        let msg = it
            .last_error
            .as_deref()
            .and_then(ItemError::decode)
            .map(|e| e.message)
            .unwrap_or_default();
        println!(
            "  failed: {} ({msg})",
            it.file_name
                .clone()
                .unwrap_or_else(|| it.section_id.to_string())
        );
    }
    Ok(match status {
        JobStatus::Completed => ExitCode::SUCCESS,
        JobStatus::Paused => {
            println!("paused; run the same command again to resume");
            ExitCode::from(2)
        }
        _ => ExitCode::from(1),
    })
}

/// Build the M4B for a library book. Exit 0 on success, 1 on failure (the MP3s are untouched).
pub fn m4b(lib: &Library, book: String) -> Result<std::process::ExitCode> {
    let id = lib
        .find_book(&book)?
        .with_context(|| format!("no book matches “{book}”"))?
        .id;
    let cancel = n2a_app::audio::CancelToken::new();
    let flag = cancel.clone();
    ctrlc::set_handler(move || flag.cancel()).context("could not install the Ctrl-C handler")?;
    match n2a_app::m4b::build_book_m4b(lib, id, &cancel) {
        Ok(o) => {
            println!(
                "built {} ({} chapters, {} s, {:.1} MB{})",
                o.path.display(),
                o.chapters,
                o.duration_ms / 1000,
                o.size as f64 / 1_048_576.0,
                if o.reencoded { ", re-encoded" } else { "" }
            );
            Ok(std::process::ExitCode::SUCCESS)
        }
        Err(e) => {
            println!("the M4B could not be built: {e}");
            println!("your MP3 chapter files are untouched; run the command again to retry");
            Ok(std::process::ExitCode::from(1))
        }
    }
}

fn service() -> Result<n2a_app::service::AppService> {
    n2a_app::service::AppService::open_default(std::sync::Arc::new(n2a_app::events::NullSink))
        .map_err(|e| anyhow::anyhow!("{} ({})", e.message, e.code))
}

/// `n2a output <book>`: the finished files and which of them are stale.
pub fn output(lib: &Library, book: String) -> Result<std::process::ExitCode> {
    let id = lib
        .find_book(&book)?
        .with_context(|| format!("no book matches “{book}”"))?
        .id;
    let out = service()?
        .book_output(&id.to_string())
        .map_err(|e| anyhow::anyhow!("{}", e.message))?;
    match &out.output_dir {
        None => println!("nothing has been converted yet"),
        Some(d) => println!("{d}"),
    }
    for f in &out.files {
        let mark = match f.status.as_str() {
            "stale" => "STALE  ",
            "missing" => "MISSING",
            _ => "ok     ",
        };
        println!(
            "{mark} {}  {} s  {:.1} MB",
            f.file_name, f.duration_seconds, f.size_mb
        );
    }
    println!("m4b: {}", out.m4b.status);
    let stale = out.files.iter().filter(|f| f.status == "stale").count();
    if stale > 0 {
        println!("{stale} chapter(s) are out of date; run `n2a regenerate` to remake them");
    }
    Ok(std::process::ExitCode::SUCCESS)
}

/// `n2a regenerate <book>`: remake stale chapters (plus any named with --also) and wait.
pub fn regenerate(lib: &Library, book: String, also: Vec<u32>) -> Result<std::process::ExitCode> {
    let id = lib
        .find_book(&book)?
        .with_context(|| format!("no book matches “{book}”"))?
        .id;
    let svc = service()?;
    let out = svc
        .book_output(&id.to_string())
        .map_err(|e| anyhow::anyhow!("{}", e.message))?;
    let job = out
        .job_id
        .clone()
        .context("nothing has been converted yet")?;
    let ids: Vec<String> = out
        .files
        .iter()
        .filter(|f| {
            f.status == "stale"
                || also.iter().any(|n| {
                    f.file_name.starts_with(&format!("{n:0>3} "))
                        || f.file_name.starts_with(&format!("{n} "))
                })
        })
        .map(|f| f.section_id.clone())
        .collect();
    if ids.is_empty() {
        println!("nothing is out of date");
        return Ok(std::process::ExitCode::SUCCESS);
    }
    println!("remaking {} chapter(s)", ids.len());
    svc.regenerate(&job, ids)
        .map_err(|e| anyhow::anyhow!("{}", e.message))?;
    loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let q = svc.queue().map_err(|e| anyhow::anyhow!("{}", e.message))?;
        let Some(j) = q.jobs.iter().find(|j| j.id == job) else {
            break;
        };
        if !matches!(j.status.as_str(), "queued" | "running") {
            println!("finished: {}, {} failed", j.status, j.failed);
            svc.shutdown();
            return Ok(if j.failed == 0 {
                std::process::ExitCode::SUCCESS
            } else {
                std::process::ExitCode::from(1)
            });
        }
    }
    svc.shutdown();
    Ok(std::process::ExitCode::from(1))
}
