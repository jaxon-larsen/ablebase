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
        r#"{"schema_version":2,"command":"entity.upsert","params":{"kind":"skill","entity":{"id":"skills/languages/sql","name":"SQL","category":"languages","keywords":["sql","postgresql"],"tags":[]}}}"#,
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
            schema_version: 2,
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

fn call(
    app: &mut App,
    command: &str,
    params: serde_json::Value,
) -> ablebase_core::Result<serde_json::Value> {
    ablebase_build::handle_request(
        app,
        Request {
            schema_version: 2,
            id: None,
            command: command.into(),
            params,
        },
    )
}

fn seeded_app() -> App {
    std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
    let mut app = App {
        db: Db::open_in_memory().expect("db"),
    };
    let seed = fs::read_to_string(workspace_root().join("fixtures/demo/seed.jsonl"))
        .expect("read demo seed");
    for line in seed.lines().filter(|line| !line.trim().is_empty()) {
        handle(&mut app, line);
    }
    app
}

/// The bot path: match → confirm (Accept all, or an edited list) → pack, all over JSON.
#[test]
fn match_confirm_pack_persists_confirmed_skills() {
    let mut app = seeded_app();
    let job = "job/demo-data-engineer";
    let proposal = call(&mut app, "match", json!({ "job_id": job })).expect("match");
    let matched: Vec<String> = proposal["matched"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["skill_id"].as_str().unwrap().to_string())
        .collect();
    assert!(
        matched.contains(&"skills/languages/python".to_string()),
        "{proposal}"
    );
    assert!(
        !matched.contains(&"skills/languages/rust".to_string()),
        "{proposal}"
    );

    // Accept all stores exactly the matched ids on the selection.
    let report = call(
        &mut app,
        "pack",
        json!({ "job_id": job, "accept_matches": true }),
    )
    .expect("pack accept-all");
    let sel_id = report["selection_id"].as_str().unwrap().to_string();
    let sel = app.db.get_selection(&sel_id).unwrap();
    assert_eq!(sel.confirmed_skills.as_deref(), Some(matched.as_slice()));

    // With neither field, tailored pack and score refuse to guess a confirmation.
    for command in ["pack", "score"] {
        let err = call(&mut app, command, json!({ "job_id": job })).unwrap_err();
        assert_eq!(err.code(), "invalid_params", "{command}: {err}");
        assert!(
            err.to_string().contains("accept_matches"),
            "{command}: {err}"
        );
    }
    let sel = app.db.get_selection(&sel_id).unwrap();
    assert_eq!(sel.confirmed_skills.as_deref(), Some(matched.as_slice()));

    // An explicit empty list confirms nothing (CLI `--skills=`).
    call(
        &mut app,
        "pack",
        json!({ "job_id": job, "confirmed_skills": [] }),
    )
    .expect("pack confirm-none");
    let sel = app.db.get_selection(&sel_id).unwrap();
    assert_eq!(sel.confirmed_skills.as_deref(), Some(&[][..]));

    // An edited list: drop pytest, hand-add Rust (absent from the JD). Rust counts as a
    // required-tier direct hit; pytest no longer counts as asked for.
    let mut edited: Vec<String> = matched
        .iter()
        .filter(|id| id.as_str() != "skills/tools/pytest")
        .cloned()
        .collect();
    edited.push("skills/languages/rust".into());
    call(
        &mut app,
        "pack",
        json!({ "job_id": job, "confirmed_skills": edited }),
    )
    .expect("pack edited");
    let sel = app.db.get_selection(&sel_id).unwrap();
    assert_eq!(sel.confirmed_skills.as_deref(), Some(edited.as_slice()));
    let scores: ablebase_core::ScoreResult =
        serde_json::from_value(sel.score_snapshot.clone().unwrap()).unwrap();
    assert!(
        scores.skill_scores["skills/languages/rust"] == 0.5,
        "{scores:?}"
    );
    assert!(scores
        .required_skills
        .contains(&"skills/languages/rust".to_string()));
    assert!(!scores
        .required_skills
        .contains(&"skills/tools/pytest".to_string()));

    // `score` takes the same confirmation fields.
    let scored = call(
        &mut app,
        "score",
        json!({ "job_id": job, "confirmed_skills": edited }),
    )
    .expect("score edited");
    assert!(
        scored["skill_scores"]["skills/languages/rust"]
            == scores.skill_scores["skills/languages/rust"]
    );

    // Unknown ids fail loudly instead of being dropped.
    let err = call(
        &mut app,
        "pack",
        json!({ "job_id": job, "confirmed_skills": ["skills/nope"] }),
    )
    .unwrap_err();
    assert!(err.to_string().contains("skills/nope"), "{err}");
}

#[test]
fn bullet_and_entity_order_overrides_reorder_print() {
    let mut app = seeded_app();
    let job = "job/demo-data-engineer";
    let report = call(
        &mut app,
        "pack",
        json!({ "job_id": job, "accept_matches": true }),
    )
    .expect("pack");
    let sel_id = report["selection_id"].as_str().unwrap().to_string();
    let mut sel = app.db.get_selection(&sel_id).unwrap();
    sel.included
        .entities
        .retain(|id| !id.starts_with("experience/"));
    sel.included.bullets = vec![
        "experience/northwind:0".into(),
        "experience/northwind:1".into(),
        "experience/cascade-ta:0".into(),
    ];
    app.db.upsert_selection(sel).unwrap();

    let ids_in_order = |app: &App| -> Vec<String> {
        ablebase_render::preview_docx(&app.db, &sel_id)
            .unwrap()
            .document_map
            .into_iter()
            .map(|b| b.id)
            .filter(|id| id.starts_with("experience/"))
            .collect()
    };
    // Default: current role (cascade-ta, present) before the ended internship; bullets by position.
    assert_eq!(
        ids_in_order(&app),
        [
            "experience/cascade-ta",
            "experience/cascade-ta:0",
            "experience/northwind",
            "experience/northwind:0",
            "experience/northwind:1",
        ]
    );

    call(
        &mut app,
        "selection.patch",
        json!({ "id": sel_id, "entity_order": ["experience/northwind"] }),
    )
    .expect("patch entity_order");
    call(
        &mut app,
        "resume.edit",
        json!({
            "selection_id": sel_id,
            "target": "bullet_order",
            "scope": "once",
            "value": ["experience/northwind:1"]
        }),
    )
    .expect("edit bullet_order");
    assert_eq!(
        ids_in_order(&app),
        [
            "experience/northwind",
            "experience/northwind:1",
            "experience/northwind:0",
            "experience/cascade-ta",
            "experience/cascade-ta:0",
        ]
    );

    // Re-packing keeps the overrides; `null` clears them.
    call(
        &mut app,
        "pack",
        json!({ "job_id": job, "accept_matches": true }),
    )
    .expect("repack");
    let sel = app.db.get_selection(&sel_id).unwrap();
    assert_eq!(sel.presentation.entity_order, ["experience/northwind"]);
    call(
        &mut app,
        "selection.patch",
        json!({ "id": sel_id, "entity_order": null, "bullet_order": [] }),
    )
    .expect("clear orders");
    let sel = app.db.get_selection(&sel_id).unwrap();
    assert!(sel.presentation.entity_order.is_empty() && sel.presentation.bullet_order.is_empty());
}

#[test]
fn job_load_accepts_field_aliases() {
    let mut app = seeded_app();
    let dir = tempdir().unwrap();
    let path = dir.path().join("queue.json");
    fs::write(
        &path,
        serde_json::to_string(&json!([{
            "id": "alias-co",
            "title": "Engineer",
            "employer": "Alias Co",
            "link": "https://example.com/jobs/1",
            "jd_text": "  ",
            "jd": "Requirements: Python."
        }]))
        .unwrap(),
    )
    .unwrap();
    call(
        &mut app,
        "job.load",
        json!({ "path": path.display().to_string() }),
    )
    .expect("load");
    let job = app.db.get_job("job/alias-co").unwrap();
    assert_eq!(job.company.as_deref(), Some("Alias Co"));
    assert_eq!(
        job.source_url.as_deref(),
        Some("https://example.com/jobs/1")
    );
    assert_eq!(job.jd_text, "Requirements: Python.");
}

#[test]
fn manual_edits_survive_reopen_and_overflow_without_silent_trimming() {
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
        schema_version: 2,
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
    assert!(rendered.page_count > 1 && rendered.overflow_pages > 0 && rendered.trimmed.is_empty());
    assert!(rendered
        .document_map
        .iter()
        .any(|block| block.id == oversized));
    assert!(rendered.document_map.iter().any(|block| block.id == added));
    assert!(rendered
        .document_map
        .iter()
        .all(|block| block.id != removed));
    assert!(
        reopened.db.get_bullet(removed).is_ok(),
        "library evidence remains"
    );
}

#[test]
fn cli_ergonomics_bare_job_id_selection_subcommands_and_file_out() {
    let out = tempdir().expect("tempdir");
    let db_path = out.path().join("cli.db");
    let mut app = App::open(Some(&db_path)).expect("open library");
    let seed = fs::read_to_string(workspace_root().join("fixtures/demo/seed.jsonl"))
        .expect("read demo seed");
    for line in seed.lines().filter(|line| !line.trim().is_empty()) {
        handle(&mut app, line);
    }
    drop(app);

    let bin = env!("CARGO_BIN_EXE_ablebase");
    let run_cli = |args: &[&str]| -> serde_json::Value {
        let output = std::process::Command::new(bin)
            .env("ABLEBASE_LEXICAL_ONLY", "1")
            .arg("--db")
            .arg(&db_path)
            .args(args)
            .output()
            .expect("run ablebase");
        assert!(
            output.status.success(),
            "ablebase {:?} failed:\nstdout: {}\nstderr: {}",
            args,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).expect("json response")
    };

    // Bare job id without `job/` prefix works on match and pack.
    let matched = run_cli(&["match", "--job", "demo-data-engineer"]);
    assert_eq!(matched["result"]["job_id"], "job/demo-data-engineer");

    let packed = run_cli(&["pack", "--job", "demo-data-engineer", "--accept-matches"]);
    let sel_id = packed["result"]["selection_id"]
        .as_str()
        .expect("selection_id")
        .to_string();
    assert_eq!(sel_id, "selection/job/demo-data-engineer");

    // `ablebase selection list|get|patch` work directly without raw `ablebase json`.
    let listed = run_cli(&["selection", "list"]);
    assert!(listed["result"]["items"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| item["id"] == sel_id)));

    let got = run_cli(&["selection", "get", "--id", &sel_id]);
    assert_eq!(got["result"]["id"], sel_id);

    let patched = run_cli(&[
        "selection",
        "patch",
        "--id",
        &sel_id,
        "--include",
        "experience/northwind:2",
        "--pin-bullets",
        "experience/northwind:2",
    ]);
    assert!(patched["result"]["included"]["bullets"]
        .as_array()
        .is_some_and(|b| b.iter().any(|x| x == "experience/northwind:2")));

    // `render --out <file.pdf|file.docx>` writes to the exact file path.
    let pdf_file = out.path().join("named/custom-resume.pdf");
    let rendered_pdf = run_cli(&[
        "render",
        "--selection",
        &sel_id,
        "--out",
        pdf_file.to_str().unwrap(),
    ]);
    assert_eq!(
        rendered_pdf["result"]["pdf_path"].as_str(),
        Some(pdf_file.to_str().unwrap())
    );
    assert!(pdf_file.is_file());
    assert!(pdf_file.with_extension("map.json").is_file());

    let docx_file = out.path().join("named/custom-resume.docx");
    let rendered_docx = run_cli(&[
        "render",
        "--selection",
        &sel_id,
        "--out",
        docx_file.to_str().unwrap(),
    ]);
    assert_eq!(
        rendered_docx["result"]["docx_path"].as_str(),
        Some(docx_file.to_str().unwrap())
    );
    assert!(docx_file.is_file());
}
