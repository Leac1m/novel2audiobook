//! The `n2a` developer CLI: headless access to every use case. Rule: depends on n2a-app only.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use n2a_app::analyze::{
    analyze_path, inspect_report, render_chapters, render_inspect, render_section_text,
};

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
    /// Print the prepared text of one section (its number in the `chapters` table).
    Text {
        epub: PathBuf,
        /// Section number as shown by `chapters` (starting at 1).
        section: usize,
        /// Do not speak the title first (the heading stays in the text).
        #[arg(long)]
        no_title: bool,
    },
}

fn main() -> Result<()> {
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
    }
    Ok(())
}
