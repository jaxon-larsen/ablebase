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
    if let Some(value) = req.params.get("dry_run") {
        if value
            .as_bool()
            .ok_or_else(|| Error::InvalidParams("dry_run must be boolean".into()))?
        {
            return crate::preview::preview(app, req);
        }
    }
    let name = req.command.as_str();
    if matches!(
        name,
        "entry.list"
            | "entry.create"
            | "entry.update"
            | "bullet.create"
            | "preset.list"
            | "preset.save"
            | "preset.delete"
            | "resume.get"
            | "resume.list"
            | "resume.update"
            | "resume.refit"
            | "resume.duplicate"
            | "section.add"
            | "section.remove"
            | "section.update"
            | "placement.add"
            | "placement.remove"
            | "history.undo"
            | "history.redo"
            | "history.exports"
            | "review.get"
    ) {
        return app
            .db
            .with_immediate_tx(|| crate::editor::handle(&app.db, name, &req.params));
    }
    let mut cmd = Command::parse(name, &req.params)?;
    if let Command::Pack(ref mut params) = cmd {
        resolve_pack_defaults(app, params, name == "resume.build")?;
    }
    execute(app, cmd)
}

// Resolve implicit selection IDs as well as named ones before picking a starter
// or page target. Re-measuring a saved draft must not reset its layout.
fn resolve_pack_defaults(app: &App, params: &mut PackParams, builder: bool) -> Result<()> {
    if params.fresh && params.refill {
        return Err(Error::InvalidParams("choose either fresh or refill".into()));
    }
    let job = if let Some(job) = &params.job {
        Some(job.id.clone())
    } else if params.general {
        Some(
            params
                .job_id
                .clone()
                .unwrap_or_else(|| "job/general".into()),
        )
    } else {
        params
            .job_id
            .as_deref()
            .map(|id| app.db.resolve_job_id(id))
            .transpose()?
    };
    let id = params
        .selection_id
        .clone()
        .or_else(|| job.as_ref().map(|id| format!("selection/{id}")));
    let saved = match id.as_deref().map(|id| app.db.get_selection(id)).transpose() {
        Err(Error::NotFound(_)) => None,
        other => other?,
    };
    if let Some(sel) = &saved {
        let use_saved_job =
            params.job_id.is_none() && params.job.is_none() && params.selection_id.is_some();
        if use_saved_job {
            params.job_id = Some(sel.job_id.clone());
            params.general = false;
        }
        if !params.fresh || params.starter.is_none() {
            params.page_target.get_or_insert(sel.page_target);
        }
        if !params.fresh
            && !params.accept_matches
            && params.confirmed_skills.is_none()
            && params.selection_id.is_some()
            && (use_saved_job || job.as_deref() == Some(sel.job_id.as_str()))
        {
            params.confirmed_skills = sel.confirmed_skills.clone();
        }
    } else if builder && params.starter.is_none() {
        params.starter = Some("professional".into());
    }
    if params.page_target.is_none() {
        if let Some(key) = params.starter.as_deref() {
            params.page_target =
                Some(ablebase_core::builder::resolve_starter(&app.db, key)?.1 as f32);
        }
    }
    Ok(())
}

/// Envelope + exit code for CLI `ablebase json` and clap wrappers.
pub fn dispatch(app: &mut App, req: Request) -> (Response, i32) {
    let id = req.id.clone();
    Response::from_result(id, handle_request(app, req))
}

pub fn execute(app: &mut App, cmd: Command) -> Result<Value> {
    match cmd {
        Command::SelectionGet(params) => {
            let sel = app.db.get_selection(&params.id)?;
            let map = ablebase_render::selection_document_map(&app.db, &sel)?;
            let known: std::collections::HashSet<_> = app
                .db
                .list_bullets(None)?
                .into_iter()
                .map(|b| b.id)
                .collect();
            let prefs = &sel.presentation;
            let placed = prefs
                .outline
                .iter()
                .flat_map(|o| &o.sections)
                .flat_map(|s| &s.placements)
                .flat_map(|x| std::iter::once(&x.source).chain(&x.bullets));
            let unresolved: std::collections::BTreeSet<_> = sel
                .included
                .bullets
                .iter()
                .chain(&prefs.bullet_order)
                .chain(&prefs.pinned_bullets)
                .chain(&prefs.hidden)
                .chain(prefs.text.keys())
                .chain(placed)
                .filter(|id| id.contains(':') && !known.contains(*id))
                .collect();
            let mut result = serde_json::to_value(&sel)?;
            result["document_map"] = json!(map);
            result["unresolved_bullets"] = json!(unresolved);
            result["printed"] = json!(sel.printed());
            Ok(result)
        }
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
        fresh: params.fresh,
        fill_strategy: params.fill_strategy,
        exclude_tags: params.exclude_tags,
        max_projects: params.max_projects,
        refill: params.refill,
        strict_fit: params.fit_policy == ablebase_core::command::FitPolicy::Strict,
        starter: params.starter,
        general_skills: params.general_skills,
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
    let mut result = render_file(app, &params)?;
    if params.check_links {
        let links =
            ablebase_core::links::check_links(&app.db, Some(&params.selection_id), false, false)?;
        let mut warnings = vec![];
        if links.broken > 0 || links.inconclusive > 0 {
            warnings.push(format!(
                "Link check found {} broken and {} inconclusive links. Review links.items before sending.",
                links.broken, links.inconclusive
            ));
        }
        result["warnings"] = json!(warnings);
        result["links"] = json!(links);
    } else {
        let urls = ablebase_core::links::collect_selection_urls(&app.db, &params.selection_id)?;
        if !urls.is_empty() {
            result["warnings"] = json!([format!(
                "Links not checked ({}). Run validate --check-links before sending.",
                urls.len()
            )]);
        }
    }
    Ok(result)
}

fn render_file(app: &mut App, params: &RenderParams) -> Result<Value> {
    let out_dir = params
        .out_dir
        .as_deref()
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
    ablebase_render::record_export(
        &app.db,
        &params.selection_id,
        &r.pdf_path,
        &r.pdf_sha256,
        "pdf",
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
