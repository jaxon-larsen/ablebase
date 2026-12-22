#[path = "support/demo.rs"]
mod demo;
#[path = "support/exports.rs"]
mod exports;
use serde_json::{json, Value};
use std::path::Path;
fn call(db: &Path, command: &str, params: Value) -> Value {
    let (response, exit) = ablebase_build::dispatch_json(
        json!({"schema_version":3,"command":command,"params":params})
            .to_string()
            .as_bytes(),
        Some(db),
    );
    assert_eq!(exit, 0, "{command}: {:?}", response.error);
    response.result.unwrap()
}
#[test]
fn demo_sources_and_linked_exports_survive_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("demo.db");
    demo::seed(&db);
    let entries = call(&db, "entry.list", json!({}));
    assert!(entries["links"].as_array().unwrap().len() >= 5);
    let work = entries["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["data"]["organization"] == "Northwind Analytics")
        .unwrap();
    let id = &call(
        &db,
        "resume.build",
        json!({"template_id":"comprehensive","page_target":0}),
    )["resume_id"];
    let preview = call(&db, "resume.preview", json!({"resume_id":id}));
    let map = preview["document_map"].as_array().unwrap();
    let parent = map.iter().find(|p| p["source_id"] == work["id"]).unwrap();
    assert!(map
        .iter()
        .any(|b| b["parent_id"] == parent["id"] && b["source_id"] == work["bullets"][0]["id"]));
    for fmt in ["pdf", "docx"] {
        let path = dir.path().join(format!("example.{fmt}"));
        let result = call(
            &db,
            "resume.export",
            json!({"resume_id":id,"format":fmt,"path":path}),
        );
        assert_eq!(result["document_map"], preview["document_map"]);
        let text = if fmt == "pdf" {
            exports::extract_pdf_text(&path)
        } else {
            let (text, rels) = exports::docx_parts(&path);
            assert!(rels.contains("https://github.com/alex-rivera-demo/shelfmark"));
            Some(text)
        };
        if let Some(text) = text {
            for marker in [
                "Alex Rivera",
                "Northwind Analytics",
                "ShelfMark",
                "AWS Certified Cloud Practitioner",
                "PostgreSQL",
            ] {
                assert!(text.contains(marker), "{marker}: {text}")
            }
        }
    }
    let dest = dir.path().join("site.json");
    call(&db, "portfolio.export", json!({"path":dest}));
    let site = std::fs::read_to_string(&dest).unwrap();
    assert!(site.contains("ShelfMark"));
    assert!(!site.contains(id.as_str().unwrap()));
    assert_eq!(
        call(&db, "resume.exports", json!({"resume_id":id}))["exports"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}
