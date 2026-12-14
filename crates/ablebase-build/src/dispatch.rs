//! Unified JSON/CLI/Desktop protocol dispatch for host commands + core `App`.

use std::path::{Path, PathBuf};

use ablebase_core::command::{Command, PackParams, RenderParams, SiteExportParams, SiteResumeSpec};
use ablebase_core::models::ResumeFileKind;
use ablebase_core::{App, Error, Request, Response, Result, SCHEMA_VERSION};
use ablebase_optimize::PackOptions;
use serde_json::{json, Value};

use crate::{build_resume, BuildRequest, JobSource};

/// Parse and run any protocol command (core + pack/render/site.export).
pub fn handle_request(app: &mut App, req: Request) -> Result<Value> {
    if req.schema_version != SCHEMA_VERSION {
        return Err(Error::UnsupportedSchema(req.schema_version));
    }
    let cmd = Command::parse(&req.command, &req.params)?;
    execute(app, cmd)
}

/// Envelope + exit code for CLI `ablebase json` and clap wrappers.
pub fn dispatch(app: &mut App, req: Request) -> (Response, i32) {
    let id = req.id.clone();
    Response::from_result(id, handle_request(app, req))
}

pub fn execute(app: &mut App, cmd: Command) -> Result<Value> {
    match cmd {
        Command::Pack(p) => pack(app, p),
        Command::Render(p) => render(app, p),
        Command::SiteExport(p) => site_export(app, p),
        other => app.execute(other),
    }
}

pub fn pack(app: &mut App, params: PackParams) -> Result<Value> {
    if params.job.is_some() && params.job_id.is_some() {
        return Err(Error::InvalidParams(
            "pass either job or job_id, not both".into(),
        ));
    }
    let job = match params.job {
        Some(job) => {
            if params.general && job.mode != "general" {
                return Err(Error::InvalidParams(
                    "general: true conflicts with non-general inline job".into(),
                ));
            }
            JobSource::Upsert(job)
        }
        None => JobSource::Existing {
            job_id: params.job_id,
            general: params.general,
        },
    };
    let page_target = match params.page_target {
        Some(f) => f,
        None => app.db.get_settings()?.pack.page_target,
    };
    let options = PackOptions {
        density: params.density,
        label: params.label,
        file_kind: params.file_kind,
        enforce_rules: params.enforce_rules,
        accept_matches: params.accept_matches,
        confirmed_skills: params.confirmed_skills,
    };
    let report = build_resume(
        &app.db,
        BuildRequest {
            job,
            page_target,
            selection_id: params.selection_id,
            options,
            strict_page_target: params.strict_page_target,
        },
    )?;
    Ok(serde_json::to_value(report)?)
}

pub fn render(app: &mut App, params: RenderParams) -> Result<Value> {
    let out_dir = params
        .out_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("output"));
    if params.format == ResumeFileKind::Docx {
        let d = ablebase_render::render_docx_selection(&app.db, &params.selection_id, &out_dir)?;
        return Ok(json!({
            "render_id": d.render_id,
            "docx_path": d.docx_path,
            "docx_bytes": d.docx_bytes,
            "docx_sha256": d.docx_sha256,
            "document_map": d.document_map,
        }));
    }
    let r = ablebase_render::render_selection_with_options(
        &app.db,
        &params.selection_id,
        &out_dir,
        params.no_trim,
    )?;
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

pub fn site_export(app: &mut App, params: SiteExportParams) -> Result<Value> {
    let out = Path::new(&params.out);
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

    let export = ablebase_core::site_export::write_site_export(
        &app.db,
        &json_path,
        params.include_excluded,
    )?;

    let mut exported_pdfs = Vec::new();
    for SiteResumeSpec {
        selection_id: sel_id,
        path: raw_dest,
    } in &params.resumes
    {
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
