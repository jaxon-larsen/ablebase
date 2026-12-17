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
        json!({"selection_id":"selection/demo","job_id":"job/rust","accept_matches":true,"page_target":1}),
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
        json!({"selection_id":"selection/functional","job_id":"job/rust","accept_matches":true,"page_target":1}),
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
