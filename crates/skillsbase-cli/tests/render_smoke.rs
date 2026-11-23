//! Demo seed → pack → render → assert page_count (CI-safe; lexical-only).

use std::fs;
use std::path::PathBuf;

use skillsbase_core::{App, Config, Db, Request};
use tempfile::tempdir;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn demo_pack_render_is_one_page() {
    // Keep CI offline and free of ONNX Runtime / model downloads.
    std::env::set_var("SKILLSBASE_LEXICAL_ONLY", "1");

    let mut app = App {
        config: Config::default(),
        db: Db::open_in_memory().expect("open in-memory db"),
    };

    let seed_path = workspace_root().join("fixtures/demo/seed.jsonl");
    let seed = fs::read_to_string(&seed_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", seed_path.display()));
    for (i, line) in seed.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let req: Request = serde_json::from_str(line)
            .unwrap_or_else(|e| panic!("seed line {}: parse: {e}", i + 1));
        app.handle(req)
            .unwrap_or_else(|e| panic!("seed line {}: {e}", i + 1));
    }

    let pack = skillsbase_optimize::pack_job(&app.db, "job/demo-data-engineer", 1.0, None)
        .expect("pack demo job");
    assert!(
        !pack.included.bullets.is_empty(),
        "demo pack should include bullets"
    );
    assert!(
        !pack.included.skills.is_empty(),
        "demo pack should reserve skills"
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
    .expect("render demo selection");

    assert_eq!(
        rendered.page_count, 1,
        "demo persona must fit one page (got {} pages, {} bytes)",
        rendered.page_count, rendered.pdf_bytes
    );
    assert!(rendered.pdf_bytes > 1000, "PDF should not be empty");
    assert!(
        !rendered.document_map.is_empty(),
        "document map should list editable blocks"
    );
    assert!(rendered.document_map_path.is_file());
}
