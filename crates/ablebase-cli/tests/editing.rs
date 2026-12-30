#[path = "support/exports.rs"]
mod exports;
#[path = "support/library.rs"]
mod library;
use library::Library;
use serde_json::{json, Value};

#[test]
fn revert_deleted_identity_cannot_overwrite_restored_evidence() {
    let l = Library::new();
    let parent = l.entry(
        "experience",
        json!({"title":"Original","organization":"Acme"}),
    );
    let bullet =
        l.db.create_bullet(&parent, "Original", false, false)
            .unwrap();
    for entry_id in [&bullet, &parent] {
        l.call("entry.delete", json!({ "entry_id": entry_id }), 0);
        let id = l.db.list_revisions(Some(entry_id), 1).unwrap()[0].id;
        let preview = l.call("library.revert", json!({ "id": id }), 0);
        let apply = json!({"id":id,"preview_id":preview["preview_id"],"confirm":true,"overwrite_conflicts":true});
        l.call("library.revert", apply.clone(), 0);
        l.call(
            "entry.update",
            json!({"entry_id":entry_id,"exclude_from_portfolio":true}),
            0,
        );
        assert_eq!(l.call("library.revert", apply, 1)["code"], "conflict");
        assert_eq!(
            l.call("library.revert", json!({"id":id}), 1)["code"],
            "conflict"
        );
        assert_eq!(
            l.call("entry.get", json!({"entry_id":entry_id}), 0)["data"]["exclude_from_portfolio"],
            true
        );
    }
}

#[test]
fn replacement_revert_checks_drafts_and_saves_recovery_copy() {
    let l = Library::new();
    let create = |label: &str| l.call("resume.create", json!({"label":label,"sections":[]}), 0);
    let original = create("Original");
    l.replace(Library::new().archive());
    let id = l.db.list_revisions(Some("library"), 1).unwrap()[0].id;
    let preview = || l.call("library.revert", json!({"id":id}), 0);
    let apply = |p: &Value, exit| {
        l.call(
            "library.revert",
            json!({"id":id,"confirm":true,"preview_id":p["preview_id"]}),
            exit,
        )
    };
    let stale = preview();
    let new = create("Recent");
    assert_eq!(apply(&stale, 1)["code"], "conflict");
    let fresh = preview();
    assert_eq!(
        fresh["diffs"][0]["current"]["resumes"][0]["label"],
        "Recent"
    );
    assert_eq!(
        fresh["diffs"][0]["target"]["resumes"][0]["label"],
        "Original"
    );
    let saved = apply(&fresh, 0);
    assert_eq!(
        l.call("resume.list", json!({}), 0)["resumes"][0]["resume_id"],
        original["resume_id"]
    );
    let restored = Library::new();
    let mut params = json!({"mode":"replace","path":saved["backup"]});
    let check = restored.call("library.restore", params.clone(), 0);
    params["preview_id"] = check["preview_id"].clone();
    params["confirm"] = json!(true);
    restored.call("library.restore", params, 0);
    assert_eq!(
        restored.call("resume.list", json!({}), 0)["resumes"][0]["resume_id"],
        new["resume_id"]
    );
}

#[test]
fn older_entry_and_bullet_revisions_warn_about_full_snapshot_restore() {
    let lib = Library::new();
    let id = lib.entry("project", json!({"name":"Map"}));
    let bullet = lib.db.create_bullet(&id, "Before", false, false).unwrap();
    for (target, action, kind, snapshot) in [
        (
            &id,
            "entry_update",
            "entry",
            json!(lib.db.record(&id).unwrap()),
        ),
        (
            &bullet,
            "upsert",
            "bullet",
            json!(lib.db.get_bullet(&bullet).unwrap()),
        ),
    ] {
        let row = lib
            .db
            .record_revision(ablebase_core::revision::NewRevision {
                action,
                target_kind: kind,
                target_id: target,
                field: None,
                old_value: Some(&snapshot.to_string()),
                new_value: None,
                source: "api",
            })
            .unwrap();
        lib.call(
            "entry.update",
            json!({"entry_id":target,"exclude_from_portfolio":true}),
            0,
        );
        let preview = lib.call("library.revert", json!({"id":row}), 0);
        assert_eq!(preview["legacy_full_snapshot"], true);
        assert!(preview["diffs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["privacy"] == true));
    }
}

#[test]
fn reversing_reverts_preserves_privacy_and_detects_newer_wording() {
    let lib = Library::new();
    let id = lib.entry("project", json!({"name":"Initial"}));
    let bullet = lib.db.create_bullet(&id, "Initial", false, false).unwrap();
    for (target, key) in [(&bullet, "text"), (&id, "name")] {
        let change =
            |value: &str| lib.call("entry.update", json!({"entry_id":target,(key):value}), 0);
        let latest = || lib.db.list_revisions(Some(target), 1).unwrap().remove(0);
        let revert = |row: i64, conflict: bool| {
            let preview = lib.call("library.revert", json!({"id":row}), 0);
            assert_eq!(preview["legacy_full_snapshot"], false);
            assert_eq!(preview["has_conflicts"], conflict);
            let mut apply = json!({"id":row,"preview_id":preview["preview_id"],"confirm":true});
            if conflict {
                assert_eq!(
                    lib.call("library.revert", apply.clone(), 1)["code"],
                    "conflict"
                );
                apply["overwrite_conflicts"] = json!(true);
            }
            lib.call("library.revert", apply, 0);
        };
        change("Updated");
        revert(latest().id, false);
        let undo = latest();
        assert_eq!(undo.action, "revert");
        assert!(undo.can_revert());
        lib.call(
            "entry.update",
            json!({"entry_id":target,"exclude_from_portfolio":true}),
            0,
        );
        revert(undo.id, false);
        let data = || lib.call("entry.get", json!({"entry_id":target}), 0)["data"].clone();
        assert_eq!(data()[key], "Updated");
        assert_eq!(data()["exclude_from_portfolio"], true);
        let redo = latest();
        change("Newer");
        revert(redo.id, true);
        assert_eq!(data()[key], "Initial");
        assert_eq!(data()["exclude_from_portfolio"], true);
    }
}

#[test]
fn sharing_contact_links_uses_existing_labels_in_baseline() {
    let lib = Library::new();
    lib.call("entry.create",json!({"kind":"profile","full_name":"Morgan","links":{"github":"https://example.org/old"},
      "fields":[{"id":"portfolio","kind":"link","label":"Work","content":"https://example.org/first","destination":"resume"}]}),0);
    let id = lib.call("resume.build", json!({}), 0)["resume_id"].clone();
    let mut req = json!({"resume_id":id,"expected_revision":1,"placement_id":"profile","action":"update","kind":"profile",
        "links":["GitHub"," work "],"pending":{"op":"set_profile","fields":{"full_name":"Morgan"},
        "links":{"GitHub":"https://example.org/new"," work ":"https://example.org/second"}}});
    let preview = lib.call("resume.save_evidence", req.clone(), 0);
    req["preview_id"] = preview["preview_id"].clone();
    req["confirm"] = json!(true);
    lib.call("resume.save_evidence", req, 0);
    let saved = lib.call("resume.get", json!({"resume_id":id}), 0);
    assert_eq!(
        saved["document"]["contact_baseline"]["links"],
        json!({"github":"https://example.org/new","Work":"https://example.org/second"})
    );
    let review = lib.call("resume.review", json!({"resume_id":id}), 0);
    assert!(!review.to_string().contains("contact_changed"));
}

#[test]
fn edit_confirmation_handles_generated_ids_and_rejects_changed_input() {
    let lib = Library::new();
    let draft = lib.call(
        "resume.create",
        json!({"label":"Test","sections":[{"id":"work","title":"Work","sources":["experience"]}]}),
        0,
    );
    let mut req = json!({"resume_id":draft["resume_id"],"expected_revision":1,"dry_run":true,"edits":[
        {"op":"add_section","title":"More","sources":["project"]},
        {"op":"add_placement","section_id":"work","placement":{"kind":"role","fields":{"title":"One"},"children":[{"kind":"bullet","fields":{"text":"Nested"}}]}},
        {"op":"add_placement","section_id":"work","placement":{"id":"fixed","kind":"role","fields":{"title":"Two"}}},
        {"op":"add_child","parent_id":"fixed","placement":{"kind":"bullet","fields":{"text":"Added"}}}
    ]});
    let preview = lib.call("resume.edit", req.clone(), 0);
    req["preview_id"] = preview["preview_id"].clone();
    req["dry_run"] = json!(false);
    let mut changed = req.clone();
    changed["edits"][1]["placement"]["fields"]["title"] = json!("Different");
    assert_eq!(lib.call("resume.edit", changed, 1)["code"], "conflict");
    assert_eq!(lib.call("resume.edit", req, 0)["revision"], 2);
}

#[test]
fn portfolio_preview_rejects_save_arguments_and_bullets_follow_implicit_exclusion() {
    let l = Library::new();
    let path = l.path.with_extension("json");
    for params in [
        json!({"preview":true,"path":path}),
        json!({"preview":true,"preview_id":"old"}),
    ] {
        l.call("portfolio.export", params, 2);
    }
    assert!(!path.exists());
    let id = l.entry("project", json!({"name":"Maps"}));
    l.call(
        "entry.create",
        json!({"kind":"bullet","parent_id":id,"text":"Private","exclude":true}),
        0,
    );
    l.call("entry.create",json!({"kind":"bullet","parent_id":id,"text":"Public","exclude":true,"exclude_from_portfolio":false}),0);
    let public = l.call("portfolio.export", json!({"preview":true}), 0);
    assert_eq!(
        public["portfolio"]["entities"][&id]["bullets"],
        json!(["Public"])
    );
}

#[test]
fn portfolio_preview_matches_file_and_stale_export_leaves_destination_intact() {
    let l = Library::new();
    let id = l.entry("project", json!({"name":"Example","notes":"Private memo","exclude":true,"exclude_from_portfolio":false}));
    let hidden = l.entry(
        "skill",
        json!({"name":"Hidden","exclude_from_portfolio":true}),
    );
    l.call(
        "entry.create",
        json!({"kind":"research","title":"Custom study"}),
        0,
    );
    let bullet = l.db.create_bullet(&id, "Primary", true, false).unwrap();
    l.db.create_variant(&bullet, "Alternate").unwrap();
    l.db.create_bullet(&id, "Hidden bullet", false, true)
        .unwrap();
    let path = l.path.with_extension("json");
    let preview = l.call("portfolio.export", json!({"preview":true}), 0);
    assert!(!path.exists());
    assert_eq!(preview["entity_count"], 1);
    assert_eq!(preview["excluded_count"], 1);
    assert_eq!(preview["custom_count"], 1);
    assert_eq!(preview["omitted_bullets"], 1);
    assert!(preview["entries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["id"] == hidden && e["excluded"] == true));
    let public = &preview["portfolio"];
    assert_eq!(public["entities"][&id]["bullets"], json!(["Primary"]));
    for private in ["Alternate", "Private memo", "Hidden", "Custom study"] {
        assert!(!public.to_string().contains(private));
    }
    let save = json!({"path":path,"preview_id":preview["preview_id"]});
    l.call("portfolio.export", save.clone(), 0);
    let file = std::fs::read(&path).unwrap();
    assert_eq!(&serde_json::from_slice::<Value>(&file).unwrap(), public);
    l.call(
        "entry.update",
        json!({"entry_id":id,"description":"Updated","expected_description":null}),
        0,
    );
    assert_eq!(l.call("portfolio.export", save, 1)["code"], "conflict");
    assert_eq!(std::fs::read(&path).unwrap(), file);
}

#[test]
fn public_description_rejects_stale_edits_even_when_originally_blank() {
    let l = Library::new();
    let id = l.entry("project", json!({"name":"Example"}));
    l.call(
        "entry.update",
        json!({"entry_id":id,"description":"Updated","expected_description":null}),
        0,
    );
    for old in [Value::Null, json!("Outdated")] {
        let update = json!({"entry_id":id,"description":"Unreviewed","expected_description":old});
        assert_eq!(l.call("entry.update", update, 1)["code"], "conflict");
    }
    assert_eq!(
        l.db.portfolio_description(&id).unwrap().as_deref(),
        Some("Updated")
    );
}

#[test]
fn review_stress() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Engineer","organization":"Example"}),
    );
    for i in 0..15 {
        lib.db
            .create_bullet(&role, &format!("Original {i}"), false, false)
            .unwrap();
    }
    let a = lib.call("resume.build", json!({"page_target":0}), 0);
    let b = lib.call("resume.build", json!({"page_target":0}), 0);
    let before = lib.document(&b);
    let doc = lib.document(&a);
    let children = doc["sections"][1]["placements"][0]["children"]
        .as_array()
        .unwrap();
    let edits:Vec<_>=children.iter().enumerate().map(|(i,c)|json!({"op":"update_placement","placement_id":c["id"],"fields":{"text":format!("Tailored {i}")}})).collect();
    let id = &a["resume_id"];
    let review = || lib.call("resume.review", json!({"resume_id":id}), 0);
    let batch = json!({"resume_id":id,"expected_revision":1,"edits":edits});
    lib.call("resume.edit", batch, 0);
    assert_eq!(lib.document(&b), before);
    assert!(lib.db.list_bullets(None).unwrap()[0]
        .text
        .starts_with("Original"));
    let snapshot = lib.archive();
    let result = review();
    assert_eq!(lib.archive(), snapshot);
    assert_eq!(result["warnings"], json!([]));
    let ids: Vec<_> = result["differences"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].clone())
        .collect();
    assert_eq!(ids.len(), 15);
    let ack = |r, issues: Value, exit| {
        lib.call(
            "resume.acknowledge",
            json!({"resume_id":id,"expected_revision":r,"issue_ids":issues}),
            exit,
        )
    };
    lib.call(
        "resume.acknowledge",
        json!({"resume_id":b["resume_id"],"expected_revision":1,"issue_ids":ids}),
        2,
    );
    ack(2, json!(ids[..4]), 0);
    assert_eq!(review()["differences"].as_array().unwrap().len(), 11);
    ack(2, json!(ids[4..]), 1);
    ack(3, json!(ids[4..]), 0);
    assert_eq!(review()["differences"], json!([]));
    let mut bullet = lib
        .db
        .get_bullet(children[0]["source_id"].as_str().unwrap())
        .unwrap();
    bullet.text = "New library wording".into();
    lib.db.upsert_bullet(bullet).unwrap();
    assert_eq!(review()["differences"].as_array().unwrap().len(), 1);
    let map = || lib.call("resume.preview", json!({"resume_id":id}), 0)["document_map"].clone();
    let old = map();
    let read = |format: &str| {
        let path = lib.path.with_extension(format);
        if format == "pdf" {
            exports::extract_pdf_text(&path)
        } else {
            Some(exports::docx_parts(&path).0)
        }
    };
    for format in ["pdf", "docx"] {
        lib.call(
            "resume.export",
            json!({"resume_id":id,"format":format,"path":lib.path.with_extension(format)}),
            0,
        );
    }
    let template = lib.call(
        "template.save",
        json!({"resume_id":id,"name":"Personal"}),
        0,
    );
    lib.call(
        "library.settings",
        json!({"default_template_id":template["template_id"]}),
        0,
    );
    let zip = lib.path.with_extension("zip");
    lib.call("library.backup", json!({"path":zip}), 0);
    let restored = Library::new();
    restore_backup(&restored, &zip);
    let expected = lib.archive();
    let actual = restored.archive();
    for key in [
        "templates",
        "default_template_id",
        "resumes",
        "history",
        "receipts",
        "variants",
    ] {
        assert_eq!(
            actual["extensions"]["documents"][key], expected["extensions"]["documents"][key],
            "{key}"
        );
    }
    restored.call(
        "resume.undo",
        json!({"resume_id":id,"expected_revision":4}),
        0,
    );
    restored.call(
        "resume.redo",
        json!({"resume_id":id,"expected_revision":5}),
        0,
    );
    assert_eq!(restored.document(&a), lib.document(&a));
    let original = [read("pdf"), read("docx")];
    lib.call(
        "entry.delete",
        json!({"entry_id":children[1]["source_id"]}),
        0,
    );
    assert_eq!(review()["warnings"][0]["code"], "missing_source");
    assert_eq!(map(), old);
    for format in ["pdf", "docx"] {
        let result = lib.call(
            "resume.export",
            json!({"resume_id":id,"format":format,"path":lib.path.with_extension(format)}),
            0,
        );
        assert_eq!(result["document_map"], old);
        let text = read(format);
        assert_eq!(text, original[usize::from(format == "docx")]);
        if let Some(text) = text {
            assert!(text.contains("Tailored 1"));
        }
        assert_eq!(result["warnings"][0]["code"], "missing_source");
    }
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":4,"edits":[{"op":"set_page_target","page_target":1},{"op":"set_profile","fields":{"headline":"Line\n".repeat(110)}}]}),0);
    let both = review();
    let diff = &both["differences"][0]["id"];
    let overflow = both["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["code"] == "page_overflow")
        .unwrap();
    assert_eq!(
        ack(5, json!([diff, overflow["id"]]), 2)["code"],
        "invalid_params"
    );
    assert_eq!(review(), both);
    ack(5, json!([diff]), 0);
    assert_eq!(review()["warnings"], both["warnings"]);
}

#[test]
fn edit_and_history_are_isolated() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Engineer","organization":"Acme"}),
    );
    lib.db
        .create_bullet(&role, "Built it", false, false)
        .unwrap();
    let a=lib.call("resume.build",json!({"sections":[{"id":"work","title":"Practice","sources":["experience"],"max_entries":1}]}),0);
    let id = &a["resume_id"];
    let before = lib.document(&a);
    let placement = &before["sections"][0]["placements"][0]["id"];
    let mut change = json!({"resume_id":id,"expected_revision":1,"dry_run":true,"edits":[
 {"op":"update_section","section_id":"work","max_entries":null,"title":"Roles"},
 {"op":"duplicate_placement","placement_id":placement},
 {"op":"add_section","id":"empty","title":"Projects"},
 {"op":"move_section","section_id":"empty","index":0}]});
    let archive = lib.archive();
    let preview = lib.call("resume.edit", change.clone(), 0);
    assert_eq!(lib.archive(), archive);
    assert_eq!(
        preview["printed"]["placement_ids"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    change["dry_run"] = json!(false);
    let saved = lib.call("resume.edit", change.clone(), 0);
    let after = &saved["document"];
    assert!(after["sections"][1]["max_entries"].is_null());
    let placements = &after["sections"][1]["placements"];
    assert_ne!(placements[0]["id"], placements[1]["id"]);
    assert_ne!(
        placements[0]["children"][0]["id"],
        placements[1]["children"][0]["id"]
    );
    lib.call("resume.edit", change, 1);
    let duplicate = lib.call(
        "resume.duplicate",
        json!({"resume_id":id,"label":"Copy"}),
        0,
    );
    let history =
        |op: &str, rev, exit| lib.call(op, json!({"resume_id":id,"expected_revision":rev}), exit);
    history("resume.undo", 2, 0);
    assert_eq!(lib.document(&a), before);
    history("resume.redo", 3, 0);
    assert_eq!(lib.document(&a), *after);
    history("resume.undo", 4, 0);
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":5,"edits":[{"op":"set_page_target","page_target":2.0}]}),0);
    history("resume.redo", 6, 2);
    assert_eq!(lib.document(&duplicate), *after);
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":6,"edits":[{"op":"remove_section","section_id":"work"}]}),2);
    assert_eq!(lib.document(&a)["sections"][0]["title"], "Practice");
}

#[test]
fn preview_and_shared_save_are_atomic() {
    let lib = Library::new();
    let first = lib.call(
        "entry.create",
        json!({"kind":"skill","name":"Kubernetes","aliases":["K8s"]}),
        0,
    );
    let role = lib.call(
        "entry.create",
        json!({"kind":"experience","title":"Engineer","organization":"Example",
    "skills":[{"name":"K8s"},{"name":"Rust"}]}),
        0,
    );
    let role_id = role["entry_id"].as_str().unwrap();
    assert_eq!(lib.db.list_skills().unwrap().len(), 2);
    assert_eq!(lib.db.list_entity_links(Some(role_id)).unwrap().len(), 2);
    let snap = lib.archive();
    lib.call(
        "entry.create",
        json!({"kind":"experience","title":"Developer","organization":"Example",
    "skills":[{"name":"SQL"},{"skill_id":"skills/bad"}]}),
        2,
    );
    assert_eq!(lib.archive(), snap);
    let d = lib.call("resume.build", json!({"page_target":0}), 0);
    let doc = lib.document(&d);
    let parent = &doc["sections"][1]["placements"][0]["id"];
    let id = &d["resume_id"];
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":1,"edits":[{"op":"add_child","parent_id":parent,"placement":{"id":"new","kind":"bullet","fields":{"text":"Built something"}}}]}),0);
    assert!(lib.db.list_bullets(None).unwrap().is_empty());
    let save = |action: &str, rev, confirm: bool, token: Value, exit| {
        lib.call("resume.save_evidence",json!({"action":action,"resume_id":id,"placement_id":"new","fields":["text"],"expected_revision":rev,"confirm":confirm,"preview_id":token}),exit)
    };
    let before = lib.archive();
    let preview = save("create", 2, false, Value::Null, 0);
    assert_eq!(before, lib.archive());
    let created = save("create", 2, true, preview["preview_id"].clone(), 0);
    let source = created["source_id"].as_str().unwrap();
    assert_eq!(lib.db.get_bullet(source).unwrap().text, "Built something");
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":3,"edits":[{"op":"update_placement","placement_id":"new","fields":{"text":"Alternative"}}]}),0);
    let prior = save("update", 4, false, Value::Null, 0);
    let mut bullet = lib.db.get_bullet(source).unwrap();
    bullet.text = "Concurrent".into();
    lib.db.upsert_bullet(bullet).unwrap();
    save("update", 4, true, prior["preview_id"].clone(), 1);
    let variant = save("alternative", 4, false, Value::Null, 0);
    let applied = save("alternative", 4, true, variant["preview_id"].clone(), 0);
    assert!(applied["variant_id"].is_string());
    assert_eq!(lib.db.get_bullet(source).unwrap().text, "Concurrent");
    let review = lib.call("resume.review", json!({"resume_id":id}), 0);
    assert_eq!(review["differences"], json!([]));
    lib.call(
        "resume.undo",
        json!({"resume_id":id,"expected_revision":5}),
        0,
    );
    assert_eq!(lib.db.variants(source).unwrap().len(), 1);
    assert_eq!(
        lib.db
            .get_skill(first["entry_id"].as_str().unwrap())
            .unwrap()
            .name,
        "Kubernetes"
    );
}

#[test]
fn picker_refill_and_refit_protect_manual_edits() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Engineer","organization":"Example"}),
    );
    let first = lib
        .db
        .create_bullet(&role, "Primary", false, false)
        .unwrap();
    let d=lib.call("resume.build",json!({"sections":[{"title":"Work","id":"work","sources":["experience"],"per_entry":1}],"page_target":0}),0);
    let id = &d["resume_id"];
    let doc = lib.document(&d);
    let placement = &doc["sections"][0]["placements"][0]["children"][0]["id"];
    let edit = |rev, edits: Value| {
        lib.call(
            "resume.edit",
            json!({"resume_id":id,"expected_revision":rev,"edits":edits}),
            0,
        )
    };
    edit(
        1,
        json!([{"op":"update_placement","placement_id":placement,"fields":{"text":"Personal wording"}}]),
    );
    for _ in 0..30 {
        lib.db
            .create_bullet(&role, &"Built a useful tool. ".repeat(10), false, false)
            .unwrap();
    }
    let trial = |op: &str, rev, target| {
        lib.call(
            op,
            json!({"resume_id":id,"expected_revision":rev,"page_target":target}),
            0,
        )
    };
    let archive = lib.archive();
    assert_eq!(trial("resume.refill", 2, 0)["added"], json!([]));
    assert_eq!(lib.archive(), archive);
    edit(
        2,
        json!([{"op":"update_section","section_id":"work","per_entry":null}]),
    );
    let preview = trial("resume.refill", 3, 0);
    assert_eq!(preview["added"].as_array().unwrap().len(), 30);
    let saved = lib.call(
        "resume.refill",
        json!({"resume_id":id,"expected_revision":3,"apply":true}),
        0,
    );
    assert_eq!(saved["revision"], 4);
    let fit = trial("resume.refit", 4, 1);
    assert_eq!(fit["page_count"], 1);
    assert!(!fit["removed"].as_array().unwrap().is_empty());
    assert_eq!(lib.document(&d)["page_target"], 0);
    let result = lib.call(
        "resume.refit",
        json!({"resume_id":id,"expected_revision":4,"apply":true,"page_target":1}),
        0,
    );
    assert!(result["document"].to_string().contains("Personal wording"));
    let picker = || {
        lib.call(
            "resume.evidence",
            json!({"resume_id":id,"section_id":"work"}),
            0,
        )
    };
    assert!(picker()["selected_ids"]
        .as_array()
        .unwrap()
        .contains(&json!(first)));
    edit(
        5,
        json!([{"op":"set_selection","section_id":"work","source_ids":[]}]),
    );
    assert_eq!(picker()["selected_ids"], json!([]));
    edit(
        6,
        json!([{"op":"set_selection","section_id":"work","source_ids":[role,first]}]),
    );
    assert_eq!(picker()["selected_ids"], json!([role, first]));
    let variant = lib.db.create_variant(&first, "Another wording").unwrap();
    let candidates = picker();
    let choice = candidates["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["source_id"] == first)
        .unwrap();
    assert_eq!(choice["variants"][&variant], "Another wording");
    let add = json!({"op":"add_evidence","section_id":"work","source_id":role});
    let repeated = edit(7, json!([add, add]));
    let roles = &repeated["document"]["sections"][0]["placements"];
    assert_ne!(roles[1]["id"], roles[2]["id"]);
    assert_eq!(roles[2]["source_id"], role);
}

#[test]
fn review_compares_contacts_links_and_only_printable_fields() {
    let lib = Library::new();
    lib.call(
        "entry.create",
        json!({"kind":"profile","full_name":"Sam","email":"old@example.org"}),
        0,
    );
    let project = lib.call(
        "entry.create",
        json!({"kind":"project","name":"App","url":"https://example.org/old"}),
        0,
    );
    let source = &project["entry_id"];
    let d = lib.call(
        "resume.build",
        json!({"sections":[{"title":"Projects","sources":["project"]}]}),
        0,
    );
    let id = &d["resume_id"];
    let doc = lib.document(&d);
    let placement = &doc["sections"][0]["placements"][0]["id"];
    let review = || lib.call("resume.review", json!({"resume_id":id}), 0);
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":1,"edits":[{"op":"set_profile","fields":{"email":"local@example.org"}}]}),0);
    lib.call(
        "entry.update",
        json!({"entry_id":source,"notes":"private","tags":["new"]}),
        0,
    );
    assert_eq!(review()["warning_count"], 0);
    assert_eq!(review()["differences"], json!([]));
    lib.call(
        "entry.update",
        json!({"entry_id":"profile","email":"new@example.org"}),
        0,
    );
    lib.call(
        "entry.update",
        json!({"entry_id":source,"url":"https://example.org/new"}),
        0,
    );
    let view = review();
    assert_eq!(view["warnings"][0]["code"], "contact_changed");
    assert_eq!(view["warnings"][0]["draft"], "local@example.org");
    assert_eq!(view["differences"][0]["field"], "links.url");
    lib.call(
        "resume.edit",
        json!({"resume_id":id,"expected_revision":2,"edits":[
           {"op":"use_library","placement_id":"profile","field":"email"},
           {"op":"use_library","placement_id":placement,"field":"links.url"}
        ]}),
        0,
    );
    assert_eq!(review()["warnings"], json!([]));
    assert_eq!(review()["differences"], json!([]));
    lib.call("entry.update", json!({"entry_id":source,"exclude":true}), 0);
    assert_eq!(review()["warnings"][0]["code"], "excluded_source");
}

#[test]
fn local_skill_preview_rechecks_aliases_and_ambiguous_names() {
    let lib = Library::new();
    let d = lib.call(
        "resume.create",
        json!({"label":"Local","sections":[{"id":"tools","title":"Tools","sources":["skill"]}]}),
        0,
    );
    let id = &d["resume_id"];
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":1,"edits":[
    {"op":"add_placement","section_id":"tools","placement":{"id":"local","kind":"skill","fields":{"name":"K8s"}}}]}),0);
    let save = |token: Value, exit| {
        lib.call("resume.save_evidence",json!({"resume_id":id,"placement_id":"local","action":"create","fields":["name"],"expected_revision":2,"confirm":!token.is_null(),"preview_id":token}),exit)
    };
    let preview = save(Value::Null, 0);
    let first = lib.entry("skill", json!({"name":"Kubernetes","aliases":["K8s"]}));
    save(preview["preview_id"].clone(), 1);
    assert_eq!(save(Value::Null, 0)["reuse"], first);
    lib.entry(
        "skill",
        json!({"name":"Container system","aliases":["K8s"]}),
    );
    save(Value::Null, 2);
}

#[test]
fn refit_charges_retained_choices_even_with_unlimited_pages() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Developer","organization":"Example"}),
    );
    for i in 0..6 {
        lib.db
            .create_bullet(&role, &format!("Source {i}"), false, false)
            .unwrap();
    }
    let draft = lib.call(
        "resume.build",
        json!({"sections":[{"id":"work","title":"Work","sources":["experience"]}],"page_target":0}),
        0,
    );
    let doc = lib.document(&draft);
    let parent = &doc["sections"][0]["placements"][0];
    let id = &draft["resume_id"];
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":1,"edits":[
    {"op":"add_child","parent_id":parent["id"],"placement":{"kind":"bullet","fields":{"text":"My manual bullet"}}},
    {"op":"update_section","section_id":"work","per_entry":2}
 ]}),0);
    let preview = lib.call(
        "resume.refit",
        json!({"resume_id":id,"expected_revision":2}),
        0,
    );
    assert_eq!(preview["removed"].as_array().unwrap().len(), 5);
    let items = preview["document"]["sections"][0]["placements"][0]["children"]
        .as_array()
        .unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[1]["fields"]["text"], "My manual bullet");
    assert_eq!(
        lib.document(&draft)["sections"][0]["placements"][0]["children"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
}

#[test]
fn missing_source_ids_and_invalid_shared_writes_do_not_mutate() {
    let lib = Library::new();
    let role = lib.call(
        "entry.create",
        json!({"kind":"experience","title":"Dev","organization":"Acme"}),
        0,
    );
    let id = &role["entry_id"];
    let draft = lib.call("resume.build", json!({}), 0);
    let doc = lib.document(&draft);
    let place = &doc["sections"][1]["placements"][0]["id"];
    let rid = &draft["resume_id"];
    lib.call("resume.edit",json!({"resume_id":rid,"expected_revision":1,"edits":[{"op":"update_placement","placement_id":place,"fields":{"title":"Senior","organization":"Local only"}}]}),0);
    let mut params = json!({"resume_id":rid,"expected_revision":2,"placement_id":place,"fields":["title"],"action":"update"});
    let before = lib.archive();
    let preview = lib.call("resume.save_evidence", params.clone(), 0);
    assert_eq!(lib.archive(), before);
    params["confirm"] = json!(true);
    params["preview_id"] = preview["preview_id"].clone();
    let saved = lib.call("resume.save_evidence", params, 0);
    assert_eq!(saved["revision"], 3);
    let updated = lib.call("entry.get", json!({"entry_id":id}), 0);
    assert_eq!(updated["data"]["title"], "Senior");
    assert_eq!(updated["data"]["organization"], "Acme");
    let after = lib.archive();
    lib.call("resume.edit",json!({"resume_id":rid,"expected_revision":3,"edits":[{"op":"set_selection","section_id":doc["sections"][1]["id"],"source_ids":["invalid"]}]}),2);
    assert_eq!(lib.archive(), after);
}

#[test]
fn delete_revert_restores_variants() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Developer","organization":"Acme"}),
    );
    let bullet = lib
        .db
        .create_bullet(&role, "Primary", false, false)
        .unwrap();
    let variant = lib.db.create_variant(&bullet, "Alternative").unwrap();
    for id in [&bullet, &role] {
        lib.call("entry.delete", json!({"entry_id":id}), 0);
        assert!(lib.db.variants(&bullet).unwrap().is_empty());
        let revision = lib.db.list_revisions(Some(id), 1).unwrap()[0].id;
        let preview = lib.db.preview_revert(revision).unwrap();
        lib.db
            .revert_revision_checked(revision, preview["preview_id"].as_str().unwrap(), false)
            .unwrap();
        assert_eq!(lib.db.variants(&bullet).unwrap()[&variant], "Alternative");
    }
}

#[test]
fn custom_entry_delete_reverts_with_children_after_zip_restore() {
    let lib = Library::new();
    let created = lib.call(
        "entry.create",
        json!({"kind":"research","title":"Study","fields":[{"label":"Lab","value":"North"}]}),
        0,
    );
    let id = created["entry_id"].as_str().unwrap();
    let bullet = lib.db.create_bullet(id, "Findings", false, false).unwrap();
    let variant = lib.db.create_variant(&bullet, "Selected findings").unwrap();
    let draft = lib.call(
        "resume.create",
        json!({"label":"Research","sections":[
            {"id":"work","title":"Research","sources":["other"]}
        ]}),
        0,
    );
    let rid = &draft["resume_id"];
    let selection = lib.call(
        "resume.edit",
        json!({"resume_id":rid,"expected_revision":1,
            "edits":[{"op":"set_selection","section_id":"work","source_ids":[id,bullet]}]
        }),
        0,
    );
    let placement = &selection["document"]["sections"][0]["placements"][0]["children"][0]["id"];
    lib.call(
        "resume.edit",
        json!({"resume_id":rid,"expected_revision":2,
            "edits":[{"op":"select_variant","placement_id":placement,"variant_id":variant}]
        }),
        0,
    );
    let saved = lib.document(&draft);
    let before = lib.call("entry.get", json!({"entry_id":id}), 0);
    lib.call("entry.delete", json!({"entry_id":id}), 0);
    assert!(lib.db.is_retired(id).unwrap());
    assert!(lib.db.list_bullets(Some(id)).unwrap().is_empty());
    let zip = lib.path.with_extension("zip");
    lib.call("library.backup", json!({"path":zip}), 0);
    let restored = Library::new();
    restore_backup(&restored, &zip);
    let review = || restored.call("resume.review", json!({"resume_id":rid}), 0);
    assert!(review()["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w["code"] == "missing_source" && w["source_id"] == bullet));
    let revision = restored.db.list_revisions(Some(id), 1).unwrap()[0].id;
    let preview = restored.db.preview_revert(revision).unwrap();
    restored
        .db
        .revert_revision_checked(revision, preview["preview_id"].as_str().unwrap(), false)
        .unwrap();
    assert_eq!(
        restored.call("entry.get", json!({"entry_id":id}), 0),
        before
    );
    assert_eq!(
        restored.db.variants(&bullet).unwrap()[&variant],
        "Selected findings"
    );
    assert_eq!(restored.document(&draft), saved);
    let parent = &saved["sections"][0]["placements"][0];
    assert_eq!(parent["source_id"], id);
    let child = &parent["children"][0];
    assert_eq!(child["source_id"], bullet);
    assert_eq!(child["variant_id"], variant);
    assert_eq!(child["fields"]["text"], "Selected findings");
    let result = review();
    assert_eq!(result["warnings"], json!([]));
    assert_eq!(result["differences"], json!([]));
}

#[test]
fn explicit_selection_protects_generated_placements() {
    let lib = Library::new();
    let role = lib.entry("experience", json!({"title":"Dev","organization":"Acme"}));
    let bullet = lib
        .db
        .create_bullet(&role, "Keep me", false, false)
        .unwrap();
    let draft = lib.call(
        "resume.build",
        json!({"sections":[{"id":"work","title":"Work","sources":["experience"]}],"page_target":0}),
        0,
    );
    let before = lib.document(&draft);
    let parent = &before["sections"][0]["placements"][0];
    assert_eq!(parent["children"][0]["source_id"], bullet);
    let id = &draft["resume_id"];
    lib.call(
        "resume.edit",
        json!({"resume_id":id,"expected_revision":1,"edits":[
            {"op":"set_selection","section_id":"work","source_ids":[role,bullet]},
            {"op":"update_section","section_id":"work","per_entry":0}
        ]}),
        0,
    );
    let preview = lib.call(
        "resume.refit",
        json!({"resume_id":id,"expected_revision":2}),
        0,
    );
    let kept = &preview["document"]["sections"][0]["placements"][0];
    assert_eq!(kept["children"][0]["id"], parent["children"][0]["id"]);
    assert_eq!(kept["manual"], true);
}

#[test]
fn move_rejects_wrong_employer_even_after_source_deletion() {
    let lib = Library::new();
    for name in ["A", "B"] {
        let role = lib.entry("experience", json!({"title":"Dev","organization":name}));
        lib.db.create_bullet(&role, name, false, false).unwrap();
    }
    let draft = lib.call(
        "resume.build",
        json!({"sections":[{"id":"work","title":"Work","sources":["experience"]}],"page_target":0}),
        0,
    );
    let doc = lib.document(&draft);
    let roles = &doc["sections"][0]["placements"];
    let bullet = &roles[0]["children"][0];
    assert!(bullet["id"].is_string() && roles[1]["id"].is_string());
    let edits = json!({"resume_id":draft["resume_id"],"expected_revision":1,"edits":[
        {"op":"move_placement","placement_id":bullet["id"],"parent_id":roles[1]["id"],"index":0}
    ]});
    lib.call("resume.edit", edits.clone(), 2);
    lib.call("entry.delete", json!({"entry_id":bullet["source_id"]}), 0);
    lib.call("resume.edit", edits, 2);
    assert_eq!(lib.document(&draft), doc);
}

fn restore_backup(lib: &Library, path: &std::path::Path) {
    let preview = lib.call("library.restore", json!({"path":path,"mode":"replace"}), 0);
    let restored = lib.call(
        "library.restore",
        json!({"path":path,"mode":"replace","preview_id":preview["preview_id"],"confirm":true}),
        0,
    );
    assert!(std::path::Path::new(restored["backup"].as_str().unwrap()).is_file());
}

#[test]
fn draft_design_keeps_facts_and_controls_both_formats() {
    let lib = Library::new();
    lib.entry(
        "education",
        json!({"institution":"Academy","degree":"History","gpa":"3.91 / 4"}),
    );
    lib.entry(
        "project",
        json!({"name":"Catalog","project_type":"Capstone"}),
    );
    let build=lib.call("resume.build",json!({"page_target":0,"sections":[{"title":"Education","sources":["education"]},{"title":"Work","sources":["project"]}]}),0);
    let id = &build["resume_id"];
    let doc = lib.document(&build);
    assert_eq!(doc["style"]["paper_size"], "us-letter");
    assert_eq!(
        doc["sections"][0]["placements"][0]["fields"]["gpa"],
        "3.91 / 4"
    );
    assert_eq!(
        doc["sections"][1]["placements"][0]["fields"]["project_type"],
        "Capstone"
    );
    let check = |a4: bool| {
        let preview = lib.call("resume.preview", json!({"resume_id":id}), 0);
        let text = preview["document_map"].to_string();
        assert_eq!(text.contains("3.91"), !a4);
        assert_eq!(text.contains("Capstone"), a4);
        let svg = preview["svg"].as_str().unwrap();
        assert!(
            svg.contains(if a4 {
                "viewBox=\"0 0 595."
            } else {
                "viewBox=\"0 0 612"
            }),
            "{}",
            &svg[..200]
        );
        for format in ["docx", "pdf"] {
            let path = lib.path.with_extension(format);
            let result = lib.call(
                "resume.export",
                json!({"resume_id":id,"format":format,"path":path}),
                0,
            );
            assert_eq!(result["document_map"], preview["document_map"]);
            let content = if format == "docx" {
                let xml = exports::docx_parts(&path).0;
                assert!(xml.contains(if a4 {
                    r#"w:pgSz w:w="11906" w:h="16838""#
                } else {
                    r#"w:pgSz w:w="12240" w:h="15840""#
                }));
                Some(xml)
            } else {
                exports::extract_pdf_text(&path)
            };
            if let Some(text) = content {
                assert_eq!(text.contains("3.91"), !a4);
                assert_eq!(text.contains("Capstone"), a4);
            }
        }
    };
    check(false);
    let mut style = doc["style"].clone();
    style["paper_size"] = json!("a4");
    style["show_gpa"] = json!(false);
    style["show_project_type"] = json!(true);
    lib.call(
        "resume.edit",
        json!({"resume_id":id,"expected_revision":1,"edits":[{"op":"set_style","style":style}]}),
        0,
    );
    assert_eq!(doc["sections"], lib.document(&build)["sections"]);
    check(true);
    let template = lib.call("template.save", json!({"name":"A4","resume_id":id}), 0);
    assert_eq!(template["style"], style);
    let reused = lib.call(
        "resume.build",
        json!({"template_id":template["template_id"]}),
        0,
    );
    assert_eq!(lib.document(&reused)["style"], style);
    let bad = json!({"resume_id":id,"expected_revision":2,"edits":[{"op":"set_style","style":{"paper_size":"legal"}}]});
    lib.call("resume.edit", bad, 2);
    lib.call(
        "resume.undo",
        json!({"resume_id":id,"expected_revision":2}),
        0,
    );
    assert_eq!(lib.document(&build), doc);
}

#[test]
fn every_style_preserves_labeled_fields_and_group_links_on_letter_and_a4() {
    use ablebase_core::builder::{styles, PaperSize};
    let lib = Library::new();
    let role = lib.call(
        "entry.create",
        json!({
            "kind":"experience", "title":"Engineer", "organization":"Example",
            "fields":[
                {"id":"size","kind":"text","label":"Team size","content":"6","destination":"both"},
                {"id":"memo","kind":"text","label":"Private","content":"Confidential"},
                {"id":"url","kind":"link","label":"Staff","content":"https://example.org/internal"}
            ]
        }),
        0,
    );
    let draft = lib.call(
        "resume.create",
        json!({"label":"Style sample","sections":[
            {"id":"work","title":"Experience"}, {"id":"skills","title":"Skills"}
        ]}),
        0,
    );
    let id = &draft["resume_id"];
    lib.call("resume.edit", json!({"resume_id":id,"expected_revision":1,"edits":[
        {"op":"set_profile","fields":{"full_name":"Alex Rivera","phone":"555-1818"},
         "links":{"Private":"https://example.org/private"},"hidden_contact":["phone","links.Private"]},
        {"op":"add_evidence","section_id":"work","source_id":role["entry_id"]},
        {"op":"add_placement","section_id":"work","placement":{"kind":"role","hidden":true,
         "fields":{"title":"Unpublished"},"links":{"Secret":"https://example.org/hidden"}}},
        {"op":"add_placement","section_id":"skills","placement":{"kind":"skill_group","fields":{"title":"Skills"},
        "links":{"Examples":"https://example.org/work"},"children":[{"kind":"skill","fields":{"name":"Python"}}]}}
    ]}),0);
    let mut revision = 2;
    for style in styles() {
        for paper_size in [PaperSize::UsLetter, PaperSize::A4] {
            let mut style = style.clone();
            style.paper_size = paper_size;
            lib.call(
                "resume.edit",
                json!({"resume_id":id,"expected_revision":revision,
                "edits":[{"op":"set_style","style":style}]}),
                0,
            );
            revision += 1;
            let preview = lib.call("resume.preview", json!({"resume_id":id}), 0);
            assert_eq!(preview["page_count"], 1);
            for format in ["docx", "pdf"] {
                let path = lib.path.with_extension(format);
                let result=lib.call("resume.export",json!({"resume_id":id,"format":format,"path":path,"expected_revision":revision}),0);
                assert_eq!(result["document_map"], preview["document_map"]);
                let context = format!("{format} {} {paper_size:?}", style.name);
                let check_privacy = |content: &str| {
                    for private in [
                        "block:",
                        "555-1818",
                        "Confidential",
                        "Unpublished",
                        "example.org/internal",
                        "example.org/private",
                        "example.org/hidden",
                    ] {
                        assert!(!content.contains(private), "{context} leaked {private}");
                    }
                };
                let text = if format == "docx" {
                    let (xml, rels) = exports::docx_parts(&path);
                    check_privacy(&rels);
                    assert!(
                        rels.contains(r#"Target="https://example.org/work""#),
                        "{context}: {rels}"
                    );
                    assert!(xml.contains(match paper_size {
                        PaperSize::A4 => r#"w:pgSz w:w="11906" w:h="16838""#,
                        PaperSize::UsLetter => r#"w:pgSz w:w="12240" w:h="15840""#,
                    }));
                    xml
                } else {
                    if let Some(urls) =
                        exports::poppler("pdfinfo", &["-url", path.to_str().unwrap()])
                    {
                        check_privacy(&urls);
                        assert!(
                            urls.split_whitespace()
                                .any(|url| url == "https://example.org/work"),
                            "{context}: {urls}"
                        );
                    }
                    let Some(text) = exports::extract_pdf_text(&path) else {
                        continue;
                    };
                    text
                };
                check_privacy(&text);
                for term in ["Team size: 6", "Python", "Examples"] {
                    assert!(
                        text.contains(term),
                        "{format} {} {paper_size:?} missing {term}",
                        style.name
                    );
                }
                assert!(!text.contains("Details: Team size"));
            }
        }
    }
}

#[test]
fn preview_targets_follow_occurrences_without_export_links() {
    let lib = Library::new();
    let draft = lib.call(
        "resume.create",
        json!({"label":"Targets","template_id":"blank","sections":[{"id":"work","title":"Work"}]}),
        0,
    );
    let id = &draft["resume_id"];
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":1,"edits":[
   {"op":"set_profile","fields":{"full_name":"Example Author"}},
   {"op":"add_placement","section_id":"work","placement":{"id":"parent","kind":"role","fields":{"title":"Analyst"},"children":[
   {"id":"one","kind":"bullet","fields":{"text":"Analyzed trends"}},
   {"id":"two","kind":"bullet","fields":{"text":"Analyzed trends"}},
   {"id":"hidden","hidden":true,"kind":"bullet","fields":{"text":"Hidden"}}]}}
 ]}),0);
    let before = lib.archive();
    let preview = lib.call("resume.preview", json!({"resume_id":id}), 0);
    assert_eq!(before, lib.archive());
    let targets = preview["edit_regions"][0]
        .as_array()
        .expect("first page must have editing targets");
    for key in ["profile", "work", "parent", "one", "two"] {
        let region = targets
            .iter()
            .find(|r| r["id"] == key)
            .unwrap_or_else(|| panic!("missing {key}"));
        for dim in ["x", "y", "width", "height"] {
            assert!((0.0..=1.0).contains(&region[dim].as_f64().unwrap()));
        }
    }
    assert!(!targets.iter().any(|r| r["id"] == "hidden"));
    let path = lib.path.with_extension("pdf");
    lib.call(
        "resume.export",
        json!({"resume_id":id,"path":path,"format":"pdf"}),
        0,
    );
    assert!(!std::fs::read(path)
        .unwrap()
        .windows(6)
        .any(|w| w == b"block:"));
}

#[test]
fn inline_sharing_previews_an_unsaved_role_and_only_selected_bullets() {
    let lib = Library::new();
    let draft=lib.call("resume.create",json!({"label":"Inline","sections":[{"id":"work","title":"Work","sources":["experience"]}]}),0);
    let mut request = json!({"resume_id":draft["resume_id"],"expected_revision":1,
        "action":"create","placement_id":"one","fields":["title","organization"],"links":["Work samples"],
        "child_ids":["a"],"skills":[{"name":"SQL"}],
        "pending":{"op":"add_placement","section_id":"work","placement":{"id":"one","kind":"role",
          "fields":{"title":"Engineer","organization":"Example"},"links":{"Work samples":"https://example.org"},
          "children":[{"id":"a","kind":"bullet","fields":{"text":"Shipped a dashboard"}},
          {"id":"b","kind":"bullet","fields":{"text":"Keep local"}}]}}});
    let before = lib.archive();
    let preview = lib.call("resume.save_evidence", request.clone(), 0);
    assert_eq!(preview["children"][0]["text"], "Shipped a dashboard");
    assert_eq!(preview["children"].as_array().unwrap().len(), 1);
    assert_eq!(lib.archive(), before);
    request["preview_id"] = preview["preview_id"].clone();
    request["confirm"] = json!(true);
    let mut changed = request.clone();
    changed["pending"]["placement"]["children"][1]["fields"]["text"] = json!("Changed locally");
    assert_eq!(
        lib.call("resume.save_evidence", changed, 1)["code"],
        "conflict"
    );
    assert_eq!(lib.archive(), before);
    let saved = lib.call("resume.save_evidence", request.clone(), 0);
    assert_eq!(saved["revision"], 2);
    let doc = lib.document(&draft);
    let role = &doc["sections"][0]["placements"][0];
    assert_eq!(role["source_id"], saved["source_id"]);
    let stored = lib.db.record(saved["source_id"].as_str().unwrap()).unwrap();
    assert_eq!(stored.bullets.len(), 1);
    assert_eq!(role["children"][0]["source_id"], stored.bullets[0].id);
    assert!(role["children"][1]["source_id"].is_null());
    let snapshot = lib.archive();
    assert_eq!(
        lib.call("resume.save_evidence", request, 1)["code"],
        "conflict"
    );
    assert_eq!(lib.archive(), snapshot);
    lib.call(
        "resume.undo",
        json!({"resume_id":draft["resume_id"],"expected_revision":2}),
        0,
    );
    assert_eq!(lib.document(&draft)["sections"][0]["placements"], json!([]));
    assert_eq!(lib.db.list_bullets(None).unwrap().len(), 1);
}

#[test]
fn editor_hidden_contacts_keep_their_values_and_do_not_print() {
    let lib = Library::new();
    let draft = lib.call("resume.create", json!({"label":"Privacy"}), 0);
    let id = &draft["resume_id"];
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":1,"edits":[
      {"op":"set_profile","fields":{"full_name":"Alex","phone":"555-1818"},"links":{"Portfolio":"https://example.org"},
       "hidden_contact":["phone","links.Portfolio"]}
    ]}),0);
    let preview = lib.call("resume.preview", json!({"resume_id":id}), 0);
    assert_eq!(preview["document"]["profile"]["phone"], "555-1818");
    assert!(!preview["document_map"].to_string().contains("555-1818"));
    assert!(!preview["document_map"].to_string().contains("example.org"));
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":2,"edits":[{"op":"set_profile","hidden_contact":[]}]}),0);
    let map = lib.call("resume.preview", json!({"resume_id":id}), 0)["document_map"].to_string();
    assert!(map.contains("555-1818") && map.contains("example.org"));
}

#[test]
fn inline_sharing_requires_a_verified_parent_and_supports_alternatives() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Developer","organization":"Acme"}),
    );
    let other = lib.entry(
        "experience",
        json!({"title":"Developer","organization":"Second"}),
    );
    let draft = lib.call(
        "resume.create",
        json!({"label":"Local","sections":[{"id":"work","title":"Work"}]}),
        0,
    );
    let id = &draft["resume_id"];
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":1,"edits":[
        {"op":"add_placement","section_id":"work","placement":{"kind":"role","id":"local","fields":{"title":"Developer"}}}
    ]}),0);
    let mut request = json!({"resume_id":id,"expected_revision":2,"action":"create","placement_id":"new","fields":["text"],
       "pending":{"op":"add_child","parent_id":"local","placement":{"kind":"bullet","id":"new","fields":{"text":"Wrote tests"}}}});
    let before = lib.archive();
    lib.call("resume.save_evidence", request.clone(), 2);
    request["parent_id"] = json!(role);
    let preview = lib.call("resume.save_evidence", request.clone(), 0);
    assert_eq!(preview["parent"]["data"]["organization"], "Acme");
    assert_eq!(before, lib.archive());
    request["confirm"] = json!(true);
    request["preview_id"] = preview["preview_id"].clone();
    let saved = lib.call("resume.save_evidence", request, 0);
    assert_eq!(
        lib.document(&draft)["sections"][0]["placements"][0]["source_id"],
        role
    );
    let mut req = json!({"resume_id":id,"expected_revision":3,"action":"alternative","placement_id":"new","fields":["text"],
       "pending":{"op":"update_placement","placement_id":"new","fields":{"text":"Added automated tests"}}});
    let proposal = lib.call("resume.save_evidence", req.clone(), 0);
    req["preview_id"] = proposal["preview_id"].clone();
    req["confirm"] = json!(true);
    let alternative = lib.call("resume.save_evidence", req, 0);
    assert!(alternative["variant_id"].is_string());
    assert_eq!(
        lib.db
            .get_bullet(saved["source_id"].as_str().unwrap())
            .unwrap()
            .text,
        "Wrote tests"
    );
    lib.call("resume.save_evidence",json!({"resume_id":id,"expected_revision":4,"action":"create","placement_id":"new","fields":["text"],"parent_id":other}),2);
}

#[test]
fn inline_profile_sharing_is_selective_and_detects_conflicts() {
    let lib = Library::new();
    lib.entry(
        "profile",
        json!({"full_name":"Original","email":"old@example.org","summary":"Before"}),
    );
    let d = lib.call("resume.build", json!({}), 0);
    let mut request = json!({"resume_id":d["resume_id"],"expected_revision":1,"placement_id":"profile",
        "action":"update","kind":"profile","fields":["email"],"links":["Portfolio"],
        "pending":{"op":"set_profile","fields":{"full_name":"Private","email":"new@example.org"},"links":{"Portfolio":"https://example.org"}}});
    let before = lib.archive();
    let preview = lib.call("resume.save_evidence", request.clone(), 0);
    assert_eq!(preview["patch"], json!({"email":"new@example.org"}));
    assert_eq!(lib.archive(), before);
    request["confirm"] = json!(true);
    request["preview_id"] = preview["preview_id"].clone();
    lib.call(
        "entry.update",
        json!({"entry_id":"profile","email":"external@example.org"}),
        0,
    );
    let current = lib.archive();
    assert_eq!(
        lib.call("resume.save_evidence", request.clone(), 1)["code"],
        "conflict"
    );
    assert_eq!(lib.archive(), current);
    request["confirm"] = json!(false);
    let refresh = lib.call("resume.save_evidence", request.clone(), 0);
    request["preview_id"] = refresh["preview_id"].clone();
    request["confirm"] = json!(true);
    lib.call("resume.save_evidence", request, 0);
    let profile = lib.db.record("profile").unwrap();
    assert_eq!(profile.data["email"], "new@example.org");
    assert_eq!(profile.data["full_name"], "Original");
    assert_eq!(profile.data["summary"], "Before");
    assert_eq!(lib.document(&d)["profile"]["full_name"], "Private");
    assert_eq!(
        lib.document(&d)["contact_baseline"]["fields"]["email"],
        "new@example.org"
    );
    assert_eq!(profile.fields[0]["destination"], "resume");
    let summary = &lib.document(&d)["sections"][0]["placements"][0]["id"];
    let mut update = json!({"resume_id":d["resume_id"],"expected_revision":2,"placement_id":summary,"kind":"profile","action":"update","fields":["text"],"pending":{"op":"update_placement","placement_id":summary,"fields":{"text":"My new summary"}}});
    let proposal = lib.call("resume.save_evidence", update.clone(), 0);
    update["preview_id"] = proposal["preview_id"].clone();
    update["confirm"] = json!(true);
    lib.call("resume.save_evidence", update, 0);
    assert_eq!(
        lib.db.record("profile").unwrap().data["summary"],
        "My new summary"
    );
}

#[test]
fn layout_fit_previews_only_formatting_and_one_undo_restores_it() {
    let l = Library::new();
    let d=l.call("resume.create",json!({"label":"Page budget","page_target":1,"sections":[{"id":"work","title":"Experience"}]}),0);
    let id = &d["resume_id"];
    let body = (1..=46)
        .map(|i| format!("Line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    l.call("resume.edit", json!({"resume_id":id,"expected_revision":1,"edits":[
 {"op":"set_style","style":{"margin":100,"size":11,"leading":6}},
 {"op":"add_placement","section_id":"work","placement":{"id":"note","kind":"paragraph","fields":{"text":body}}}
 ]}),0);
    let before = l.document(&d);
    let snapshot = l.archive();
    let req = json!({"resume_id":id,"expected_revision":2,"dry_run":true,"edits":[{"op":"fit_to_target"}]});
    let fit = l.call("resume.edit", req.clone(), 0);
    assert_eq!(fit["page_count"], 1);
    assert_eq!(fit["fit"]["before"], 2);
    assert_eq!(fit["fit"]["status"], "fitted");
    assert_eq!(fit["document"]["sections"], before["sections"]);
    assert_eq!(l.archive(), snapshot);
    let style = &fit["document"]["style"];
    assert!(style["margin"].as_f64().unwrap() < 100.);
    assert_eq!(style["size"], 11.);
    l.call(
        "resume.edit",
        json!({"resume_id":id,"expected_revision":2,"edits":[{"op":"set_style","style":style}]}),
        0,
    );
    assert_eq!(l.document(&d), fit["document"]);
    l.call(
        "resume.undo",
        json!({"resume_id":id,"expected_revision":3}),
        0,
    );
    assert_eq!(l.document(&d), before);
    let mut hard = req;
    hard["expected_revision"] = json!(4);
    hard["edits"] = json!([{"op":"update_placement","placement_id":"note","fields":{"text":body.repeat(6)}},{"op":"fit_to_target"}]);
    let impossible = l.call("resume.edit", hard, 0);
    assert_eq!(impossible["fit"]["status"], "overflow");
    assert_eq!(impossible["document"]["style"], before["style"]);
    assert_eq!(l.document(&d), before);
}

#[test]
fn layout_strict_pdf_guard_is_a_draft_choice() {
    let l = Library::new();
    let d=l.call("resume.build",json!({"label":"Protected","strict_fit":true,"page_target":1,"sections":[{"id":"work","title":"Experience"}]}),0);
    let id = &d["resume_id"];
    assert_eq!(l.document(&d)["strict_fit"], true);
    let pdf = l.path.with_extension("pdf");
    let request = json!({"resume_id":id,"format":"pdf","path":pdf});
    l.call("resume.export", request.clone(), 0);
    let bytes = std::fs::read(&pdf).unwrap();
    l.call("resume.edit",json!({"resume_id":id,"expected_revision":1,"edits":[{"op":"add_placement","section_id":"work","placement":{"kind":"paragraph","fields":{"text":"Full line of text\n".repeat(155)}}}]}),0);
    let archive = l.archive();
    assert_eq!(
        l.call("resume.export", request.clone(), 1)["code"],
        "page_overflow"
    );
    assert_eq!(l.archive(), archive);
    assert_eq!(std::fs::read(&pdf).unwrap(), bytes);
    l.call(
        "resume.export",
        json!({"resume_id":id,"format":"docx","path":l.path.with_extension("docx")}),
        0,
    );
    let duplicate = l.call(
        "resume.duplicate",
        json!({"resume_id":id,"label":"Copy"}),
        0,
    );
    assert_eq!(l.document(&duplicate)["strict_fit"], true);
    let edit = |r, strict| json!({"resume_id":id,"expected_revision":r,"edits":[{"op":"set_page_target","page_target":1,"strict_fit":strict}]});
    l.call("resume.edit", edit(2, false), 0);
    let ordinary = l.call("resume.export", request.clone(), 0);
    assert!(ordinary["overflow_pages"].as_u64().unwrap() > 0);
    l.call(
        "resume.undo",
        json!({"resume_id":id,"expected_revision":3}),
        0,
    );
    assert_eq!(l.call("resume.export", request, 1)["code"], "page_overflow");
    let fresh = Library::new();
    fresh.replace(l.archive());
    assert_eq!(fresh.document(&d)["strict_fit"], true);
    let mut assemble = json!({"label":"Manual","mode":"manual","page_target":1,"strict_fit":true});
    let preview = l.call("resume.assemble", assemble.clone(), 0);
    assert_eq!(preview["document"]["strict_fit"], true);
    assemble["preview_id"] = preview["preview_id"].clone();
    assemble["confirm"] = json!(true);
    let saved = l.call("resume.assemble", assemble, 0);
    assert_eq!(l.document(&saved)["strict_fit"], true);
}

#[test]
fn sharing_new_github_link_stays_private_while_existing_legacy_updates_in_place() {
    let l = Library::new();
    let fresh_proj = l.entry("project", json!({"name":"Fresh"}));
    let legacy_proj = l.entry(
        "project",
        json!({"name":"Legacy","github":"https://github.com/example/old"}),
    );
    let d = l.call(
        "resume.create",
        json!({"label":"Links","sections":[{"id":"work","title":"Projects","sources":["project"]}]}),
        0,
    );
    let rid = &d["resume_id"];
    let sel = l.call(
        "resume.edit",
        json!({"resume_id":rid,"expected_revision":1,"edits":[{"op":"set_selection","section_id":"work","source_ids":[fresh_proj,legacy_proj]}]}),
        0,
    );
    let placements = sel["document"]["sections"][0]["placements"]
        .as_array()
        .unwrap();
    let p_fresh = placements
        .iter()
        .find(|p| p["source_id"] == fresh_proj)
        .unwrap()["id"]
        .clone();
    let p_legacy = placements
        .iter()
        .find(|p| p["source_id"] == legacy_proj)
        .unwrap()["id"]
        .clone();
    l.call(
        "resume.edit",
        json!({"resume_id":rid,"expected_revision":2,"edits":[
            {"op":"update_placement","placement_id":p_fresh,"links":{"github":"HTTPS://github.com/example/new","demo":"https://example.org/demo"}},
            {"op":"update_placement","placement_id":p_legacy,"links":{"GitHub":"https://github.com/example/updated"}}
        ]}),
        0,
    );
    let collision = json!({"resume_id":rid,"expected_revision":3,"placement_id":p_fresh,"action":"update",
        "pending":{"op":"update_placement","placement_id":p_fresh,"links":{"GitHub":"https://one.test","github":"https://two.test"}},
        "links":["GitHub","github"]});
    assert_eq!(
        l.call("resume.save_evidence", collision, 2)["code"],
        "invalid_params"
    );
    // Share new "github" and "demo" links onto Fresh: both must be resume-only.
    let mut share_fresh = json!({"resume_id":rid,"expected_revision":3,"placement_id":p_fresh,"action":"update","links":["github","demo"]});
    let prev_fresh = l.call("resume.save_evidence", share_fresh.clone(), 0);
    for entry in prev_fresh["link_destinations"].as_array().unwrap() {
        assert_eq!(entry["destination"], "resume");
        assert_eq!(entry["existing"], false);
    }
    share_fresh["preview_id"] = prev_fresh["preview_id"].clone();
    share_fresh["confirm"] = json!(true);
    l.call("resume.save_evidence", share_fresh, 0);
    // Share "GitHub" onto Legacy (case-insensitive match): updates legacy in place as "both".
    let mut share_legacy = json!({"resume_id":rid,"expected_revision":4,"placement_id":p_legacy,"action":"update","links":["GitHub"]});
    let prev_legacy = l.call("resume.save_evidence", share_legacy.clone(), 0);
    assert_eq!(prev_legacy["link_destinations"][0]["existing"], true);
    assert_eq!(prev_legacy["link_destinations"][0]["destination"], "both");
    assert_eq!(
        prev_legacy["shared_links"]["GitHub"],
        "https://github.com/example/updated"
    );
    assert_eq!(prev_legacy["link_destinations"][0]["storage"], "legacy");
    share_legacy["preview_id"] = prev_legacy["preview_id"].clone();
    share_legacy["confirm"] = json!(true);
    l.call("resume.save_evidence", share_legacy, 0);
    let legacy_after = l.call("entry.get", json!({"entry_id":legacy_proj}), 0);
    assert_eq!(
        legacy_after["data"]["github"],
        "https://github.com/example/updated"
    );
    let portfolio = l.path.with_extension("json");
    l.call("portfolio.export", json!({"path":portfolio}), 0);
    let exported = std::fs::read_to_string(&portfolio).unwrap();
    assert!(!exported.contains("github.com/example/new"));
    assert!(!exported.contains("example.org/demo"));
    assert!(exported.contains("github.com/example/updated"));
}

#[test]
fn stale_previews_parent_rename_dry_run_export_and_manual_only_guards() {
    let l = Library::new();
    let role = l.entry(
        "experience",
        json!({"title":"Engineer","organization":"Acme"}),
    );
    let bullet =
        l.db.create_bullet(&role, "Shipped API", false, false)
            .unwrap();
    let skill = l.entry("skill", json!({"name":"Rust"}));
    let d = l.call(
        "resume.create",
        json!({"label":"Guards","page_target":1,"sections":[
            {"id":"work","title":"Work","sources":["experience"],"manual_only":true},
            {"id":"skills","title":"Skills","sources":["skill"]}
        ]}),
        0,
    );
    let rid = &d["resume_id"];
    // manual_only section remains eligible for manual selection.
    let ev = l.call(
        "resume.evidence",
        json!({"resume_id":rid,"section_id":"work"}),
        0,
    );
    let role_cand = ev["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["source_id"] == role)
        .unwrap();
    assert_eq!(role_cand["eligible"], true);
    // Unconfirmed skill reports confirmed separately from eligible.
    let d_confirm = l.call(
        "resume.build",
        json!({"label":"Confirmed","posting":"Seeking developer","confirmed_skills":[],"sections":[{"id":"skills","title":"Skills","sources":["skill"]}]}),
        0,
    );
    let ev_skill = l.call(
        "resume.evidence",
        json!({"resume_id":d_confirm["resume_id"]}),
        0,
    );
    let sk = ev_skill["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["source_id"] == skill)
        .unwrap();
    assert_eq!(sk["eligible"], true);
    assert_eq!(sk["confirmed"], false);
    assert_eq!(sk["confirmation_reason"], "not_confirmed");
    // dry_run rejects page_target: 0 + strict_fit: true.
    assert_eq!(
        l.call(
            "resume.edit",
            json!({"resume_id":rid,"expected_revision":1,"dry_run":true,"edits":[{"op":"set_page_target","page_target":0,"strict_fit":true}]}),
            2
        )["code"],
        "invalid_params"
    );
    // fit_to_target returns already_fits, rejects page_target: 0, rejects non-dry-run.
    let fit = l.call(
        "resume.edit",
        json!({"resume_id":rid,"expected_revision":1,"dry_run":true,"edits":[{"op":"fit_to_target"}]}),
        0,
    );
    assert_eq!(fit["fit"]["status"], "already_fits");
    assert_eq!(
        l.call(
            "resume.edit",
            json!({"resume_id":rid,"expected_revision":1,"dry_run":false,"edits":[{"op":"fit_to_target"}]}),
            2
        )["code"],
        "invalid_params"
    );
    assert_eq!(
        l.call(
            "resume.edit",
            json!({"resume_id":rid,"expected_revision":1,"dry_run":true,"edits":[{"op":"set_page_target","page_target":0},{"op":"fit_to_target"}]}),
            2
        )["code"],
        "invalid_params"
    );
    // Stale preview_id on resume.edit after Library edit fails.
    let sel_edits = json!([{"op":"set_selection","section_id":"work","source_ids":[role,bullet]}]);
    let sel_prev = l.call(
        "resume.edit",
        json!({"resume_id":rid,"expected_revision":1,"dry_run":true,"edits":sel_edits}),
        0,
    );
    l.call(
        "entry.update",
        json!({"entry_id":role,"title":"Senior Engineer"}),
        0,
    );
    assert_eq!(
        l.call(
            "resume.edit",
            json!({"resume_id":rid,"expected_revision":1,"preview_id":sel_prev["preview_id"],"edits":sel_edits}),
            1
        )["code"],
        "conflict"
    );
    // Apply fresh selection.
    let applied = l.call(
        "resume.edit",
        json!({"resume_id":rid,"expected_revision":1,"edits":sel_edits}),
        0,
    );
    let role_pid = applied["document"]["sections"][0]["placements"][0]["id"].clone();
    let bullet_pid =
        applied["document"]["sections"][0]["placements"][0]["children"][0]["id"].clone();
    // Stale expected_issue_id on use_library fails after another Library edit.
    l.call(
        "entry.update",
        json!({"entry_id":role,"title":"Staff Engineer"}),
        0,
    );
    let review = l.call("resume.review", json!({"resume_id":rid}), 0);
    let issue = review["differences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["placement_id"] == role_pid && i["field"] == "title")
        .unwrap();
    let stale_issue_id = issue["id"].clone();
    l.call(
        "entry.update",
        json!({"entry_id":role,"title":"Principal Engineer"}),
        0,
    );
    assert_eq!(
        l.call(
            "resume.edit",
            json!({"resume_id":rid,"expected_revision":2,"edits":[{"op":"use_library","placement_id":role_pid,"field":"title","expected_issue_id":stale_issue_id}]}),
            1
        )["code"],
        "conflict"
    );
    // Existing bullet save_evidence invalidates preview_id when parent employer is renamed.
    l.call(
        "resume.edit",
        json!({"resume_id":rid,"expected_revision":2,"edits":[{"op":"update_placement","placement_id":bullet_pid,"fields":{"text":"Shipped v2"}}]}),
        0,
    );
    let mut share = json!({"resume_id":rid,"expected_revision":3,"placement_id":bullet_pid,"action":"update","fields":["text"]});
    let share_prev = l.call("resume.save_evidence", share.clone(), 0);
    l.call(
        "entry.update",
        json!({"entry_id":role,"organization":"Acme Corp"}),
        0,
    );
    share["preview_id"] = share_prev["preview_id"].clone();
    share["confirm"] = json!(true);
    assert_eq!(l.call("resume.save_evidence", share, 1)["code"], "conflict");
    // Export with stale expected_revision fails without writing file or receipt.
    let pdf = l.path.with_extension("pdf");
    assert_eq!(
        l.call(
            "resume.export",
            json!({"resume_id":rid,"format":"pdf","path":pdf,"expected_revision":1}),
            1
        )["code"],
        "conflict"
    );
    assert!(!pdf.exists());
    // Refill with stale preview_id fails.
    let refill_prev = l.call(
        "resume.refill",
        json!({"resume_id":rid,"expected_revision":3}),
        0,
    );
    l.call(
        "entry.update",
        json!({"entry_id":skill,"name":"Rust Lang"}),
        0,
    );
    assert_eq!(
        l.call(
            "resume.refill",
            json!({"resume_id":rid,"expected_revision":3,"apply":true,"preview_id":refill_prev["preview_id"]}),
            1
        )["code"],
        "conflict"
    );
}
