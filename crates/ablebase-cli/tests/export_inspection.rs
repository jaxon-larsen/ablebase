//! Inspect exported PDF and DOCX files for both original-format and template drafts.

use std::fs;
use std::io::Read;
use std::path::Path;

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

fn call(app: &mut App, command: &str, params: serde_json::Value) -> serde_json::Value {
    ablebase_build::handle_request(
        app,
        Request {
            schema_version: 2,
            id: None,
            command: command.into(),
            params,
        },
    )
    .unwrap_or_else(|error| panic!("{command} failed: {error:?}"))
}

fn seeded_app(db: Db) -> App {
    std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
    let mut app = App { db };
    let seed = fs::read_to_string(workspace_root().join("fixtures/demo/seed.jsonl"))
        .expect("read demo seed");
    for line in seed.lines().filter(|line| !line.trim().is_empty()) {
        handle(&mut app, line);
    }
    app
}

fn extract_pdf_text(path: &Path) -> Option<String> {
    match std::process::Command::new("pdftotext")
        .args([path.to_str().unwrap(), "-"])
        .output()
    {
        Ok(output) => {
            assert!(
                output.status.success(),
                "pdftotext failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            Some(String::from_utf8_lossy(&output.stdout).into_owned())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if std::env::var_os("CI").is_some() {
                panic!("pdftotext is required in CI");
            }
            None
        }
        Err(error) => panic!("pdftotext failed to start: {error}"),
    }
}

fn docx_parts(path: &Path) -> (String, String) {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut document = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut document)
        .unwrap();
    let mut rels = String::new();
    zip.by_name("word/_rels/document.xml.rels")
        .unwrap()
        .read_to_string(&mut rels)
        .unwrap();
    (document, rels)
}

fn assert_markers(label: &str, text: &str) {
    let first = text
        .find("First sentence.")
        .unwrap_or_else(|| panic!("{label} missing first line: {text}"));
    let second = text
        .find("Second sentence.")
        .unwrap_or_else(|| panic!("{label} missing second line: {text}"));
    assert!(first < second, "{label} lost multiline order: {text}");
    assert!(
        text[first + "First sentence.".len()..second].contains('\n'),
        "{label} flattened the multiline bullet: {text}"
    );
    let reordered_first = text
        .find("Added fuzzy search")
        .unwrap_or_else(|| panic!("{label} missing reordered bullet: {text}"));
    let reordered_second = text
        .find("SQLite-backed Rust CLI")
        .unwrap_or_else(|| panic!("{label} missing original first bullet: {text}"));
    assert!(
        reordered_first < reordered_second,
        "{label} ignored bullet_order: {text}"
    );
    assert!(
        !text.contains("Cut dashboard query latency"),
        "{label} still shows the hidden bullet: {text}"
    );
    assert!(
        text.contains("Expected May 2031") || text.contains("May 2031"),
        "{label} missing education override: {text}"
    );
}

#[test]
fn exported_pdf_and_docx_keep_edits_for_original_and_template_drafts() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("export.db");
    let mut app = seeded_app(Db::open(&db_path).unwrap());
    let original_education = json!(app.db.get_education("education/cascade-bs").unwrap());

    for (starter, selection) in [
        (None, "selection/original-export"),
        (Some("technical"), "selection/template-export"),
    ] {
        let mut build = json!({
            "general": true,
            "selection_id": selection,
            "page_target": 0
        });
        if let Some(name) = starter {
            build["starter"] = json!(name);
            call(&mut app, "resume.build", build);
        } else {
            call(&mut app, "pack", build);
        }

        let first = "projects/shelfmark:0";
        let second = "projects/shelfmark:1";
        call(
            &mut app,
            "resume.edit",
            json!({
                "selection_id": selection,
                "scope": "once",
                "target": "experience/cascade-ta:0",
                "field": "text",
                "text": "First sentence.\nSecond sentence."
            }),
        );
        call(
            &mut app,
            "selection.patch",
            json!({
                "id": selection,
                "bullet_order": [second, first]
            }),
        );
        call(
            &mut app,
            "resume.edit",
            json!({
                "selection_id": selection,
                "scope": "once",
                "target": "experience/northwind:1",
                "field": "hidden",
                "text": ""
            }),
        );
        call(
            &mut app,
            "resume.update",
            json!({
                "selection_id": selection,
                "fields": { "education/cascade-bs/graduation": "May 2031" }
            }),
        );

        let pdf = call(
            &mut app,
            "render",
            json!({
                "selection_id": selection,
                "format": "pdf",
                "out_dir": dir.path().join(format!("{selection}-pdf"))
            }),
        );
        let docx = call(
            &mut app,
            "render",
            json!({
                "selection_id": selection,
                "format": "docx",
                "out_dir": dir.path().join(format!("{selection}-docx"))
            }),
        );

        if let Some(text) = extract_pdf_text(Path::new(pdf["pdf_path"].as_str().unwrap())) {
            assert_markers(&format!("{selection} pdf"), &text);
            let bytes = fs::read(pdf["pdf_path"].as_str().unwrap()).unwrap();
            let raw = String::from_utf8_lossy(&bytes);
            assert!(
                raw.contains("https://github.com/alex-rivera-demo")
                    || text.contains("https://github.com/alex-rivera-demo")
                    || text.contains("github.com/alex-rivera-demo"),
                "{selection} pdf lost the public link"
            );
            assert!(
                !raw.contains("block:"),
                "{selection} pdf still contains a preview block: link"
            );
        }

        let (document, rels) = docx_parts(Path::new(docx["docx_path"].as_str().unwrap()));
        assert!(document.contains("First sentence."), "{document}");
        assert!(document.contains("Second sentence."), "{document}");
        assert!(
            document.contains("<w:br/>") || document.contains("<w:br "),
            "{selection} docx missing a line break: {document}"
        );
        let fuzzy = document
            .find("Added fuzzy search")
            .expect("reordered docx bullet");
        let sqlite = document
            .find("SQLite-backed Rust CLI")
            .expect("original docx bullet");
        assert!(fuzzy < sqlite, "{selection} docx ignored bullet_order");
        assert!(
            !document.contains("Cut dashboard query latency"),
            "{selection} docx still shows the hidden bullet"
        );
        assert!(
            document.contains("May 2031"),
            "{selection} docx missing education override"
        );
        assert!(
            rels.contains("https://github.com/alex-rivera-demo"),
            "{selection} docx lost the public link"
        );
        assert!(
            !document.contains("block:"),
            "{selection} docx contains a preview block: link"
        );
    }

    assert_eq!(
        original_education,
        json!(app.db.get_education("education/cascade-bs").unwrap())
    );
}
