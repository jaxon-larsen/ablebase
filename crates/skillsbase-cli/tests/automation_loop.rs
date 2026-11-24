//! Phase 3 smoke: update library → pack → render → obtain PDF (CLI/API loop).

use std::fs;

use skillsbase_core::{App, Config, Db, Request};
use tempfile::tempdir;

fn workspace_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn handle(app: &mut App, line: &str) {
    let req: Request = serde_json::from_str(line).expect("parse request");
    app.handle(req).expect("handle");
}

#[test]
fn update_library_then_rebuild_resume() {
    std::env::set_var("SKILLSBASE_LEXICAL_ONLY", "1");

    let mut app = App {
        config: Config::default(),
        db: Db::open_in_memory().expect("db"),
    };

    let seed_path = workspace_root().join("fixtures/demo/seed.jsonl");
    let seed = fs::read_to_string(&seed_path).expect("read demo seed");
    for line in seed.lines() {
        let line = line.trim();
        if !line.is_empty() {
            handle(&mut app, line);
        }
    }

    // Update library: add a skill an agent would upsert mid-loop.
    handle(
        &mut app,
        r#"{"schema_version":0,"command":"entity.upsert","params":{"kind":"skill","entity":{"id":"skills/languages/sql","name":"SQL","category":"languages","keywords":["sql","postgresql"],"tags":[]}}}"#,
    );

    let pack = skillsbase_optimize::pack_job(&app.db, "job/demo-data-engineer", 1.0, None)
        .expect("pack after library update");
    assert!(
        !pack.included.skills.is_empty(),
        "pack should still reserve skills"
    );

    let out = tempdir().expect("tempdir");
    let prefs = app.config.render.presentation.clone();
    let rendered = skillsbase_render::render_selection(
        &app.db,
        "selection/job/demo-data-engineer",
        out.path(),
        "default",
        &prefs,
    )
    .expect("render after update");

    assert_eq!(rendered.page_count, 1);
    assert!(rendered.pdf_path.is_file(), "pdf_path must exist on disk");
    assert!(
        rendered.pdf_bytes > 1000,
        "agents need a non-empty PDF to obtain"
    );
    assert!(
        !rendered.document_map.is_empty(),
        "document_map for review/edit"
    );

    let listed = app
        .handle(Request {
            schema_version: 0,
            id: None,
            command: "entity.get".into(),
            params: serde_json::json!({
                "kind": "skill",
                "id": "skills/languages/sql"
            }),
        })
        .expect("get upserted skill");
    assert_eq!(listed["name"], "SQL");
}