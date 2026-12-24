//! The `n2a` developer CLI: headless access to every use case. Rule: depends on n2a-app only.

mod speech_cmds;

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use n2a_app::analyze::{
    analyze_path, inspect_report, pronunciation_suggestions, render_chapters, render_inspect,
    render_section_text, render_suggestions,
};
use n2a_app::core::SelectionOp;
use n2a_app::library::{Edit, Library};
use n2a_app::update::{self, UPDATE_AUTO_CHECK};

#[derive(Parser)]
#[command(name = "n2a", version, about = "Novel to audiobook: developer CLI")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print metadata, contents and the detected chapter structure of an EPUB.
    Inspect {
        epub: PathBuf,
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
    },
    /// Print the detected chapters with warnings.
    Chapters { epub: PathBuf },
    /// Add an EPUB to the library (detects chapters and stores the result).
    Import { epub: PathBuf },
    /// List the books in the library.
    Books,
    /// Show a library book's chapters. Use the id or a unique start of it.
    Show { book: String },
    /// Choose which chapters are converted: `all`, `none` or a range like `3-7` (as numbered by `show`).
    Select { book: String, what: String },
    /// Change a section's title.
    Rename {
        book: String,
        section: usize,
        title: String,
    },
    /// Detect chapters again, discarding your edits.
    Redetect { book: String },
    /// Manage the speech engine (Piper).
    #[command(subcommand)]
    Runtime(speech_cmds::RuntimeCmd),
    /// Manage FFmpeg.
    #[command(subcommand)]
    Ffmpeg(speech_cmds::FfmpegCmd),
    /// List, search, install and remove voices.
    #[command(subcommand)]
    Voices(speech_cmds::VoicesCmd),
    /// Speak the start of a section with a voice and print the MP3 path (a test of the whole pipeline).
    Synth {
        epub: PathBuf,
        /// Section number as shown by `chapters` (starting at 1).
        section: usize,
        /// How much text to speak.
        #[arg(long, default_value_t = 1000)]
        chars: usize,
        #[arg(long)]
        voice: Option<String>,
        #[arg(long)]
        no_title: bool,
    },
    /// Convert a book to MP3 chapters. Ctrl-C pauses; run it again to resume.
    Convert {
        /// A library book id (or its start) or an EPUB file.
        book: String,
        /// Convert only these chapters, for example `3..7` (numbers as shown by `show`).
        #[arg(long)]
        range: Option<String>,
        #[arg(long)]
        voice: Option<String>,
        /// Folder to create the book's folder in (otherwise the book's or the default output folder).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Build the book's chaptered M4B from its finished chapters.
    M4b {
        /// A library book id (or its start).
        book: String,
    },
    /// List a book's finished chapter files and flag the ones whose text changed since.
    Output {
        /// A library book id (or its start) or part of its title.
        book: String,
    },
    /// Remake the chapters flagged as out of date (never happens on its own).
    Regenerate {
        book: String,
        /// Also remake these chapter file numbers even if they are not stale, e.g. `3,5`.
        #[arg(long, value_delimiter = ',')]
        also: Vec<u32>,
    },
    /// Print the prepared text of one section (its number in the `chapters` table).
    Text {
        epub: PathBuf,
        /// Section number as shown by `chapters` (starting at 1).
        section: usize,
        /// Do not speak the title first (the heading stays in the text).
        #[arg(long)]
        no_title: bool,
    },
    /// Look for a newer version of the desktop app.
    #[command(subcommand)]
    Update(UpdateCmd),
    /// Suggest pronunciations for the Chinese (pinyin) names in an EPUB.
    Pronounce {
        epub: PathBuf,
        /// Machine-readable output.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum UpdateCmd {
    /// Say whether a newer version has been published. `N2A_UPDATE_URL` checks another manifest.
    Check,
    /// Show or change whether the desktop app looks for updates by itself.
    Auto { state: Option<OnOff> },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum OnOff {
    On,
    Off,
}

fn main() -> Result<std::process::ExitCode> {
    let cli = Cli::parse();
    match cli.command {
        Command::Inspect { epub, json } => {
            let mut a = analyze_path(&epub)
                .with_context(|| format!("could not read {}", epub.display()))?;
            let report = inspect_report(&mut a);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print!("{}", render_inspect(&report));
            }
        }
        Command::Chapters { epub } => {
            let mut a = analyze_path(&epub)
                .with_context(|| format!("could not read {}", epub.display()))?;
            print!("{}", render_chapters(&inspect_report(&mut a).sections));
        }
        Command::Import { epub } => {
            let lib = Library::open_default()?;
            let out = lib
                .import_epub(&epub)
                .with_context(|| format!("could not import {}", epub.display()))?;
            println!(
                "{} {} ({})",
                if out.already_present {
                    "Already in the library:"
                } else {
                    "Imported:"
                },
                out.book.title,
                out.book.id
            );
        }
        Command::Books => {
            let lib = Library::open_default()?;
            for b in lib.store().list_books()? {
                println!("{}  {}  {}", b.id, b.title, b.authors.join(", "));
            }
        }
        Command::Show { book } => {
            let (lib, id) = find(&book)?;
            let o = lib.open_book(id)?;
            let lines: Vec<_> = o
                .map
                .in_output_order()
                .into_iter()
                .map(n2a_app::analyze::section_line)
                .collect();
            print!("{}", render_chapters(&lines));
            println!("{}", o.map.selection_summary());
            for n in o.notes {
                println!("note: {n}");
            }
        }
        Command::Select { book, what } => {
            let (lib, id) = find(&book)?;
            let op = match what.as_str() {
                "all" => SelectionOp::All,
                "none" => SelectionOp::None,
                r => {
                    let (a, b) = r
                        .split_once('-')
                        .context("use `all`, `none` or a range like 3-7")?;
                    SelectionOp::Range {
                        from_order: a.trim().parse::<u32>()?.saturating_sub(1),
                        to_order: b.trim().parse::<u32>()?.saturating_sub(1),
                    }
                }
            };
            let m = lib.edit(id, Edit::Select(op))?;
            println!("{}", m.selection_summary());
        }
        Command::Rename {
            book,
            section,
            title,
        } => {
            let (lib, id) = find(&book)?;
            let m = lib.open_book(id)?.map;
            let s = m
                .in_output_order()
                .into_iter()
                .nth(section.saturating_sub(1))
                .context("no such section")?
                .id;
            lib.edit(id, Edit::SetTitle(s, title))?;
            println!("Renamed.");
        }
        Command::Redetect { book } => {
            let (lib, id) = find(&book)?;
            let m = lib.redetect(id)?;
            println!(
                "Detected {} sections; earlier edits were discarded.",
                m.sections.len()
            );
        }
        Command::Convert {
            book,
            range,
            voice,
            out,
        } => {
            return speech_cmds::convert(&Library::open_default()?, book, range, voice, out);
        }
        Command::M4b { book } => {
            return speech_cmds::m4b(&Library::open_default()?, book);
        }
        Command::Output { book } => {
            return speech_cmds::output(&Library::open_default()?, book);
        }
        Command::Regenerate { book, also } => {
            return speech_cmds::regenerate(&Library::open_default()?, book, also);
        }
        Command::Runtime(c) => speech_cmds::runtime(&Library::open_default()?, c)?,
        Command::Ffmpeg(c) => speech_cmds::ffmpeg(&Library::open_default()?, c)?,
        Command::Voices(c) => speech_cmds::voices(&Library::open_default()?, c)?,
        Command::Synth {
            epub,
            section,
            chars,
            voice,
            no_title,
        } => speech_cmds::synth(
            &Library::open_default()?,
            epub,
            section,
            chars,
            voice,
            no_title,
        )?,
        Command::Text {
            epub,
            section,
            no_title,
        } => {
            let a = analyze_path(&epub)
                .with_context(|| format!("could not read {}", epub.display()))?;
            match render_section_text(&a, section, !no_title) {
                Some(t) => print!("{t}"),
                None => bail!(
                    "there is no section {section}; the book has {}",
                    a.detection.map.sections.len()
                ),
            }
        }
        Command::Update(UpdateCmd::Check) => {
            let current = env!("CARGO_PKG_VERSION");
            match update::check(&update::manifest_url(), current)
                .map_err(|e| anyhow::anyhow!("{} ({})", e.message, e.detail.unwrap_or_default()))?
            {
                Some(u) => {
                    println!("Version {} is available (this is {current}).", u.version);
                    println!("Packages: {}", u.platforms.join(", "));
                    if let Some(n) = u.notes {
                        println!("\n{}", n.trim());
                    }
                }
                None => println!("Version {current} is the newest."),
            }
        }
        Command::Update(UpdateCmd::Auto { state }) => {
            let lib = Library::open_default()?;
            if let Some(s) = state {
                lib.store()
                    .set_setting(UPDATE_AUTO_CHECK, &matches!(s, OnOff::On))?;
            }
            let on = lib.store().get_setting(UPDATE_AUTO_CHECK)?.unwrap_or(true);
            println!(
                "Automatic update checks are {}.",
                if on { "on" } else { "off" }
            );
        }
        Command::Pronounce { epub, json } => {
            let a = analyze_path(&epub)
                .with_context(|| format!("could not read {}", epub.display()))?;
            let s = pronunciation_suggestions(&a);
            if json {
                println!("{}", serde_json::to_string_pretty(&s)?);
            } else {
                print!("{}", render_suggestions(&s));
            }
        }
    }
    Ok(std::process::ExitCode::SUCCESS)
}

fn find(text: &str) -> Result<(Library, n2a_app::core::BookId)> {
    let lib = Library::open_default()?;
    let book = lib
        .find_book(text)?
        .with_context(|| format!("no single book matches {text:?}; run `n2a books`"))?;
    Ok((lib, book.id))
}
