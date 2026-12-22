#[path = "support/exports.rs"]
mod exports;
use std::io::Write;
use std::process::{Command, Stdio};

fn request(db: &std::path::Path, input: &str, exit: i32) -> serde_json::Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ablebase"))
        .arg("--db")
        .arg(db)
        .arg("json")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(exit),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let body: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(body["schema_version"], 3);
    assert_eq!(body["ok"], exit == 0);
    assert!(body.get("id").is_some());
    body
}

#[test]
fn old_request_never_writes() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("absent/library.db");
    for input in [
        "{",
        r#"{"schema_version":2,"id":"old","command":"job.list","params":{}}"#,
        r#"{"schema_version":3,"command":"job.list","params":{}}"#,
        r#"{"schema_version":3,"command":"library.info","params":{"extra":1}}"#,
    ] {
        let body = request(&db, input, 2);
        assert!(!db.parent().unwrap().exists(), "{input}");
        if input.contains("old") {
            assert_eq!(body["id"], "old");
            assert_eq!(body["error"]["code"], "unsupported_schema");
        }
    }
}

#[test]
fn retired_commands_never_open_a_library() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("absent.db");
    for command in [
        "job.load",
        "job.upsert",
        "job.get",
        "job.list",
        "job.match",
        "match",
        "score",
        "pack",
        "selection.get",
        "selection.evidence",
        "selection.patch",
        "selection.apply_evidence",
        "review.get",
        "validate",
        "render",
        "history.undo",
        "history.redo",
        "history.exports",
        "site.export",
        "entity.upsert",
        "link.create",
        "settings.preset",
        "preset.list",
    ] {
        let input = serde_json::json!({"schema_version":3,"command":command,"params":{}});
        let body = request(&db, &input.to_string(), 2);
        assert_eq!(body["error"]["code"], "unknown_command", "{command}");
        assert!(!db.exists());
    }
}

#[test]
fn json_command_and_parameter_errors_are_distinct() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("absent.db");
    for (command, params, code) in [
        (
            "resume.export",
            serde_json::json!({"resume_id":"a","format":"txt","path":"a.txt"}),
            "invalid_params",
        ),
        (
            "resume.edit",
            serde_json::json!({"resume_id":"a","expected_revision":1,"edits":[{"op":"bad"}]}),
            "invalid_params",
        ),
        (
            "library.info",
            serde_json::json!({"command":"library.create"}),
            "invalid_params",
        ),
        (
            "resume.unknown",
            serde_json::json!({"path":"a"}),
            "unknown_command",
        ),
    ] {
        let input = serde_json::json!({"schema_version":3,"command":command,"params":params});
        assert_eq!(request(&db, &input.to_string(), 2)["error"]["code"], code);
    }
    assert!(!db.exists());
}

#[test]
fn json_help_describes_public_commands() {
    let output = Command::new(env!("CARGO_BIN_EXE_ablebase"))
        .args(["json", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains(r#""schema_version":3"#));
    for name in [
        "library.info",
        "library.create",
        "library.backup",
        "resume.create",
        "entry.create",
        "entry.update",
        "entry.delete",
        "entry.list",
        "entry.get",
        "entry.link",
        "entry.unlink",
        "resume.edit",
        "resume.evidence",
        "resume.save_evidence",
        "resume.list",
        "resume.duplicate",
        "resume.delete",
        "resume.undo",
        "resume.redo",
        "resume.review",
        "resume.acknowledge",
        "resume.refill",
        "resume.refit",
        "resume.exports",
        "resume.get",
        "resume.preview",
        "resume.export",
    ] {
        assert!(help.contains(name), "{name}");
    }
    for name in [
        "library.settings",
        "template.list",
        "template.get",
        "template.save",
        "template.delete",
        "template.sections",
        "resume.match",
        "resume.score",
        "resume.build",
    ] {
        assert!(help.contains(name));
    }
    let version = Command::new(env!("CARGO_BIN_EXE_ablebase"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim(),
        format!("ablebase {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn storage_contract_guards_existing_data() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("library.db");
    let create = r#"{"schema_version":3,"command":"library.create","params":{}}"#;
    assert_eq!(request(&db, create, 0)["result"]["schema_version"], "10");
    let before = std::fs::read(&db).unwrap();
    request(&db, create, 1);
    request(
        &db,
        r#"{"schema_version":2,"command":"settings.preset","params":{"preset":"tech-starter"}}"#,
        2,
    );
    let info = request(&db, r#"{"schema_version":3,"command":"library.info"}"#, 0);
    assert_eq!(info["result"]["requires_upgrade"], false);
    assert_eq!(std::fs::read(&db).unwrap(), before);
    let zip = dir.path().join("backup.zip");
    let backup =
        serde_json::json!({"schema_version":3,"command":"library.backup","params":{"path":zip}});
    request(&db, &backup.to_string(), 0);
    assert!(zip.is_file());
    let restore = serde_json::json!({"schema_version":3,"command":"library.restore","params":{"path":zip,"mode":"replace"}});
    let preview = request(&db, &restore.to_string(), 0);
    assert_eq!(preview["result"]["format_version"], 3);
}

#[test]
fn manual_resume_round_trip() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("manual.db");
    let call = |command: &str, params: serde_json::Value, exit| {
        let input = json!({"schema_version":3,"command":command,"params":params});
        request(&db, &input.to_string(), exit)
    };
    call("library.create", json!({}), 0);
    let created = call(
        "resume.create",
        json!({"label":"First resume","template_id":"blank"}),
        0,
    );
    let id = &created["result"]["resume_id"];
    let edit = json!({"resume_id":id,"expected_revision":1,"edits":[
        {"op":"set_profile","fields":{"full_name":"Alex Example","email":"alex@example.org"}},
        {"op":"add_section","id":"jobs","title":"Experience"},
        {"op":"add_section","id":"skills","title":"Skills"},
        {"op":"add_placement","section_id":"jobs","placement":{
            "id":"first","kind":"role","fields":{"title":"Intern","organization":"Northwind"},
            "children":[{"id":"a","kind":"bullet","fields":{"text":"Built the pipeline"}}]}},
        {"op":"add_placement","section_id":"jobs","placement":{
            "id":"second","kind":"role","fields":{"title":"Lead","organization":"Contoso"},
            "links":{"Portfolio":"https://example.org/old"},
            "children":[{"id":"b","kind":"bullet","fields":{"text":"Led the team"}}]}},
        {"op":"add_placement","section_id":"skills","placement":{
            "id":"tools","kind":"skill_group","fields":{"title":"Tools"},
            "children":[{"id":"rust","kind":"skill","fields":{"name":"Rust"}},
                        {"id":"sql","kind":"skill","fields":{"name":"Old skill"}}]}}
    ]});
    call("resume.edit", edit.clone(), 0);
    let get = json!({"resume_id":id});
    let before = call("resume.get", get.clone(), 0);
    assert_eq!(before["result"]["revision"], 2);
    call("resume.edit", edit, 1);
    let mut changes = json!({"resume_id":id,"expected_revision":2,"dry_run":true,"edits":[
        {"op":"update_placement","placement_id":"first","fields":{"title":"Engineer"}},
        {"op":"update_placement","placement_id":"second","fields":{"title":"Manager"},
            "links":{"Portfolio":"https://example.org/work"}},
        {"op":"update_placement","placement_id":"sql","fields":{"name":"SQL"}}
    ]});
    let trial = call("resume.edit", changes.clone(), 0);
    assert_eq!(call("resume.get", get.clone(), 0), before);
    changes["dry_run"] = json!(false);
    call("resume.edit", changes, 0);
    let saved = call("resume.get", get.clone(), 0);
    assert_eq!(saved["result"]["revision"], 3);
    let preview = call("resume.preview", get.clone(), 0);
    let view = &preview["result"];
    assert_eq!(view["document_map"], trial["result"]["document_map"]);
    assert!(view["svg"]
        .as_str()
        .unwrap()
        .contains("https://example.org/work"));
    assert_eq!(
        view["printed"]["placement_ids"],
        json!(["first", "a", "second", "b", "tools", "rust", "sql"])
    );
    assert_eq!(view["printed"]["source_ids"], json!([]));
    assert_eq!(view["page_count"], 1);
    assert!(view["svg"].as_str().unwrap().contains("block:first"));
    for (bullet, parent) in [("a", "first"), ("b", "second")] {
        let block = view["document_map"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["id"] == bullet)
            .unwrap();
        assert_eq!(block["parent_id"], parent);
    }
    let bad = call(
        "resume.edit",
        json!({"resume_id":id,"expected_revision":3,"edits":[
        {"op":"update_placement","placement_id":"first","fields":{"title":" "}}]}),
        2,
    );
    assert!(bad["error"]["message"].as_str().unwrap().contains("title"));
    call(
        "resume.edit",
        json!({"resume_id":id,"expected_revision":3,"edits":[
        {"op":"update_placement","placement_id":"first","links":{"Bad":"file:///private"}}]}),
        2,
    );
    assert_eq!(call("resume.get", get.clone(), 0), saved);
    for format in ["pdf", "docx"] {
        let path = dir.path().join(format!("draft.{format}"));
        let exported = call(
            "resume.export",
            json!({"resume_id":id,"format":format,"path":path}),
            0,
        );
        assert_eq!(exported["result"]["document_map"], view["document_map"]);
        assert_eq!(exported["result"]["revision"], 3);
        let bytes = std::fs::read(&path).unwrap();
        let text = if format == "pdf" {
            assert!(!String::from_utf8_lossy(&bytes).contains("block:"));
            exports::extract_pdf_text(&path)
        } else {
            let (xml, rels) = exports::docx_parts(&path);
            assert!(rels.contains("https://example.org/work"));
            assert!(!rels.contains("block:"));
            Some(xml)
        };
        if let Some(text) = text {
            let mut rest = text.as_str();
            for marker in [
                "Alex Example",
                "Engineer",
                "Northwind",
                "Built the pipeline",
                "Manager",
                "Contoso",
                "Led the team",
                "Tools",
                "Rust",
                "SQL",
            ] {
                rest = rest
                    .split_once(marker)
                    .unwrap_or_else(|| panic!("missing {marker} in {format}"))
                    .1;
            }
        }
        assert_eq!(
            exported["result"]["sha256"],
            ablebase_render::sha256_hex(&bytes)
        );
    }
    let hidden = call(
        "resume.edit",
        json!({"resume_id":id,"expected_revision":3,"edits":[
        {"op":"update_placement","placement_id":"first","hidden":true}]}),
        0,
    );
    assert_eq!(hidden["result"]["revision"], 4);
    let after = call("resume.preview", get, 0);
    assert_eq!(
        after["result"]["printed"]["placement_ids"],
        json!(["second", "b", "tools", "rust", "sql"])
    );
}

#[test]
fn generated_snapshot_is_independent() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("build.db");
    let db = ablebase_core::Db::create(&path).unwrap();
    let skill = db
        .entry_write(
            &json!({"preset":"skill","data":{"name":"Rust","aliases":["Ferris"]}}),
            true,
        )
        .unwrap();
    let call = |command: &str, params| {
        request(
            &path,
            &json!({"schema_version":3,"command":command,"params":params}).to_string(),
            0,
        )["result"]
            .clone()
    };
    let a = call("resume.build", json!({"page_target":0}));
    let b = call("resume.build", json!({}));
    assert_ne!(a["resume_id"], b["resume_id"]);
    assert_eq!(a["revision"], 1);
    let query = json!({"resume_id":a["resume_id"]});
    let saved = call("resume.get", query.clone());
    assert_eq!(saved["document"]["page_target"], 0);
    let preview = call("resume.preview", query.clone());
    assert_eq!(preview["printed"]["source_ids"], json!([skill]));
    assert_ne!(
        preview["printed"]["placement_ids"],
        preview["printed"]["source_ids"]
    );
    db.entry_write(
        &json!({"preset":"skill","id":skill,"data":{"name":"Renamed"}}),
        false,
    )
    .unwrap();
    assert_eq!(
        call("resume.preview", query)["document_map"],
        preview["document_map"]
    );
}
