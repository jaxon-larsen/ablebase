use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ablebase_core::api::{App, Request, Response, SCHEMA_VERSION};
use ablebase_core::{Db, Density, Error, ResumeFileKind};
use clap::{Parser, Subcommand};
use serde_json::{json, Value};

#[derive(Parser, Debug)]
#[command(name = "ablebase", about = "Evidence-grounded resume engine")]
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
enum Commands {
    /// JSON request/response envelope on stdin/stdout
    Json,
    Score {
        #[arg(long)]
        job: String,
    },
    Pack {
        #[arg(long, required_unless_present = "general")]
        job: Option<String>,
        /// Pack a general (non-JD-tailored) resume using neutral evidence scoring
        #[arg(long)]
        general: bool,
        #[arg(long)]
        pages: Option<f32>,
        #[arg(long)]
        selection: Option<String>,
        #[arg(long, value_parser = ["compact", "standard", "spacious"])]
        density: Option<String>,
        #[arg(long)]
        label: Option<String>,
        #[arg(long, value_parser = ["pdf", "docx"])]
        format: Option<String>,
    },
    Render {
        #[arg(long)]
        selection: String,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, default_value = "pdf", value_parser = ["pdf", "docx"])]
        format: String,
        /// Fail instead of trimming overflowing bullets when rendering PDF
        #[arg(long)]
        no_trim: bool,
    },
    /// Edit resume text/presentation then optionally re-render
    Edit {
        #[arg(long)]
        selection: String,
        #[arg(long)]
        target: String,
        #[arg(long)]
        scope: String,
        #[arg(long)]
        text: Option<String>,
        #[arg(long)]
        field: Option<String>,
        /// Required when --scope library mutates library evidence
        #[arg(long)]
        confirm_library: bool,
        /// Re-render resume after edit
        #[arg(long)]
        render: bool,
        #[arg(long, default_value = "pdf", value_parser = ["pdf", "docx"])]
        format: String,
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
        #[arg(long)]
        strict: bool,
    },
    /// Inspect or revert library revision history
    Revision {
        #[command(subcommand)]
        action: RevisionAction,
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
    let mut app = App::open(cli.db.as_deref())?;

    match cli.command {
        Commands::Json => {
            let mut buf = String::new();
            io::stdin().read_to_string(&mut buf)?;
            let req: Request = serde_json::from_str(&buf)?;
            let (resp, exit) = dispatch(&mut app, req);
            let mut out = serde_json::to_string_pretty(&resp)?;
            out.push('\n');
            io::stdout().write_all(out.as_bytes())?;
            Ok(ExitCode::from(exit as u8))
        }
        Commands::Score { job } => {
            let req = Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "score".into(),
                params: json!({ "job_id": job }),
            };
            let (resp, exit) = dispatch(&mut app, req);
            println!("{}", serde_json::to_string_pretty(&resp)?);
            Ok(ExitCode::from(exit as u8))
        }
        Commands::Pack {
            job,
            general,
            pages,
            selection,
            density,
            label,
            format,
        } => {
            let page_target = match pages {
                Some(p) => p,
                None => app.db.get_settings()?.pack.page_target,
            };
            let parsed_density = density.as_deref().map(parse_density).transpose()?;
            let parsed_format = format.as_deref().map(render_format).transpose()?;
            let opts = ablebase_optimize::PackOptions {
                density: parsed_density,
                label,
                file_kind: parsed_format,
            };
            let res = resolve_or_create_pack_job(&app.db, job.as_deref(), general)
                .and_then(|jid| pack_cmd(&mut app, &jid, page_target, selection.as_deref(), opts));
            print_result(res)
        }
        Commands::Render {
            selection,
            out,
            format,
            no_trim,
        } => print_result(render_cmd(
            &mut app,
            &selection,
            out.as_deref(),
            render_format(&format)?,
            no_trim,
        )),
        Commands::Edit {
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
            });
            if let Some(t) = text {
                params["text"] = json!(t);
            }
            if let Some(f) = field {
                params["field"] = json!(f);
            }
            let fmt = render_format(&format)?;
            let req = Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "resume.edit".into(),
                params,
            };
            let res = app.handle(req).and_then(|mut v| {
                if render {
                    let r = render_cmd(&mut app, &selection, out.as_deref(), fmt, false)?;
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
            let res = parse_resume_specs(&resume)
                .and_then(|specs| export_site_cmd(&mut app, &out, include_excluded, &specs));
            print_result(res)
        }
        Commands::Validate { selection, strict } => {
            let res = ablebase_core::validate::validate_selection(&app.db, &selection, strict);
            match res {
                Ok(v) => {
                    let ok = v.ok;
                    let json = serde_json::to_value(&v)?;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&Response::ok(None, json))?
                    );
                    if !ok {
                        Ok(ExitCode::from(1))
                    } else {
                        Ok(ExitCode::SUCCESS)
                    }
                }
                Err(e) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&Response::err(None, &e))?
                    );
                    Ok(ExitCode::from(e.exit_code() as u8))
                }
            }
        }
        Commands::Revision { action } => match action {
            RevisionAction::List { target, limit } => {
                let res = app
                    .db
                    .list_revisions(target.as_deref(), limit)
                    .map(|items| json!({ "items": items }));
                print_result(res)
            }
            RevisionAction::Revert { id } => {
                let res = app.db.revert_revision(id);
                print_result(res)
            }
        },
    }
}

fn print_result(res: Result<Value, Error>) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match res {
        Ok(v) => {
            println!("{}", serde_json::to_string_pretty(&Response::ok(None, v))?);
            Ok(ExitCode::SUCCESS)
        }
        Err(e) => {
            let resp = Response::err(None, &e);
            println!("{}", serde_json::to_string_pretty(&resp)?);
            Ok(ExitCode::from(e.exit_code() as u8))
        }
    }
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

fn resolve_or_create_pack_job(db: &Db, job: Option<&str>, general: bool) -> Result<String, Error> {
    if general {
        let gid = job
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("job/general")
            .to_string();
        if db.get_job(&gid).is_err() {
            db.upsert_job(ablebase_core::Job {
                id: gid.clone(),
                title: Some("General Resume".into()),
                company: None,
                source_url: None,
                jd_text: String::new(),
                mode: "general".into(),
                created_at: String::new(),
                updated_at: String::new(),
            })?;
        }
        return Ok(gid);
    }
    job.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| Error::InvalidParams("missing job_id".into()))
}

fn dispatch(app: &mut App, req: Request) -> (Response, i32) {
    let id = req.id.clone();
    let command = req.command.clone();
    match command.as_str() {
        "pack" => match pack_from_params(app, &req.params) {
            Ok(v) => (Response::ok(id, v), 0),
            Err(e) => (Response::err(id, &e), e.exit_code()),
        },
        "render" => match render_from_params(app, &req.params) {
            Ok(v) => (Response::ok(id, v), 0),
            Err(e) => (Response::err(id, &e), e.exit_code()),
        },
        "library.export" => match library_export(app, &req.params) {
            Ok(v) => (Response::ok(id, v), 0),
            Err(e) => (Response::err(id, &e), e.exit_code()),
        },
        "library.import" => match library_import(app, &req.params) {
            Ok(v) => (Response::ok(id, v), 0),
            Err(e) => (Response::err(id, &e), e.exit_code()),
        },
        "site.export" => match site_export_from_params(app, &req.params) {
            Ok(v) => (Response::ok(id, v), 0),
            Err(e) => (Response::err(id, &e), e.exit_code()),
        },
        _ => match app.handle(req) {
            Ok(v) => (Response::ok(id, v), 0),
            Err(e) => (Response::err(id, &e), e.exit_code()),
        },
    }
}

fn library_export(app: &mut App, params: &Value) -> Result<Value, Error> {
    let path = params
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| Error::InvalidParams("missing path".into()))?;
    let include_jobs = params
        .get("include_jobs")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    ablebase_core::interchange::export_zip(&app.db, Path::new(path), include_jobs)?;
    Ok(json!({ "path": path }))
}

fn library_import(app: &mut App, params: &Value) -> Result<Value, Error> {
    let path = params
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| Error::InvalidParams("missing path".into()))?;
    let mode_s = params
        .get("mode")
        .and_then(|v| v.as_str())
        .unwrap_or("merge");
    let mode = ablebase_core::interchange::ImportMode::parse(mode_s)?;
    let include_settings = params.get("include_settings").and_then(|v| v.as_bool());
    let upserted =
        ablebase_core::interchange::import_zip(&app.db, Path::new(path), mode, include_settings)?;
    Ok(json!({ "upserted": upserted }))
}

fn parse_density(value: &str) -> Result<Density, Error> {
    match value.trim().to_lowercase().as_str() {
        "compact" => Ok(Density::Compact),
        "standard" => Ok(Density::Standard),
        "spacious" => Ok(Density::Spacious),
        other => Err(Error::InvalidParams(format!(
            "density must be compact|standard|spacious, got {other}"
        ))),
    }
}

fn pack_from_params(app: &mut App, params: &Value) -> Result<Value, Error> {
    let general = params
        .get("general")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let job_opt = params.get("job_id").and_then(|v| v.as_str());
    let job_id = resolve_or_create_pack_job(&app.db, job_opt, general)?;
    let page_target = match params.get("page_target").and_then(|v| v.as_f64()) {
        Some(f) => f as f32,
        None => app.db.get_settings()?.pack.page_target,
    };
    let selection_id = params.get("selection_id").and_then(|v| v.as_str());
    let density = params
        .get("density")
        .and_then(|v| v.as_str())
        .map(parse_density)
        .transpose()?;
    let label = params
        .get("label")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let file_kind = params
        .get("file_kind")
        .and_then(|v| v.as_str())
        .map(render_format)
        .transpose()?;
    let options = ablebase_optimize::PackOptions {
        density,
        label,
        file_kind,
    };
    pack_cmd(app, &job_id, page_target, selection_id, options)
}

fn pack_cmd(
    app: &mut App,
    job_id: &str,
    page_target: f32,
    selection_id: Option<&str>,
    options: ablebase_optimize::PackOptions,
) -> Result<Value, Error> {
    let out = ablebase_optimize::pack_job_with_options(
        &app.db,
        job_id,
        page_target,
        selection_id,
        options,
    )?;
    let sid = selection_id
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("selection/{job_id}"));
    let mut sel = app.db.get_selection(&sid)?;
    let fit = if sel.presentation.file_kind == Some(ResumeFileKind::Docx) {
        None
    } else if let Some(snap) = sel.score_snapshot.take() {
        if let Ok(scores) = serde_json::from_value::<ablebase_core::ScoreResult>(snap) {
            Some(ablebase_render::fit_selection_pdf(&app.db, &sid, &scores)?)
        } else {
            None
        }
    } else {
        None
    };
    let final_sel = app.db.get_selection(&sid)?;
    let mut dropped = out.dropped;
    if let Some(ref f) = fit {
        if !f.added.is_empty() {
            let added_set: std::collections::HashSet<&str> =
                f.added.iter().map(String::as_str).collect();
            dropped.retain(|d| !added_set.contains(d.id.as_str()));
        }
        for id in &f.trimmed {
            if !dropped.iter().any(|d| d.id == *id) {
                dropped.push(ablebase_optimize::DroppedItem {
                    id: id.clone(),
                    reason: "over_budget".into(),
                });
            }
        }
    }
    Ok(json!({
        "selection_id": sid,
        "included": final_sel.included,
        "used_units": out.used_units,
        "budget_units": out.budget_units,
        "dropped": dropped,
        "trimmed": fit.as_ref().map(|f| f.trimmed.clone()).unwrap_or_default(),
        "overflow_pages": fit.as_ref().map(|f| f.overflow_pages).unwrap_or(0),
        "fill_ratio": fit.as_ref().and_then(|f| f.fill_ratio),
        "calibration_version": out.calibration_version,
        "scored": true
    }))
}

fn render_from_params(app: &mut App, params: &Value) -> Result<Value, Error> {
    let selection_id = params
        .get("selection_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| Error::InvalidParams("missing selection_id".into()))?;
    let out = params
        .get("out_dir")
        .and_then(|v| v.as_str())
        .map(Path::new);
    let format = match params.get("format") {
        None => ResumeFileKind::Pdf,
        Some(value) => render_format(
            value
                .as_str()
                .ok_or_else(|| Error::InvalidParams("format must be pdf or docx".into()))?,
        )?,
    };
    let no_trim = params
        .get("no_trim")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    render_cmd(app, selection_id, out, format, no_trim)
}

fn render_format(value: &str) -> Result<ResumeFileKind, Error> {
    match value {
        "pdf" => Ok(ResumeFileKind::Pdf),
        "docx" => Ok(ResumeFileKind::Docx),
        _ => Err(Error::InvalidParams("format must be pdf or docx".into())),
    }
}

fn render_cmd(
    app: &mut App,
    selection_id: &str,
    out: Option<&Path>,
    format: ResumeFileKind,
    no_trim: bool,
) -> Result<Value, Error> {
    let out_dir = out
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("output"));
    if format == ResumeFileKind::Docx {
        let d = ablebase_render::render_docx_selection(&app.db, selection_id, &out_dir)?;
        return Ok(json!({
            "render_id": d.render_id,
            "docx_path": d.docx_path,
            "docx_bytes": d.docx_bytes,
            "docx_sha256": d.docx_sha256,
            "document_map": d.document_map,
        }));
    }
    let r =
        ablebase_render::render_selection_with_options(&app.db, selection_id, &out_dir, no_trim)?;
    Ok(json!({
        "render_id": r.render_id,
        "pdf_path": r.pdf_path,
        "page_count": r.page_count,
        "overflow_pages": r.overflow_pages,
        "fill_ratio": r.fill_ratio,
        "trimmed": r.trimmed,
        "pdf_bytes": r.pdf_bytes,
        "pdf_sha256": r.pdf_sha256,
        "document_map": r.document_map,
        "document_map_path": r.document_map_path,
    }))
}

fn site_export_from_params(app: &mut App, params: &Value) -> Result<Value, Error> {
    let out_str = params
        .get("out")
        .and_then(|v| v.as_str())
        .ok_or_else(|| Error::InvalidParams("missing out".into()))?;
    let include_excluded = params
        .get("include_excluded")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let resumes: Vec<(String, String)> = params
        .get("resumes")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let sel = item.get("selection_id").and_then(|v| v.as_str())?;
                    let dest = item
                        .get("pdf_path")
                        .or_else(|| item.get("path"))
                        .and_then(|v| v.as_str())?;
                    Some((sel.trim().to_string(), dest.trim().to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
    export_site_cmd(app, Path::new(out_str), include_excluded, &resumes)
}

fn export_site_cmd(
    app: &mut App,
    out: &Path,
    include_excluded: bool,
    resume_specs: &[(String, String)],
) -> Result<Value, Error> {
    let is_json_file = out
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    let json_path = if is_json_file {
        out.to_path_buf()
    } else {
        out.join("src").join("data").join("ablebase.json")
    };
    let repo_base = if is_json_file {
        None
    } else {
        Some(out.to_path_buf())
    };

    let export =
        ablebase_core::site_export::write_site_export(&app.db, &json_path, include_excluded)?;

    let mut exported_pdfs = Vec::new();
    for (sel_id, raw_dest) in resume_specs {
        let dest_raw = Path::new(raw_dest);
        let dest = if dest_raw.is_relative() {
            if let Some(base) = &repo_base {
                base.join(dest_raw)
            } else {
                dest_raw.to_path_buf()
            }
        } else {
            dest_raw.to_path_buf()
        };
        let is_docx = dest
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("docx"));
        if is_docx {
            let (bytes, _) = ablebase_render::render_to_docx_file(&app.db, sel_id, &dest)?;
            let sha256 = ablebase_render::sha256_hex(
                &std::fs::read(&dest).map_err(|e| Error::Render(e.to_string()))?,
            );
            exported_pdfs.push(json!({
                "selection_id": sel_id,
                "format": "docx",
                "path": dest.display().to_string(),
                "docx_path": dest.display().to_string(),
                "docx_bytes": bytes,
                "sha256": sha256,
            }));
        } else {
            let page_count = ablebase_render::render_to_pdf_file(&app.db, sel_id, &dest)?;
            let sha256 = ablebase_render::sha256_hex(
                &std::fs::read(&dest).map_err(|e| Error::Render(e.to_string()))?,
            );
            exported_pdfs.push(json!({
                "selection_id": sel_id,
                "format": "pdf",
                "path": dest.display().to_string(),
                "pdf_path": dest.display().to_string(),
                "page_count": page_count,
                "sha256": sha256,
            }));
        }
    }

    Ok(json!({
        "json_path": json_path.display().to_string(),
        "entity_count": export.entities.len(),
        "has_profile": export.profile.is_some(),
        "pdfs": exported_pdfs,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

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
                    "file_kind": "docx"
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
}
