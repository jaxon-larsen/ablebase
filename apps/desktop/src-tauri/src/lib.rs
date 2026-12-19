use std::path::{Path, PathBuf};
use std::sync::Arc;

use ablebase_core::{
    app_data_db_path, app_local_output_dir, App, Config, HostState, Request, ResumeFileKind,
    SCHEMA_VERSION,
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
async fn api(
    state: tauri::State<'_, Arc<AppState>>,
    command: String,
    params: Value,
) -> Result<Value, String> {
    if command == "embed.preflight" {
        let tier_params: ablebase_core::command::EmbedTierParams = if params.is_null() {
            Default::default()
        } else {
            serde_json::from_value(params).map_err(|e| e.to_string())?
        };
        let preflight = with_app(&state, |h| h.app.prepare_embed_preflight(tier_params))?;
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

#[tauri::command]
fn updater_configured(app: tauri::AppHandle) -> bool {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|v| v.get("pubkey"))
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().is_empty())
}

#[tauri::command]
async fn sync_installed_cli(
    target_version: String,
) -> Result<Option<ablebase_core::self_update::CliUpdateOutcome>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        ablebase_core::self_update::sync_installed_cli(&target_version).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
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
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Arc::new(AppState {
            inner: Mutex::new(handle),
        }))
        .invoke_handler(tauri::generate_handler![
            library_info,
            open_db,
            api,
            render_selection,
            preview_docx,
            save_resume,
            updater_configured,
            sync_installed_cli,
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

    fn pack_via_api(app: &mut App, params: Value) -> ablebase_core::Result<Value> {
        ablebase_build::handle_request(
            app,
            Request {
                schema_version: SCHEMA_VERSION,
                id: None,
                command: "pack".into(),
                params,
            },
        )
    }

    #[test]
    fn draft_options_preview_and_undo_match_the_shared_build_dispatcher() {
        let mut app = App {
            db: ablebase_core::Db::open_in_memory().unwrap(),
        };
        seed_demo_library(&mut app);
        let id = "selection/desktop";
        let mut call = |name: &str, params: Value| {
            ablebase_build::handle_request(
                &mut app,
                Request {
                    schema_version: SCHEMA_VERSION,
                    id: None,
                    command: name.into(),
                    params,
                },
            )
            .unwrap()
        };
        call(
            "resume.build",
            json!({"selection_id":id,"general":true,"starter":"technical","page_target":0,"max_projects":0}),
        );
        let before = call("selection.get", json!({"id":id}));
        let mut payload = json!({"selection_id":id,"fields":{"education/cascade-bs/minor":"","education/cascade-bs/degree":"Sample Degree"},"label":"Edited","dry_run":true});
        let proposed = call("resume.update", payload.clone());
        assert_eq!(before, call("selection.get", json!({"id":id})));
        payload["dry_run"] = json!(false);
        call("resume.update", payload);
        call("resume.build", json!({"selection_id":id}));
        let after = call("selection.get", json!({"id":id}));
        assert_eq!(proposed["after"], after["document_map"]);
        assert!(after["document_map"].to_string().contains("Sample Degree"));
        assert!(!after["document_map"].to_string().contains("Data Analytics"));
        assert_eq!(before["included"], after["included"]);
        call("history.undo", json!({"selection_id":id}));
        let restored = call("selection.get", json!({"id":id}));
        assert_eq!(restored["document_map"], before["document_map"]);
        assert_eq!(restored["label"], before["label"]);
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

        let mut job: ablebase_core::Job =
            serde_json::from_value(json!({ "id": "job/comprehensive" })).unwrap();
        let err = pack_via_api(
            &mut app,
            json!({
                "job": job,
                "page_target": 1,
                "strict_page_target": true,
            }),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("Paste a job description first."),
            "{err}"
        );
        job.mode = "general".into();
        let selection_id = pack_via_api(
            &mut app,
            json!({
                "job": job,
                "page_target": 4,
                "density": "standard",
                "file_kind": "pdf",
                "label": "Comprehensive resume",
                "strict_page_target": true,
            }),
        )
        .unwrap()["selection_id"]
            .as_str()
            .unwrap()
            .to_string();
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
    fn save_pdf_preserves_word_draft_and_reports_overflow() {
        let out = tempfile::tempdir().unwrap();
        let mut handle = open_handle(Some(&out.path().join("library.db"))).unwrap();
        seed_demo_library(&mut handle.app);

        let selection_id = "selection/overflow";
        let long_bullet = "experience/northwind:1";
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
                    bullets: vec!["experience/northwind:0".into(), long_bullet.into()],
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
                    "target": long_bullet,
                    "scope": "once",
                    "text": "An edited evidence bullet. ".repeat(450),
                }),
            })
            .unwrap();

        let path = out.path().join("resume.pdf");
        let report = save_resume_file(&handle.app.db, selection_id, &path, ResumeFileKind::Pdf);
        let response = serde_json::to_value(report.unwrap()).unwrap();
        assert!(std::fs::read(path).unwrap().starts_with(b"%PDF-"));
        assert!(response["page_count"].as_u64().unwrap() > 1);
        assert!(response["overflow_pages"].as_u64().unwrap() > 0);
        assert_eq!(response["trimmed"], json!([]));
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
        let report = pack_via_api(
            &mut handle.app,
            json!({
                "job": {
                    "id": "job/tailored",
                    "title": "Engineer",
                    "jd_text": "Requirements: Python.",
                    "mode": "job"
                },
                "page_target": 1,
                "accept_matches": true,
                "strict_page_target": true
            }),
        )
        .unwrap();
        let selection_id = report["selection_id"].as_str().unwrap().to_string();
        let val = call(
            &mut handle.app,
            "validate",
            json!({ "selection_id": selection_id }),
        );
        assert_eq!(val["ok"], true);

        call(
            &mut handle.app,
            "resume.edit",
            json!({
                "selection_id": selection_id,
                "target": "education/cascade-bs/graduation",
                "scope": "once",
                "field": "field_override",
                "text": "Dec 2027"
            }),
        );
        let sel_after_override = handle.app.db.get_selection(&selection_id).unwrap();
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
                "selection_id": selection_id,
                "target": "education/cascade-bs/graduation",
                "scope": "once",
                "field": "clear_field_override"
            }),
        );
        assert!(!handle
            .app
            .db
            .get_selection(&selection_id)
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
