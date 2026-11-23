use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use serde_json::{json, Value};
use skillsbase_core::api::{App, Request, Response};
use skillsbase_core::{Config, Error};

#[derive(Parser, Debug)]
#[command(name = "skillsbase", about = "Evidence-grounded resume engine")]
struct Cli {
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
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
        #[arg(long)]
        job: String,
        #[arg(long)]
        pages: Option<f32>,
        #[arg(long)]
        selection: Option<String>,
    },
    Render {
        #[arg(long)]
        selection: String,
        #[arg(long)]
        out: Option<PathBuf>,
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
        /// Re-render PDF after edit
        #[arg(long)]
        render: bool,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// One-shot import from legacy Documents/skillsbase content/ YAML (lossy)
    MigrateLegacy {
        #[arg(long)]
        from: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("skillsbase: {e}");
            ExitCode::from(1)
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let config = Config::load().unwrap_or_default();
    let mut app = App::open(config, cli.db.as_deref())?;

    match cli.command {
        Commands::Json => {
            let mut buf = String::new();
            io::stdin().read_to_string(&mut buf)?;
            let req: Request = serde_json::from_str(&buf)?;
            let id = req.id.clone();
            let (resp, exit) = dispatch(&mut app, req);
            let mut out = serde_json::to_string_pretty(&resp)?;
            out.push('\n');
            io::stdout().write_all(out.as_bytes())?;
            let _ = id;
            Ok(ExitCode::from(exit as u8))
        }
        Commands::Score { job } => {
            let req = Request {
                schema_version: 0,
                id: None,
                command: "score".into(),
                params: json!({ "job_id": job }),
            };
            sugar_print(&mut app, req)
        }
        Commands::Pack {
            job,
            pages,
            selection,
        } => {
            let page_target = pages.unwrap_or(app.config.pack.page_target);
            match pack_cmd(&mut app, &job, page_target, selection.as_deref()) {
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
        Commands::Render { selection, out } => {
            match render_cmd(&mut app, &selection, out.as_deref()) {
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
        Commands::Edit {
            selection,
            target,
            scope,
            text,
            field,
            render,
            out,
        } => {
            let mut params = json!({
                "selection_id": selection,
                "target": target,
                "scope": scope,
            });
            if let Some(t) = text {
                params["text"] = json!(t);
            }
            if let Some(f) = field {
                params["field"] = json!(f);
            }
            let req = Request {
                schema_version: 0,
                id: None,
                command: "resume.edit".into(),
                params,
            };
            match app.handle(req) {
                Ok(mut v) => {
                    if render {
                        match render_cmd(&mut app, &selection, out.as_deref()) {
                            Ok(r) => {
                                if let Some(obj) = v.as_object_mut() {
                                    obj.insert("render".into(), r);
                                }
                            }
                            Err(e) => {
                                let resp = Response::err(None, &e);
                                println!("{}", serde_json::to_string_pretty(&resp)?);
                                return Ok(ExitCode::from(e.exit_code() as u8));
                            }
                        }
                    }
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
        Commands::MigrateLegacy { from } => {
            let content = if from.join("content").is_dir() {
                from.join("content")
            } else {
                from
            };
            match skillsbase_core::migrate::migrate_legacy_content(&app.db, &content) {
                Ok(report) => {
                    let v = json!({
                        "upserted": report.upserted,
                        "skipped": report.skipped.len(),
                        "warnings": report.warnings.len(),
                        "skipped_sample": report.skipped.iter().take(10).collect::<Vec<_>>(),
                        "warning_sample": report.warnings.iter().take(10).collect::<Vec<_>>(),
                    });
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
    }
}

fn sugar_print(app: &mut App, req: Request) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let (resp, exit) = dispatch(app, req);
    println!("{}", serde_json::to_string_pretty(&resp)?);
    Ok(ExitCode::from(exit as u8))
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
    skillsbase_core::interchange::export_zip(&app.db, Path::new(path), include_jobs)?;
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
    let mode = skillsbase_core::interchange::ImportMode::parse(mode_s)?;
    let upserted = skillsbase_core::interchange::import_zip(&app.db, Path::new(path), mode)?;
    Ok(json!({ "upserted": upserted }))
}

fn pack_from_params(app: &mut App, params: &Value) -> Result<Value, Error> {
    let job_id = params
        .get("job_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| Error::InvalidParams("missing job_id".into()))?;
    let page_target = params
        .get("page_target")
        .and_then(|v| v.as_f64())
        .map(|f| f as f32)
        .unwrap_or(app.config.pack.page_target);
    let selection_id = params.get("selection_id").and_then(|v| v.as_str());
    pack_cmd(app, job_id, page_target, selection_id)
}

fn pack_cmd(
    app: &mut App,
    job_id: &str,
    page_target: f32,
    selection_id: Option<&str>,
) -> Result<Value, Error> {
    let out = skillsbase_optimize::pack_job(&app.db, job_id, page_target, selection_id)?;
    let sid = selection_id
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("selection/{job_id}"));
    Ok(json!({
        "selection_id": sid,
        "included": out.included,
        "used_units": out.used_units,
        "budget_units": out.budget_units,
        "dropped": out.dropped,
        "calibration_version": out.calibration_version,
        "scored": true
    }))
}

fn render_from_params(app: &mut App, params: &Value) -> Result<Value, Error> {
    let selection_id = params
        .get("selection_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| Error::InvalidParams("missing selection_id".into()))?;
    let out = params.get("out_dir").and_then(|v| v.as_str()).map(Path::new);
    render_cmd(app, selection_id, out)
}

fn render_cmd(app: &mut App, selection_id: &str, out: Option<&Path>) -> Result<Value, Error> {
    let out_dir = out
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("output"));
    let template = app.config.render.template.clone();
    let prefs = app.config.render.presentation.clone();
    let r = skillsbase_render::render_selection(
        &app.db,
        selection_id,
        &out_dir,
        &template,
        &prefs,
    )?;
    Ok(json!({
        "render_id": r.render_id,
        "pdf_path": r.pdf_path,
        "page_count": r.page_count,
        "pdf_bytes": r.pdf_bytes,
        "document_map": r.document_map,
        "document_map_path": r.document_map_path,
    }))
}
