use ablebase_core::{Config, HostState, Response, SCHEMA_VERSION};
use serde_json::{json, Value};
use std::path::PathBuf;

#[cfg(windows)]
mod onnx_cache;
mod word;

// Each invocation captures its own path. A delayed request cannot cross libraries.
fn dispatch(request: Value, path: Option<PathBuf>) -> Response {
    ablebase_build::dispatch_json(request.to_string().as_bytes(), path.as_deref()).0
}

#[tauri::command]
async fn api(
    request: Value,
    path: Option<PathBuf>,
    latest: tauri::State<'_, word::Latest>,
) -> Result<Response, String> {
    let exporting = request["command"] == "resume.export";
    let response = tauri::async_runtime::spawn_blocking(move || dispatch(request, path))
        .await
        .map_err(|e| e.to_string())?;
    if exporting {
        latest.remember(&response);
    }
    Ok(response)
}

#[tauri::command]
async fn open_db(
    path: Option<PathBuf>,
    create: bool,
    include_entries: bool,
) -> Result<Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let remember = path.is_some();
        let path = match path {
            Some(p) => p,
            None => Config::discover().map_err(|e| e.to_string())?.db_path,
        };
        let command = if create {
            "library.create"
        } else {
            "library.open"
        };
        let mut request = json!({"schema_version":SCHEMA_VERSION,"command":command});
        if !create && include_entries {
            request["params"] = json!({"include_entries": true});
        }
        let response = dispatch(request, Some(path.clone()));
        if response.ok && remember {
            HostState::save_last_db_path(&path).map_err(|e| {
                format!(
                    "Library available at {} but could not save preference: {e}",
                    path.display()
                )
            })?;
        }
        Ok(response)
    })
    .await
    .map_err(|e| e.to_string())?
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(word::Latest::default())
        .invoke_handler(tauri::generate_handler![
            word::open_word_export,
            open_db,
            api,
            updater_configured,
            sync_installed_cli
        ])
        .setup(|app| {
            #[cfg(windows)]
            tauri::async_runtime::spawn_blocking(onnx_cache::cleanup_legacy_runtime);
            if let Some(config) = app.config().app.windows.first().cloned() {
                let builder = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?;
                // WebView2 150+ ignores WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS in elevated hosts
                // (such as GitHub Actions windows-latest). Honor smoke-test args via the native API
                // in debug builds only.
                #[cfg(all(debug_assertions, windows))]
                let builder = match std::env::var("ABLEBASE_SMOKE_BROWSER_ARGS") {
                    Ok(args) if !args.trim().is_empty() => {
                        builder.additional_browser_args(&format!(
                            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection {}",
                            args.trim()
                        ))
                    }
                    _ => builder,
                };
                builder.build()?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running ablebase desktop");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bridge_isolates_paths_and_rejects_stale_writes() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("a.db");
        let call = |cmd: &str, params: Value| {
            dispatch(
                json!({"schema_version":3,"command":cmd,"params":params}),
                Some(db.clone()),
            )
        };
        assert!(call("library.create", json!({})).ok);
        let draft = call("resume.create", json!({"label":"First"}))
            .result
            .unwrap();
        assert!(
            !dispatch(
                json!({"schema_version":3,"command":"library.open"}),
                Some(dir.path().join("missing.db"))
            )
            .ok
        );
        let change = json!({"resume_id":draft["resume_id"],"expected_revision":1,"edits":[{"op":"rename","label":"Changed"}]});
        assert!(call("resume.edit", change.clone()).ok);
        assert_eq!(call("resume.edit", change).error.unwrap().code, "conflict");
        assert!(call("resume.preview", json!({"resume_id":draft["resume_id"]})).ok);
    }
}
