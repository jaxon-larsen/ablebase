use std::path::{Path, PathBuf};
use std::sync::Arc;

use ablebase_core::interchange::{export_zip, import_zip, ImportMode};
use ablebase_core::{
    app_data_db_path, app_local_output_dir, App, Config, Density, HostState, Job, Request,
    ResumeFileKind, SCHEMA_VERSION,
};
use parking_lot::Mutex;
use serde_json::{json, Value};

#[cfg(windows)]
mod onnx_cache;

pub struct AppState {
    pub inner: Mutex<AppHandle>,
}

pub struct AppHandle {
    pub app: App,
    pub db_path: PathBuf,
}

fn open_handle(db_override: Option<&Path>) -> Result<AppHandle, String> {
    let db_path = db_override
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| Config::load().db_path);
    let app = App::open(Some(&db_path)).map_err(|e| e.to_string())?;
    Ok(AppHandle { app, db_path })
}

fn with_app<F, T>(state: &AppState, f: F) -> Result<T, String>
where
    F: FnOnce(&mut AppHandle) -> Result<T, ablebase_core::Error>,
{
    let mut guard = state.inner.lock();
    f(&mut guard).map_err(|e| e.to_string())
}

#[tauri::command]
fn library_info(state: tauri::State<'_, Arc<AppState>>) -> Result<Value, String> {
    with_app(&state, |h| {
        let settings = h.app.db.get_settings()?;
        Ok(json!({
            "db_path": h.db_path.to_string_lossy(),
            "settings": settings,
            "migration_warnings": h.app.db.migration_warnings(),
        }))
    })
}

#[tauri::command]
fn open_db(state: tauri::State<'_, Arc<AppState>>, path: String) -> Result<Value, String> {
    let handle = open_handle(Some(Path::new(&path)))?;
    if let Err(e) = HostState::save_last_db_path(&handle.db_path) {
        eprintln!("ablebase: failed to persist state.json: {e}");
    }
    let info = json!({
        "db_path": handle.db_path.to_string_lossy(),
        "ok": true,
    });
    *state.inner.lock() = handle;
    Ok(info)
}

#[tauri::command]
fn export_library_zip(
    state: tauri::State<'_, Arc<AppState>>,
    path: String,
    include_jobs: Option<bool>,
) -> Result<Value, String> {
    with_app(&state, |h| {
        export_zip(&h.app.db, Path::new(&path), include_jobs.unwrap_or(false))?;
        Ok(json!({ "path": path }))
    })
}

#[tauri::command]
fn export_library_json(state: tauri::State<'_, Arc<AppState>>, path: String) -> Result<(), String> {
    let path = Path::new(&path);
    if !path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
    {
        return Err("Choose a filename ending in .json.".into());
    }
    with_app(&state, |h| {
        ablebase_core::site_export::write_site_export(&h.app.db, path, false)?;
        Ok(())
    })
}

#[tauri::command]
fn import_library_zip(
    state: tauri::State<'_, Arc<AppState>>,
    path: String,
    mode: String,
    include_settings: Option<bool>,
) -> Result<Value, String> {
    with_app(&state, |h| {
        let parsed_mode = ImportMode::parse(&mode)?;
        let upserted = import_zip(&h.app.db, Path::new(&path), parsed_mode, include_settings)?;
        Ok(json!({ "upserted": upserted }))
    })
}

#[tauri::command]
async fn api(
    state: tauri::State<'_, Arc<AppState>>,
    command: String,
    params: Value,
) -> Result<Value, String> {
    if command == "embed.preflight" {
        let preflight = with_app(&state, |h| h.app.prepare_embed_preflight())?;
        return tauri::async_runtime::spawn_blocking(move || {
            preflight.run().map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    let state = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        with_app(&state, |h| {
            ablebase_build::handle_request(
                &mut h.app,
                Request {
                    schema_version: SCHEMA_VERSION,
                    id: None,
                    command,
                    params,
                },
            )
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn build_resume(
    state: tauri::State<'_, Arc<AppState>>,
    job: Job,
    page_target: u8,
    density: Density,
    label: Option<String>,
    file_kind: ResumeFileKind,
    enforce_rules: Option<bool>,
    accept_matches: Option<bool>,
    confirmed_skills: Option<Vec<String>>,
) -> Result<Value, String> {
    let options = ablebase_optimize::PackOptions {
        density: Some(density),
        label,
        file_kind: Some(file_kind),
        enforce_rules,
        accept_matches: accept_matches.unwrap_or(false),
        confirmed_skills,
    };
    let guard = state.inner.lock();
    let report = build_resume_draft(&guard.app.db, job, page_target, options)?;
    Ok(json!({
        "selection_id": report.selection_id,
        "warnings": report.warnings,
        "omitted_required_skills": report.omitted_required_skills,
    }))
}

fn build_resume_draft(
    db: &ablebase_core::Db,
    job: Job,
    page_target: u8,
    options: ablebase_optimize::PackOptions,
) -> Result<ablebase_build::BuildReport, String> {
    ablebase_build::build_resume(
        db,
        ablebase_build::BuildRequest {
            job: ablebase_build::JobSource::Upsert(job),
            page_target: f32::from(page_target),
            selection_id: None,
            options,
            strict_page_target: true,
        },
    )
    .map_err(|e| match e {
        ablebase_core::Error::InvalidParams(msg) => msg,
        other => other.to_string(),
    })
}

#[tauri::command]
fn render_selection(
    state: tauri::State<'_, Arc<AppState>>,
    selection_id: String,
) -> Result<Value, String> {
    with_app(&state, |h| {
        let out_dir = app_local_output_dir();
        let r = ablebase_render::render_selection(&h.app.db, &selection_id, &out_dir)?;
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
            "svg": r.svg,
        }))
    })
}

#[tauri::command]
fn preview_docx(
    state: tauri::State<'_, Arc<AppState>>,
    selection_id: String,
) -> Result<ablebase_render::DocxPreview, String> {
    with_app(&state, |h| {
        ablebase_render::preview_docx(&h.app.db, &selection_id)
    })
}

#[tauri::command]
fn save_resume(
    state: tauri::State<'_, Arc<AppState>>,
    selection_id: String,
    path: String,
    file_kind: ResumeFileKind,
) -> Result<Option<ablebase_render::FitReport>, String> {
    with_app(&state, |h| {
        save_resume_file(&h.app.db, &selection_id, Path::new(&path), file_kind)
    })
}

fn save_resume_file(
    db: &ablebase_core::Db,
    selection_id: &str,
    path: &Path,
    file_kind: ResumeFileKind,
) -> ablebase_core::Result<Option<ablebase_render::FitReport>> {
    match file_kind {
        ResumeFileKind::Pdf => {
            ablebase_render::render_to_pdf_file_with_options(db, selection_id, path, false)
                .map(Some)
        }
        ResumeFileKind::Docx => {
            ablebase_render::render_to_docx_file(db, selection_id, path)?;
            Ok(None)
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let handle = open_handle(None).unwrap_or_else(|e| {
        eprintln!("ablebase: falling back to app-data library ({e})");
        let db_path = app_data_db_path();
        let app = App::open(Some(&db_path)).expect("open app-data library");
        AppHandle { app, db_path }
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Arc::new(AppState {
            inner: Mutex::new(handle),
        }))
        .invoke_handler(tauri::generate_handler![
            library_info,
            open_db,
            export_library_zip,
            export_library_json,
            import_library_zip,
            api,
            build_resume,
            render_selection,
            preview_docx,
            save_resume,
        ])
        .setup(|_| {
            #[cfg(windows)]
            tauri::async_runtime::spawn_blocking(onnx_cache::cleanup_legacy_runtime);
            let _ = std::fs::create_dir_all(
                app_data_db_path()
                    .parent()
                    .unwrap_or_else(|| Path::new(".")),
            );
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running ablebase desktop");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seed_demo_library(app: &mut App) {
        for line in include_str!("../../../../fixtures/demo/seed.jsonl").lines() {
            app.handle(serde_json::from_str(line).unwrap()).unwrap();
        }
    }

    #[test]
    fn desktop_builds_comprehensive_resume_without_a_job_description() {
        let mut app = App {
            db: ablebase_core::Db::open_in_memory().unwrap(),
        };
        seed_demo_library(&mut app);
        for position in 3..35 {
            app.db
                .upsert_bullet(ablebase_core::Bullet {
                    id: format!("experience/northwind:{position}"),
                    entity_id: "experience/northwind".into(),
                    entity_kind: "experience".into(),
                    position,
                    text: format!("Documented data pipeline {position} and verified recovery from ingestion failures using integration tests."),
                    exclude: position == 3,
                    exclude_from_portfolio: None,
                })
                .unwrap();
        }
        let mut settings = app.db.get_settings().unwrap();
        settings.rules.max_skills_per_heading = Some(1);
        settings.rules.enforce_rules = true;
        app.db.upsert_settings(&settings).unwrap();
        for (id, name) in [("skills/lang/rust", "Rust"), ("skills/lang/go", "Go")] {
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

        let mut job: Job = serde_json::from_value(json!({ "id": "job/comprehensive" })).unwrap();
        assert_eq!(
            build_resume_draft(&app.db, job.clone(), 1, Default::default()).unwrap_err(),
            "Paste a job description first."
        );
        job.mode = "general".into();
        let selection_id = build_resume_draft(
            &app.db,
            job,
            4,
            ablebase_optimize::PackOptions {
                density: Some(Density::Standard),
                file_kind: Some(ResumeFileKind::Pdf),
                label: Some("Comprehensive resume".into()),
                enforce_rules: None,
                ..Default::default()
            },
        )
        .unwrap()
        .selection_id;
        let selection = app.db.get_selection(&selection_id).unwrap();
        assert_eq!(selection.presentation.enforce_rules, Some(false));
        let lang_count = selection
            .included
            .skills
            .iter()
            .filter(|id| id.starts_with("skills/lang") || *id == "skills/python")
            .count();
        assert_eq!(
            lang_count, 1,
            "comprehensive builds still honor max_skills_per_heading=1, got {:?}",
            selection.included.skills
        );
        assert_eq!(selection.page_target, 4.0);
        assert_eq!(selection.label.as_deref(), Some("Comprehensive resume"));
        assert_eq!(app.db.get_job(&selection.job_id).unwrap().mode, "general");
        assert!(!selection
            .included
            .bullets
            .iter()
            .any(|id| id == "experience/northwind:3"));

        let out = tempfile::tempdir().unwrap();
        let pdf = out.path().join("comprehensive.pdf");
        let report = save_resume_file(&app.db, &selection_id, &pdf, ResumeFileKind::Pdf)
            .unwrap()
            .unwrap();
        assert!((2..=4).contains(&report.page_count));
        assert!(std::fs::read(pdf).unwrap().starts_with(b"%PDF-"));

        let docx = out.path().join("comprehensive.docx");
        assert!(
            save_resume_file(&app.db, &selection_id, &docx, ResumeFileKind::Docx)
                .unwrap()
                .is_none()
        );
        assert!(std::fs::read(docx).unwrap().starts_with(b"PK"));
    }

    #[test]
    fn save_pdf_reports_evidence_trimmed_from_word_draft() {
        let out = tempfile::tempdir().unwrap();
        let mut handle = open_handle(Some(&out.path().join("library.db"))).unwrap();
        seed_demo_library(&mut handle.app);

        let selection_id = "selection/overflow";
        let trimmed_bullet = "experience/northwind:1";
        handle
            .app
            .db
            .upsert_selection(ablebase_core::Selection {
                id: selection_id.into(),
                job_id: "job/demo-data-engineer".into(),
                label: None,
                page_target: 1.0,
                included: ablebase_core::Included {
                    section_order: vec!["experience".into()],
                    entities: vec!["experience/northwind".into()],
                    bullets: vec!["experience/northwind:0".into(), trimmed_bullet.into()],
                    skills: vec![],
                },
                score_snapshot: None,
                presentation: ablebase_core::PresentationOverrides {
                    file_kind: Some(ResumeFileKind::Docx),
                    ..Default::default()
                },
                created_at: String::new(),
                updated_at: String::new(),
                confirmed_skills: None,
            })
            .unwrap();
        handle
            .app
            .handle(Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "resume.edit".into(),
                params: json!({
                    "selection_id": selection_id,
                    "target": trimmed_bullet,
                    "scope": "once",
                    "text": "An edited evidence bullet. ".repeat(450),
                }),
            })
            .unwrap();

        let path = out.path().join("resume.pdf");
        let report = save_resume_file(&handle.app.db, selection_id, &path, ResumeFileKind::Pdf);
        let response = serde_json::to_value(report.unwrap()).unwrap();
        assert!(std::fs::read(path).unwrap().starts_with(b"%PDF-"));
        assert_eq!(response["page_count"], 1);
        assert_eq!(response["overflow_pages"], 0);
        assert_eq!(response["trimmed"], json!([trimmed_bullet]));
    }

    #[test]
    fn desktop_api_roundtrips_links_validate_overrides_and_revisions() {
        let out = tempfile::tempdir().unwrap();
        let mut handle = open_handle(Some(&out.path().join("library.db"))).unwrap();
        seed_demo_library(&mut handle.app);

        let call = |app: &mut App, command: &str, params: Value| -> Value {
            ablebase_build::handle_request(
                app,
                Request {
                    schema_version: SCHEMA_VERSION,
                    id: None,
                    command: command.into(),
                    params,
                },
            )
            .unwrap()
        };

        // Links CRUD (Library UI)
        call(
            &mut handle.app,
            "link.upsert",
            json!({ "from_id": "skills/languages/python", "to_id": "experience/northwind", "rel": "skills" }),
        );
        let links = call(
            &mut handle.app,
            "link.list",
            json!({ "entity_id": "skills/languages/python" }),
        );
        assert_eq!(links["items"].as_array().unwrap().len(), 1);

        // Settings defaults + rules (Settings UI)
        let mut settings = handle.app.db.get_settings().unwrap();
        settings.render.font_preset = ablebase_core::models::FontPreset::Serif;
        settings.render.accent_color = "#112233".into();
        settings.presentation.show_gpa = false;
        settings.rules.detect_duplicate_skills = true;
        let saved = call(
            &mut handle.app,
            "settings.set",
            json!({ "settings": settings }),
        );
        assert_eq!(saved["render"]["font_preset"], "serif");
        assert_eq!(saved["presentation"]["show_gpa"], false);

        // Build + validate + per-resume field_override (Build / Editor UI)
        let report = build_resume_draft(
            &handle.app.db,
            serde_json::from_value(json!({
                "id": "job/tailored",
                "title": "Engineer",
                "jd_text": "Requirements: Python.",
                "mode": "job"
            }))
            .unwrap(),
            1,
            ablebase_optimize::PackOptions {
                accept_matches: true,
                ..Default::default()
            },
        )
        .unwrap();
        let val = call(
            &mut handle.app,
            "validate",
            json!({ "selection_id": report.selection_id }),
        );
        assert_eq!(val["ok"], true);

        call(
            &mut handle.app,
            "resume.edit",
            json!({
                "selection_id": report.selection_id,
                "target": "education/cascade-bs/graduation",
                "scope": "once",
                "field": "field_override",
                "text": "Dec 2027"
            }),
        );
        let sel_after_override = handle.app.db.get_selection(&report.selection_id).unwrap();
        assert_eq!(
            sel_after_override
                .presentation
                .fields
                .get("education/cascade-bs/graduation")
                .map(String::as_str),
            Some("Dec 2027")
        );
        call(
            &mut handle.app,
            "resume.edit",
            json!({
                "selection_id": report.selection_id,
                "target": "education/cascade-bs/graduation",
                "scope": "once",
                "field": "clear_field_override"
            }),
        );
        assert!(!handle
            .app
            .db
            .get_selection(&report.selection_id)
            .unwrap()
            .presentation
            .fields
            .contains_key("education/cascade-bs/graduation"));

        // Revision history list + revert (Settings UI)
        let before_name = handle
            .app
            .db
            .get_skill("skills/languages/python")
            .unwrap()
            .name;
        call(
            &mut handle.app,
            "entity.upsert",
            json!({
                "kind": "skill",
                "entity": { "id": "skills/languages/python", "name": "Python 3" }
            }),
        );
        let revs = call(&mut handle.app, "revision.list", json!({ "limit": 10 }));
        let rev_id = revs["items"][0]["id"].as_i64().unwrap();
        call(&mut handle.app, "revision.revert", json!({ "id": rev_id }));
        assert_eq!(
            handle
                .app
                .db
                .get_skill("skills/languages/python")
                .unwrap()
                .name,
            before_name
        );

        call(
            &mut handle.app,
            "link.delete",
            json!({ "from_id": "skills/languages/python", "to_id": "experience/northwind", "rel": "skills" }),
        );
        assert_eq!(
            call(
                &mut handle.app,
                "link.list",
                json!({ "entity_id": "skills/languages/python" })
            )["items"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
    }
}
