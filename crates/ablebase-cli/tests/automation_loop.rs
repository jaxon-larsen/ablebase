//! Exercise the installed interface in an empty working directory.
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};
#[path = "support/exports.rs"]
mod exports;

#[test]
fn public_automation_loop() {
    let root = tempfile::tempdir().unwrap();
    let db = root.path().join("example.db");
    let run = |args: &[&str], input: Value| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ablebase"))
            .current_dir(root.path())
            .env("ABLEBASE_LEXICAL_ONLY", "1")
            .arg("--db")
            .arg(&db)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        if !input.is_null() {
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.to_string().as_bytes())
                .unwrap();
        }
        let result = child.wait_with_output().unwrap();
        assert!(
            result.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&result.stdout)
        );
        let body: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(body["schema_version"], 3);
        body["result"].clone()
    };
    let api = |command: &str, params: Value| {
        run(
            &["json"],
            json!({"command":command,"schema_version":3,"params":params}),
        )
    };
    run(&["library", "create"], Value::Null);
    let role = api(
        "entry.create",
        json!({"kind":"experience","title":"Engineer","organization":"Example","skills":[{"name":"Kubernetes","aliases":["K8s"]}]}),
    );
    let bullet = api(
        "entry.create",
        json!({"kind":"bullet","parent_id":role["entry_id"],"text":"Built Kubernetes services"}),
    );
    let posting = "Required: K8s";
    let proposal = api("resume.match", json!({"posting":posting}));
    let skill = &proposal["matched"][0]["skill_id"];
    assert_eq!(skill, &role["skill_ids"][0]);
    let built = run(
        &[
            "resume",
            "build",
            "--posting",
            posting,
            "--skills",
            skill.as_str().unwrap(),
            "--page-target",
            "2.0",
        ],
        Value::Null,
    );
    let id = &built["resume_id"];
    let read = |cmd| api(cmd, json!({"resume_id":id}));
    let draft = read("resume.get");
    let placement = draft["document"]["sections"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["placements"].as_array().into_iter().flatten())
        .find(|p| p["source_id"] == role["entry_id"])
        .unwrap();
    let child = &placement["children"][0];
    assert_eq!(child["source_id"], bullet["entry_id"]);
    api(
        "resume.edit",
        json!({"resume_id":id,"expected_revision":draft["revision"],"edits":[{"op":"update_placement","placement_id":child["id"],"fields":{"text":"Deployed Kubernetes"}}]}),
    );
    let diff = read("resume.review");
    let ack = api(
        "resume.acknowledge",
        json!({"resume_id":id,"expected_revision":2,"issue_ids":[diff["differences"][0]["id"]]}),
    );
    assert_eq!(read("resume.review")["differences"], json!([]));
    api(
        "resume.refill",
        json!({"resume_id":id,"expected_revision":ack["revision"],"apply":true}),
    );
    let revision = &read("resume.get")["revision"];
    for format in ["pdf", "docx"] {
        let path = root.path().join(format!("tailored.{format}"));
        let export = api(
            "resume.export",
            json!({"resume_id":id,"format":format,"path":path}),
        );
        assert_eq!(&export["revision"], revision);
        assert_eq!(
            export["sha256"],
            ablebase_render::sha256_hex(&std::fs::read(&path).unwrap())
        );
        let content = if format == "pdf" {
            exports::extract_pdf_text(&path)
        } else {
            Some(exports::docx_parts(&path).0)
        };
        if let Some(text) = content {
            assert!(text.contains("Deployed Kubernetes"), "{text}");
        }
    }
    assert_eq!(
        read("resume.exports")["exports"].as_array().unwrap().len(),
        2
    );

    let manual = api(
        "resume.create",
        json!({"label":"New","template_id":"blank","sections":[{"id":"work","title":"Work"}]}),
    );
    let local = &manual["resume_id"];
    api(
        "resume.edit",
        json!({"resume_id":local,"expected_revision":1,"edits":[{"op":"add_placement","section_id":"work","placement":{"id":"role","kind":"role","fields":{"title":"Analyst","organization":"Team"}}}]}),
    );
    let mut request = json!({"resume_id":local,"expected_revision":2,"placement_id":"role","fields":["title","organization"],"action":"create"});
    let preview = api("resume.save_evidence", request.clone());
    request["preview_id"] = preview["preview_id"].clone();
    request["confirm"] = json!(true);
    let saved = api("resume.save_evidence", request);
    api(
        "entry.update",
        json!({"entry_id":saved["source_id"],"title":"Lead Analyst"}),
    );
    let general = api("resume.build", json!({"page_target":0}));
    assert_ne!(general["resume_id"], *local);
    assert!(api("resume.get", json!({"resume_id":general["resume_id"]}))
        .to_string()
        .contains("Lead Analyst"));
    assert!(!api("resume.get", json!({"resume_id":local}))
        .to_string()
        .contains("Lead Analyst"));
}
