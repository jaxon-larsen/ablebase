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

const HIDDEN_TEXT: &str = "HIDDEN_TEXT_SENTINEL";
const HIDDEN_URL: &str = "https://hidden.invalid/secret-path";
const HIDDEN_SKILL: &str = "HiddenSkillSentinel";
const SCORE_TERM: &str = "ZirconiumWidget";
const VISIBLE: &str = "Visible control";
const TYPED_LINK: &str = "https://example.org/typed-link";
const RESUME_TEXT: &str = "Public resume note";
const BOTH_LINK: &str = "https://example.org/both-link";
const LIBRARY_ONLY: &str = "LIBRARY_ONLY_SENTINEL";
const PORTFOLIO_ONLY: &str = "PORTFOLIO_ONLY_SENTINEL";

fn call_err(db: &Path, command: &str, params: Value, exit: i32) -> Value {
    let (response, status) = ablebase_build::dispatch_json(
        json!({"schema_version":3,"command":command,"params":params})
            .to_string()
            .as_bytes(),
        Some(db),
    );
    assert_eq!(status, exit, "{command}: {:?}", response.error);
    serde_json::to_value(response.error.unwrap()).unwrap()
}

fn mixed_fields(skill: &str) -> Value {
    json!([
        {"label":"Internal note","role":"","hidden":true,"value":HIDDEN_TEXT},
        {"label":"Internal URL","role":"","hidden":true,"value":HIDDEN_URL},
        {"label":"Internal skills","role":"skills","hidden":true,"value":skill},
        {"label":"Score trap","role":"","hidden":true,"value":SCORE_TERM},
        {"label":"Visible","role":"","value":VISIBLE},
        {"label":"Typed","role":"url","value":TYPED_LINK},
        {"id":"resume-text","kind":"text","label":"Note","content":RESUME_TEXT,"destination":"resume"},
        {"id":"both-link","kind":"link","label":"Both","content":BOTH_LINK,"destination":"both"},
        {"id":"library-text","kind":"text","label":"Private","content":LIBRARY_ONLY,"destination":"library"},
        {"id":"portfolio-text","kind":"text","label":"Site","content":PORTFOLIO_ONLY,"destination":"portfolio"}
    ])
}

fn seed_hidden_role(db: &Path) -> (String, String) {
    call(db, "library.create", json!({}));
    let skill = call(
        db,
        "entry.create",
        json!({"kind":"skill","name":HIDDEN_SKILL}),
    )["entry_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let role = call(
        db,
        "entry.create",
        json!({
            "kind":"experience",
            "title":"Analyst",
            "organization":"City Works",
            "fields": mixed_fields(&skill)
        }),
    )["entry_id"]
        .as_str()
        .unwrap()
        .to_owned();
    (role, skill)
}

fn details_of<'a>(document: &'a Value, source: &str) -> &'a str {
    document["sections"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["placements"].as_array().into_iter().flatten())
        .find(|p| p["source_id"] == source)
        .and_then(|p| p["fields"]["details"].as_str())
        .unwrap_or("")
}

fn assert_public_output(db: &Path, resume_id: &Value, source: &str, dir: &Path) {
    let saved = call(db, "resume.get", json!({"resume_id":resume_id}));
    let details = details_of(&saved["document"], source);
    assert!(details.contains(VISIBLE), "{details}");
    assert!(details.contains(RESUME_TEXT), "{details}");
    for hidden in [HIDDEN_TEXT, HIDDEN_URL, HIDDEN_SKILL, SCORE_TERM] {
        assert!(!details.contains(hidden), "{details}");
    }
    let preview = call(db, "resume.preview", json!({"resume_id":resume_id}));
    let preview_text = preview.to_string();
    for hidden in [HIDDEN_TEXT, HIDDEN_URL, SCORE_TERM] {
        assert!(!preview_text.contains(hidden), "{preview_text}");
    }
    assert!(preview_text.contains(VISIBLE), "{preview_text}");
    assert!(preview_text.contains(TYPED_LINK), "{preview_text}");
    assert!(preview_text.contains(BOTH_LINK), "{preview_text}");
    for private in [LIBRARY_ONLY, PORTFOLIO_ONLY] {
        assert!(!preview_text.contains(private), "{preview_text}");
    }
    for fmt in ["pdf", "docx"] {
        let path = dir.join(format!("hidden.{fmt}"));
        call(
            db,
            "resume.export",
            json!({"resume_id":resume_id,"format":fmt,"path":path}),
        );
        let text = if fmt == "pdf" {
            exports::extract_pdf_text(&path).unwrap_or_default()
        } else {
            let (document, rels) = exports::docx_parts(&path);
            format!("{document}{rels}")
        };
        if !text.is_empty() {
            for hidden in [HIDDEN_TEXT, HIDDEN_URL, SCORE_TERM] {
                assert!(!text.contains(hidden), "{fmt}: {text}");
            }
            assert!(text.contains(VISIBLE), "{fmt}: {text}");
            assert!(
                text.contains("typed-link") || text.contains(TYPED_LINK),
                "{fmt}: {text}"
            );
        }
    }
}

fn write_schema9(path: &Path, skill: &str, role: &str) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch(include_str!("../../ablebase-core/migrations/001_init.sql"))
        .unwrap();
    conn.execute_batch(include_str!(
        "../../ablebase-core/migrations/007_portfolio_visibility.sql"
    ))
    .unwrap();
    conn.execute_batch(include_str!(
        "../../ablebase-core/migrations/008_skill_match_flags.sql"
    ))
    .unwrap();
    conn.execute_batch(include_str!(
        "../../ablebase-core/migrations/009_entries.sql"
    ))
    .unwrap();
    conn.execute(
        "INSERT INTO entry(id,preset,data,fields) VALUES(?1,'skill',?2,'[]')",
        rusqlite::params![
            skill,
            json!({"id":skill,"name":HIDDEN_SKILL,"skill_kind":"skill"}).to_string()
        ],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO entry(id,preset,data,fields) VALUES(?1,'experience',?2,?3)",
        rusqlite::params![
            role,
            json!({"id":role,"title":"Analyst","organization":"City Works"}).to_string(),
            mixed_fields(skill).to_string()
        ],
    )
    .unwrap();
}

#[test]
fn hidden_legacy_fields_stay_out_of_new_resumes() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("hidden.db");
    let (role, _) = seed_hidden_role(&db);
    let stored = call(&db, "entry.get", json!({"entry_id":role}));
    assert_eq!(
        stored["fields"],
        mixed_fields(stored["fields"][2]["value"].as_str().unwrap())
    );
    let scored = call(
        &db,
        "resume.score",
        json!({"posting":HIDDEN_SKILL,"confirmed_skills":[]}),
    );
    let control_dir = tempfile::tempdir().unwrap();
    let control = control_dir.path().join("control.db");
    call(&control, "library.create", json!({}));
    call(
        &control,
        "entry.create",
        json!({"kind":"skill","name":HIDDEN_SKILL}),
    );
    call(
        &control,
        "entry.create",
        json!({"kind":"experience","title":"Analyst","organization":"City Works","fields":[{"label":"Visible","role":"","value":VISIBLE}]}),
    );
    let control_score = call(
        &control,
        "resume.score",
        json!({"posting":HIDDEN_SKILL,"confirmed_skills":[]}),
    );
    assert_ne!(
        scored["entity_scores"], control_score["entity_scores"],
        "hidden skill references should still affect ranking: {scored} vs {control_score}"
    );
    let built = call(
        &db,
        "resume.build",
        json!({"template_id":"comprehensive","page_target":0}),
    );
    assert_public_output(&db, &built["resume_id"], &role, dir.path());
    assert_eq!(
        call(&db, "entry.get", json!({"entry_id":role}))["fields"],
        stored["fields"]
    );

    let mut assembled = json!({"mode":"automatic","label":"Assembled","template_id":"comprehensive","page_target":0});
    let preview = call(&db, "resume.assemble", assembled.clone());
    assert!(!preview.to_string().contains(HIDDEN_URL), "{preview}");
    assembled["preview_id"] = preview["preview_id"].clone();
    assembled["confirm"] = json!(true);
    let saved = call(&db, "resume.assemble", assembled);
    let assembled_doc = call(&db, "resume.get", json!({"resume_id":saved["resume_id"]}));
    assert!(!details_of(&assembled_doc["document"], &role).contains(HIDDEN_URL));

    let manual = call(
        &db,
        "resume.create",
        json!({"label":"Manual","template_id":"blank","sections":[{"id":"work","title":"Experience","sources":["experience"]}]}),
    );
    let added = call(
        &db,
        "resume.edit",
        json!({
            "resume_id": manual["resume_id"],
            "expected_revision": 1,
            "edits":[{"op":"add_evidence","section_id":"work","source_id":role}]
        }),
    );
    assert!(!details_of(&added["document"], &role).contains(HIDDEN_URL));

    let first = call(
        &db,
        "resume.create",
        json!({"label":"Refill","template_id":"blank","sections":[{"id":"work","title":"Experience","sources":["experience"]}]}),
    );
    let extra = call(
        &db,
        "entry.create",
        json!({"kind":"experience","title":"Later role","organization":"City Works"}),
    )["entry_id"]
        .clone();
    call(
        &db,
        "resume.edit",
        json!({
            "resume_id": first["resume_id"],
            "expected_revision": 1,
            "edits":[{"op":"add_evidence","section_id":"work","source_id":extra}]
        }),
    );
    let refill = call(
        &db,
        "resume.refill",
        json!({"resume_id":first["resume_id"],"expected_revision":2,"apply":true}),
    );
    let refilled = call(&db, "resume.get", json!({"resume_id":first["resume_id"]}));
    assert!(details_of(&refilled["document"], &role).contains(VISIBLE));
    assert!(!details_of(&refilled["document"], &role).contains(HIDDEN_URL));
    assert!(!refill["added"].as_array().unwrap().is_empty());
}

#[test]
fn schema9_conversion_omits_hidden_fields_from_new_drafts() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("legacy.db");
    let dest = dir.path().join("converted.db");
    let skill = "skills/hidden-skill";
    let role = "experience/hidden-role";
    write_schema9(&source, skill, role);
    let before = std::fs::read(&source).unwrap();
    let _host = HostGuard::new(dir.path());
    let preview = call(&source, "library.upgrade", json!({"destination": dest}));
    let activated = call(
        &source,
        "library.upgrade",
        json!({"destination": dest, "preview_id": preview["preview_id"], "confirm": true}),
    );
    assert_eq!(activated["status"], "activated");
    assert_eq!(std::fs::read(&source).unwrap(), before);
    let stored = call(&dest, "entry.get", json!({"entry_id":role}));
    assert_eq!(stored["fields"][0]["hidden"], true);
    let built = call(
        &dest,
        "resume.build",
        json!({"template_id":"comprehensive","page_target":0}),
    );
    assert_public_output(&dest, &built["resume_id"], role, dir.path());
}

struct HostGuard {
    prev: Vec<(&'static str, Option<std::ffi::OsString>)>,
}
impl HostGuard {
    fn new(root: &Path) -> Self {
        let prev = ["LOCALAPPDATA", "XDG_DATA_HOME"]
            .into_iter()
            .map(|k| (k, std::env::var_os(k)))
            .collect();
        std::env::set_var("LOCALAPPDATA", root);
        std::env::set_var("XDG_DATA_HOME", root);
        Self { prev }
    }
}
impl Drop for HostGuard {
    fn drop(&mut self) {
        for (k, v) in self.prev.drain(..) {
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
    }
}

#[test]
fn saved_drafts_with_hidden_copies_require_review_before_export() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("saved.db");
    let (role, skill) = seed_hidden_role(&db);
    let built = call(
        &db,
        "resume.build",
        json!({"template_id":"comprehensive","page_target":0}),
    );
    let id = built["resume_id"].clone();
    let saved = call(&db, "resume.get", json!({"resume_id":id}));
    let placement = saved["document"]["sections"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["placements"].as_array().into_iter().flatten())
        .find(|p| p["source_id"] == role)
        .unwrap()["id"]
        .clone();
    let stale = format!(
        "{HIDDEN_TEXT} {HIDDEN_URL} {HIDDEN_SKILL} {SCORE_TERM} {VISIBLE} {TYPED_LINK} Note: {RESUME_TEXT}"
    );
    let edited = call(
        &db,
        "resume.edit",
        json!({
            "resume_id": id,
            "expected_revision": saved["revision"],
            "edits":[{"op":"update_placement","placement_id":placement,"fields":{"details": stale}}]
        }),
    );
    let review = call(&db, "resume.review", json!({"resume_id":id}));
    let review_text = review.to_string();
    for hidden in [HIDDEN_TEXT, HIDDEN_URL, SCORE_TERM] {
        assert!(!review_text.contains(hidden), "{review_text}");
    }
    assert!(
        review["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "hidden_fields"),
        "{review}"
    );
    let pdf = dir.path().join("blocked.pdf");
    let err = call_err(
        &db,
        "resume.export",
        json!({"resume_id":id,"format":"pdf","path":pdf}),
        1,
    );
    assert!(!pdf.exists());
    assert!(!err.to_string().contains(HIDDEN_URL), "{err}");
    assert_eq!(
        call(&db, "resume.exports", json!({"resume_id":id}))["exports"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    // Excluding the source from automatic drafts must not lift the block.
    call(&db, "entry.update", json!({"entry_id":role,"exclude":true}));
    let excluded = call(&db, "resume.review", json!({"resume_id":id}));
    assert!(
        excluded["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "hidden_fields"),
        "{excluded}"
    );
    call_err(
        &db,
        "resume.export",
        json!({"resume_id":id,"format":"pdf","path":pdf}),
        1,
    );
    assert!(!pdf.exists());
    call(
        &db,
        "entry.update",
        json!({"entry_id":role,"exclude":false}),
    );

    let issue = review["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["code"] == "hidden_fields")
        .unwrap();
    let replaced = call(
        &db,
        "resume.edit",
        json!({
            "resume_id": id,
            "expected_revision": edited["revision"],
            "edits":[{
                "op":"use_library",
                "placement_id": placement,
                "field":"details",
                "expected_issue_id": issue["id"]
            }]
        }),
    );
    assert!(!details_of(&replaced["document"], &role).contains(HIDDEN_URL));
    call(
        &db,
        "resume.export",
        json!({"resume_id":id,"format":"pdf","path":dir.path().join("clean.pdf")}),
    );
    let undone = call(
        &db,
        "resume.undo",
        json!({"resume_id":id,"expected_revision":replaced["revision"]}),
    );
    assert!(details_of(&undone["document"], &role).contains(HIDDEN_URL));
    let blocked = dir.path().join("undo.pdf");
    call_err(
        &db,
        "resume.export",
        json!({"resume_id":id,"format":"pdf","path":blocked}),
        1,
    );
    assert!(!blocked.exists());

    let edited_copy = call(
        &db,
        "resume.edit",
        json!({
            "resume_id": id,
            "expected_revision": undone["revision"],
            "edits":[{"op":"update_placement","placement_id":placement,"fields":{"details": format!("Edited {HIDDEN_URL} {VISIBLE}")}}]
        }),
    );
    let edited_review = call(&db, "resume.review", json!({"resume_id":id}));
    assert!(
        !edited_review.to_string().contains(HIDDEN_URL),
        "{edited_review}"
    );
    assert!(
        edited_review["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "hidden_fields"),
        "{edited_review}"
    );
    call_err(
        &db,
        "resume.export",
        json!({"resume_id":id,"format":"docx","path":dir.path().join("edited.docx")}),
        1,
    );

    call(&db, "entry.delete", json!({"entry_id":role}));
    let missing = call(&db, "resume.review", json!({"resume_id":id}));
    assert!(
        missing["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "missing_source"),
        "{missing}"
    );
    let after_delete = call(&db, "resume.get", json!({"resume_id":id}));
    assert_eq!(after_delete["revision"], edited_copy["revision"]);
    assert!(details_of(&after_delete["document"], &role).contains(HIDDEN_URL));
    let _ = skill;
}
