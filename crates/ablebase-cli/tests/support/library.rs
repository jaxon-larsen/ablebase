use ablebase_core::{interchange::ImportMode, Db};
use serde_json::{json, Value};
use std::path::PathBuf;
pub struct Library {
    pub db: Db,
    pub path: PathBuf,
    _dir: tempfile::TempDir,
}
impl Library {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("generation.db");
        Self {
            db: Db::create(&path).unwrap(),
            path,
            _dir: dir,
        }
    }
    pub fn call(&self, command: &str, params: Value, exit: i32) -> Value {
        let req = json!({"schema_version":3,"command":command,"params":params});
        let (body, status) =
            ablebase_build::dispatch_json(&serde_json::to_vec(&req).unwrap(), Some(&self.path));
        assert_eq!(status, exit, "{command} {:?}", body.error);
        if exit == 0 {
            body.result.unwrap()
        } else {
            serde_json::to_value(body.error.unwrap()).unwrap()
        }
    }
    pub fn entry(&self, preset: &str, data: Value) -> String {
        self.db
            .entry_write(&json!({"preset":preset,"data":data}), true)
            .unwrap()
    }
    pub fn archive(&self) -> Value {
        serde_json::to_value(self.db.export_library_bundle(true).unwrap()).unwrap()
    }
    #[allow(dead_code)]
    pub fn replace(&self, archive: Value) {
        self.db
            .import_library_bundle(
                &serde_json::from_value(archive).unwrap(),
                ImportMode::Replace,
            )
            .unwrap();
    }
    pub fn document(&self, build: &Value) -> Value {
        self.call("resume.get", json!({"resume_id":build["resume_id"]}), 0)["document"].clone()
    }
}
