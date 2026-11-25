use std::path::{Path, PathBuf};
use std::sync::Arc;

use ablebase_core::interchange::{export_zip, import_zip, ImportMode};
use ablebase_core::{
    app_data_db_path, app_local_output_dir, App, Config, HostState, Request, SCHEMA_VERSION,
};
use parking_lot::Mutex;
use serde_json::{json, Value};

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
            "layouts": ["default"],
            "file_kinds": ["pdf"],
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
fn api(
    state: tauri::State<'_, Arc<AppState>>,
    command: String,
    params: Value,
) -> Result<Value, String> {
    with_app(&state, |h| {
        h.app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command,
            params,
        })
    })
}

#[tauri::command]
fn pack_job(
    state: tauri::State<'_, Arc<AppState>>,
    job_id: String,
    page_target: Option<f32>,
    selection_id: Option<String>,
) -> Result<Value, String> {
    with_app(&state, |h| {
        let pages = match page_target {
            Some(p) => p,
            None => h.app.db.get_settings()?.pack.page_target,
        };
        let sid = selection_id.clone();
        let out = ablebase_optimize::pack_job(&h.app.db, &job_id, pages, sid.as_deref())?;
        let selection_id = sid.unwrap_or_else(|| format!("selection/{job_id}"));
        Ok(json!({
            "selection_id": selection_id,
            "included": out.included,
            "used_units": out.used_units,
            "budget_units": out.budget_units,
            "dropped": out.dropped,
            "calibration_version": out.calibration_version,
            "scored": true
        }))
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
            "pdf_bytes": r.pdf_bytes,
            "document_map": r.document_map,
            "document_map_path": r.document_map_path,
            "svg": r.svg,
        }))
    })
}

#[tauri::command]
fn resume_edit_and_render(
    state: tauri::State<'_, Arc<AppState>>,
    selection_id: String,
    target: String,
    scope: String,
    text: Option<String>,
    field: Option<String>,
) -> Result<Value, String> {
    with_app(&state, |h| {
        let mut params = json!({
            "selection_id": selection_id,
            "target": target,
            "scope": scope,
        });
        if let Some(t) = text {
            params["text"] = json!(t);
        }
        if let Some(f) = field {
            params["field"] = json!(f);
        }
        let edited = h.app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "resume.edit".into(),
            params,
        })?;
        let out_dir = app_local_output_dir();
        let r = ablebase_render::render_selection(&h.app.db, &selection_id, &out_dir)?;
        Ok(json!({
            "edit": edited,
            "render_id": r.render_id,
            "pdf_path": r.pdf_path,
            "page_count": r.page_count,
            "pdf_bytes": r.pdf_bytes,
            "document_map": r.document_map,
            "document_map_path": r.document_map_path,
            "svg": r.svg,
        }))
    })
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
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(Arc::new(AppState {
            inner: Mutex::new(handle),
        }))
        .invoke_handler(tauri::generate_handler![
            library_info,
            open_db,
            export_library_zip,
            import_library_zip,
            api,
            pack_job,
            render_selection,
            resume_edit_and_render,
        ])
        .setup(|_| {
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
