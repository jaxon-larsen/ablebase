use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ablebase_core::api::{App, Request, Response, SCHEMA_VERSION};
use ablebase_core::{Error, RenderParams, ResumeFileKind, SiteExportParams, SiteResumeSpec};
use clap::{Parser, Subcommand};
use serde_json::{json, Value};

#[derive(Parser, Debug)]
#[command(name = "ablebase", version, about = "Evidence-grounded resume engine")]
struct Cli {
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum RevisionAction {
    /// List recorded library revisions
    List {
        #[arg(long)]
        target: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Revert a specific library revision by id
    Revert {
        #[arg(long)]
        id: i64,
    },
}

#[derive(Subcommand, Debug)]
enum JobAction {
    /// Load one or more queued postings from a YAML/JSON file into job.upsert
    Load {
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        status: Option<String>,
    },
    /// List jobs stored in the library
    List,
}

#[derive(Subcommand, Debug)]
enum LibraryAction {
    /// Re-run open-time migrations (skill-id rewrite, settings check, and retired
    /// category_map.devops cleanup) after fixing what blocked them
    Repair,
}

#[derive(Subcommand, Debug)]
enum SelectionAction {
    /// List saved resume selections
    List,
    /// Inspect saved picks, resolved PDF document map, and unresolved bullet references
    Get {
        /// Selection id (e.g. `selection/job/acme`)
        #[arg(long)]
        id: String,
    },
    /// Include, exclude, unhide, pin, or reorder evidence in an existing selection
    Patch {
        /// Compare the printed draft before and after without saving
        #[arg(long)]
        dry_run: bool,
        /// Include entries without bullets on templates
        #[arg(long, requires = "include")]
        title_only: bool,
        /// Selection id (e.g. `selection/job/acme`)
        #[arg(long)]
        id: String,
        /// Comma-separated entity, bullet (full id or `entity:position`), or skill ids to include
        #[arg(long, value_delimiter = ',')]
        include: Option<Vec<String>>,
        /// Comma-separated entity, bullet, or skill ids to hide for this resume
        #[arg(long, value_delimiter = ',')]
        exclude: Option<Vec<String>>,
        /// Comma-separated hidden ids to restore
        #[arg(long, value_delimiter = ',')]
        unhide: Option<Vec<String>>,
        /// Comma-separated included bullet refs (full id or `entity:position`) to pin across re-packs
        #[arg(long, value_delimiter = ',')]
        pin_bullets: Option<Vec<String>>,
        /// Comma-separated included entity ids to pin across re-packs
        #[arg(long, value_delimiter = ',')]
        pin_entities: Option<Vec<String>>,
        /// Comma-separated bullet refs printed first within their entry (`--bullet-order=` clears)
        #[arg(long, value_delimiter = ',')]
        bullet_order: Option<Vec<String>>,
        /// Comma-separated entity or skill ids printed first within their section (`--entity-order=` clears)
        #[arg(long, value_delimiter = ',')]
        entity_order: Option<Vec<String>>,
    },
}

#[derive(Subcommand, Debug)]
enum HistoryAction {
    Undo {
        #[arg(long)]
        selection: String,
    },
    Redo {
        #[arg(long)]
        selection: String,
    },
}

#[derive(clap::Args, Debug, serde::Serialize)]
struct Packing {
    /// Limit automatic projects, counting protected projects first (default unlimited)
    #[arg(long)]
    max_projects: Option<usize>,
    /// Add evidence without removing current picks
    #[arg(long)]
    refill: bool,
    /// Rank automatic choices again, keeping manual placements and overrides
    #[arg(long, conflicts_with = "refill")]
    fresh: bool,
    /// How to use remaining space during generation or refill
    #[arg(long,default_value="ranked", value_parser=["ranked","existing_entries_first","none"])]
    fill_strategy: String,
    /// Omit entries with any of these tags from automatic choices
    #[arg(long, value_delimiter = ',')]
    exclude_tags: Vec<String>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Undo or redo one saved draft change
    History {
        #[command(subcommand)]
        action: HistoryAction,
    },
    /// Check for and install standalone CLI updates from ablebase-releases
    Update {
        /// Check whether a newer version is available without downloading
        #[arg(long)]
        check: bool,
        /// Install a specific version (defaults to latest)
        #[arg(long)]
        version: Option<String>,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Unified resume builder
    Resume {
        #[command(subcommand)]
        action: ResumeAction,
    },
    /// JSON request/response envelope on stdin/stdout
    #[command(
        long_about = "Read one JSON request on stdin and write the JSON response envelope to stdout.\n\
        Envelope: {\"schema_version\":2,\"id\":\"req-1\",\"command\":\"<cmd>\",\"params\":{...}}\n\
        Commands: entity.{get,list,upsert,delete,kinds}, link.{list,upsert,delete},\n\
        entry.{list,create,update}, bullet.create, preset.{list,save,delete},\n\
        job.{upsert,load,get,list}, match, score, pack, resume.build,\n\
        resume.{get,list,update,refit,duplicate,edit}, section.{add,update,remove},\n\
        placement.{add,remove}, history.{undo,redo,exports}, review.get,\n\
        render, validate, links.check, selection.{list,get,patch,evidence,apply_evidence},\n\
        revision.{list,revert}, settings.{get,set,patch,preset}, skill.set_heading,\n\
        library.{export,import,repair}, site.export, embed.{preflight,status,enable,disable,delete}."
    )]
    Json,
    /// Score library evidence against a job using explicit skill confirmation
    Score {
        /// Job id (`job/<slug>` or bare `<slug>`)
        #[arg(long)]
        job: String,
        /// Accept all: confirm every matched skill (plus any --skills)
        #[arg(long)]
        accept_matches: bool,
        /// Confirmed skill ids, comma-separated; an empty `--skills=` confirms none
        #[arg(long, value_delimiter = ',')]
        skills: Option<Vec<String>>,
    },
    /// Propose skills for a job: matched, unresolved (flagged), and unmatched JD terms
    Match {
        /// Job id (`job/<slug>` or bare `<slug>`)
        #[arg(long)]
        job: String,
    },
    /// Pack a tailored or general resume selection (run `ablebase render` to write PDF/DOCX)
    Pack {
        #[command(flatten)]
        packing: Packing,
        /// Job id (`job/<slug>` or bare `<slug>`)
        #[arg(long, required_unless_present_any = ["general","selection"])]
        job: Option<String>,
        /// Pack a general (non-JD-tailored) resume using neutral evidence scoring
        #[arg(long)]
        general: bool,
        /// Target page count (default from DB `pack.page_target`, typically 1.0)
        #[arg(long)]
        pages: Option<f32>,
        /// Selection id to create/overwrite (default: `selection/<job_id>`)
        #[arg(long)]
        selection: Option<String>,
        /// Layout density preset (`compact`, `standard`, or `spacious`)
        #[arg(long, value_parser = ["compact", "standard", "spacious"])]
        density: Option<String>,
        /// Human-readable label for this saved selection
        #[arg(long)]
        label: Option<String>,
        /// Preferred output format stored on the selection (`pdf` or `docx`; use `render` to export)
        #[arg(long, value_parser = ["pdf", "docx"])]
        format: Option<String>,
        /// Do not fail on remaining rule violations (pack still applies library rule gates)
        #[arg(long)]
        no_rules: bool,
        /// Fail on any rule violation for this build (overrides general-mode default)
        #[arg(long, conflicts_with = "no_rules")]
        enforce_rules: bool,
        /// Accept all: confirm every matched skill from `match` (plus any --skills)
        #[arg(long)]
        accept_matches: bool,
        /// Confirmed skill ids, comma-separated (unresolved and hand-added skills allowed); an
        /// empty `--skills=` confirms none
        #[arg(long, value_delimiter = ',')]
        skills: Option<Vec<String>>,
    },
    /// Render a saved selection to PDF or Word (.docx)
    Render {
        /// Check selection URLs over the network and return link warnings
        #[arg(long)]
        check_links: bool,
        /// Selection id (e.g. `selection/job/acme`)
        #[arg(long)]
        selection: String,
        /// Output directory (default `output/`) or explicit `.pdf` / `.docx` file path
        #[arg(long)]
        out: Option<PathBuf>,
        /// Output format (`pdf` or `docx`; inferred from `.docx` `--out` path when omitted)
        #[arg(long, value_parser = ["pdf", "docx"])]
        format: Option<String>,
        /// Fail instead of trimming overflowing bullets when rendering PDF
        #[arg(long)]
        no_trim: bool,
    },
    /// Edit resume text, headings, order, or overrides, then optionally re-render
    #[command(
        long_about = "Edit a saved selection (`--scope once`) or underlying library record (`--scope library --confirm-library`).\n\
        Valid --field values: text, name, skill_category, show_project_type, section_order,\n\
        bullet_order, entity_order, hidden, unhide, field_override (target `education/<id>/<field>`),\n\
        clear_field_override, density, file_kind, label."
    )]
    Edit {
        /// Preview a one-time edit without writing history or exporting a file
        #[arg(long,conflicts_with_all=["render","confirm_library"])]
        dry_run: bool,
        /// Check selection URLs over the network and return link warnings
        #[arg(long, requires = "render")]
        check_links: bool,
        /// Selection id (e.g. `selection/job/acme`)
        #[arg(long)]
        selection: String,
        /// Target id (full bullet id, `entity:position`, `entity_id`, `skill_id`, `education/<id>/<field>`, `bullet_order`, `entity_order`, etc.)
        #[arg(long)]
        target: String,
        /// Edit scope: `once` (selection-only) or `library` (mutates DB + requires --confirm-library)
        #[arg(long, value_parser = ["once", "library"])]
        scope: String,
        /// Replacement text or JSON value
        #[arg(long)]
        text: Option<String>,
        /// Field to update (inferred from `--target` when omitted)
        #[arg(long)]
        field: Option<String>,
        /// Required when --scope library mutates library evidence
        #[arg(long)]
        confirm_library: bool,
        /// Re-render resume after edit
        #[arg(long)]
        render: bool,
        /// Output format when `--render` is set (`pdf` or `docx`; inferred from `.docx` `--out` path when omitted)
        #[arg(long, value_parser = ["pdf", "docx"])]
        format: Option<String>,
        /// Output directory or file path when `--render` is set
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Export library JSON (and optional rendered PDFs/DOCX) for the portfolio site
    ExportSite {
        /// Output JSON file or portfolio repository root directory
        #[arg(long)]
        out: PathBuf,
        /// Include entities/bullets marked exclude=true
        #[arg(long)]
        include_excluded: bool,
        /// Render and copy a resume file: <selection_id>=<dest_path>
        #[arg(long)]
        resume: Vec<String>,
    },
    /// Validate a selection against configured LibrarySettings.rules
    Validate {
        #[arg(long)]
        selection: String,
        /// Report rule issues as errors (non-zero exit) instead of warnings
        #[arg(long)]
        strict: bool,
        /// Probe printed profile/project/publication URLs over HTTP
        #[arg(long)]
        check_links: bool,
    },
    /// Probe public HTTP/HTTPS links in the library or a specific selection
    CheckLinks {
        #[arg(long)]
        selection: Option<String>,
        #[arg(long)]
        include_excluded: bool,
        #[arg(long)]
        strict: bool,
    },
    /// Inspect or revert library revision history
    Revision {
        #[command(subcommand)]
        action: RevisionAction,
    },
    /// Load or list job postings
    Job {
        #[command(subcommand)]
        action: JobAction,
    },
    /// Inspect or patch saved resume selections
    Selection {
        #[command(subcommand)]
        action: SelectionAction,
    },
    /// Library maintenance
    Library {
        #[command(subcommand)]
        action: LibraryAction,
    },
}

#[derive(Subcommand, Debug)]
enum ResumeAction {
    Build {
        #[command(flatten)]
        packing: Packing,
        #[arg(long)]
        job: Option<String>,
        #[arg(long)]
        starter: Option<String>,
        #[arg(long)]
        selection: Option<String>,
        #[arg(long)]
        pages: Option<u32>,
        #[arg(long)]
        accept_matches: bool,
        #[arg(long)]
        general_skills: bool,
        #[arg(long, value_delimiter = ',')]
        skills: Option<Vec<String>>,
        #[arg(long,default_value="warn",value_parser=["warn","strict"])]
        fit_policy: String,
        #[arg(long,value_parser=["pdf","docx"])]
        format: Option<String>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("ablebase: {e}");
            ExitCode::from(1)
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode, Box<dyn std::error::Error>> {
    ablebase_core::self_update::cleanup_old_self_update_backups();

    if let Commands::Update {
        check,
        version,
        json: as_json,
    } = &cli.command
    {
        return run_cli_update(*check, version.as_deref(), *as_json);
    }

    let mut app = App::open(cli.db.as_deref())?;

    match cli.command {
        Commands::History { action } => {
            let (command, selection) = match action {
                HistoryAction::Undo { selection } => ("history.undo", selection),
                HistoryAction::Redo { selection } => ("history.redo", selection),
            };
            dispatch_print(&mut app, command, json!({"selection_id":selection}))
        }
        Commands::Resume {
            action:
                ResumeAction::Build {
                    packing,
                    job,
                    starter,
                    selection,
                    pages,
                    accept_matches,
                    general_skills,
                    skills,
                    fit_policy,
                    format,
                },
        } => dispatch_pack(
            &mut app,
            "resume.build",
            packing,
            json!({
                "job_id": job,
                "general": job.is_none(),
                "starter": starter,
                "selection_id": selection,
                "page_target": pages,
                "fit_policy": fit_policy,
                "file_kind": format,
                "accept_matches": accept_matches,
                "general_skills": general_skills,
                "confirmed_skills": skill_list(skills)
            }),
        ),
        Commands::Json => {
            let mut buf = String::new();
            io::stdin().read_to_string(&mut buf)?;
            let req: Request = serde_json::from_str(&buf)?;
            let (resp, exit) = ablebase_build::dispatch(&mut app, req);
            let mut out = serde_json::to_string_pretty(&resp)?;
            out.push('\n');
            io::stdout().write_all(out.as_bytes())?;
            Ok(ExitCode::from(exit as u8))
        }
        Commands::Score {
            job,
            accept_matches,
            skills,
        } => dispatch_print(
            &mut app,
            "score",
            json!({
                "job_id": job,
                "accept_matches": accept_matches,
                "confirmed_skills": skill_list(skills),
            }),
        ),
        Commands::Match { job } => dispatch_print(&mut app, "match", json!({ "job_id": job })),
        Commands::Pack {
            packing,
            job,
            general,
            pages,
            selection,
            density,
            label,
            format,
            no_rules,
            enforce_rules,
            accept_matches,
            skills,
        } => {
            let rule_override = if no_rules {
                Some(false)
            } else if enforce_rules {
                Some(true)
            } else {
                None
            };
            dispatch_pack(
                &mut app,
                "pack",
                packing,
                json!({
                    "job_id":job,"general":general,"page_target":pages,"selection_id":selection,
                    "density":density,"label":label,"file_kind":format,"enforce_rules":rule_override,
                    "accept_matches": accept_matches, "confirmed_skills":skill_list(skills)
                }),
            )
        }
        Commands::Render {
            check_links,
            selection,
            out,
            format,
            no_trim,
        } => {
            let effective_format = render_format(format.as_deref(), out.as_deref())?;
            let params = RenderParams {
                check_links,
                selection_id: selection,
                out_dir: out.map(|p| p.display().to_string()),
                format: effective_format,
                no_trim,
            };
            print_result(ablebase_build::render(&mut app, params))
        }
        Commands::Edit {
            dry_run,
            check_links,
            selection,
            target,
            scope,
            text,
            field,
            confirm_library,
            render,
            format,
            out,
        } => {
            let mut params = json!({
                "selection_id": selection,
                "target": target,
                "scope": scope,
                "confirm_library": confirm_library,
                "dry_run": dry_run,
            });
            if let Some(t) = text {
                params["text"] = json!(t);
            }
            if let Some(f) = field {
                params["field"] = json!(f);
            }
            // Resolve before editing so a bad --format/--out pair fails without changing anything.
            let fmt = render_format(format.as_deref(), out.as_deref())?;
            let req = Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "resume.edit".into(),
                params,
            };
            let res = ablebase_build::handle_request(&mut app, req).and_then(|mut v| {
                if render {
                    let r = ablebase_build::render(
                        &mut app,
                        RenderParams {
                            check_links,
                            selection_id: selection.clone(),
                            out_dir: out.map(|p| p.display().to_string()),
                            format: fmt,
                            no_trim: false,
                        },
                    )?;
                    if let Some(obj) = v.as_object_mut() {
                        obj.insert("render".into(), r);
                    }
                }
                Ok(v)
            });
            print_result(res)
        }
        Commands::ExportSite {
            out,
            include_excluded,
            resume,
        } => {
            let res = parse_resume_specs(&resume).map(|specs| SiteExportParams {
                out: out.display().to_string(),
                include_excluded,
                resumes: specs
                    .into_iter()
                    .map(|(selection_id, path)| SiteResumeSpec { selection_id, path })
                    .collect(),
            });
            print_result(res.and_then(|p| ablebase_build::site_export(&mut app, p)))
        }
        Commands::Validate {
            selection,
            strict,
            check_links,
        } => dispatch_check(
            &mut app,
            "validate",
            json!({
                "selection_id": selection,
                "strict": strict,
                "check_links": check_links,
            }),
        ),
        Commands::CheckLinks {
            selection,
            include_excluded,
            strict,
        } => dispatch_check(
            &mut app,
            "links.check",
            json!({
                "selection_id": selection,
                "include_excluded": include_excluded,
                "strict": strict,
            }),
        ),
        Commands::Revision { action } => match action {
            RevisionAction::List { target, limit } => {
                let mut params = json!({ "limit": limit });
                if let Some(tid) = target {
                    params["target_id"] = json!(tid);
                }
                dispatch_print(&mut app, "revision.list", params)
            }
            RevisionAction::Revert { id } => {
                dispatch_print(&mut app, "revision.revert", json!({ "id": id }))
            }
        },
        Commands::Job { action } => match action {
            JobAction::Load {
                file,
                id,
                all,
                status,
            } => {
                let mut params = json!({
                    "path": file.display().to_string(),
                    "all": all,
                });
                if let Some(lid) = id {
                    params["listing_id"] = json!(lid);
                }
                if let Some(st) = status {
                    params["status"] = json!(st);
                }
                dispatch_print(&mut app, "job.load", params)
            }
            JobAction::List => dispatch_print(&mut app, "job.list", json!({})),
        },
        Commands::Selection { action } => match action {
            SelectionAction::List => dispatch_print(&mut app, "selection.list", json!({})),
            SelectionAction::Get { id } => {
                dispatch_print(&mut app, "selection.get", json!({ "id": id }))
            }
            SelectionAction::Patch {
                id,
                dry_run,
                title_only,
                include,
                exclude,
                unhide,
                pin_bullets,
                pin_entities,
                bullet_order,
                entity_order,
            } => {
                let mut params = json!({ "id": id, "dry_run":dry_run, "title_only":title_only });
                if let Some(items) = skill_list(include) {
                    params["include"] = json!(items);
                }
                if let Some(items) = skill_list(exclude) {
                    params["exclude"] = json!(items);
                }
                if let Some(items) = skill_list(unhide) {
                    params["unhide"] = json!(items);
                }
                if let Some(items) = skill_list(pin_bullets) {
                    params["pin_bullets"] = json!(items);
                }
                if let Some(items) = skill_list(pin_entities) {
                    params["pin_entities"] = json!(items);
                }
                if let Some(items) = skill_list(bullet_order) {
                    params["bullet_order"] = json!(items);
                }
                if let Some(items) = skill_list(entity_order) {
                    params["entity_order"] = json!(items);
                }
                dispatch_print(&mut app, "selection.patch", params)
            }
        },
        Commands::Library {
            action: LibraryAction::Repair,
        } => dispatch_print(&mut app, "library.repair", json!({})),
        Commands::Update { .. } => unreachable!("handled before opening DB"),
    }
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

/// `--skills a,b` → trimmed ids; `--skills=` → an explicit empty confirmation.
fn skill_list(skills: Option<Vec<String>>) -> Option<Vec<String>> {
    skills.map(|v| {
        v.into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    })
}

fn dispatch_pack(
    app: &mut App,
    command: &str,
    packing: Packing,
    mut params: Value,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    params
        .as_object_mut()
        .unwrap()
        .extend(serde_json::to_value(packing)?.as_object().unwrap().clone());
    dispatch_print(app, command, params)
}

fn dispatch_print(
    app: &mut App,
    command: &str,
    params: Value,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let req = Request {
        schema_version: SCHEMA_VERSION,
        id: None,
        command: command.into(),
        params,
    };
    let (resp, exit) = ablebase_build::dispatch(app, req);
    println!("{}", serde_json::to_string_pretty(&resp)?);
    Ok(ExitCode::from(exit as u8))
}

fn dispatch_check(
    app: &mut App,
    command: &str,
    params: Value,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let req = Request {
        schema_version: SCHEMA_VERSION,
        id: None,
        command: command.into(),
        params,
    };
    let (resp, exit) = ablebase_build::dispatch(app, req);
    println!("{}", serde_json::to_string_pretty(&resp)?);
    if exit == 0
        && resp
            .result
            .as_ref()
            .and_then(|r| r.get("ok"))
            .and_then(Value::as_bool)
            == Some(false)
    {
        Ok(ExitCode::from(1))
    } else {
        Ok(ExitCode::from(exit as u8))
    }
}

fn print_result(res: Result<Value, Error>) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let (resp, code) = Response::from_result(None, res);
    println!("{}", serde_json::to_string_pretty(&resp)?);
    Ok(ExitCode::from(code as u8))
}

fn parse_resume_specs(specs: &[String]) -> Result<Vec<(String, String)>, Error> {
    specs
        .iter()
        .map(|spec| {
            let Some((sel_id, raw_dest)) = spec.split_once('=') else {
                return Err(Error::InvalidParams(format!(
                    "resume spec must be <selection_id>=<dest_pdf_path>, got {spec}"
                )));
            };
            Ok((sel_id.trim().to_string(), raw_dest.trim().to_string()))
        })
        .collect()
}

/// Output format for `render` and `edit --render`: explicit `--format`, else inferred from a
/// `.docx` `--out` path, else PDF. An explicit format that disagrees with a `.pdf`/`.docx`
/// `--out` extension is an error.
fn render_format(format: Option<&str>, out: Option<&Path>) -> Result<ResumeFileKind, Error> {
    let ext = out
        .filter(|p| !p.is_dir())
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| e == "pdf" || e == "docx");
    let chosen = match (format, ext.as_deref()) {
        (Some(f), Some(e)) if f != e => {
            return Err(Error::InvalidParams(format!(
                "--format {f} conflicts with --out extension .{e}; use a .{f} path, a directory, or --format {e}"
            )))
        }
        (Some(f), _) => f.to_string(),
        (None, Some(e)) => e.to_string(),
        (None, None) => "pdf".to_string(),
    };
    serde_json::from_value(json!(chosen)).map_err(|e| Error::InvalidParams(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ablebase_core::Db;

    fn dispatch(app: &mut App, req: Request) -> (Response, i32) {
        ablebase_build::dispatch(app, req)
    }

    #[test]
    fn render_format_infers_from_out_and_rejects_conflicts() {
        let kind =
            |f: Option<&str>, o: Option<&str>| render_format(f, o.map(Path::new)).map(|k| json!(k));
        assert_eq!(kind(None, None).unwrap(), json!("pdf"));
        assert_eq!(kind(None, Some("out/r.docx")).unwrap(), json!("docx"));
        assert_eq!(kind(None, Some("out/r.PDF")).unwrap(), json!("pdf"));
        assert_eq!(kind(Some("docx"), Some("out")).unwrap(), json!("docx"));
        assert_eq!(kind(Some("docx"), Some("r.docx")).unwrap(), json!("docx"));
        assert!(matches!(
            kind(Some("pdf"), Some("x.docx")),
            Err(Error::InvalidParams(_))
        ));
        assert!(matches!(
            kind(Some("docx"), Some("x.pdf")),
            Err(Error::InvalidParams(_))
        ));
    }

    #[test]
    fn json_pack_supports_general_without_job_id() {
        std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
        let mut app = App {
            db: Db::open_in_memory().unwrap(),
        };
        let req = Request {
            schema_version: SCHEMA_VERSION,
            id: Some("g1".into()),
            command: "pack".into(),
            params: json!({ "general": true }),
        };
        let (resp, exit) = dispatch(&mut app, req);
        assert_eq!(exit, 0);
        assert!(resp.ok);
        assert_eq!(
            resp.result.as_ref().unwrap()["selection_id"],
            "selection/job/general"
        );
    }

    #[test]
    fn json_pack_options_docx_hash_validate_and_revisions_work() {
        std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
        let tmp = tempfile::tempdir().unwrap();
        let mut app = App {
            db: Db::open_in_memory().unwrap(),
        };
        app.db
            .upsert_profile(ablebase_core::Profile {
                id: "profile".into(),
                full_name: "CLI Tester".into(),
                headline: None,
                email: None,
                phone: None,
                location: None,
                links: json!({}),
                summary: None,
                updated_at: String::new(),
            })
            .unwrap();
        app.db
            .upsert_skill(ablebase_core::Skill {
                id: "skills/languages/rust".into(),
                name: "Rust".into(),
                category: Some("languages".into()),
                skill_kind: "skill".into(),
                years: None,
                started: None,
                notes: None,
                keywords: vec!["rust".into()],
                tags: vec![],
                aliases: vec![],
                case_sensitive: false,
                needs_context: vec![],
                exclude: false,
                exclude_from_portfolio: None,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();
        app.db
            .upsert_job(ablebase_core::Job {
                id: "job/cli".into(),
                title: Some("Rust Dev".into()),
                company: None,
                source_url: None,
                jd_text: "Requirements: Rust".into(),
                mode: "job".into(),
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();

        let (pack_resp, exit) = dispatch(
            &mut app,
            Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "pack".into(),
                params: json!({
                    "job_id": "job/cli",
                    "density": "compact",
                    "label": "Compact Draft",
                    "file_kind": "docx",
                    "accept_matches": true
                }),
            },
        );
        assert_eq!(exit, 0);
        assert!(pack_resp.ok);

        let (render_resp, exit) = dispatch(
            &mut app,
            Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "render".into(),
                params: json!({
                    "selection_id": "selection/job/cli",
                    "out_dir": tmp.path().to_string_lossy(),
                    "format": "docx"
                }),
            },
        );
        assert_eq!(exit, 0);
        let r = render_resp.result.unwrap();
        assert_eq!(r["render_id"], "render/selection/job/cli:docx");
        assert_eq!(r["docx_sha256"].as_str().unwrap().len(), 64);

        let (val_resp, exit) = dispatch(
            &mut app,
            Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "validate".into(),
                params: json!({ "selection_id": "selection/job/cli", "strict": false }),
            },
        );
        assert_eq!(exit, 0);
        assert_eq!(val_resp.result.unwrap()["ok"], true);
    }

    #[test]
    fn pack_and_render_prints_named_go_docker_git_over_incidental_skills() {
        std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
        let tmp = tempfile::tempdir().unwrap();
        let mut app = App {
            db: Db::open_in_memory().unwrap(),
        };
        let mut settings = ablebase_core::LibrarySettings::preset("tech-starter").unwrap();
        settings.rules = ablebase_core::RulesSettings {
            require_evidence: true,
            max_skills_per_heading: Some(10),
            detect_duplicate_skills: true,
            min_course_number: Some(3000),
            enforce_rules: true,
            ..Default::default()
        };
        app.db.upsert_settings(&settings).unwrap();
        app.db
            .upsert_profile(ablebase_core::Profile {
                id: "profile".into(),
                full_name: "Skill Choice Tester".into(),
                headline: None,
                email: None,
                phone: None,
                location: None,
                links: json!({}),
                summary: None,
                updated_at: String::new(),
            })
            .unwrap();
        app.db
            .upsert_experience(ablebase_core::Experience {
                id: "experience/swe".into(),
                title: "Software Engineer Intern".into(),
                organization: "Acme".into(),
                location: None,
                start_date: Some("2025-05".into()),
                end_date: Some("present".into()),
                employment_type: None,
                notes: None,
                keywords: vec![
                    "python".into(),
                    "go".into(),
                    "sql".into(),
                    "postgresql".into(),
                    "docker".into(),
                    "git".into(),
                    "linux".into(),
                    "pytest".into(),
                    "aws".into(),
                ],
                tags: vec![],
                exclude: false,
                exclude_from_portfolio: None,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();
        for pos in 0..8 {
            app.db
                .upsert_bullet(ablebase_core::Bullet {
                    id: format!("experience/swe:{pos}"),
                    entity_id: "experience/swe".into(),
                    entity_kind: "experience".into(),
                    position: pos,
                    text: format!(
                        "Built backend APIs and automated test pipelines in Python and Go ({pos})."
                    ),
                    exclude: false,
                    exclude_from_portfolio: None,
                })
                .unwrap();
        }

        let required_skills = [
            ("skills/languages/python", "Python", "languages"),
            ("skills/languages/go", "Go", "languages"),
            ("skills/languages/sql", "SQL", "languages"),
            ("tools/databases/postgresql", "PostgreSQL", "databases"),
            ("tools/developer-tools/docker", "Docker", "developer-tools"),
            ("tools/developer-tools/git", "Git", "developer-tools"),
            ("tools/platforms/linux", "Linux", "platforms"),
            ("tools/developer-tools/pytest", "Pytest", "developer-tools"),
            ("tools/platforms/aws", "AWS", "platforms"),
        ];
        let noise_skills = [
            (
                "tools/developer-tools/cmake",
                "CMake",
                "developer-tools",
                vec!["build automation", "c++"],
            ),
            (
                "tools/analytics/matplotlib",
                "Matplotlib",
                "analytics",
                vec!["python", "plotting"],
            ),
            (
                "tools/analytics/pandas",
                "Pandas",
                "analytics",
                vec!["python", "sql"],
            ),
            (
                "skills/languages/powershell",
                "PowerShell",
                "languages",
                vec!["automation", "scripting"],
            ),
            (
                "tools/editors-agents/neovim",
                "Neovim",
                "tools",
                vec!["automation", "linux", "git"],
            ),
        ];

        for (id, name, cat) in required_skills {
            app.db
                .upsert_skill(ablebase_core::Skill {
                    id: id.into(),
                    name: name.into(),
                    category: Some(cat.into()),
                    skill_kind: "skill".into(),
                    years: None,
                    started: None,
                    notes: None,
                    keywords: vec![],
                    tags: vec![],
                    aliases: vec![],
                    case_sensitive: false,
                    needs_context: vec![],
                    exclude: false,
                    exclude_from_portfolio: None,
                    sort_hint: 0,
                    created_at: String::new(),
                    updated_at: String::new(),
                })
                .unwrap();
            app.db
                .upsert_entity_link(ablebase_core::EntityLink {
                    from_id: id.into(),
                    to_id: "experience/swe".into(),
                    rel: "skills".into(),
                })
                .unwrap();
        }
        for (id, name, cat, kws) in noise_skills {
            app.db
                .upsert_skill(ablebase_core::Skill {
                    id: id.into(),
                    name: name.into(),
                    category: Some(cat.into()),
                    skill_kind: "tool".into(),
                    years: None,
                    started: None,
                    notes: Some("Automated Python engineering tool".into()),
                    keywords: kws.into_iter().map(str::to_string).collect(),
                    tags: vec![],
                    aliases: vec![],
                    case_sensitive: false,
                    needs_context: vec![],
                    exclude: false,
                    exclude_from_portfolio: None,
                    sort_hint: 0,
                    created_at: String::new(),
                    updated_at: String::new(),
                })
                .unwrap();
            app.db
                .upsert_entity_link(ablebase_core::EntityLink {
                    from_id: id.into(),
                    to_id: "experience/swe".into(),
                    rel: "skills".into(),
                })
                .unwrap();
        }

        app.db
            .upsert_job(ablebase_core::Job {
                id: "job/posting".into(),
                title: Some("Software Engineer".into()),
                company: None,
                source_url: None,
                jd_text: "Requirements: Python, Go, SQL, PostgreSQL, Docker, Git, Linux, Pytest, and AWS with automated testing.".into(),
                mode: "job".into(),
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();

        let (pack_resp, exit) = dispatch(
            &mut app,
            Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "pack".into(),
                params: json!({ "job_id": "job/posting", "page_target": 1.0, "accept_matches": true }),
            },
        );
        assert_eq!(exit, 0);
        assert!(pack_resp.ok);

        let (render_resp, exit) = dispatch(
            &mut app,
            Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "render".into(),
                params: json!({
                    "selection_id": "selection/job/posting",
                    "out_dir": tmp.path().to_string_lossy(),
                    "format": "pdf"
                }),
            },
        );
        assert_eq!(exit, 0);
        let doc_map = render_resp.result.unwrap()["document_map"]
            .as_array()
            .unwrap()
            .clone();
        let printed_skills: Vec<&str> = doc_map
            .iter()
            .filter(|b| b["kind"] == "skill")
            .filter_map(|b| b["text"].as_str())
            .collect();
        for expected in [
            "Go",
            "Docker",
            "Git",
            "Linux",
            "SQL",
            "Python",
            "PostgreSQL",
            "Pytest",
            "AWS",
        ] {
            assert!(
                printed_skills.contains(&expected),
                "expected '{expected}' to be printed; got {printed_skills:?}"
            );
        }
    }

    #[test]
    fn pack_no_rules_keeps_heading_caps_and_evidence_gates() {
        std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
        let tmp = tempfile::tempdir().unwrap();
        let mut app = App {
            db: Db::open_in_memory().unwrap(),
        };
        let mut settings = ablebase_core::LibrarySettings::preset("tech-starter").unwrap();
        settings.rules = ablebase_core::RulesSettings {
            require_evidence: true,
            max_skills_per_heading: Some(1),
            detect_duplicate_skills: true,
            min_course_number: Some(3000),
            enforce_rules: true,
            ..Default::default()
        };
        app.db.upsert_settings(&settings).unwrap();
        app.db
            .upsert_profile(ablebase_core::Profile {
                id: "profile".into(),
                full_name: "Rule Override Tester".into(),
                headline: None,
                email: None,
                phone: None,
                location: None,
                links: json!({}),
                summary: None,
                updated_at: String::new(),
            })
            .unwrap();
        for (id, name) in [
            ("skills/languages/rust", "Rust"),
            ("skills/languages/go", "Go"),
            ("skills/languages/python", "Python"),
        ] {
            app.db
                .upsert_skill(ablebase_core::Skill {
                    id: id.into(),
                    name: name.into(),
                    category: Some("languages".into()),
                    skill_kind: "skill".into(),
                    years: None,
                    started: None,
                    notes: None,
                    keywords: vec![],
                    tags: vec![],
                    aliases: vec![],
                    case_sensitive: false,
                    needs_context: vec![],
                    exclude: false,
                    exclude_from_portfolio: None,
                    sort_hint: 0,
                    created_at: String::new(),
                    updated_at: String::new(),
                })
                .unwrap();
        }
        app.db
            .upsert_experience(ablebase_core::Experience {
                id: "experience/evidence".into(),
                title: "Engineer".into(),
                organization: "Acme".into(),
                location: None,
                start_date: Some("2024-01".into()),
                end_date: None,
                employment_type: None,
                notes: None,
                keywords: vec![],
                tags: vec![],
                exclude: false,
                exclude_from_portfolio: None,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();
        for sid in [
            "skills/languages/rust",
            "skills/languages/go",
            "skills/languages/python",
        ] {
            app.db
                .upsert_entity_link(ablebase_core::EntityLink {
                    from_id: sid.into(),
                    to_id: "experience/evidence".into(),
                    rel: "skills".into(),
                })
                .unwrap();
        }
        app.db
            .upsert_job(ablebase_core::Job {
                id: "job/override".into(),
                title: Some("Systems".into()),
                company: None,
                source_url: None,
                jd_text: "Requirements: Rust, Go, Python".into(),
                mode: "job".into(),
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();

        // enforce_rules=false only softens validate severity: per-heading caps (when set),
        // evidence, duplicates, and the course floor all still gate pack.
        let (pack_resp, exit) = dispatch(
            &mut app,
            Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "pack".into(),
                params: json!({
                    "job_id": "job/override",
                    "enforce_rules": false,
                    "accept_matches": true,
                }),
            },
        );
        assert_eq!(exit, 0);
        let skills = pack_resp.result.as_ref().unwrap()["included"]["skills"]
            .as_array()
            .unwrap();
        assert_eq!(
            skills.len(),
            1,
            "heading cap must gate even when enforce_rules=false: {skills:?}"
        );

        let (val_resp, exit) = dispatch(
            &mut app,
            Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "validate".into(),
                params: json!({ "selection_id": "selection/job/override", "strict": false }),
            },
        );
        assert_eq!(exit, 0);
        let val = val_resp.result.unwrap();
        assert_eq!(val["ok"], true);
        assert_eq!(val["enforced"], false);
        assert!(val["warnings"].as_array().unwrap().is_empty());

        // Evidence/duplicate gates still surface as advisory warnings when enforce_rules=false.
        app.db
            .upsert_skill(ablebase_core::Skill {
                id: "skills/languages/unlinked".into(),
                name: "Elixir".into(),
                category: Some("languages".into()),
                skill_kind: "skill".into(),
                years: None,
                started: None,
                notes: None,
                keywords: vec![],
                tags: vec![],
                aliases: vec![],
                case_sensitive: false,
                needs_context: vec![],
                exclude: false,
                exclude_from_portfolio: None,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();
        let mut sel = app.db.get_selection("selection/job/override").unwrap();
        sel.included.skills.push("skills/languages/unlinked".into());
        app.db.upsert_selection(sel).unwrap();
        let (val_resp, exit) = dispatch(
            &mut app,
            Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "validate".into(),
                params: json!({ "selection_id": "selection/job/override", "strict": false }),
            },
        );
        assert_eq!(exit, 0);
        let val = val_resp.result.unwrap();
        assert_eq!(val["ok"], true);
        let warnings = val["warnings"].as_array().unwrap();
        assert!(
            warnings.iter().any(|w| w["code"] == "unlinked_skill"),
            "expected unlinked_skill advisory warning: {warnings:?}"
        );
        // --strict (or enforce_rules) turns advisory issues into errors; heading caps also apply.
        let (strict_resp, _) = dispatch(
            &mut app,
            Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "validate".into(),
                params: json!({ "selection_id": "selection/job/override", "strict": true }),
            },
        );
        let strict_val = strict_resp.result.unwrap();
        assert_eq!(strict_val["ok"], false);
        assert_eq!(strict_val["enforced"], true);
        let errors = strict_val["errors"].as_array().unwrap();
        assert!(
            errors.iter().any(|e| e["code"] == "unlinked_skill"),
            "expected unlinked_skill error under --strict: {errors:?}"
        );
        assert!(
            errors.iter().any(|e| e["code"] == "max_skills_per_heading"),
            "expected heading-cap error under --strict: {errors:?}"
        );

        let (render_resp, exit) = dispatch(
            &mut app,
            Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "render".into(),
                params: json!({
                    "selection_id": "selection/job/override",
                    "out_dir": tmp.path().to_string_lossy(),
                    "format": "pdf"
                }),
            },
        );
        assert_eq!(exit, 0);
        assert!(render_resp.ok);

        // Library settings remain strict.
        assert!(app.db.get_settings().unwrap().rules.enforce_rules);
    }

    #[test]
    fn json_links_check_reports_broken_and_reachable() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 512];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let status = if path == "/ok" {
                    "HTTP/1.1 200 OK"
                } else {
                    "HTTP/1.1 404 Not Found"
                };
                let _ = stream.write_all(
                    format!("{status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .as_bytes(),
                );
            }
        });
        let base = format!("http://{addr}");
        let mut app = App {
            db: Db::open_in_memory().unwrap(),
        };
        app.db
            .upsert_profile(ablebase_core::Profile {
                id: "profile".into(),
                full_name: "Web Checker".into(),
                headline: None,
                email: None,
                phone: None,
                location: None,
                links: json!({
                    "website": format!("{base}/ok"),
                    "github": format!("{base}/dead"),
                }),
                summary: None,
                updated_at: String::new(),
            })
            .unwrap();
        let (resp, exit) = dispatch(
            &mut app,
            Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "links.check".into(),
                params: json!({}),
            },
        );
        assert_eq!(exit, 0);
        let r = resp.result.unwrap();
        assert_eq!(r["ok"], false);
        assert_eq!(r["checked"], 2);
        assert_eq!(r["broken"], 1);
    }
}
