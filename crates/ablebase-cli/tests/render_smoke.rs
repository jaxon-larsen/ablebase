//! Demo seed → pack → render → assert page_count (CI-safe; lexical-only).

use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::Command;

use ablebase_core::{App, Db, Density, PaperSize, Request, ResumeFileKind};
use ablebase_optimize::{pack_job_with_options, PackOptions};
use tempfile::tempdir;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn demo_app(db: Db) -> App {
    let mut app = App { db };
    let seed = fs::read_to_string(workspace_root().join("fixtures/demo/seed.jsonl"))
        .expect("read demo fixture");
    for line in seed.lines().filter(|line| !line.trim().is_empty()) {
        app.handle(serde_json::from_str::<Request>(line).expect("parse demo request"))
            .expect("seed demo database");
    }
    app
}

#[test]
fn demo_pack_render_is_one_page() {
    // Keep CI offline and free of ONNX Runtime / model downloads.
    std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");

    let app = demo_app(Db::open_in_memory().expect("open in-memory db"));

    let pack = ablebase_optimize::pack_job(&app.db, "job/demo-data-engineer", 1.0, None)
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
    let rendered =
        ablebase_render::render_selection(&app.db, "selection/job/demo-data-engineer", out.path())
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

    let compact_id = "selection/compact-review";
    let compact = pack_job_with_options(
        &app.db,
        "job/demo-data-engineer",
        1.0,
        Some(compact_id),
        PackOptions {
            density: Some(Density::Compact),
            label: Some("Compact draft".into()),
            ..PackOptions::default()
        },
    )
    .expect("pack with draft layout");
    assert!(compact.budget_units > pack.budget_units);
    let mut draft = app
        .db
        .get_selection(compact_id)
        .expect("reopen compact draft");
    assert_eq!(draft.label.as_deref(), Some("Compact draft"));
    assert_eq!(draft.presentation.density, Some(Density::Compact));
    assert_eq!(
        app.db.get_settings().unwrap().render.density,
        Density::Standard
    );

    let compact_preview = ablebase_render::render_selection(&app.db, compact_id, out.path())
        .expect("render compact draft");
    let exported = out.path().join("compact.pdf");
    assert_eq!(
        ablebase_render::render_to_pdf_file(&app.db, compact_id, &exported).expect("save PDF"),
        compact_preview.page_count,
    );
    assert!(fs::read(exported).unwrap().starts_with(b"%PDF-"));

    draft.id = "selection/standard-review".into();
    draft.presentation.density = None;
    app.db
        .upsert_selection(draft)
        .expect("save matching standard draft");
    let standard_preview =
        ablebase_render::render_selection(&app.db, "selection/standard-review", out.path())
            .expect("render matching standard draft");
    assert_ne!(compact_preview.svg, standard_preview.svg);
}

#[test]
fn docx_cli_exports_the_reviewed_draft_as_editable_word_content() {
    std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
    let out = tempdir().unwrap();
    let db_path = out.path().join("demo.db");
    let app = demo_app(Db::open(&db_path).unwrap());
    let selection_id = "selection/word-review";
    pack_job_with_options(
        &app.db,
        "job/demo-data-engineer",
        1.0,
        Some(selection_id),
        PackOptions {
            density: Some(Density::Compact),
            file_kind: Some(ResumeFileKind::Docx),
            ..PackOptions::default()
        },
    )
    .unwrap();
    let saved_bullet = "experience/northwind:0";
    let hidden_bullet = "experience/northwind:1";
    let mut selection = app.db.get_selection(selection_id).unwrap();
    selection.included.bullets = vec![saved_bullet.into(), hidden_bullet.into()];
    selection.presentation.hidden.push(hidden_bullet.into());
    selection.presentation.text.insert(
        saved_bullet.into(),
        "Built Python <ETL> & reviewed Café data".into(),
    );
    app.db.upsert_selection(selection).unwrap();
    let mut settings = app.db.get_settings().unwrap();
    settings.render.paper_size = PaperSize::A4;
    settings
        .presentation
        .section_titles
        .insert("experience".into(), "Selected Research & Work".into());
    app.db.upsert_settings(&settings).unwrap();
    assert_eq!(
        app.db
            .get_selection(selection_id)
            .unwrap()
            .presentation
            .file_kind,
        Some(ResumeFileKind::Docx)
    );
    let preview = ablebase_render::preview_docx(&app.db, selection_id).unwrap();
    assert_eq!(preview.density, Density::Compact);
    assert!(preview.document_map.iter().any(|b| b.id == saved_bullet));
    assert!(preview.document_map.iter().all(|b| b.id != hidden_bullet));
    drop(app);

    let rendered = Command::new(env!("CARGO_BIN_EXE_ablebase"))
        .args([
            "render",
            "--selection",
            selection_id,
            "--format",
            "docx",
            "--db",
        ])
        .arg(&db_path)
        .arg("--out")
        .arg(out.path())
        .output()
        .unwrap();
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let envelope: serde_json::Value = serde_json::from_slice(&rendered.stdout).unwrap();
    let path = envelope["result"]["docx_path"].as_str().unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut part = |name| {
        let mut xml = String::new();
        zip.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
        xml
    };
    let document = part("word/document.xml");
    assert!(document.contains("Selected Research &amp; Work"));
    assert!(document.contains("Built Python &lt;ETL&gt; &amp; reviewed Café data"));
    assert!(!document.contains("Cut dashboard query latency"));
    assert!(document.contains("Northwind Analytics · Remote · Jun 2025 – Aug 2025"));
    assert!(document.contains("<w:numPr>"));
    assert!(document.contains(r#"w:w="11906" w:h="16838""#));
    let rels = part("word/_rels/document.xml.rels");
    assert!(rels.contains("https://github.com/alex-rivera-demo"));
    assert!(part("word/styles.xml").contains(r#"w:styleId="Heading1""#));
}
