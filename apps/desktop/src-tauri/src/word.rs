use ablebase_core::Response;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(serde::Deserialize, Clone)]
struct Receipt {
    receipt_id: String,
    path: PathBuf,
    sha256: String,
}

// Only accept receipts produced by a live export, never a client-provided path or imported history.
#[derive(Clone, Default)]
pub(crate) struct Latest(Arc<Mutex<Option<Receipt>>>);
impl Latest {
    pub fn remember(&self, reply: &Response) {
        if let Some(value) = reply
            .result
            .as_ref()
            .filter(|v| reply.ok && v["format"] == "docx")
        {
            *self.0.lock().unwrap() = Receipt::deserialize(value).ok();
        }
    }

    fn verified(&self, id: &str) -> Result<PathBuf, String> {
        let receipt = self
            .0
            .lock()
            .unwrap()
            .as_ref()
            .filter(|r| r.receipt_id == id)
            .cloned()
            .ok_or("Export this Word file again to open it.")?;
        let path = receipt.path;
        if !path.is_absolute()
            || !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("docx"))
            || !path.symlink_metadata().is_ok_and(|m| m.is_file())
        {
            return Err("The exported Word file is no longer available.".into());
        }
        let mut hash = Sha256::new();
        let mut file = File::open(&path).map_err(|e| e.to_string())?;
        std::io::copy(&mut file, &mut hash).map_err(|e| e.to_string())?;
        if format!("{:x}", hash.finalize()) != receipt.sha256 {
            return Err(
                "The Word file changed since export. Open it directly or export again.".into(),
            );
        }
        Ok(path)
    }
}

#[tauri::command]
pub(crate) async fn open_word_export(
    receipt_id: String,
    latest: tauri::State<'_, Latest>,
) -> Result<(), String> {
    let latest = latest.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = latest.verified(&receipt_id)?;
        open::that(path).map_err(|e| format!("Could not open the exported Word file: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn word_export_opens_only_unchanged_recent_docx() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("library.db");
        let file = dir.path().join("A & B.docx");
        let call = |command: &str, params| {
            super::super::dispatch(
                json!({"schema_version":3,"command":command,"params":params}),
                Some(db.clone()),
            )
        };
        assert!(call("library.create", json!({})).ok);
        let resume = call("resume.create", json!({"label":"Word"}))
            .result
            .unwrap();
        let reply = call(
            "resume.export",
            json!({"resume_id":resume["resume_id"],"format":"docx","path":file}),
        );
        let id = reply.result.as_ref().unwrap()["receipt_id"]
            .as_str()
            .unwrap();
        let latest = Latest::default();
        assert!(latest.verified(id).is_err());
        latest.remember(&reply);
        assert_eq!(latest.verified(id).unwrap(), file);
        assert!(latest.verified("different").is_err());
        std::fs::write(file, "changed").unwrap();
        assert!(latest.verified(id).is_err());
    }
}
