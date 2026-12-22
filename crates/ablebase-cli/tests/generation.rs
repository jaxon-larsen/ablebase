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
    for i in 0..26 {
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
        26
    );
}
