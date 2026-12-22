use ablebase_core::{Error, Response, SCHEMA_VERSION};
use clap::{Args, Parser, Subcommand};
use serde_json::{json, Map, Value};
use std::{
    io::{self, Read},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    name = "ablebase",
    version,
    about = "Build and edit résumés in a local evidence library"
)]
struct Cli {
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Read one API 3 request from standard input
    #[command(
        long_about = r#"Example: {"schema_version":3,"command":"library.info","params":{}}

library.info library.create library.upgrade library.retain_reader library.restore library.backup entry.create entry.update entry.get entry.list entry.delete entry.link entry.unlink resume.save_evidence resume.match resume.score resume.build library.settings template.list template.get template.save template.delete template.sections resume.create resume.refill resume.refit resume.evidence resume.edit resume.review resume.acknowledge resume.preview resume.export resume.undo resume.redo resume.list resume.exports resume.delete resume.duplicate resume.get library.open library.revisions library.revert portfolio.export embed.status embed.enable embed.disable embed.delete embed.preflight"#
    )]
    Json,
    /// Check for or install a CLI release
    Update {
        #[arg(long)]
        check: bool,
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// create, info, open, upgrade, retain-reader, restore, settings, backup, revisions, revert
    Library(Operation),
    /// create, update, get, list, delete, link, unlink
    Entry(Operation),
    /// list, get, sections, save, delete
    Template(Operation),
    /// create, match, score, build, list, get, duplicate, delete, evidence, edit, save-evidence, undo, redo, refill, refit, preview, review, acknowledge, export, exports
    Resume(Operation),
    /// export
    Portfolio(Operation),
    /// status, enable, disable, preflight, delete
    Embed(Operation),
}

#[derive(Args)]
struct Operation {
    operation: String,
    /// API 3 params object for nested values, e.g. edits or sections
    #[arg(long, conflicts_with = "params_file")]
    params: Option<String>,
    #[arg(long)]
    params_file: Option<PathBuf>,
    #[arg(long)]
    resume_id: Option<String>,
    #[arg(long)]
    entry_id: Option<String>,
    #[arg(long)]
    template_id: Option<String>,
    #[arg(long)]
    section_id: Option<String>,
    #[arg(long)]
    parent_id: Option<String>,
    #[arg(long)]
    expected_revision: Option<u64>,
    #[arg(long)]
    label: Option<String>,
    #[arg(long)]
    kind: Option<String>,
    #[arg(long)]
    name: Option<String>,
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    organization: Option<String>,
    #[arg(long)]
    text: Option<String>,
    #[arg(long)]
    path: Option<PathBuf>,
    #[arg(long)]
    destination: Option<PathBuf>,
    #[arg(long)]
    reader: Option<PathBuf>,
    #[arg(long)]
    recovery_dir: Option<PathBuf>,
    #[arg(long)]
    preview_id: Option<String>,
    #[arg(long)]
    confirm: bool,
    #[arg(long)]
    mode: Option<String>,
    #[arg(long)]
    format: Option<String>,
    /// Whole pages, 0 for unlimited
    #[arg(long)]
    page_target: Option<f64>,
    #[arg(long, conflicts_with = "posting_file")]
    posting: Option<String>,
    #[arg(long)]
    posting_file: Option<PathBuf>,
    /// Comma-separated confirmed IDs. --skills= confirms none.
    #[arg(long)]
    skills: Option<String>,
    #[arg(long)]
    accept_matches: bool,
    #[arg(long)]
    strict_fit: bool,
    #[arg(long)]
    check_links: bool,
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    apply: bool,
    #[arg(long)]
    tier: Option<String>,
}

impl Operation {
    fn request(self, group: &str) -> ablebase_core::Result<Vec<u8>> {
        let raw = match self.params_file {
            Some(path) => Some(
                std::fs::read_to_string(path).map_err(|e| Error::InvalidParams(e.to_string()))?,
            ),
            None => self.params,
        };
        let mut params: Map<String, Value> = serde_json::from_str(raw.as_deref().unwrap_or("{}"))
            .map_err(|e| Error::InvalidParams(e.to_string()))?;
        let mut add = |key: &str, value: Value| {
            if params.insert(key.into(), value).is_some() {
                Err(Error::InvalidParams(format!("duplicate parameter {key}")))
            } else {
                Ok(())
            }
        };
        macro_rules! options { ($($name:ident),*)=>{$(if let Some(v)=self.$name {add(stringify!($name),json!(v))?;})*}; }
        options!(
            resume_id,
            entry_id,
            template_id,
            section_id,
            parent_id,
            expected_revision,
            label,
            kind,
            name,
            title,
            organization,
            text,
            path,
            destination,
            reader,
            recovery_dir,
            preview_id,
            mode,
            format,
            posting,
            tier
        );
        if let Some(v) = self.page_target {
            add("page_target", json!(ablebase_core::template::pages(v)?))?;
        }
        if let Some(path) = self.posting_file {
            add("posting", json!({"path":path}))?;
        }
        if let Some(ids) = self.skills {
            let list = if ids.is_empty() {
                vec![]
            } else {
                ids.split(',').map(str::trim).collect()
            };
            add("confirmed_skills", json!(list))?;
        }
        for (k, b) in [
            ("confirm", self.confirm),
            ("accept_matches", self.accept_matches),
            ("strict_fit", self.strict_fit),
            ("dry_run", self.dry_run),
            ("apply", self.apply),
            ("check_links", self.check_links),
        ] {
            if b {
                add(k, json!(true))?;
            }
        }
        if self.operation.contains('_') {
            return Err(Error::InvalidParams(
                "use hyphenated operation names".into(),
            ));
        }
        let command = format!("{group}.{}", self.operation.replace('-', "_"));
        Ok(serde_json::to_vec(
            &json!({"schema_version":SCHEMA_VERSION,"command":command,"params":params}),
        )?)
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let input = match cli.command {
        Commands::Update {
            check,
            version,
            json,
        } => {
            return run_cli_update(check, version.as_deref(), json).unwrap_or_else(|e| {
                eprintln!("ablebase: {e}");
                ExitCode::FAILURE
            })
        }
        Commands::Json => {
            let mut input = Vec::new();
            io::stdin()
                .read_to_end(&mut input)
                .map(|_| input)
                .map_err(|e| Error::InvalidParams(e.to_string()))
        }
        Commands::Library(op) => op.request("library"),
        Commands::Entry(op) => op.request("entry"),
        Commands::Resume(op) => op.request("resume"),
        Commands::Template(op) => op.request("template"),
        Commands::Portfolio(op) => op.request("portfolio"),
        Commands::Embed(op) => op.request("embed"),
    };
    let (body, code) = match input {
        Ok(bytes) => ablebase_build::dispatch_json(&bytes, cli.db.as_deref()),
        Err(e) => Response::from_result(None, Err(e)),
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&body).expect("serializable response")
    );
    ExitCode::from(code as u8)
}
fn run_cli_update(
    check_only: bool,
    version: Option<&str>,
    as_json: bool,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let current = env!("CARGO_PKG_VERSION");
    if check_only {
        let info = ablebase_core::self_update::check_cli_update(current)?;
        if as_json {
            println!("{}", serde_json::to_string_pretty(&info)?);
        } else if info.update_available {
            println!(
                "Update available: {} -> {} ({})",
                info.current_version, info.latest_version, info.artifact_name
            );
        } else {
            println!("ablebase {} is up to date.", info.current_version);
        }
        return Ok(ExitCode::SUCCESS);
    }

    let exe = std::env::current_exe()?;
    let outcome = ablebase_core::self_update::install_cli_update(&exe, current, version)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&outcome)?);
    } else if outcome.updated {
        println!(
            "Updated ablebase {} -> {} at {}",
            outcome.previous_version, outcome.updated_version, outcome.cli_path
        );
    } else {
        println!(
            "ablebase {} ({})",
            outcome.previous_version,
            outcome.skipped_reason.as_deref().unwrap_or("no changes")
        );
    }
    Ok(ExitCode::SUCCESS)
}
