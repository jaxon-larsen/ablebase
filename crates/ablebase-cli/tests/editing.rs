#[path = "support/exports.rs"]
mod exports;
#[path = "support/library.rs"]
mod library;
use library::Library;
use serde_json::{json, Value};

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
        lib.db.revert_revision(revision).unwrap();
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
    restored.db.revert_revision(revision).unwrap();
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
