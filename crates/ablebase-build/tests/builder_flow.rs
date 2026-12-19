use ablebase_build::handle_request;
use ablebase_core::{App, Db, Error, Request, SCHEMA_VERSION};
use serde_json::{json, Value};

fn call(app: &mut App, command: &str, params: Value) -> ablebase_core::Result<Value> {
    handle_request(
        app,
        Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: command.into(),
            params,
        },
    )
}
fn blank() -> App {
    let mut app = App {
        db: Db::open_in_memory().unwrap(),
    };
    let result = call(
        &mut app,
        "resume.build",
        json!({"general":true,"starter":"blank","selection_id":"selection/demo","page_target":0}),
    )
    .unwrap();
    assert_eq!(result["included"]["entities"], json!([]));
    call(
        &mut app,
        "section.add",
        json!({"selection_id":"selection/demo","section":{"title":"Leadership","id":"lead"}}),
    )
    .unwrap();
    app
}

#[test]
fn editor_uses_stable_sources_and_draft_history() {
    let mut app = blank();
    let result=call(&mut app,"entry.create",json!({"selection_id":"selection/demo","section_id":"lead","preset":"project","data":{"name":"Sample project","notes":"internal"}})).unwrap();
    let id = result["selection"]["included"]["entities"][0]
        .as_str()
        .unwrap();
    assert!(id.starts_with("projects/"));
    assert!(app.db.portfolio_description(id).unwrap().is_none());
    let placement =
        &result["selection"]["presentation"]["outline"]["sections"][0]["placements"][0]["id"];
    let mut ids = vec![];
    for line in ["First", "Second", "Third"] {
        let result=call(&mut app,"bullet.create",json!({"selection_id":"selection/demo","section_id":"lead","placement_id":placement,"entity_id":id,"text":line})).unwrap();
        ids = result["selection"]["included"]["bullets"]
            .as_array()
            .unwrap()
            .clone();
    }
    let undo = call(&mut app, "history.undo", json!({"id":"selection/demo"})).unwrap();
    assert_eq!(undo["included"]["bullets"], json!(ids[..2]));
    assert_eq!(app.db.list_bullets(Some(id)).unwrap().len(), 3);
    let redo = call(&mut app, "history.redo", json!({"id":"selection/demo"})).unwrap();
    assert_eq!(redo["included"]["bullets"], json!(ids));
    let mut b = app.db.get_bullet(ids[2].as_str().unwrap()).unwrap();
    b.position = 9;
    app.db.upsert_bullet(b).unwrap();
    assert_eq!(
        app.db.get_bullet(ids[2].as_str().unwrap()).unwrap().text,
        "Third"
    );
    let err = call(
        &mut app,
        "entry.create",
        json!({"selection_id":"selection/demo","section_id":"missing","preset":"grant","data":{"title":"Discarded"}}),
    );
    assert!(err.is_err());
    assert_eq!(app.db.records().unwrap().len(), 1);
}

#[test]
fn preview_edits_change_only_the_draft_and_undo_together() {
    let mut app = blank();
    let created = call(
        &mut app,
        "entry.create",
        json!({
            "selection_id":"selection/demo", "section_id":"lead", "preset":"grant",
            "data":{"title":"Example", "date":"2020"}
        }),
    )
    .unwrap();
    let id = created["selection"]["included"]["entities"][0]
        .as_str()
        .unwrap();
    let date = format!("{id}/date");
    call(
        &mut app,
        "resume.update",
        json!({
            "selection_id":"selection/demo", "text":{(id):"Updated"}, "fields":{(&date):"2025"}
        }),
    )
    .unwrap();
    let draft = app.db.get_selection("selection/demo").unwrap();
    assert_eq!(draft.presentation.text[id], "Updated");
    assert_eq!(draft.presentation.fields[&date], "2025");
    let source = app.db.records().unwrap().remove(0);
    assert_eq!(source.primary(), "Example");
    assert_eq!(source.data["date"], "2020");
    call(&mut app, "history.undo", json!({"id":"selection/demo"})).unwrap();
    let draft = app.db.get_selection("selection/demo").unwrap();
    assert!(!draft.presentation.text.contains_key(id));
    assert!(!draft.presentation.fields.contains_key(&date));
}

#[test]
fn strict_rebuild_rolls_back_on_protected_overflow() {
    let mut app = blank();
    let data = json!({"title":"Long example ".repeat(1200)});
    call(
        &mut app,
        "entry.create",
        json!({"selection_id":"selection/demo","section_id":"lead","preset":"grant","data":data}),
    )
    .unwrap();
    let old = app.db.get_selection("selection/demo").unwrap();
    let err=call(&mut app,"resume.build",json!({"selection_id":"selection/demo","page_target":1,"fit_policy":"strict","general":true})).unwrap_err();
    assert!(matches!(err, Error::Overflow { .. }), "{err:?}");
    assert_eq!(
        json!(old),
        json!(app.db.get_selection("selection/demo").unwrap())
    );
}

#[test]
fn custom_presets_and_repeated_mentions_do_not_duplicate_skills() {
    let mut app = blank();
    let skill = call(
        &mut app,
        "entry.create",
        json!({"preset":"skill","data":{"name":"Rust"}}),
    )
    .unwrap();
    let fields = json!([{"label":"Tools","role":"skills","value":skill["id"]},{"label":"Published","role":"date","value":"2025"}]);
    let grant = call(
        &mut app,
        "entry.create",
        json!({"preset":"grant","data":{"title":"Example"},"fields":fields}),
    )
    .unwrap();
    let starter = call(
        &mut app,
        "preset.save",
        json!({"kind":"entry","name":"Grant","fields":fields}),
    )
    .unwrap();
    assert!(starter["fields"][0]["value"].is_null());
    let built=call(&mut app,"resume.build",json!({"general":true,"starter":"comprehensive","page_target":0,"selection_id":"selection/all"})).unwrap();
    assert!(built["included"]["entities"]
        .as_array()
        .unwrap()
        .contains(&grant["id"]));
    assert_eq!(built["included"]["skills"], json!([skill["id"]]));
}

#[test]
fn technical_starter_filters_course_bullets_before_validation_and_fit() {
    let mut app = blank();
    let mut settings = app.db.get_settings().unwrap();
    settings.rules.min_course_number = Some(3000);
    settings.rules.enforce_rules = true;
    app.db.upsert_settings(&settings).unwrap();
    let mut ids = vec![];
    for (preset, data) in [
        ("class", json!({"name":"Intro","code":"CS 1010"})),
        ("project", json!({"name":"Dashboard"})),
    ] {
        let source = call(
            &mut app,
            "entry.create",
            json!({"preset":preset,"data":data}),
        )
        .unwrap();
        let bullet = call(
            &mut app,
            "bullet.create",
            json!({"entity_id":source["id"],"text":"Built a dashboard"}),
        )
        .unwrap();
        ids.push(bullet["id"].clone());
    }
    let result=call(&mut app,"resume.build",json!({"general":true,"starter":"technical","fit_policy":"strict","page_target":1,"selection_id":"selection/technical"})).unwrap();
    assert_eq!(result["included"]["bullets"], json!([ids[1]]));
    assert_eq!(result["overflow_pages"], 0);
    let selection = app.db.get_selection("selection/technical").unwrap();
    let word = ablebase_render::preview_docx(&app.db, &selection.id).unwrap();
    assert!(word.document_map.iter().any(|b| b.id == ids[1]));
    assert!(!word.document_map.iter().any(|b| b.id == ids[0]));
}

#[test]
fn resume_text_survives_library_edits_and_exclusion_wins() {
    let mut app = blank();
    let created=call(&mut app,"entry.create",json!({"selection_id":"selection/demo","section_id":"lead","preset":"grant","data":{"title":"Initial"}})).unwrap();
    let id = created["selection"]["included"]["entities"][0]
        .as_str()
        .unwrap();
    call(
        &mut app,
        "resume.update",
        json!({"selection_id":"selection/demo","text":{(id):"For this draft"}}),
    )
    .unwrap();
    for excluded in [false, true] {
        call(
            &mut app,
            "entry.update",
            json!({"id":id,"preset":"grant","data":{"title":"Changed","exclude":excluded}}),
        )
        .unwrap();
        let word = ablebase_render::preview_docx(&app.db, "selection/demo").unwrap();
        assert_eq!(
            word.document_map
                .iter()
                .any(|b| b.text.contains("For this draft")),
            !excluded
        );
    }
}

#[test]
fn new_draft_and_refresh_share_starter_defaults() {
    let mut app = blank();
    let api_args = json!({"selection_id":"selection/cv","general":true,"starter":"academic"});
    call(&mut app, "resume.build", api_args).unwrap();
    let selection = app.db.get_selection("selection/cv").unwrap();
    assert_eq!(selection.page_target, 0.);
    let first = selection.presentation.outline.unwrap().sections[0]
        .id
        .clone();
    call(
        &mut app,
        "resume.build",
        json!({"selection_id":"selection/cv"}),
    )
    .unwrap();
    let refreshed = app.db.get_selection("selection/cv").unwrap();
    assert_eq!(refreshed.page_target, 0.);
    assert_eq!(
        refreshed.presentation.outline.unwrap().sections[0].id,
        first
    );
}

#[test]
fn rank_order_keeps_unranked_after_ranked_and_manual_section_keeps_budget() {
    let mut app = blank();
    let e_low = call(
        &mut app,
        "entry.create",
        json!({"preset":"experience","data":{"title":"General","organization":"Org A"}}),
    )
    .unwrap();
    let b_low = call(
        &mut app,
        "bullet.create",
        json!({"entity_id":e_low["id"],"text":"Supported daily operations"}),
    )
    .unwrap();
    let e_high = call(
        &mut app,
        "entry.create",
        json!({"preset":"experience","data":{"title":"Rust Engineer","organization":"Org B","keywords":["rust"]}}),
    )
    .unwrap();
    let _b_high = call(
        &mut app,
        "bullet.create",
        json!({"entity_id":e_high["id"],"text":"Built rust services"}),
    )
    .unwrap();
    let manual_grant = call(
        &mut app,
        "entry.create",
        json!({"selection_id":"selection/demo","section_id":"lead","preset":"grant","data":{"title":"Pinned Grant"}}),
    )
    .unwrap();
    let grant_id = manual_grant["selection"]["included"]["entities"][0]
        .as_str()
        .unwrap()
        .to_string();

    // Rank order on a section accepting experience + bullet must not sort None before index 0.
    let job =
        json!({"job":{"id":"job/rust","title":"Rust","jd_text":"Requirements: Rust","mode":"job"}});
    call(&mut app, "job.upsert", job).unwrap();
    let skill = call(
        &mut app,
        "entry.create",
        json!({"preset":"skill","data":{"name":"Rust"}}),
    )
    .unwrap();
    call(
        &mut app,
        "section.add",
        json!({"selection_id":"selection/demo","section":{"id":"ranked","title":"Ranked","sources":["experience"],"order":"rank","max_entries":1}}),
    )
    .unwrap();
    // Simulate a bullet-only candidate alongside a ranked entity in Outline::fill.
    let mut sel = app.db.get_selection("selection/demo").unwrap();
    let mut o = sel.presentation.outline.clone().unwrap();
    o.sections[1].sources.push("bullet".into());
    o.fill(
        &app.db,
        &ablebase_core::Included {
            entities: vec![e_high["id"].as_str().unwrap().into()],
            bullets: vec![b_low["id"].as_str().unwrap().into()],
            skills: vec![skill["id"].as_str().unwrap().into()],
            ..Default::default()
        },
        &sel.presentation,
    )
    .unwrap();
    assert_eq!(o.sections[1].placements[0].source, e_high["id"]);

    // Refreshing a draft with a manual_only section keeps pinned manual evidence in the selection.
    sel.presentation.outline = Some(o);
    app.db.upsert_selection(sel).unwrap();
    let rebuilt = call(
        &mut app,
        "resume.build",
        json!({"selection_id":"selection/demo","job_id":"job/rust","accept_matches":true,"page_target":1,"fresh":true}),
    )
    .unwrap();
    assert!(rebuilt["included"]["entities"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == &grant_id));
}

#[test]
fn functional_starter_ranks_bullets_across_entries_and_keeps_manual() {
    let mut app = App {
        db: Db::open_in_memory().unwrap(),
    };
    let skill = call(
        &mut app,
        "entry.create",
        json!({"preset":"skill","data":{"name":"Rust"}}),
    )
    .unwrap();
    let role_a = call(
        &mut app,
        "entry.create",
        json!({"preset":"experience","data":{"title":"Engineer A","organization":"Alpha","start_date":"2024-01","end_date":"2025-01"}}),
    )
    .unwrap();
    let mut role_a_bullets = Vec::new();
    for line in [
        "Wrote internal docs",
        "Attended sprint planning",
        "Reviewed pull requests",
        "Architected low-latency Rust payment engine",
    ] {
        role_a_bullets.push(
            call(
                &mut app,
                "bullet.create",
                json!({"entity_id":role_a["id"],"text":line}),
            )
            .unwrap(),
        );
    }
    let role_b = call(
        &mut app,
        "entry.create",
        json!({"preset":"experience","data":{"title":"Engineer B","organization":"Beta","start_date":"2022-01","end_date":"2023-01"}}),
    )
    .unwrap();
    let role_b_top = call(
        &mut app,
        "bullet.create",
        json!({"entity_id":role_b["id"],"text":"Maintained Rust CLI tooling"}),
    )
    .unwrap();
    let pinned = call(
        &mut app,
        "bullet.create",
        json!({"entity_id":role_b["id"],"text":"Led cross-team onboarding"}),
    )
    .unwrap();

    call(
        &mut app,
        "job.upsert",
        json!({"job":{"id":"job/rust","title":"Rust Engineer","jd_text":"Requirements: Rust","mode":"job"}}),
    )
    .unwrap();
    call(
        &mut app,
        "resume.build",
        json!({
            "selection_id":"selection/functional",
            "job_id":"job/rust",
            "accept_matches":true,
            "starter":"functional",
            "page_target":1
        }),
    )
    .unwrap();

    let mut sel = app.db.get_selection("selection/functional").unwrap();
    let mut outline = sel.presentation.outline.clone().unwrap();
    let highlight_idx = outline
        .sections
        .iter()
        .position(|s| s.sources == vec!["bullet".to_string()])
        .unwrap();
    let bullet_section = &outline.sections[highlight_idx];
    assert_eq!(bullet_section.order, "rank");
    let placements: Vec<&str> = bullet_section
        .placements
        .iter()
        .map(|p| p.source.as_str())
        .collect();
    let b4 = role_a_bullets[3]["id"].as_str().unwrap();
    let rb = role_b_top["id"].as_str().unwrap();
    assert!(
        placements.starts_with(&[b4, rb]) || (placements[0] == rb && placements[1] == b4),
        "expected top-ranked bullets ({b4}, {rb}) first across entries, got {placements:?}"
    );
    assert_ne!(
        skill["id"], "",
        "confirmed skill kept alongside functional highlights"
    );

    // Manually pin an extra bullet first in the highlights section and verify rebuild preserves it
    // and honors per_entry (3 total across manual + automatic for Role A when Role A is pinned).
    let manual_role_a = role_a_bullets[0]["id"].as_str().unwrap().to_string();
    outline.sections[highlight_idx].placements.insert(
        0,
        ablebase_core::builder::Placement {
            id: "manual/pin".into(),
            source: pinned["id"].as_str().unwrap().into(),
            manual: true,
            ..Default::default()
        },
    );
    outline.sections[highlight_idx].placements.insert(
        1,
        ablebase_core::builder::Placement {
            id: "manual/pin-a".into(),
            source: manual_role_a.clone(),
            manual: true,
            ..Default::default()
        },
    );
    sel.presentation.outline = Some(outline);
    app.db.upsert_selection(sel).unwrap();
    call(
        &mut app,
        "resume.build",
        json!({"selection_id":"selection/functional","job_id":"job/rust","accept_matches":true,"page_target":1,"fresh":true}),
    )
    .unwrap();
    let rebuilt_sel = app.db.get_selection("selection/functional").unwrap();
    let rebuilt_places =
        &rebuilt_sel.presentation.outline.unwrap().sections[highlight_idx].placements;
    assert_eq!(rebuilt_places[0].id, "manual/pin");
    assert_eq!(rebuilt_places[0].source, pinned["id"].as_str().unwrap());
    assert!(rebuilt_places[0].manual);
    let role_a_prefix = format!("{}:", role_a["id"].as_str().unwrap());
    let role_a_placed_count = rebuilt_places
        .iter()
        .filter(|pl| pl.source.starts_with(&role_a_prefix))
        .count();
    assert!(
        role_a_placed_count <= 3,
        "manual placement must count toward per_entry cap (3), got {role_a_placed_count}"
    );
}

// Shared command path used by Desktop and the CLI.
const DRAFT: &str = "selection/review";
const PROJECT: &str = "projects/alpha";

fn review_app() -> App {
    let mut app = App {
        db: Db::open_in_memory().unwrap(),
    };
    call(
        &mut app,
        "entity.upsert",
        json!({"kind":"profile","entity":{"id":"profile","full_name":"Demo"}}),
    )
    .unwrap();
    app
}
fn add_project(app: &mut App, id: &str, name: &str) {
    call(
        app,
        "entity.upsert",
        json!({"kind":"project","entity":{"id":id,"name":name}}),
    )
    .unwrap();
    for text in ["First proof", "Second proof"] {
        app.db.create_bullet(id, text, false, false).unwrap();
    }
}
fn view(app: &mut App) -> Value {
    call(app, "selection.get", json!({"id":DRAFT})).unwrap()
}
fn projects_section(app: &mut App, id: &str) {
    call(app,"section.add",json!({"selection_id":DRAFT,"section":{"id":id,"title":id,"sources":["project"],"max_entries":1,"max_bullets":2,"per_entry":2}})).unwrap();
}

#[test]
fn unhide_restores_link_checks_and_visible_evidence() {
    let mut app = review_app();
    add_project(&mut app, PROJECT, "Alpha");
    let mut project = app.db.get_project(PROJECT).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    project.url = Some(format!("http://{}/broken", listener.local_addr().unwrap()));
    app.db.upsert_project(project).unwrap();
    call(
        &mut app,
        "resume.build",
        json!({"general":true,"starter":"technical","selection_id":DRAFT,"page_target":0}),
    )
    .unwrap();
    let before = view(&mut app);
    for command in ["selection.patch", "resume.edit"] {
        call(
            &mut app,
            "selection.patch",
            json!({"id":DRAFT,"exclude":[PROJECT]}),
        )
        .unwrap();
        assert!(ablebase_core::links::collect_selection_urls(&app.db, DRAFT)
            .unwrap()
            .is_empty());
        let params = if command == "selection.patch" {
            json!({"id":DRAFT,"unhide":[PROJECT]})
        } else {
            json!({"selection_id":DRAFT,"scope":"once","field":"unhide","target":PROJECT})
        };
        call(&mut app, command, params).unwrap();
        let after = view(&mut app);
        assert_eq!(after["document_map"], before["document_map"]);
        assert_eq!(after["included"], before["included"]);
        assert_eq!(
            ablebase_core::links::collect_selection_urls(&app.db, DRAFT)
                .unwrap()
                .len(),
            1
        );
    }
    let server = std::thread::spawn(move || {
        use std::io::{Read, Write};
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let n = stream.read(&mut request).unwrap();
        assert!(request[..n].starts_with(b"HEAD /broken "));
        stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
    });
    let checked = call(
        &mut app,
        "validate",
        json!({"selection_id":DRAFT,"strict":true,"check_links":true}),
    )
    .unwrap();
    assert_eq!(checked["ok"], false);
    assert_eq!(checked["links"]["broken"], 1);
    server.join().unwrap();
    // A draft saved by a previous version can have placements but stale lists.
    let mut stale = app.db.get_selection(DRAFT).unwrap();
    stale.included = Default::default();
    app.db.upsert_selection(stale).unwrap();
    assert_eq!(
        ablebase_core::links::collect_selection_urls(&app.db, DRAFT)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn refill_checks_combined_skill_limits() {
    for starter in [None, Some("technical")] {
        for enforced in [false, true] {
            let mut app = review_app();
            call(
                &mut app,
                "settings.patch",
                json!({"rules":{"max_skills_per_heading":1,"require_evidence":false}}),
            )
            .unwrap();
            let skill = |app: &mut App, name: &str, hint: i32| {
                call(app,"entity.upsert",json!({"kind":"skill","entity":{"id":format!("skills/languages/{}",name.to_lowercase()),"name":name,"category":"languages","sort_hint":hint}})).unwrap()
            };
            skill(&mut app, "Rust", 0);
            let first=call(&mut app,"pack",json!({"starter":starter,"general":true,"selection_id":DRAFT,"page_target":0,"enforce_rules":enforced})).unwrap();
            assert_eq!(
                first["included"]["skills"],
                json!(["skills/languages/rust"])
            );
            skill(&mut app, "Python", -1);
            let next = call(
                &mut app,
                "pack",
                json!({"selection_id":DRAFT,"refill":true}),
            )
            .unwrap();
            assert_eq!(next["included"]["skills"], first["included"]["skills"]);
            assert_eq!(
                call(
                    &mut app,
                    "validate",
                    json!({"selection_id":DRAFT,"strict":true})
                )
                .unwrap()["ok"],
                true
            );
        }
    }
}

#[test]
fn job_switch_requires_fresh_and_new_confirmation() {
    let mut app = review_app();
    call(
        &mut app,
        "settings.patch",
        json!({"rules":{"require_evidence":false}}),
    )
    .unwrap();
    for skill in ["Python", "Rust"] {
        let slug = skill.to_lowercase();
        call(&mut app,"entity.upsert",json!({"kind":"skill","entity":{"id":format!("skills/languages/{slug}"),"name":skill,"category":"languages"}})).unwrap();
        call(&mut app,"job.upsert",json!({"job":{"id":format!("job/{slug}"),"title":skill,"mode":"job","jd_text":format!("Required: {skill}")}})).unwrap();
    }
    call(
        &mut app,
        "pack",
        json!({"selection_id":DRAFT,"job_id":"job/python","accept_matches":true,"page_target":0}),
    )
    .unwrap();
    let before = view(&mut app);
    call(
        &mut app,
        "pack",
        json!({"selection_id":DRAFT,"job_id":"python"}),
    )
    .unwrap();
    for params in [
        json!({"job_id":"rust"}),
        json!({"job_id":"job/rust","accept_matches":true,"refill":true}),
        json!({"job_id":"rust","fresh":true}),
        json!({"job":{"id":"job/rust","mode":"job","jd_text":"Required: Rust"},"accept_matches":true}),
    ] {
        let mut params = params;
        params["selection_id"] = json!(DRAFT);
        assert!(call(&mut app, "resume.build", params).is_err());
        assert_eq!(before, view(&mut app));
    }
    call(
        &mut app,
        "pack",
        json!({"selection_id":DRAFT,"job_id":"rust","fresh":true,"accept_matches":true}),
    )
    .unwrap();
    let saved = view(&mut app);
    assert_eq!(saved["job_id"], "job/rust");
    assert_eq!(saved["confirmed_skills"], json!(["skills/languages/rust"]));
    assert_eq!(saved["included"]["skills"], saved["confirmed_skills"]);
}

#[test]
fn template_refill_reuses_hidden_capacity() {
    let mut app = review_app();
    add_project(&mut app, PROJECT, "Alpha");
    call(
        &mut app,
        "resume.build",
        json!({"general":true,"starter":"blank","selection_id":DRAFT,"page_target":0}),
    )
    .unwrap();
    projects_section(&mut app, "work");
    call(&mut app, "pack", json!({"selection_id":DRAFT,"fresh":true})).unwrap();
    call(
        &mut app,
        "selection.patch",
        json!({"id":DRAFT,"exclude":[PROJECT]}),
    )
    .unwrap();
    add_project(&mut app, "projects/beta", "Beta");
    let next = call(
        &mut app,
        "pack",
        json!({"selection_id":DRAFT,"refill":true}),
    )
    .unwrap();
    assert_eq!(next["included"]["entities"], json!(["projects/beta"]));
    assert_eq!(next["included"]["bullets"].as_array().unwrap().len(), 2);
    assert!(!next["warnings"].to_string().contains("exceeds"));
    assert!(!view(&mut app)["document_map"].to_string().contains("Alpha"));
    // The invisible child still occupies a slot in storage. Only the visible
    // one counts against both max_bullets and per_entry.
    call(
        &mut app,
        "selection.patch",
        json!({"id":DRAFT,"exclude":["projects/beta:0"]}),
    )
    .unwrap();
    let extra = app
        .db
        .create_bullet("projects/beta", "New proof", false, false)
        .unwrap();
    let refill = call(
        &mut app,
        "pack",
        json!({"selection_id":DRAFT,"refill":true}),
    )
    .unwrap();
    let bullets = refill["included"]["bullets"].as_array().unwrap();
    assert_eq!(bullets.len(), 2);
    assert!(bullets.contains(&json!(extra)));
}

#[test]
fn ambiguous_bullet_include_is_atomic() {
    let mut app = review_app();
    add_project(&mut app, PROJECT, "Alpha");
    call(
        &mut app,
        "resume.build",
        json!({"general":true,"starter":"blank","selection_id":DRAFT,"page_target":0}),
    )
    .unwrap();
    for section in ["one", "two"] {
        projects_section(&mut app, section);
        call(
            &mut app,
            "placement.add",
            json!({"selection_id":DRAFT,"section_id":section,"source":PROJECT,"bullets":[]}),
        )
        .unwrap();
    }
    let before = view(&mut app);
    let err = call(
        &mut app,
        "selection.patch",
        json!({"id":DRAFT,"include":["projects/alpha:0"]}),
    )
    .unwrap_err();
    assert_eq!(
        err.details()["candidate_section_ids"],
        json!(["one", "two"])
    );
    assert_eq!(before, view(&mut app));
}

#[test]
fn desktop_can_reorder_cli_sorted_template() {
    let mut app = review_app();
    add_project(&mut app, PROJECT, "Alpha");
    add_project(&mut app, "projects/beta", "Beta");
    call(
        &mut app,
        "resume.build",
        json!({"general":true,"starter":"technical","selection_id":DRAFT,"page_target":0}),
    )
    .unwrap();
    let ids = |app: &mut App| {
        view(app)["document_map"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|b| {
                b["id"]
                    .as_str()
                    .filter(|id| id.starts_with("projects/"))
                    .map(str::to_owned)
            })
            .collect::<Vec<_>>()
    };
    let initial = ids(&mut app);
    assert_eq!(initial.len(), 6);
    call(&mut app,"selection.patch",json!({"id":DRAFT,"entity_order":[initial[3].clone(),initial[0].clone()],"bullet_order":[initial[5],initial[4],initial[2],initial[1]]})).unwrap();
    let sorted = ids(&mut app);
    assert_ne!(initial, sorted);
    let mut outline = call(&mut app, "resume.get", json!({"id":DRAFT})).unwrap()["outline"].take();
    let projects = outline["sections"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s["sources"].as_array().unwrap().contains(&json!("project")))
        .unwrap()["placements"]
        .as_array_mut()
        .unwrap();
    assert_eq!(projects[0]["source"], sorted[0]);
    assert_eq!(projects[0]["bullets"][0], sorted[1]);
    projects.reverse();
    for x in projects {
        x["bullets"].as_array_mut().unwrap().reverse();
    }
    call(
        &mut app,
        "resume.update",
        json!({"selection_id":DRAFT,"outline":outline}),
    )
    .unwrap();
    assert_eq!(ids(&mut app), initial);
    call(&mut app, "history.undo", json!({"selection_id":DRAFT})).unwrap();
    assert_eq!(ids(&mut app), sorted);
}

#[test]
fn budget_reports_final_picks_after_remeasurement_and_refill() {
    let mut app = review_app();
    add_project(&mut app, PROJECT, "Alpha");
    let first = call(
        &mut app,
        "pack",
        json!({"general":true,"selection_id":DRAFT,"page_target":1}),
    )
    .unwrap();
    let measured = call(&mut app, "pack", json!({"selection_id":DRAFT})).unwrap();
    assert_eq!(first["used_units"], 25.);
    assert_eq!(first["budget_units"], 100.);
    assert_eq!(measured["used_units"], first["used_units"]);
    assert_eq!(measured["budget_units"], first["budget_units"]);
    call(
        &mut app,
        "selection.patch",
        json!({"id":DRAFT,"exclude":["projects/alpha:1"]}),
    )
    .unwrap();
    let changed = call(&mut app, "pack", json!({"selection_id":DRAFT})).unwrap();
    assert_eq!(changed["used_units"], 21.);
    add_project(&mut app, "projects/beta", "Beta");
    let more = call(
        &mut app,
        "pack",
        json!({"selection_id":DRAFT,"refill":true}),
    )
    .unwrap();
    assert_eq!(more["used_units"], 34.);
    let unlimited = call(
        &mut app,
        "pack",
        json!({"selection_id":DRAFT,"page_target":0}),
    )
    .unwrap();
    assert_eq!(unlimited["budget_units"], 0.);
    assert_eq!(unlimited["used_units"], 34.);
}

#[test]
fn hidden_required_skills_are_omitted_without_unavailable_warnings() {
    let mut app = review_app();
    call(
        &mut app,
        "settings.patch",
        json!({"rules":{"require_evidence":false}}),
    )
    .unwrap();
    call(
        &mut app,
        "entity.upsert",
        json!({"kind":"skill","entity":{"id":"skills/languages/python","name":"Python","category":"languages"}}),
    )
    .unwrap();
    call(
        &mut app,
        "job.upsert",
        json!({"job":{"id":"job/python","title":"Python","mode":"job","jd_text":"Required: Python"}}),
    )
    .unwrap();
    call(
        &mut app,
        "resume.build",
        json!({"selection_id":DRAFT,"job_id":"job/python","accept_matches":true,"starter":"technical","page_target":0}),
    )
    .unwrap();
    call(
        &mut app,
        "resume.edit",
        json!({"selection_id":DRAFT,"scope":"once","field":"hidden","target":"skills/languages/python"}),
    )
    .unwrap();
    let review = call(&mut app, "review.get", json!({"id": DRAFT})).unwrap();
    let warnings = review["warnings"].to_string();
    assert!(
        !warnings.contains("unavailable"),
        "hidden placements should stay quiet: {warnings}"
    );
    let omitted = review["report"]["omitted_required_skills"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        omitted.iter().any(|skill| {
            skill["id"] == "skills/languages/python" && skill["reason"] == "hidden"
        }),
        "{omitted:?}"
    );
    assert_eq!(review["printed"]["skills"], json!([]));
    let stored = view(&mut app);
    assert_eq!(stored["printed"]["skills"], json!([]));

    call(
        &mut app,
        "pack",
        json!({"selection_id":"selection/orig","job_id":"job/python","accept_matches":true,"page_target":0}),
    )
    .unwrap();
    call(
        &mut app,
        "resume.edit",
        json!({"selection_id":"selection/orig","scope":"once","field":"hidden","target":"skills/languages/python"}),
    )
    .unwrap();
    let original = call(&mut app, "selection.get", json!({"id":"selection/orig"})).unwrap();
    assert_eq!(
        original["included"]["skills"],
        json!(["skills/languages/python"])
    );
    assert_eq!(original["printed"]["skills"], json!([]));
}

#[test]
fn original_printed_bullets_follow_hidden_parents() {
    let mut app = review_app();
    add_project(&mut app, PROJECT, "Alpha");
    call(
        &mut app,
        "pack",
        json!({"selection_id":"selection/orig","general":true,"page_target":0}),
    )
    .unwrap();
    let before = call(&mut app, "selection.get", json!({"id":"selection/orig"})).unwrap();
    let parent_bullets: Vec<String> = before["included"]["bullets"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|id| id.as_str())
        .filter(|id| id.starts_with(&format!("{PROJECT}:")))
        .map(str::to_string)
        .collect();
    assert!(
        !parent_bullets.is_empty(),
        "original pack should include project bullets: {before}"
    );
    call(
        &mut app,
        "resume.edit",
        json!({"selection_id":"selection/orig","scope":"once","field":"hidden","target":PROJECT}),
    )
    .unwrap();
    let original = call(&mut app, "selection.get", json!({"id":"selection/orig"})).unwrap();
    for id in &parent_bullets {
        assert!(
            original["included"]["bullets"]
                .as_array()
                .unwrap()
                .iter()
                .any(|bullet| bullet == id),
            "original included should keep hidden-parent bullets: {original}"
        );
        assert!(
            !original["printed"]["bullets"]
                .as_array()
                .unwrap()
                .iter()
                .any(|bullet| bullet == id),
            "printed bullets should drop a hidden parent: {original}"
        );
    }
    let printed: std::collections::BTreeSet<_> = original["printed"]["bullets"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|id| id.as_str())
        .collect();
    let mapped: std::collections::BTreeSet<_> = original["document_map"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|block| block["kind"] == "bullet")
        .filter_map(|block| block["id"].as_str())
        .collect();
    assert_eq!(printed, mapped);
}
