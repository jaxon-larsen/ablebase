use ablebase_core::{builder, interchange::ImportMode};
use serde_json::{json, Value};
#[path = "support/library.rs"]
mod library;
use library::Library;
#[test]
fn tailored_review_is_read_only_and_empty_confirmation_survives() {
    let lib = Library::new();
    let skill = lib.entry("skill", json!({"name":"Kubernetes","aliases":["K8s"]}));
    lib.entry("skill", json!({"name":"Rust"}));
    let before = lib.archive();
    let text = "Requirements: K8s";
    let matched = lib.call("resume.match", json!({"posting":{"text":text}}), 0);
    assert_eq!(matched["matched"][0]["skill_id"], skill);
    let file = lib.path.with_extension("json");
    std::fs::write(&file, json!({"jd_text":text}).to_string()).unwrap();
    let score = lib.call(
        "resume.score",
        json!({"posting":{"path":file},"accept_matches":true}),
        0,
    );
    assert_eq!(score["confirmed_skills"], json!([skill]));
    assert_eq!(score["required_skills"], json!([skill]));
    for params in [
        json!({"posting":text}),
        json!({"posting":"  ","accept_matches":true}),
        json!({"confirmed_skills":[]}),
        json!({"accept_matches":true}),
        json!({"posting":text,"confirmed_skills":null}),
        json!({"posting":text,"confirmed_skills":["unknown"]}),
        json!({"posting":text,"accept_matches":true,"confirmed_skills":[]}),
    ] {
        for op in ["resume.score", "resume.build"] {
            assert_eq!(lib.call(op, params.clone(), 2)["code"], "invalid_params");
        }
    }
    assert_eq!(before, lib.archive());
    let general = lib.call(
        "resume.build",
        json!({"posting":text,"confirmed_skills":[]}),
        0,
    );
    assert_eq!(lib.document(&general)["confirmed_skills"], json!([]));
    assert_eq!(general["report"]["printed"]["source_ids"], json!([]));
    let tailored = lib.call(
        "resume.build",
        json!({"posting":text,"template_id":"technical","accept_matches":true}),
        0,
    );
    assert_eq!(tailored["report"]["printed"]["source_ids"], json!([skill]));
    let hidden=lib.call("resume.build",json!({"posting":text,"confirmed_skills":[skill],"sections":[{"title":"Skills","sources":["skill"],"hidden":true}]}),0);
    assert_eq!(hidden["report"]["omitted_required_skills"], json!([skill]));
    let review = lib.call("resume.review", json!({"resume_id":hidden["resume_id"]}), 0);
    assert_eq!(review["warnings"][0]["source_name"], "Kubernetes");
    assert_eq!(review["warnings"][0]["source_id"], skill);
    assert!(lib.archive().get("jobs").is_none());
    assert_eq!(lib.document(&tailored)["posting"], text);
}

#[test]
fn every_template_is_uncapped_and_variants_do_not_duplicate_evidence() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Engineer","organization":"Example","notes":"Private"}),
    );
    for i in 0..7 {
        lib.db
            .create_bullet(&role, &format!("Achievement {i}"), false, false)
            .unwrap();
    }
    for i in 0..19 {
        lib.entry("skill", json!({"name":format!("Skill {i}")}));
    }
    let before = lib.call("resume.score", json!({}), 0);
    let mut archive = lib.archive();
    let bullet = archive["bullets"][0]["id"].clone();
    archive["extensions"]["documents"]["variants"] =
        json!([["variant", bullet, "Alternate wording"]]);
    lib.replace(archive);
    assert_eq!(lib.call("resume.score", json!({}), 0), before);
    let check = |section: &Value| {
        for key in [
            "max_entries",
            "max_bullets",
            "per_entry",
            "skill_target",
            "max_skills_per_heading",
            "min_course_number",
        ] {
            assert!(section[key].is_null(), "{key} in {section}");
        }
    };
    let choices = lib.call("template.sections", json!({}), 0);
    for s in choices["sections"].as_array().unwrap() {
        check(s);
    }
    for (id, _, keys, _) in builder::STARTERS {
        let result = lib.call("resume.build", json!({"template_id":id,"page_target":0}), 0);
        let doc = lib.document(&result);
        for s in doc["sections"].as_array().unwrap() {
            check(s);
        }
        let ids = result["report"]["printed"]["source_ids"]
            .as_array()
            .unwrap();
        let expected = if keys.contains("experience") { 8 } else { 0 }
            + if keys.contains("skill") { 19 } else { 0 };
        assert_eq!(ids.len(), expected, "{id}");
        assert!(!doc.to_string().contains("Alternate wording"));
        assert!(!doc.to_string().contains("Private"));
    }
}

#[test]
fn limits_route_each_source_once_and_survive_reopen() {
    let lib = Library::new();
    for i in 0..3 {
        let role = lib.entry(
            "experience",
            json!({"title":format!("Role {i}"),"organization":"Example","tags":["work"]}),
        );
        for _ in 0..4 {
            lib.db
                .create_bullet(&role, "Accomplishment", false, false)
                .unwrap();
        }
        lib.entry(
            "skill",
            json!({"name":format!("Language {i}"),"category":"Languages"}),
        );
    }
    for code in ["CS 100", "CS 400", "Studio"] {
        lib.entry("class", json!({"name":code,"code":code}));
    }
    let sections = json!([
        {"title":"Practice","sources":["experience"],"tags":["work"],"max_entries":1,"per_entry":2},
        {"title":"Remaining","sources":["experience"],"max_bullets":1},
        {"title":"Tools","sources":["skill"],"max_skills_per_heading":1,"skill_target":2},
        {"title":"Courses","sources":["class"],"min_course_number":300}
    ]);
    let result = lib.call(
        "resume.build",
        json!({"sections":sections,"page_target":0}),
        0,
    );
    let doc = lib.document(&result);
    let sections = &doc["sections"];
    assert_eq!(sections[0]["placements"].as_array().unwrap().len(), 1);
    assert_eq!(
        sections[0]["placements"][0]["children"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(sections[1]["placements"].as_array().unwrap().len(), 2);
    assert_eq!(
        sections[1]["placements"][0]["children"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(sections[1]["placements"][1]["children"], json!([]));
    assert_eq!(
        sections[2]["placements"][0]["children"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(sections[2]["skill_target"], 2);
    assert_eq!(sections[3]["placements"].as_array().unwrap().len(), 2);
    assert_eq!(result["report"]["warnings"].as_array().unwrap().len(), 2);
    let zero = lib.call(
        "resume.build",
        json!({"sections":[{"title":"Zero","sources":["skill"],"max_entries":0}]}),
        0,
    );
    assert_eq!(zero["report"]["printed"]["source_ids"], json!([]));
}

#[test]
fn measured_fit_and_strict_validation_are_atomic() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Developer","organization":"Example"}),
    );
    for _ in 0..35 {
        lib.db
            .create_bullet(&role, &"Delivered a platform. ".repeat(12), false, false)
            .unwrap();
    }
    let result = lib.call(
        "resume.build",
        json!({"page_target":1.0,"strict_fit":true}),
        0,
    );
    assert_eq!(result["report"]["page_count"], 1);
    assert!(!result["report"]["trimmed"].as_array().unwrap().is_empty());
    let preview = lib.call(
        "resume.preview",
        json!({"resume_id":result["resume_id"]}),
        0,
    );
    assert_eq!(preview["page_count"], 1);
    assert_eq!(preview["printed"], result["report"]["printed"]);
    let before = lib.archive();
    for params in [
        json!({"page_target":1.5}),
        json!({"page_target":-1}),
        json!({"strict_fit":true,"page_target":0}),
        json!({"format":"docx","strict_fit":true}),
        json!({"sections":[{"title":"Skills","sources":["skill"],"skill_target":3,"max_entries":2}]}),
    ] {
        lib.call("resume.build", params, 2);
    }
    assert_eq!(lib.archive(), before);
}

#[test]
fn template_default_override_and_deletion_leave_drafts_intact() {
    let lib = Library::new();
    lib.entry("skill", json!({"name":"Kubernetes"}));
    let original=lib.call("resume.build",json!({"posting":"Requirements: Kubernetes","accept_matches":true,"page_target":2.0,"sections":[{"title":"Tools","sources":["skill"],"max_entries":1}]}),0);
    let before = lib.document(&original);
    let saved = lib.call(
        "template.save",
        json!({"resume_id":original["resume_id"],"name":"Personal"}),
        0,
    );
    let id = &saved["template_id"];
    let template = lib.call("template.get", json!({"template_id":id}), 0);
    assert!(!template.to_string().contains("Kubernetes"));
    assert_eq!(template["sections"][0]["max_entries"], 1);
    lib.call("library.settings", json!({"default_template_id":id}), 0);
    let inherited = lib.call("resume.build", json!({}), 0);
    assert_eq!(lib.document(&inherited)["sections"][0]["title"], "Tools");
    let explicit = lib.call("resume.build", json!({"template_id":"blank"}), 0);
    assert_eq!(lib.document(&explicit)["sections"], json!([]));
    lib.call(
        "template.delete",
        json!({"template_id":id,"expected_revision":1}),
        0,
    );
    assert_eq!(lib.db.default_template_id().unwrap(), "professional");
    assert_eq!(lib.document(&original), before);
    lib.call("resume.build", json!({"template_id":id}), 3);
}

#[test]
fn strict_overflow_keeps_the_library_unchanged() {
    let lib = Library::new();
    lib.entry(
        "profile",
        json!({"full_name":"Example","headline":"Line\n".repeat(120)}),
    );
    let before = lib.archive();
    let error = lib.call(
        "resume.build",
        json!({"page_target":1,"strict_fit":true}),
        1,
    );
    assert_eq!(error["code"], "page_overflow");
    assert_eq!(lib.archive(), before);
}

#[test]
fn fractional_template_restore_rolls_back() {
    let lib = Library::new();
    let draft = lib.call("resume.create", json!({"label":"Template source"}), 0);
    lib.call(
        "template.save",
        json!({"resume_id":draft["resume_id"],"name":"Original"}),
        0,
    );
    let before = lib.archive();
    let mut incoming = before.clone();
    let definition = &mut incoming["extensions"]["documents"]["templates"][0][3];
    let mut parsed: Value = serde_json::from_str(definition.as_str().unwrap()).unwrap();
    parsed["page_target"] = json!(1.5);
    *definition = json!(parsed.to_string());
    assert!(lib
        .db
        .import_library_bundle(
            &serde_json::from_value(incoming).unwrap(),
            ImportMode::Replace
        )
        .is_err());
    assert_eq!(lib.archive(), before);
}

#[test]
fn skill_reservations_survive_pdf_fit_without_expanding_confirmation() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Engineer","organization":"Example"}),
    );
    for i in 0..34 {
        lib.db
            .create_bullet(
                &role,
                &format!("Kubernetes {i} {}", "automation ".repeat(17)),
                false,
                false,
            )
            .unwrap();
    }
    let skill = lib.entry("skill", json!({"name":"Kubernetes"}));
    lib.entry("skill", json!({"name":"Rust"}));
    let params = json!({"posting":"Requirements: Kubernetes","confirmed_skills":[skill],"page_target":1,
        "sections":[{"title":"Work","sources":["experience"]},{"title":"Tools","sources":["skill"],"skill_target":2}]});
    let result = lib.call("resume.build", params.clone(), 0);
    let report = &result["report"];
    assert_eq!(report["page_count"], 1);
    assert_eq!(report["omitted_required_skills"], json!([]));
    assert!(!report["trimmed"].as_array().unwrap().is_empty());
    assert!(report["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w.as_str().unwrap().contains("1 of 2")));
    let doc = lib.document(&result);
    let skills = &doc["sections"][1]["placements"][0]["children"];
    assert_eq!(skills.as_array().unwrap().len(), 1);
    assert_eq!(skills[0]["source_id"], skill);
    let mut word = params;
    word["format"] = json!("docx");
    let copy = lib.call("resume.build", word, 0);
    assert!(copy["report"].get("page_count").is_none());
    assert_eq!(
        lib.document(&copy)["sections"][0]["placements"][0]["children"]
            .as_array()
            .unwrap()
            .len(),
        34
    );
}

#[test]
fn default_fit_keeps_skills_and_bullets_on_crowded_pages() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Developer","organization":"Example"}),
    );
    for i in 0..44 {
        lib.db
            .create_bullet(
                &role,
                &format!("Kubernetes automation {i} {}", "deployment ".repeat(16)),
                false,
                false,
            )
            .unwrap();
    }
    let skill = lib.entry("skill", json!({"name":"Kubernetes"}));
    lib.entry("skill", json!({"name":"Python"}));
    for template in ["professional", "technical"] {
        for tailored in [true, false] {
            let mut params = json!({"template_id":template,"page_target":1});
            if tailored {
                params["posting"] = json!("Requirements: Kubernetes");
                params["accept_matches"] = json!(true);
            }
            let build = lib.call("resume.build", params, 0);
            let report = &build["report"];
            let printed = report["printed"]["source_ids"].as_array().unwrap();
            assert!(
                printed.contains(&json!(skill)),
                "{template}, tailored={tailored}"
            );
            assert!(printed.iter().any(|id| id.as_str().unwrap().contains(':')));
            assert_eq!(report["page_count"], 1);
            assert_eq!(report["omitted_required_skills"], json!([]));
            assert!(!report["trimmed"].as_array().unwrap().is_empty());
        }
    }
}

#[test]
fn skill_review_and_opt_in_link_filter_agree() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Analyst","organization":"Example"}),
    );
    let a = lib.entry("skill", json!({"name":"Rust","aliases":["Ferris"]}));
    let b = lib.entry("skill", json!({"name":"FERRIS"}));
    let plus = lib.entry("skill", json!({"name":"C++"}));
    lib.entry("skill", json!({"name":"C"}));
    lib.call("entry.link", json!({"from_id":a,"to_id":role}), 0);
    lib.call("entry.link", json!({"from_id":role,"to_id":plus}), 0);
    let review = lib.call("resume.match", json!({"posting":"Rust, Ferris, C++"}), 0);
    let skills = &review["skills"];
    assert_eq!(skills[&a]["linked"], true);
    assert_eq!(skills[&b]["linked"], false);
    assert_eq!(skills[&plus]["linked"], true);
    assert_eq!(skills[&a]["possible_duplicates"], json!([b]));
    assert_eq!(skills[&plus]["possible_duplicates"], json!([]));
    let all = lib.call(
        "resume.build",
        json!({"posting":"Rust, Ferris, C++","confirmed_skills":[a,b,plus],"page_target":0}),
        0,
    );
    assert!(all["report"]["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|warning| warning
            .as_str()
            .unwrap()
            .contains("possible duplicate skills")));
    let build = lib.call(
        "resume.build",
        json!({"posting":"Rust, Ferris, C++","confirmed_skills":[a,b,plus],"page_target":0,
    "sections":[{"title":"Skills","sources":["skill"],"linked_only":true}]}),
        0,
    );
    let printed = build["report"]["printed"]["source_ids"].as_array().unwrap();
    assert!(printed.contains(&json!(a)));
    assert!(!printed.contains(&json!(b)));
    let id = &build["resume_id"];
    let picker = lib.call("resume.evidence", json!({"resume_id":id}), 0);
    assert!(picker["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["source_id"] == b && c["reason"] == "unlinked_skill"));
    let sid = &lib.document(&build)["sections"][0]["id"];
    lib.call("resume.edit",json!({"resume_id":id,"expected_revision":1,"edits":[{"op":"update_section","section_id":sid,"linked_only":false}]}),0);
    let refill = lib.call(
        "resume.refill",
        json!({"resume_id":id,"expected_revision":2}),
        0,
    );
    assert!(refill["printed"]["source_ids"]
        .as_array()
        .unwrap()
        .contains(&json!(b)));
}

const UNCONFIRMED: &str = "No skills were confirmed. Review matches or add skills to include them.";
const INELIGIBLE: &str =
    "No skills met the section rules. Check exclusions, tags, links and limits, or add skills by hand.";
const TRIMMED: &str =
    "Page fitting removed every selected skill. Raise the page target or set a skill target to keep some.";

fn notes(result: &Value) -> Vec<&str> {
    result["report"]["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap())
        .collect()
}

#[test]
fn builds_explain_why_skills_are_missing() {
    let lib = Library::new();
    lib.entry(
        "experience",
        json!({"title":"Analyst","organization":"Example"}),
    );
    // An empty Library has nothing to explain.
    assert!(notes(&lib.call("resume.build", json!({}), 0)).is_empty());
    let skill = lib.entry("skill", json!({"name":"Rust"}));
    assert!(notes(&lib.call("resume.build", json!({}), 0)).is_empty());

    let posting = "Requirements: watercolor painting";
    for mut params in [
        json!({"accept_matches":true}),
        json!({"confirmed_skills":[]}),
    ] {
        params["posting"] = json!(posting);
        let build = lib.call("resume.build", params.clone(), 0);
        assert_eq!(notes(&build), [UNCONFIRMED]);
        // One explanation replaces the shortfall for the same empty section.
        params["sections"] = json!([{"title":"Tools","sources":["skill"],"skill_target":2}]);
        assert_eq!(
            notes(&lib.call("resume.build", params.clone(), 0)),
            [UNCONFIRMED]
        );
        for (key, value) in [
            ("hidden", json!(true)),
            ("manual_only", json!(true)),
            ("max_entries", json!(0)),
            ("max_skills_per_heading", json!(0)),
        ] {
            let mut section = json!({"title":"Tools","sources":["skill"]});
            section[key] = value;
            params["sections"] = json!([section]);
            assert!(
                notes(&lib.call("resume.build", params.clone(), 0)).is_empty(),
                "{key}"
            );
        }
    }
    let confirmed = lib.call(
        "resume.build",
        json!({"posting":posting,"confirmed_skills":[skill]}),
        0,
    );
    assert!(notes(&confirmed).is_empty());

    let linked = json!([{"title":"Tools","sources":["skill"],"linked_only":true}]);
    for params in [
        json!({"sections":linked}),
        json!({"sections":linked,"posting":posting,"confirmed_skills":[skill]}),
    ] {
        assert_eq!(notes(&lib.call("resume.build", params, 0)), [INELIGIBLE]);
    }

    // Refill keeps the saved empty confirmation.
    let empty = lib.call(
        "resume.build",
        json!({"posting":posting,"confirmed_skills":[]}),
        0,
    );
    let refill = lib.call(
        "resume.refill",
        json!({"resume_id":empty["resume_id"],"expected_revision":1}),
        0,
    );
    assert!(!refill["printed"]["source_ids"]
        .as_array()
        .unwrap()
        .contains(&json!(skill)));

    lib.entry(
        "profile",
        json!({"full_name":"Example","headline":"Line\n".repeat(120)}),
    );
    let trimmed = lib.call("resume.build", json!({"page_target":1}), 0);
    assert!(notes(&trimmed).contains(&TRIMMED));
}

#[test]
fn assembly_notes_follow_the_edited_selection() {
    let lib = Library::new();
    lib.entry(
        "experience",
        json!({"title":"Analyst","organization":"Example"}),
    );
    let a = lib.entry("skill", json!({"name":"Rust","aliases":["Ferris"]}));
    let b = lib.entry("skill", json!({"name":"FERRIS"}));
    let compound = lib.entry("skill", json!({"name":"Rust and Ferris tooling"}));
    let mut input = json!({"label":"Target","mode":"automatic","page_target":0,
        "posting":"Requirements: watercolor painting","confirmed_skills":[]});
    let initial = lib.call("resume.assemble", input.clone(), 0);
    assert_eq!(notes(&initial), [UNCONFIRMED]);

    input["basis_id"] = initial["basis_id"].clone();
    let add = |id: &str, name: &str| json!({"op":"add_evidence","section_id":"tools","source_id":id,"placement_id":name});
    let section = json!({"op":"add_section","id":"tools","title":"Tools","sources":["skill"]});
    input["edits"] = json!([section]);
    assert_eq!(
        notes(&lib.call("resume.assemble", input.clone(), 0)),
        [UNCONFIRMED]
    );
    input["edits"] = json!([section, add(&a, "one"), add(&compound, "two")]);
    assert!(notes(&lib.call("resume.assemble", input.clone(), 0)).is_empty());
    input["edits"] = json!([
        section,
        add(&a, "one"),
        add(&compound, "two"),
        add(&b, "three")
    ]);
    let pair = lib.call("resume.assemble", input.clone(), 0);
    let pair = notes(&pair);
    assert_eq!(pair.len(), 1, "{pair:?}");
    assert!(pair[0].starts_with("Check possible duplicate skills"));
    assert!(pair[0].contains("Rust") && pair[0].contains("FERRIS"));
    assert!(!pair[0].contains("tooling"));

    // Removing skills by hand is a choice, not an omission to explain.
    let mut general = json!({"label":"General","mode":"automatic","page_target":0});
    let full = lib.call("resume.assemble", general.clone(), 0);
    assert_eq!(notes(&full).len(), 1);
    let group = full["document"]["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["title"] == "Skills")
        .unwrap()["placements"][0]["id"]
        .clone();
    general["basis_id"] = full["basis_id"].clone();
    general["edits"] = json!([{"op":"remove_placement","placement_id":group}]);
    assert!(notes(&lib.call("resume.assemble", general, 0)).is_empty());
}

fn fields(doc: &Value, source: &str) -> Value {
    doc["sections"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["placements"].as_array().unwrap())
        .find(|p| p["source_id"] == source)
        .unwrap()["fields"]
        .clone()
}

#[test]
fn new_drafts_format_dates_and_statuses() {
    let lib = Library::new();
    let facts = json!({"title":"Analyst","organization":"Example","start_date":"2026-08","end_date":"present"});
    let role = lib.entry("experience", facts.clone());
    let before = lib.call("entry.get", json!({"entry_id":role}), 0)["data"].clone();
    let open = lib.entry(
        "experience",
        json!({"title":"Lead","organization":"Example","start_date":"2024","end_date":""}),
    );
    let project = lib.entry(
        "project",
        json!({"name":"Survey","date":"2025-03","status":"Complete"}),
    );
    let mut schools = Vec::new();
    for (graduation, status, expected, kept) in [
        ("2027", "In progress", "Expected 2027", Value::Null),
        ("2027-05", "in-progress", "Expected May 2027", Value::Null),
        (
            "Expected May 2027",
            "In progress",
            "Expected May 2027",
            Value::Null,
        ),
        ("2024-05", "Complete", "May 2024", Value::Null),
        ("2024-05", "On leave", "May 2024", json!("On leave")),
        (
            "Next spring",
            "In progress",
            "Next spring",
            json!("In progress"),
        ),
    ] {
        let id = lib.entry(
            "education",
            json!({"institution":"College","degree":"BA","graduation":graduation,"status":status}),
        );
        schools.push((id, json!(expected), kept));
    }
    let undated = lib.entry(
        "education",
        json!({"institution":"College","degree":"BA","status":"In progress"}),
    );
    let build = lib.call(
        "resume.build",
        json!({"template_id":"comprehensive","page_target":0}),
        0,
    );
    let doc = lib.document(&build);
    assert_eq!(fields(&doc, &role)["dates"], "Aug 2026 – Present");
    assert_eq!(fields(&doc, &open)["dates"], "2024");
    assert_eq!(fields(&doc, &project)["dates"], "Mar 2025");
    assert!(fields(&doc, &project)["status"].is_null());
    for (id, graduation, status) in &schools {
        assert_eq!(&fields(&doc, id)["graduation"], graduation);
        assert_eq!(&fields(&doc, id)["status"], status);
    }
    assert_eq!(fields(&doc, &undated)["status"], "In progress");
    let review = lib.call("resume.review", json!({"resume_id":build["resume_id"]}), 0);
    assert_eq!(review["differences"], json!([]));
    assert_eq!(
        lib.call("entry.get", json!({"entry_id":role}), 0)["data"],
        before
    );
}

#[test]
fn applying_formatted_wording_keeps_the_library_fact() {
    let lib = Library::new();
    let school = lib.entry(
        "education",
        json!({"institution":"College","degree":"BA","graduation":"2027-05","status":"in-progress"}),
    );
    let build = lib.call("resume.build", json!({}), 0);
    let placement = lib.document(&build)["sections"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["placements"].as_array().unwrap())
        .find(|p| p["source_id"] == school)
        .unwrap()["id"]
        .clone();
    let mut params = json!({"resume_id":build["resume_id"],"expected_revision":1,"placement_id":placement,
        "action":"update","fields":["degree","graduation"]});
    let preview = lib.call("resume.save_evidence", params.clone(), 0);
    assert_eq!(preview["patch"]["graduation"], "2027-05");
    params["pending"] =
        json!({"op":"update_placement","placement_id":placement,"fields":{"graduation":"2028"}});
    let edited = lib.call("resume.save_evidence", params, 0);
    assert_eq!(edited["patch"]["graduation"], "2028");
}

#[test]
fn shared_graduations_are_stored_as_dates() {
    let lib = Library::new();
    let school = lib.entry(
        "education",
        json!({"institution":"College","degree":"BA","graduation":"2027-05","status":"in-progress"}),
    );
    let build = lib.call("resume.build", json!({}), 0);
    let placement = lib.document(&build)["sections"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["placements"].as_array().unwrap())
        .find(|p| p["source_id"] == school)
        .unwrap()["id"]
        .clone();
    let save = |action: &str, pending: Option<&str>| {
        let mut params = json!({"resume_id":build["resume_id"],"expected_revision":1,
            "placement_id":placement,"action":action,"kind":"education",
            "fields":["title","degree","graduation"]});
        if let Some(text) = pending {
            params["pending"] = json!({"op":"update_placement","placement_id":placement,
                "fields":{"graduation":text}});
        }
        lib.call("resume.save_evidence", params, 0)["patch"].clone()
    };
    // A new entry also needs the status that "Expected" stood for.
    let created = save("create", None);
    assert_eq!(created["graduation"], "2027-05");
    assert_eq!(created["status"], "In progress");
    for (text, stored) in [
        ("Expected June 2027", "2027-06"),
        ("expected Sept. 2027", "2027-09"),
        ("Expected 2028", "2028"),
        ("Dec 2027", "2027-12"),
        ("Next spring", "Next spring"),
        ("Expected next spring", "Expected next spring"),
    ] {
        let patch = save("update", Some(text));
        assert_eq!(patch["graduation"], stored, "{text}");
        assert!(patch["status"].is_null(), "{text}");
    }
    lib.call(
        "entry.update",
        json!({"entry_id":school,"graduation":"2028-05"}),
        0,
    );
    assert_eq!(save("update", None)["graduation"], "2027-05");
}

#[test]
fn added_project_status_compares_with_the_library_status() {
    let lib = Library::new();
    let project = lib.entry(
        "project",
        json!({"name":"Survey","date":"2025-03","status":"Complete"}),
    );
    let build = lib.call(
        "resume.build",
        json!({"template_id":"comprehensive","page_target":0}),
        0,
    );
    let id = &build["resume_id"];
    let placement = lib.document(&build)["sections"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["placements"].as_array().unwrap())
        .find(|p| p["source_id"] == project)
        .unwrap()["id"]
        .clone();
    let set = |revision: u64, status: &str| {
        lib.call(
            "resume.edit",
            json!({"resume_id":id,"expected_revision":revision,"edits":[
                {"op":"update_placement","placement_id":placement,"fields":{"status":status}}]}),
            0,
        );
        lib.call("resume.review", json!({"resume_id":id}), 0)["differences"].clone()
    };
    assert_eq!(set(1, "Complete"), json!([]));
    let changed = set(2, "Paused");
    assert_eq!(changed.as_array().unwrap().len(), 1);
    assert_eq!(changed[0]["library"], "Complete");
    lib.call(
        "resume.edit",
        json!({"resume_id":id,"expected_revision":3,"edits":[
            {"op":"use_library","placement_id":placement,"field":"status",
             "expected_issue_id":changed[0]["id"]}]}),
        0,
    );
    assert_eq!(
        fields(&lib.document(&build), &project)["status"],
        "Complete"
    );
}

#[test]
fn older_drafts_keep_their_raw_dates_and_comparison() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Analyst","organization":"Example","start_date":"2026-08","end_date":"present"}),
    );
    let build = lib.call(
        "resume.build",
        json!({"sections":[{"id":"work","title":"Work","sources":["experience"]}]}),
        0,
    );
    let id = build["resume_id"].as_str().unwrap();
    let mut old = lib.db.resume(id).unwrap().document;
    old.presentation = 0;
    old.sections[0].placements[0]
        .fields
        .insert("dates".into(), "2026-08 - present".into());
    lib.db.save_resume(id, 1, &old).unwrap();
    let review = lib.call("resume.review", json!({"resume_id":id}), 0);
    assert_eq!(review["differences"], json!([]));
    assert_eq!(
        fields(&lib.document(&build), &role)["dates"],
        "2026-08 - present"
    );
    let later = lib.entry(
        "experience",
        json!({"title":"Lead","organization":"Example","start_date":"2027-01","end_date":"present"}),
    );
    // Additions match the wording already on that draft.
    lib.call(
        "resume.refill",
        json!({"resume_id":id,"expected_revision":2,"apply":true}),
        0,
    );
    assert_eq!(
        fields(&lib.document(&build), &later)["dates"],
        "2027-01 - present"
    );
}

#[test]
fn default_review_and_export_never_contact_links() {
    let lib = Library::new();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/missing", listener.local_addr().unwrap());
    lib.entry(
        "profile",
        json!({"full_name":"Example","links":{"Site":url}}),
    );
    let id = lib.call("resume.build", json!({}), 0)["resume_id"].clone();
    lib.call("resume.review", json!({"resume_id":id}), 0);
    lib.call(
        "resume.export",
        json!({"resume_id":id,"format":"pdf","path":lib.path.with_extension("pdf")}),
        0,
    );
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[test]
fn template_sample_uses_shared_layout_without_reading_private_content() {
    let lib = Library::new();
    lib.entry(
        "experience",
        json!({"title":"PRIVATE FACT","organization":"Example"}),
    );
    let draft=lib.call("resume.create",json!({"label":"PRIVATE LABEL","sections":[{"title":"Community","sources":["experience"]}]}),0);
    let template = lib.call(
        "template.save",
        json!({"resume_id":draft["resume_id"],"name":"Saved"}),
        0,
    );
    let before = lib.archive();
    for id in [
        json!("professional"),
        json!("technical"),
        template["template_id"].clone(),
    ] {
        let sample = lib.call("template.preview", json!({"template_id":id}), 0);
        assert!(sample["svg"].as_str().unwrap().contains("<svg"));
        assert!(!sample.to_string().contains("PRIVATE"));
        if id == template["template_id"] {
            assert!(sample["document_map"]
                .to_string()
                .to_uppercase()
                .contains("COMMUNITY"));
        }
    }
    assert_eq!(lib.archive(), before);
}

#[test]
fn default_one_page_quality_balances_skills_and_experience() {
    let lib = Library::new();
    let roles = [
        lib.entry(
            "experience",
            json!({"title":"Senior Engineer","organization":"Northwind","start_date":"2023-01"}),
        ),
        lib.entry(
            "experience",
            json!({"title":"Platform Developer","organization":"Contoso","start_date":"2020-01"}),
        ),
    ];
    let skill_names = [
        "Kubernetes",
        "PostgreSQL",
        "Rust",
        "TypeScript",
        "Terraform",
        "Docker",
        "GraphQL",
        "Redis",
    ];
    let skills: Vec<_> = skill_names
        .iter()
        .map(|name| lib.entry("skill", json!({"name": name})))
        .collect();
    for (ri, role) in roles.iter().enumerate() {
        for bi in 0..8 {
            let bullet = lib
                .db
                .create_bullet(
                    role,
                    &format!(
                        "Delivered {} service improvement {} with measurable reliability gains across production clusters.",
                        skill_names[(ri * 3 + bi) % 6],
                        bi + 1
                    ),
                    false,
                    false,
                )
                .unwrap();
            if bi < 3 {
                lib.call(
                    "entry.link",
                    json!({"from_id": role, "to_id": skills[(ri * 3 + bi) % 6]}),
                    0,
                );
            }
            let _ = bullet;
        }
    }
    let posting = "Requirements: Kubernetes, PostgreSQL, and Rust experience.";
    let required = [&skills[0], &skills[1], &skills[2]];
    let is_bullet = |id: &Value| id.as_str().is_some_and(|s| s.contains(':'));
    let is_skill = |id: &Value| id.as_str().is_some_and(|s| s.starts_with("skills/"));

    for template in ["professional", "technical"] {
        for tailored in [false, true] {
            let mut params = json!({"template_id": template, "page_target": 1});
            if tailored {
                params["posting"] = json!(posting);
                params["accept_matches"] = json!(true);
            }
            let build = lib.call("resume.build", params, 0);
            let report = &build["report"];
            let printed = report["printed"]["source_ids"].as_array().unwrap();
            let skill_count = printed.iter().filter(|id| is_skill(id)).count();
            let bullet_count = printed.iter().filter(|id| is_bullet(id)).count();
            assert_eq!(report["page_count"], 1, "{template} tailored={tailored}");
            assert!(
                skill_count >= 2,
                "expected multiple skills on {template} tailored={tailored}, got {skill_count}"
            );
            assert!(
                bullet_count >= 2,
                "expected multiple bullets on {template} tailored={tailored}, got {bullet_count}"
            );
            if tailored {
                assert_eq!(report["omitted_required_skills"], json!([]));
                for req in required {
                    assert!(
                        printed.contains(&json!(req)),
                        "missing required {req} on {template}"
                    );
                }
            }
        }
    }

    // Explicit section limits still constrain automatic selection.
    let limited = lib.call(
        "resume.build",
        json!({
            "page_target": 1,
            "sections": [
                {"title": "Experience", "sources": ["experience"], "max_entries": 1},
                {"title": "Skills", "sources": ["skill"], "skill_target": 4, "max_entries": 4}
            ]
        }),
        0,
    );
    let limited_ids = limited["report"]["printed"]["source_ids"]
        .as_array()
        .unwrap();
    let role_count = limited_ids
        .iter()
        .filter(|id| {
            id.as_str()
                .is_some_and(|s| s.starts_with("experience/") && !s.contains(':'))
        })
        .count();
    let limited_skills = limited_ids.iter().filter(|id| is_skill(id)).count();
    assert_eq!(role_count, 1);
    assert!((2..=4).contains(&limited_skills));

    // Explicit empty confirmation prints no skills even with unlimited space.
    let empty = lib.call(
        "resume.build",
        json!({"posting": posting, "confirmed_skills": [], "page_target": 0}),
        0,
    );
    let empty_ids = empty["report"]["printed"]["source_ids"].as_array().unwrap();
    assert_eq!(empty_ids.iter().filter(|id| is_skill(id)).count(), 0);
    assert!(empty_ids.iter().filter(|id| is_bullet(id)).count() >= 2);
}

#[test]
fn assembly_preview_is_read_only_and_commit_checks_evidence_and_choices() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Engineer","organization":"Example"}),
    );
    let before = lib.archive();
    let mut input =
        json!({"mode":"automatic","label":"Proposal","template_id":"blank","page_target":1});
    let review = lib.call("resume.assemble", input.clone(), 0);
    assert_eq!(before, lib.archive());
    assert_eq!(review["document"]["sections"].as_array().unwrap().len(), 1);
    assert_eq!(
        review["document"]["sections"][0]["placements"][0]["source_id"],
        role
    );
    assert_eq!(review["page_count"], 1);
    input["preview_id"] = review["preview_id"].clone();
    input["confirm"] = json!(true);
    let mut altered = input.clone();
    altered["label"] = json!("Replaced");
    assert_eq!(lib.call("resume.assemble", altered, 1)["code"], "conflict");
    assert_eq!(before, lib.archive());
    let saved = lib.call("resume.assemble", input.clone(), 0);
    assert_eq!(saved["revision"], 1);
    assert_eq!(lib.document(&saved), review["document"]);
    lib.entry("skill", json!({"name":"Rust"}));
    assert_eq!(lib.call("resume.assemble", input, 1)["code"], "conflict");
    assert_eq!(
        lib.call("resume.list", json!({}), 0)["resumes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn assembly_manual_selection_replays_individual_occurrences_without_refitting() {
    let lib = Library::new();
    let role = lib.entry(
        "experience",
        json!({"title":"Manager","organization":"Example"}),
    );
    let mut input = json!({"label":"Hand picked","mode":"manual","page_target":1});
    let empty = lib.call("resume.assemble", input.clone(), 0);
    assert_eq!(empty["document"]["sections"], json!([]));
    let section = &empty["suggestions"][0];
    assert_eq!(section["title"], "Experience");
    input["basis_id"] = empty["basis_id"].clone();
    input["edits"] = json!([
        {"op":"add_section","id":"work","title":"Employment","sources":["experience"]},
        {"op":"add_evidence","section_id":"work","source_id":role,"placement_id":"first"},
        {"op":"add_evidence","section_id":"work","source_id":role,"placement_id":"second"},
        {"op":"remove_placement","placement_id":"first"},
        {"op":"set_page_target","page_target":0}
    ]);
    let review = lib.call("resume.assemble", input.clone(), 0);
    let items = &review["document"]["sections"][0]["placements"];
    assert_eq!(items.as_array().unwrap().len(), 1);
    assert_eq!(items[0]["id"], "second");
    assert_eq!(items[0]["manual"], true);
    input["confirm"] = json!(true);
    input["preview_id"] = review["preview_id"].clone();
    let saved = lib.call("resume.assemble", input, 0);
    assert_eq!(lib.document(&saved), review["document"]);
}

#[test]
fn assembly_exact_confirmation_order_limits_and_strict_fit() {
    let lib = Library::new();
    let skill = lib.entry("skill", json!({"name":"Python"}));
    lib.entry(
        "education",
        json!({"institution":"University","degree":"BA"}),
    );
    lib.entry(
        "experience",
        json!({"title":"Engineer","organization":"Example"}),
    );
    let mut input = json!({"label":"Target","mode":"automatic","posting":"Python","page_target":0});
    lib.call("resume.assemble", input.clone(), 2);
    input["confirmed_skills"] = json!([]);
    let empty = lib.call("resume.assemble", input.clone(), 0);
    assert_eq!(empty["document"]["confirmed_skills"], json!([]));
    let sections = empty["document"]["sections"].as_array().unwrap();
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[0]["title"], "Experience");
    assert_eq!(sections[1]["title"], "Education");
    input["confirmed_skills"] = json!([skill]);
    let review = lib.call("resume.assemble", input.clone(), 0);
    let skills = review["document"]["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["title"] == "Skills")
        .unwrap();
    assert_eq!(skills["placements"][0]["children"][0]["source_id"], skill);
    input["sections"] =
        json!([{"id":"cap","title":"Technical","sources":["skill"],"max_entries":0}]);
    let limited = lib.call("resume.assemble", input.clone(), 0);
    assert_eq!(limited["document"]["sections"][0]["placements"], json!([]));
    input["strict_fit"] = json!(true);
    lib.call("resume.assemble", input, 2);
    lib.entry(
        "profile",
        json!({"full_name":"Example","headline":"Line\n".repeat(120)}),
    );
    let mut strict = json!({"mode":"manual","label":"Long","page_target":1,"strict_fit":true});
    let preview = lib.call("resume.assemble", strict.clone(), 0);
    assert!(preview["page_count"].as_u64().unwrap() > 1);
    strict["preview_id"] = preview["preview_id"].clone();
    strict["confirm"] = json!(true);
    assert_eq!(
        lib.call("resume.assemble", strict, 1)["code"],
        "page_overflow"
    );
    assert_eq!(lib.call("resume.list", json!({}), 0)["resumes"], json!([]));
}
