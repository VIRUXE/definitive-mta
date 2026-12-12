//! definitive-mta: compare classic GTA San Andreas data files with the Definitive
//! Edition's, and generate an MTA:SA resource applying what MTA's Lua API can apply.

mod diff;
mod mta;

use anyhow::Result;
use clap::Parser;
use diff::{Report, Source, Status};
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(clap::Args)]
struct Inputs {
    /// Classic PC San Andreas: the install folder or its `data` folder
    #[arg(long, env = "GTASA_PATH", value_name = "DIR")]
    classic: PathBuf,
    /// Definitive Edition data extracted with `rage pak extract`: the `data` folder, or
    /// the folder given to `-o` (holding Gameface/Content/OriginalData/GTASA/data)
    #[arg(long, env = "GTASA_DE_DATA", value_name = "DIR")]
    definitive: PathBuf,
}

#[derive(clap::Subcommand)]
enum Command {
    /// List every data file and field that differs
    Diff {
        #[command(flatten)]
        inputs: Inputs,
        /// Also list files that are identical or differ only in formatting
        #[arg(long)]
        all: bool,
    },
    /// Write an MTA:SA resource that applies the differences MTA can apply
    Mta {
        #[command(flatten)]
        inputs: Inputs,
        /// Resource folder to write (its name is the resource name unless --name)
        #[arg(short, long, value_name = "DIR")]
        output: PathBuf,
        /// Resource name written to meta.xml and README.md
        #[arg(long)]
        name: Option<String>,
        /// Overwrite a folder this tool did not make
        #[arg(long)]
        force: bool,
    },
}

fn load(inputs: &Inputs) -> Result<Report> {
    let classic = Source::classic(&inputs.classic)?;
    let de = Source::definitive(&inputs.definitive)?;
    diff::compare(&classic, &de)
}

fn status(s: &Status) -> &'static str {
    match s {
        Status::Identical => "identical",
        Status::Formatting => "formatting",
        Status::Changed => "changed",
    }
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Diff { inputs, all } => {
            let report = load(&inputs)?;
            println!("classic:    {}\ndefinitive: {}", report.classic, report.definitive);
            for f in &report.files {
                if f.status != Status::Changed && !all {
                    continue;
                }
                println!("\n{} ({})", f.name, status(&f.status));
                for c in &f.diff.fields {
                    let v = |s: &Option<String>| s.clone().unwrap_or_else(|| "-".into());
                    println!("  {:<7} {:<32} {:<26} {} -> {}", c.kind, c.key, c.field, v(&c.classic), v(&c.definitive));
                }
                for r in &f.diff.removed {
                    println!("  - {} {}", r.key, r.fields.join(" "));
                }
                for r in &f.diff.added {
                    println!("  + {} {}", r.key, r.fields.join(" "));
                }
            }
            let changed = report.files.iter().filter(|f| f.status == Status::Changed).count();
            let formatting = report.files.iter().filter(|f| f.status == Status::Formatting).count();
            println!(
                "\n{} files compared: {changed} changed, {formatting} formatting only, {} identical",
                report.files.len(),
                report.files.len() - changed - formatting
            );
            if !report.only_classic.is_empty() {
                println!("only in classic: {}", report.only_classic.join(", "));
            }
            if !report.only_definitive.is_empty() {
                println!("only in definitive: {}", report.only_definitive.join(", "));
            }
            Ok(())
        }
        Command::Mta { inputs, output, name, force } => {
            let report = load(&inputs)?;
            let name = name.unwrap_or_else(|| {
                output.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "definitive".into())
            });
            let plan = mta::write(&report, &output, &name, force)?;
            let applied = plan.outcomes.iter().filter(|o| o.skipped.is_none()).count();
            println!(
                "wrote {} ({applied} of {} changed fields applied; README.md lists the rest and why)",
                output.display(),
                plan.outcomes.len()
            );
            Ok(())
        }
    }
}
