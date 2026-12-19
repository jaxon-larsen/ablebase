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

fn extract_pdf_text(path: &str) -> Option<String> {
    match std::process::Command::new("pdftotext")
        .args([path, "-"])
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

    let mut reopened = App::open(Some(&db_path)).expect("reopen library");
    let before = reopened.db.get_selection(selection_id).unwrap();
    let report = call(&mut reopened, "pack", json!({"selection_id":selection_id})).unwrap();
    assert!(report["overflow_pages"].as_u64().unwrap() > 0);
    assert_eq!(report["trimmed"], json!([]));
    assert_eq!(report["included"], json!(before.included));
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
    let preview = call(
        &mut reopened,
        "resume.refit",
        json!({"selection_id":selection_id}),
    )
    .unwrap();
    assert!(preview["removed"]
        .as_array()
        .unwrap()
        .contains(&json!(oversized)));
    assert_eq!(
        json!(reopened.db.get_selection(selection_id).unwrap().included),
        json!(before.included)
    );
    call(
        &mut reopened,
        "resume.refit",
        json!({"selection_id":selection_id,"apply":true}),
    )
    .unwrap();
    let after = reopened.db.get_selection(selection_id).unwrap();
    assert!(after.presentation.outline.is_none());
    assert!(after.included.bullets.contains(&added.to_string()));
    assert!(!after.included.bullets.contains(&oversized.to_string()));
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

    let dry_run = run_cli(&[
        "edit",
        "--selection",
        &sel_id,
        "--scope",
        "once",
        "--target",
        "education/cascade-bs/minor",
        "--field",
        "field_override",
        "--text",
        "",
        "--dry-run",
    ]);
    assert_eq!(dry_run["result"]["saved"], false);
    assert_eq!(dry_run["result"]["before"], got["result"]["document_map"]);
    assert!(!dry_run["result"]["after"]
        .to_string()
        .contains("Data Analytics"));
    let preview = run_cli(&[
        "selection",
        "patch",
        "--id",
        &sel_id,
        "--exclude",
        "education/cascade-bs",
        "--dry-run",
    ]);
    assert_eq!(preview["result"]["before"], got["result"]["document_map"]);
    assert_eq!(
        preview["result"]["changes"]["removed_entries"],
        json!(["education/cascade-bs"])
    );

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

    let undone = run_cli(&["history", "undo", "--selection", &sel_id]);
    assert_eq!(undone["result"]["included"], got["result"]["included"]);
    let redone = run_cli(&["history", "redo", "--selection", &sel_id]);
    assert_eq!(redone["result"]["included"], patched["result"]["included"]);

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

#[test]
fn stable_bullets_follow_selection_edits_in_pdf() {
    let mut app = seeded_app();
    let dir = tempdir().unwrap();
    let entry = "projects/shelfmark";
    let uuid = app
        .db
        .create_bullet(entry, "Canary evidence", false, false)
        .unwrap();
    let pos = "projects/shelfmark:2";
    let id = "selection/canary";
    let pack = json!({"general":true,"selection_id":id,"page_target":0});
    call(&mut app, "pack", pack.clone()).unwrap();
    let render = |app: &mut App| {
        let view = call(app, "selection.get", json!({"id":id})).unwrap();
        let pdf = call(
            app,
            "render",
            json!({"selection_id":id,"out_dir":dir.path()}),
        )
        .unwrap();
        assert_eq!(view["unresolved_bullets"], json!([]));
        assert_eq!(view["document_map"], pdf["document_map"]);
        let blocks: Vec<_> = pdf["document_map"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["id"].as_str().unwrap().starts_with(entry))
            .map(|b| {
                (
                    b["id"].as_str().unwrap().to_owned(),
                    b["text"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        if let Some(text) = extract_pdf_text(pdf["pdf_path"].as_str().unwrap()) {
            for marker in ["ShelfMark", "Canary evidence", "Edited canary"] {
                assert_eq!(
                    text.contains(marker),
                    blocks.iter().any(|(_, t)| t.contains(marker)),
                    "{text}"
                );
            }
            if let (Some(first), Some(edited)) = (text.find("SQLite"), text.find("Edited canary")) {
                assert_eq!(edited < first, blocks[1].0 == uuid);
            }
        }
        blocks
    };
    assert!(render(&mut app).iter().any(|(k, _)| k == &uuid));
    for target in [pos, uuid.as_str()] {
        let edit = |app: &mut App, field: &str, text: &str| {
            call(
                app,
                "resume.edit",
                json!({"selection_id":id,"target":target,"scope":"once","field":field,"text":text}),
            )
            .unwrap()
        };
        assert_eq!(edit(&mut app, "text", "Edited canary")["target"], uuid);
        assert!(render(&mut app).contains(&(uuid.clone(), "Edited canary".into())));
        edit(&mut app, "hidden", "");
        assert!(!render(&mut app).iter().any(|(k, _)| k == &uuid));
        edit(&mut app, "unhide", "");
        assert!(render(&mut app).iter().any(|(k, _)| k == &uuid));

        call(
            &mut app,
            "selection.patch",
            json!({"id":id,"exclude":[target]}),
        )
        .unwrap();
        assert!(!render(&mut app).iter().any(|(k, _)| k == &uuid));
        let saved = call(
            &mut app,
            "selection.patch",
            json!({"id":id,"include":[target],"pin_bullets":[target],"bullet_order":[target]}),
        )
        .unwrap();
        assert_eq!(saved["presentation"]["pinned_bullets"], json!([uuid]));
        assert_eq!(render(&mut app)[1].0, uuid);
        call(&mut app,"resume.edit",json!({"selection_id":id,"scope":"once","target":"bullet_order","text":json!(["projects/shelfmark:0",target]).to_string()})).unwrap();
        assert_eq!(render(&mut app)[2].0, uuid);
        call(
            &mut app,
            "resume.edit",
            json!({"selection_id":id,"scope":"once","target":"bullet_order","value":[target]}),
        )
        .unwrap();
        assert_eq!(render(&mut app)[1].0, uuid);
    }

    call(
        &mut app,
        "selection.patch",
        json!({"id":id,"exclude":[entry,"experience/northwind"]}),
    )
    .unwrap();
    assert!(render(&mut app).is_empty());
    let result = call(&mut app, "pack", pack).unwrap();
    for key in ["entities", "bullets"] {
        assert!(result["included"][key].as_array().unwrap().iter().all(|v| {
            let id = v.as_str().unwrap();
            !id.starts_with(entry) && !id.starts_with("experience/northwind")
        }));
    }
    assert!(render(&mut app).is_empty());
}

#[test]
fn invalid_bullet_references_fail_atomically_and_stale_ids_are_visible() {
    let mut app = seeded_app();
    let id = "selection/check";
    let missing = "projects/shelfmark:999";
    call(
        &mut app,
        "pack",
        json!({"general":true,"selection_id":id,"page_target":0}),
    )
    .unwrap();
    let before = call(&mut app, "selection.get", json!({"id":id})).unwrap();
    for (cmd, params) in [
        (
            "selection.patch",
            json!({"id":id,"exclude":["projects/shelfmark",missing]}),
        ),
        ("selection.patch", json!({"id":id,"bullet_order":[missing]})),
        (
            "selection.apply_evidence",
            json!({"id":id,"include":{"bullets":[missing]}}),
        ),
        (
            "resume.edit",
            json!({"selection_id":id,"target":missing,"scope":"once","text":"Unknown"}),
        ),
        (
            "resume.edit",
            json!({"selection_id":id,"target":"bullet_order","scope":"once","value":[2,1]}),
        ),
    ] {
        assert_eq!(
            call(&mut app, cmd, params).unwrap_err().code(),
            "invalid_params"
        );
    }
    assert_eq!(
        before,
        call(&mut app, "selection.get", json!({"id":id})).unwrap()
    );
    let mut stale = app.db.get_selection(id).unwrap();
    stale.presentation.hidden.push(missing.into());
    stale
        .presentation
        .text
        .insert(missing.into(), "Old edit".into());
    app.db.upsert_selection(stale).unwrap();
    assert_eq!(
        call(&mut app, "selection.get", json!({"id":id})).unwrap()["unresolved_bullets"],
        json!([missing])
    );
    call(
        &mut app,
        "selection.patch",
        json!({"id":id, "unhide":[missing]}),
    )
    .unwrap();
    call(
        &mut app,
        "resume.update",
        json!({"selection_id":id,"text":{(missing):""}}),
    )
    .unwrap();
    assert_eq!(
        call(&mut app, "selection.get", json!({"id":id})).unwrap()["unresolved_bullets"],
        json!([])
    );
}

#[test]
fn project_limit_and_refill_apply_before_pdf_fit() {
    let mut app = seeded_app();
    let id = "selection/limited";
    call(
        &mut app,
        "entity.upsert",
        json!({"kind":"project","entity":{"id":"projects/another","name":"Another"}}),
    )
    .unwrap();
    app.db
        .create_bullet("projects/another", "Created an offline map", false, false)
        .unwrap();
    let projects = |app: &mut App, limit: usize, refill: bool| {
        call(
            app,
            "pack",
            json!({
                "general": true, "selection_id": id, "page_target": 1,
                "max_projects": limit, "refill": refill
            }),
        )
        .unwrap();
        // Hiding is reversible. The saved selection still owns the hidden ID.
        call(app, "selection.get", json!({"id":id})).unwrap()["document_map"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|block| {
                block["id"]
                    .as_str()
                    .filter(|s| s.starts_with("projects/") && !s.contains(':'))
                    .map(str::to_owned)
            })
            .collect::<Vec<_>>()
    };
    let first = projects(&mut app, 1, false);
    assert_eq!(first.len(), 1);
    call(
        &mut app,
        "resume.edit",
        json!({"selection_id":id,"target":first[0],"scope":"once","field":"hidden"}),
    )
    .unwrap();
    assert!(projects(&mut app, 2, false).is_empty());
    let second = projects(&mut app, 2, true);
    assert!(!second.is_empty() && !second.contains(&first[0]));
    // A tighter limit cannot silently discard existing choices during refill.
    let capped = call(
        &mut app,
        "pack",
        json!({"general":true,"selection_id":id,"fresh":true,"max_projects":0}),
    )
    .unwrap();
    assert!(capped["included"]["entities"]
        .as_array()
        .unwrap()
        .iter()
        .all(|item| !item.as_str().unwrap().starts_with("projects/")));
}

#[test]
fn render_checks_links_only_when_requested() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/missing", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0u8; 1024];
        let n = stream.read(&mut request).unwrap();
        assert!(String::from_utf8_lossy(&request[..n]).starts_with("HEAD /missing"));
        stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
    });
    let dir = tempdir().unwrap();
    let mut app = App {
        db: Db::open_in_memory().unwrap(),
    };
    call(&mut app,"entity.upsert",json!({"kind":"profile","entity":{"id":"profile","full_name":"Demo","links":{"website":url}}})).unwrap();
    let packed = call(&mut app, "pack", json!({"general":true,"page_target":0})).unwrap();
    let mut params = json!({"selection_id":packed["selection_id"],"out_dir":dir.path()});
    let offline = call(&mut app, "render", params.clone()).unwrap();
    assert!(offline.get("links").is_none());
    assert!(offline["warnings"][0]
        .as_str()
        .unwrap()
        .contains("--check-links"));
    params["check_links"] = json!(true);
    let checked = call(&mut app, "render", params).unwrap();
    assert_eq!(checked["links"]["broken"], 1);
    assert_eq!(checked["links"]["items"][0]["http_status"], 404);
    assert_eq!(checked["links"]["items"][0]["url"], url);
    assert_eq!(checked["warnings"].as_array().unwrap().len(), 1);
    server.join().unwrap();
}

#[test]
fn template_and_library_edits_use_stable_bullet_keys() {
    let mut app = seeded_app();
    let id = "selection/technical";
    call(
        &mut app,
        "resume.build",
        json!({"general":true,"selection_id":id,"starter":"technical","page_target":0}),
    )
    .unwrap();
    let bullet = app
        .db
        .create_bullet("projects/shelfmark", "Original", false, false)
        .unwrap();
    let pos = "projects/shelfmark:2";
    let saved = call(
        &mut app,
        "selection.apply_evidence",
        json!({"id":id,"include":{"bullets":[pos]},"bullet_order":[pos]}),
    )
    .unwrap();
    assert_eq!(saved["presentation"]["pinned_bullets"], json!([bullet]));
    call(
        &mut app,
        "resume.update",
        json!({"selection_id":id,"text":{(pos):"One time"}}),
    )
    .unwrap();
    let get = |app: &mut App| {
        let view = call(app, "selection.get", json!({"id":id})).unwrap();
        let first = view["document_map"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["id"].as_str().unwrap().starts_with("projects/shelfmark:"))
            .unwrap();
        assert_eq!(first["id"], bullet);
        first["text"].clone()
    };
    assert_eq!(get(&mut app), "One time");
    call(&mut app,"resume.edit",json!({"selection_id":id,"target":pos,"scope":"library","confirm_library":true,"text":"Shared change"})).unwrap();
    assert_eq!(get(&mut app), "Shared change");
    assert_eq!(app.db.get_bullet(&bullet).unwrap().text, "Shared change");
}

#[test]
fn old_numeric_overrides_resolve_and_unhide_by_either_id() {
    let mut app = seeded_app();
    let id = "selection/old";
    let stable = app
        .db
        .create_bullet("projects/shelfmark", "Earlier", false, false)
        .unwrap();
    let pos = "projects/shelfmark:2";
    call(
        &mut app,
        "pack",
        json!({"selection_id":id,"general":true,"page_target":0}),
    )
    .unwrap();
    for target in [pos, stable.as_str()] {
        let mut old = app.db.get_selection(id).unwrap();
        old.included.bullets.extend([pos.into(), stable.clone()]);
        old.presentation.hidden = vec![pos.into(), stable.clone()];
        old.presentation.bullet_order = vec![pos.into()];
        old.presentation.pinned_bullets = vec![pos.into()];
        old.presentation.text.clear();
        old.presentation
            .text
            .insert(pos.into(), "Earlier edit".into());
        app.db.upsert_selection(old).unwrap();
        if target == pos {
            call(
                &mut app,
                "selection.patch",
                json!({"id":id,"unhide":[target]}),
            )
            .unwrap();
        } else {
            call(
                &mut app,
                "resume.edit",
                json!({"selection_id":id,"scope":"once","target":target,"field":"unhide"}),
            )
            .unwrap();
        }
        let view = call(&mut app, "selection.get", json!({"id":id})).unwrap();
        assert_eq!(view["presentation"]["hidden"], json!([]));
        assert_eq!(view["unresolved_bullets"], json!([]));
        assert_eq!(view["presentation"]["pinned_bullets"], json!([stable]));
        assert_eq!(
            view["document_map"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|b| b["text"] == "Earlier edit")
                .count(),
            1
        );
    }
}

#[test]
fn exclude_then_reinclude_restores_only_selected_bullets() {
    for command in ["pack", "resume.build"] {
        let mut app = seeded_app();
        let id = "selection/reversible";
        let mut pack = json!({"selection_id":id,"general":true,"page_target":0});
        if command == "resume.build" {
            pack["starter"] = json!("technical");
        }
        call(&mut app, command, pack).unwrap();
        call(
            &mut app,
            "selection.patch",
            json!({"id":id,"exclude":["projects/shelfmark:0"]}),
        )
        .unwrap();
        call(
            &mut app,
            "selection.patch",
            json!({"id":id,"exclude":["projects/shelfmark"]}),
        )
        .unwrap();
        call(
            &mut app,
            "pack",
            json!({"selection_id":id,"general":true,"page_target":0}),
        )
        .unwrap();
        call(
            &mut app,
            "selection.patch",
            json!({"id":id,"include":["projects/shelfmark"]}),
        )
        .unwrap();
        let view = call(&mut app, "selection.get", json!({"id":id})).unwrap();
        let ids: Vec<_> = view["document_map"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|b| {
                b["id"]
                    .as_str()
                    .filter(|s| *s == "projects/shelfmark" || s.starts_with("projects/shelfmark:"))
            })
            .collect();
        assert_eq!(
            ids,
            ["projects/shelfmark", "projects/shelfmark:1"],
            "{command}"
        );
    }
}

#[test]
fn new_entries_use_matching_template_section_and_refill_is_explicit() {
    let mut app = seeded_app();
    let id = "selection/template";
    let pack = json!({"selection_id":id,"general":true,"page_target":0});
    call(
        &mut app,
        "resume.build",
        json!({"selection_id":id,"general":true,"starter":"technical","page_target":0}),
    )
    .unwrap();
    let role = "experience/recent";
    call(&mut app,"entity.upsert",json!({"kind":"experience","entity":{"id":role,"title":"Assistant","organization":"Lakeside"}})).unwrap();
    let b = app
        .db
        .create_bullet(role, "Maintained an archive", false, false)
        .unwrap();
    call(
        &mut app,
        "resume.edit",
        json!({"selection_id":id,"scope":"once","target":"projects/shelfmark","field":"hidden"}),
    )
    .unwrap();
    let rebuilt = call(&mut app, "pack", pack).unwrap();
    assert!(!rebuilt["included"]["entities"]
        .as_array()
        .unwrap()
        .contains(&json!(role)));
    call(
        &mut app,
        "selection.patch",
        json!({"id":id,"include":[role]}),
    )
    .unwrap();
    let view = call(&mut app, "selection.get", json!({"id":id})).unwrap();
    for key in [role, b.as_str()] {
        assert_eq!(
            view["document_map"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|block| block["id"] == key)
                .count(),
            1
        );
    }
}

#[test]
fn project_limit_is_explicit_on_every_page_target() {
    let mut app = seeded_app();
    for i in 0..6 {
        let key = format!("projects/demo-{i}");
        call(
            &mut app,
            "entity.upsert",
            json!({"kind":"project","entity":{"id":key,"name":format!("Demo {i}")}}),
        )
        .unwrap();
        app.db
            .create_bullet(&key, "Shipped a dashboard", false, false)
            .unwrap();
    }
    for (pages, max, expected) in [(1, None, 7), (1, Some(4), 4), (0, None, 7)] {
        let result = call(
            &mut app,
            "pack",
            json!({"general":true,"page_target":pages,"max_projects":max,"fresh":true}),
        )
        .unwrap();
        let n = result["included"]["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|id| id.as_str().unwrap().starts_with("projects/"))
            .count();
        assert_eq!(n, expected);
    }
}

#[test]
fn remeasure_preserves_a_curated_draft_and_refill_only_adds() {
    for starter in [None, Some("technical")] {
        let mut app = seeded_app();
        let id = "selection/preserve";
        call(
            &mut app,
            "pack",
            json!({"general":true,"page_target":0,"selection_id":id,"starter":starter}),
        )
        .unwrap();
        let key = "projects/shelfmark";
        let mut project = app.db.get_project(key).unwrap();
        project.id = "projects/new".into();
        project.name = "New".into();
        app.db.upsert_project(project).unwrap();
        let new_id = app
            .db
            .create_bullet("projects/new", "New evidence", false, false)
            .unwrap();
        let before = call(&mut app, "selection.get", json!({"id":id})).unwrap();
        call(&mut app, "pack", json!({"general":true,"selection_id":id})).unwrap();
        let after = call(&mut app, "selection.get", json!({"id":id})).unwrap();
        for field in ["page_target", "included", "presentation", "document_map"] {
            assert_eq!(before[field], after[field], "{field}");
        }
        let refill = call(
            &mut app,
            "pack",
            json!({"general":true,"selection_id":id,"refill":true}),
        )
        .unwrap();
        assert!(refill["included"]["bullets"]
            .as_array()
            .unwrap()
            .contains(&json!(new_id)));
        for id in before["included"]["bullets"].as_array().unwrap() {
            assert!(refill["included"]["bullets"]
                .as_array()
                .unwrap()
                .contains(id));
        }
    }
}

#[test]
fn preview_is_read_only_and_history_restores_one_edit() {
    let mut app = seeded_app();
    let id = "selection/test";
    call(
        &mut app,
        "pack",
        json!({"general":true,"page_target":0,"selection_id":id}),
    )
    .unwrap();
    let before = call(&mut app, "selection.get", json!({"id":id})).unwrap();
    let mut patch = json!({"id":id,"exclude":["projects/shelfmark"],"dry_run":true});
    let preview = call(&mut app, "selection.patch", patch.clone()).unwrap();
    assert_eq!(preview["saved"], false);
    assert_eq!(preview["changes"]["removed_bullets"], 2);
    let reordered = call(&mut app,"selection.patch",json!({"id":id,"bullet_order":["projects/shelfmark:1","projects/shelfmark:0"],"dry_run":true})).unwrap();
    assert_eq!(reordered["changes"]["reordered"], true);
    let rewritten=call(&mut app,"resume.edit",json!({"selection_id":id,"scope":"once","target":"projects/shelfmark:1","field":"text","text":"Edited bullet","dry_run":true})).unwrap();
    assert_eq!(
        rewritten["changes"]["changed_text"][0]["after"],
        "Edited bullet"
    );
    assert!(call(&mut app,"resume.edit",json!({"selection_id":id,"scope":"library","target":"projects/shelfmark:1","field":"text","text":"Edited bullet","confirm_library":true,"dry_run":true})).is_err());
    assert_eq!(
        preview["changes"]["removed_entries"],
        json!(["projects/shelfmark"])
    );
    assert!(preview["page_count_before"].as_u64().unwrap() > 0);
    assert_eq!(
        before,
        call(&mut app, "selection.get", json!({"id":id})).unwrap()
    );
    assert!(call(&mut app, "history.undo", json!({"selection_id":id})).is_err());
    patch["dry_run"] = json!(false);
    call(&mut app, "selection.patch", patch).unwrap();
    let after = call(&mut app, "selection.get", json!({"id":id})).unwrap();
    assert_eq!(preview["after"], after["document_map"]);
    call(&mut app, "history.undo", json!({"selection_id":id})).unwrap();
    assert_eq!(
        before["document_map"],
        call(&mut app, "selection.get", json!({"id":id})).unwrap()["document_map"]
    );
    call(&mut app, "history.redo", json!({"selection_id":id})).unwrap();
    assert_eq!(
        after["document_map"],
        call(&mut app, "selection.get", json!({"id":id})).unwrap()["document_map"]
    );
}

#[test]
fn explicit_children_replace_hidden_placements_and_title_only_is_reversible() {
    for starter in [None, Some("technical")] {
        let mut app = seeded_app();
        let id = "selection/only";
        let key = "projects/shelfmark";
        call(
            &mut app,
            "pack",
            json!({"general":true,"selection_id":id,"starter":starter,"page_target":0}),
        )
        .unwrap();
        let children = |app: &mut App| {
            call(app, "selection.get", json!({"id":id})).unwrap()["document_map"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|b| b["id"].as_str().unwrap().starts_with("projects/shelfmark:"))
                .map(|b| b["id"].clone())
                .collect::<Vec<_>>()
        };
        let remove = json!({"id":id,"exclude":[key]});
        let restore = json!({"id":id,"include":[key]});
        call(&mut app, "selection.patch", remove.clone()).unwrap();
        call(
            &mut app,
            "selection.patch",
            json!({"id":id,"include":[key,"projects/shelfmark:1"]}),
        )
        .unwrap();
        assert_eq!(children(&mut app), vec![json!("projects/shelfmark:1")]);
        call(&mut app, "selection.patch", remove.clone()).unwrap();
        call(&mut app, "selection.patch", restore.clone()).unwrap();
        assert_eq!(children(&mut app), vec![json!("projects/shelfmark:1")]);
        call(&mut app, "selection.patch", remove.clone()).unwrap();
        let title = call(
            &mut app,
            "selection.patch",
            json!({"id":id,"include":{"entities":[key],"bullets":[]}}),
        );
        if starter.is_none() {
            assert!(title.is_err());
            continue;
        }
        title.unwrap();
        assert!(children(&mut app).is_empty());
        call(&mut app, "selection.patch", remove).unwrap();
        call(&mut app, "selection.patch", restore).unwrap();
        assert!(children(&mut app).is_empty());
    }
}

#[test]
fn placement_explains_visibility_and_ambiguity_never_mutates() {
    let mut app = seeded_app();
    let id = "selection/manual";
    let key = "projects/shelfmark";
    call(
        &mut app,
        "resume.build",
        json!({"general":true,"selection_id":id,"starter":"blank","page_target":0}),
    )
    .unwrap();
    for section in ["one", "two"] {
        call(&mut app,"section.add",json!({"selection_id":id,"section":{"title":section,"id":section,"sources":["project"]}})).unwrap();
    }
    for hidden in [false, true] {
        if hidden {
            call(
                &mut app,
                "selection.patch",
                json!({"id":id,"exclude":[key]}),
            )
            .unwrap();
        }
        let before = call(&mut app, "selection.get", json!({"id":id})).unwrap();
        let err = call(
            &mut app,
            "selection.patch",
            json!({"id":id,"include":[key]}),
        )
        .unwrap_err();
        assert_eq!(
            err.details()["candidate_section_ids"],
            json!(["one", "two"])
        );
        assert_eq!(
            before,
            call(&mut app, "selection.get", json!({"id":id})).unwrap()
        );
    }
    let result = call(
        &mut app,
        "placement.add",
        json!({"selection_id":id,"source":key,"section_id":"one"}),
    )
    .unwrap();
    assert_eq!(result["placed"], true);
    assert_eq!(result["visible"], false);
    assert_eq!(result["visibility_reason"], "entry_hidden");
    assert!(!result["warnings"].as_array().unwrap().is_empty());
    let view = call(&mut app, "selection.get", json!({"id":id})).unwrap();
    assert!(!view["document_map"].to_string().contains(key));
    call(&mut app, "selection.patch", json!({"id":id,"unhide":[key]})).unwrap();
    let visible = call(&mut app, "selection.get", json!({"id":id})).unwrap();
    assert!(visible["document_map"]
        .to_string()
        .contains("projects/shelfmark:1"));
    call(
        &mut app,
        "section.add",
        json!({"selection_id":id,"section":{"title":"Hidden","id":"hidden","hidden":true}}),
    )
    .unwrap();
    let hidden = call(
        &mut app,
        "placement.add",
        json!({"selection_id":id,"section_id":"hidden","source":key,"bullets":[]}),
    )
    .unwrap();
    assert_eq!(hidden["visible"], false);
    assert_eq!(hidden["visibility_reason"], "section_hidden");
    let placed = call(
        &mut app,
        "placement.add",
        json!({"selection_id":id,"section_id":"two","source":key,"bullets":[]}),
    )
    .unwrap();
    assert_eq!(placed["visible"], true);
    assert!(placed["visibility_reason"].is_null());
    let fresh = call(&mut app, "pack", json!({"selection_id":id,"fresh":true})).unwrap();
    assert!(fresh["included"]["entities"]
        .as_array()
        .unwrap()
        .contains(&json!(key)));
}

#[test]
fn education_fields_resolve_for_both_edit_paths_and_restore_as_one_change() {
    for starter in [None, Some("technical")] {
        let mut app = seeded_app();
        let id = "selection/education";
        let key = "education/cascade-bs";
        let original = json!(app.db.get_education(key).unwrap());
        call(
            &mut app,
            "pack",
            json!({"general":true,"selection_id":id,"starter":starter,"page_target":0}),
        )
        .unwrap();
        let view = |app: &mut App| call(app, "selection.get", json!({"id":id})).unwrap();
        let before = view(&mut app);
        assert!(before["document_map"]
            .to_string()
            .contains("Data Analytics"));
        let fields = json!({"education/cascade-bs/minor":"","education/cascade-bs/degree":"Sample Degree","education/cascade-bs/gpa":"","education/cascade-bs/institution":"Example University","education/cascade-bs/graduation":"May 2031","education/cascade-bs/status":"expected","education/cascade-bs/location":"New City"});
        let preview = call(
            &mut app,
            "resume.update",
            json!({"selection_id":id,"fields":fields,"dry_run":true}),
        )
        .unwrap();
        assert_eq!(view(&mut app), before);
        call(
            &mut app,
            "resume.update",
            json!({"selection_id":id,"fields":fields}),
        )
        .unwrap();
        let after = view(&mut app);
        assert_eq!(after["document_map"], preview["after"]);
        assert_eq!(after["included"], before["included"]);
        assert_eq!(
            after["presentation"]["outline"],
            before["presentation"]["outline"]
        );
        let word = json!(ablebase_render::preview_docx(&app.db, id).unwrap());
        // The teaching role in the fixture shares its school and location with this degree.
        let map = after["document_map"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|block| block["id"].as_str().unwrap().starts_with(key))
            .collect::<Vec<_>>();
        let paragraphs = word["paragraphs"]
            .as_array()
            .unwrap()
            .iter()
            .skip_while(|p| !p.to_string().contains(key))
            .take_while(|p| p["kind"] != "heading")
            .collect::<Vec<_>>();
        for text in [json!(map).to_string(), json!(paragraphs).to_string()] {
            for expected in [
                "Example University",
                "Sample Degree",
                "New City",
                "Expected May 2031",
            ] {
                assert!(text.contains(expected), "{expected} missing from {text}");
            }
            for hidden in [
                "Data Analytics",
                "3.7",
                "Eugene, OR",
                "Cascade State University",
            ] {
                assert!(!text.contains(hidden), "{hidden} in {text}");
            }
        }
        call(&mut app, "history.undo", json!({"selection_id":id})).unwrap();
        assert_eq!(view(&mut app)["document_map"], before["document_map"]);
        for (field, value) in [("institution", "  "), ("unknown", "bad")] {
            assert!(call(&mut app,"resume.edit",json!({"selection_id":id,"scope":"once","field":"field_override","target":format!("{key}/{field}"),"text":value})).is_err());
        }
        for (field, text, expected) in [
            ("field_override", "Statistics", "Statistics"),
            ("clear_field_override", "", "Data Analytics"),
        ] {
            call(&mut app,"resume.edit",json!({"selection_id":id,"scope":"once","field":field,"target":format!("{key}/minor"),"text":text})).unwrap();
            assert!(view(&mut app)["document_map"]
                .to_string()
                .contains(expected));
        }
        assert_eq!(original, json!(app.db.get_education(key).unwrap()));
    }
}

#[test]
fn automatic_filters_do_not_change_manual_picks_or_erase_redo() {
    let mut app = seeded_app();
    let id = "selection/automatic";
    let key = "projects/shelfmark";
    let mut project = app.db.get_project(key).unwrap();
    project.tags = vec!["internal".into()];
    app.db.upsert_project(project).unwrap();
    let first = call(
        &mut app,
        "pack",
        json!({"general":true,"selection_id":id,"page_target":0,"exclude_tags":["internal"]}),
    )
    .unwrap();
    assert!(!first["included"].to_string().contains(key));
    let none = call(
        &mut app,
        "pack",
        json!({"selection_id":id,"refill":true,"fill_strategy":"none"}),
    )
    .unwrap();
    assert_eq!(first["included"], none["included"]);
    assert!(call(
        &mut app,
        "pack",
        json!({"selection_id":id,"fresh":true,"refill":true})
    )
    .is_err());
    call(
        &mut app,
        "selection.patch",
        json!({"id":id,"include":[key],"pin_entities":[key]}),
    )
    .unwrap();
    call(&mut app, "history.undo", json!({"selection_id":id})).unwrap();
    call(&mut app, "pack", json!({"selection_id":id})).unwrap();
    call(&mut app, "history.redo", json!({"selection_id":id})).unwrap();
    let pinned = call(
        &mut app,
        "pack",
        json!({"selection_id":id,"fresh":true,"exclude_tags":["internal"]}),
    )
    .unwrap();
    assert!(pinned["included"].to_string().contains(key));
}
