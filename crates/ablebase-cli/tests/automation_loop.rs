//! Phase 3 smoke: update library → pack → render → obtain PDF (CLI/API loop).

use std::fs;

use ablebase_core::{App, Db, Request};
use serde_json::json;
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
    std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");

    let mut app = App {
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
        r#"{"schema_version":1,"command":"entity.upsert","params":{"kind":"skill","entity":{"id":"skills/languages/sql","name":"SQL","category":"languages","keywords":["sql","postgresql"],"tags":[]}}}"#,
    );

    let pack = ablebase_optimize::pack_job(&app.db, "job/demo-data-engineer", 1.0, None)
        .expect("pack after library update");
    assert!(
        !pack.included.skills.is_empty(),
        "pack should still reserve skills"
    );

    let out = tempdir().expect("tempdir");
    let rendered =
        ablebase_render::render_selection(&app.db, "selection/job/demo-data-engineer", out.path())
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
            schema_version: 1,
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

#[test]
fn manually_added_bullet_survives_reopen_and_page_trimming() {
    std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
    let out = tempdir().expect("tempdir");
    let db_path = out.path().join("library.db");
    let mut app = App::open(Some(&db_path)).expect("open library");
    let seed = fs::read_to_string(workspace_root().join("fixtures/demo/seed.jsonl"))
        .expect("read demo seed");
    for line in seed.lines().filter(|line| !line.trim().is_empty()) {
        handle(&mut app, line);
    }

    let job_id = "job/demo-data-engineer";
    let selection_id = "selection/job/demo-data-engineer";
    ablebase_optimize::pack_job(&app.db, job_id, 1.0, None).expect("pack");
    let mut selection = app.db.get_selection(selection_id).expect("selection");
    let oversized = "experience/northwind:0";
    let removed = "experience/northwind:1";
    let added = "experience/northwind:2";
    let mut bullet = app.db.get_bullet(oversized).expect("bullet");
    bullet.text = "Oversized evidence that requires its own pages. ".repeat(300);
    app.db
        .upsert_bullet(bullet)
        .expect("make automatic bullet overflow");
    selection.included.bullets = vec![oversized.into(), removed.into()];
    app.db.upsert_selection(selection).expect("store selection");

    let patch = Request {
        schema_version: 1,
        id: None,
        command: "selection.patch".into(),
        params: json!({
            "id": selection_id,
            "include": { "bullets": [added] },
            "exclude": [removed],
            "pin_bullets": [added]
        }),
    };
    app.handle(patch).expect("swap and pin");
    drop(app);

    let reopened = App::open(Some(&db_path)).expect("reopen library");
    let rendered = ablebase_render::render_selection(&reopened.db, selection_id, out.path())
        .expect("render reopened selection");
    assert_eq!(rendered.page_count, 1);
    assert!(rendered.document_map.iter().any(|block| block.id == added));
    assert!(rendered
        .document_map
        .iter()
        .all(|block| block.id != removed && block.id != oversized));
    assert!(
        reopened.db.get_bullet(removed).is_ok(),
        "library evidence remains"
    );
}
