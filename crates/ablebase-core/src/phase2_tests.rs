//! Phase 2 library-contract tests: strict settings API, patch semantics, validation,
//! duplicate detection, skill ids, job.load, and interchange errors.

use serde_json::{json, Value};

use crate::api::{App, Request, SCHEMA_VERSION};
use crate::db::Db;
use crate::error::Error;
use crate::models::*;

fn app() -> App {
    App {
        db: Db::open_in_memory().unwrap(),
    }
}

fn call(app: &mut App, command: &str, params: Value) -> crate::Result<Value> {
    app.handle(Request {
        schema_version: SCHEMA_VERSION,
        id: None,
        command: command.into(),
        params,
    })
}

fn is_invalid_params(res: &crate::Result<Value>) -> bool {
    matches!(res, Err(Error::InvalidParams(_)))
}

fn upsert(app: &mut App, kind: &str, entity: Value) -> crate::Result<Value> {
    call(
        app,
        "entity.upsert",
        json!({ "kind": kind, "entity": entity }),
    )
}

fn skill(id: &str, name: &str) -> Skill {
    Skill {
        id: id.into(),
        name: name.into(),
        category: None,
        skill_kind: "skill".into(),
        years: None,
        started: None,
        notes: None,
        keywords: vec![],
        tags: vec![],
        aliases: vec![],
        case_sensitive: false,
        needs_context: vec![],
        exclude: false,
        exclude_from_portfolio: None,
        sort_hint: 0,
        created_at: String::new(),
        updated_at: String::new(),
    }
}

// ---------------------------------------------------------------------------
// settings.set
// ---------------------------------------------------------------------------

#[test]
fn settings_set_requires_wrapper_and_full_object() {
    let mut app = app();
    // Bare body without the `settings` wrapper must not be accepted.
    let res = call(&mut app, "settings.set", json!({ "rules": {} }));
    assert!(is_invalid_params(&res), "{res:?}");
    assert!(res.unwrap_err().to_string().contains("params.settings"));

    // Wrapper present but partial.
    let res = call(
        &mut app,
        "settings.set",
        json!({ "settings": { "rules": {} } }),
    );
    assert!(is_invalid_params(&res), "{res:?}");
    let res = call(&mut app, "settings.set", json!({ "settings": {} }));
    assert!(is_invalid_params(&res), "{res:?}");

    // A section that omits non-optional fields is partial too.
    let mut full = serde_json::to_value(LibrarySettings::default()).unwrap();
    full["rules"]
        .as_object_mut()
        .unwrap()
        .remove("enforce_rules");
    let res = call(&mut app, "settings.set", json!({ "settings": full }));
    assert!(is_invalid_params(&res), "{res:?}");

    // Nothing was written by the rejected calls.
    assert!(!app.db.has_settings().unwrap());

    // The full object round-trips.
    let mut full = serde_json::to_value(LibrarySettings::default()).unwrap();
    full["render"]["accent_color"] = json!("#112233");
    let saved = call(&mut app, "settings.set", json!({ "settings": full })).unwrap();
    assert_eq!(saved["render"]["accent_color"], "#112233");

    // render.template may be omitted (defaults to "default"); other values still reject.
    full["render"].as_object_mut().unwrap().remove("template");
    let saved = call(&mut app, "settings.set", json!({ "settings": full })).unwrap();
    assert_eq!(saved["render"]["template"], "default");
    full["render"]["template"] = json!("fancy");
    let res = call(&mut app, "settings.set", json!({ "settings": full }));
    assert!(is_invalid_params(&res), "{res:?}");
}

#[test]
fn settings_set_rejects_unknown_fields_but_db_load_stays_tolerant() {
    let mut app = app();
    for (path, value) in [
        ("bogus", json!(1)),
        ("rules.bogus", json!(1)),
        ("scoring.embeding_model", json!("x")),
        ("presentation.max_skils", json!(3)),
    ] {
        let mut full = serde_json::to_value(LibrarySettings::default()).unwrap();
        match path.split_once('.') {
            Some((section, key)) => full[section][key] = value,
            None => full[path] = value,
        }
        let res = call(&mut app, "settings.set", json!({ "settings": full }));
        assert!(is_invalid_params(&res), "{path}: {res:?}");
    }

    // Removed / inert keys are rejected on both write paths with a specific reason.
    for (section, key, value) in [
        ("scoring", "boost_rules", json!([])),
        ("scoring", "downrank_soft_roles", json!(false)),
        ("scoring", "downranked_tags", json!([])),
        ("scoring", "soft_markers", json!([])),
        ("scoring", "technical_jd_markers", json!([])),
        ("scoring", "embedding_model_path", json!("C:/m.onnx")),
        ("rules", "skill_link_mode", json!("off")),
    ] {
        let mut full = serde_json::to_value(LibrarySettings::default()).unwrap();
        assert!(
            full[section].get(key).is_none(),
            "{section}.{key} must not serialize"
        );
        full[section][key] = value.clone();
        let res = call(&mut app, "settings.set", json!({ "settings": full }));
        let msg = res.unwrap_err().to_string();
        assert!(msg.contains("no longer accepted"), "{section}.{key}: {msg}");
        let res = call(
            &mut app,
            "settings.patch",
            json!({ section: { key: value } }),
        );
        assert!(is_invalid_params(&res), "{section}.{key}: {res:?}");
    }
    for (section, key, value) in [
        ("scoring", "embedding_model", json!("all-MiniLM-L6-v2-q")),
        ("scoring", "embedding_checksum", json!("abc")),
        ("scoring", "semantic_only_floor_pct", json!(35)),
        ("scoring", "semantic_only_ceiling_pct", json!(18)),
    ] {
        let mut full = serde_json::to_value(LibrarySettings::default()).unwrap();
        full[section][key] = value.clone();
        let res = call(&mut app, "settings.set", json!({ "settings": full }));
        assert!(
            is_invalid_params(&res),
            "{section}.{key} should fail unknown-key check: {res:?}"
        );
    }
    assert!(!app.db.has_settings().unwrap());

    // Legacy / unsupported values already stored in the DB still load.
    app.db
        .conn()
        .execute(
            "INSERT INTO meta (key, value) VALUES ('library_settings', ?1)",
            [json!({
                "render": { "template": "fancy" },
                "scoring": {
                    "embedding_model_path": "C:/models/custom.onnx",
                    "boost_rules": ["python"],
                    "downrank_soft_roles": true,
                    "embedding_model": "some-retired-model",
                    "embedding_checksum": "not-hex",
                    "future_field": true
                },
                "rules": { "skill_link_mode": "selection" },
                "presentation": {
                    "min_skills": 0,
                    "skill_heading_overrides": { "skills/x": "Gone" }
                }
            })
            .to_string()],
        )
        .unwrap();
    let loaded = app.db.get_settings().unwrap();
    assert_eq!(loaded.render.template, "default");
    assert!(loaded.rules.require_evidence);
    assert_eq!(loaded.rules.skill_link_mode, SkillLinkMode::Off);
    assert_eq!(loaded.presentation.min_skills, 10);
    assert!(loaded.presentation.skill_heading_overrides.is_empty());
    // Inert legacy keys are dropped from the loaded value (and from settings.get).
    let out = call(&mut app, "settings.get", json!({})).unwrap();
    for (section, key) in [
        ("scoring", "embedding_model_path"),
        ("scoring", "embedding_model"),
        ("scoring", "embedding_checksum"),
        ("scoring", "boost_rules"),
        ("scoring", "downrank_soft_roles"),
        ("rules", "skill_link_mode"),
    ] {
        assert!(out[section].get(key).is_none(), "{section}.{key}");
    }

    // The open-time migration bumps the version but never rewrites legacy values: each one the
    // runtime replaced is reported instead.
    let warnings = app.db.migrate_stored_settings().unwrap();
    let raw: Value = serde_json::from_str(
        &app.db
            .conn()
            .query_row(
                "SELECT value FROM meta WHERE key = 'library_settings'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(raw["settings_version"], LIBRARY_SETTINGS_VERSION);
    assert_eq!(raw["render"]["template"], "fancy");
    assert_eq!(raw["presentation"]["min_skills"], 0);
    assert_eq!(
        raw["presentation"]["skill_heading_overrides"]["skills/x"],
        "Gone"
    );
    assert_eq!(raw["scoring"]["embedding_model"], "some-retired-model");
    assert_eq!(raw["scoring"]["embedding_checksum"], "not-hex");
    for needle in [
        "render.template",
        "presentation.min_skills is 0",
        "skill_heading_overrides[skills/x]",
    ] {
        assert!(
            warnings.iter().any(|w| w.contains(needle)),
            "missing warning for {needle}: {warnings:?}"
        );
    }
    assert_eq!(app.db.get_settings().unwrap(), loaded);
}

/// A stored `category_map.devops` (retired) warns on open, never affects heading resolution,
/// stays in the stored row until the next settings save, and that save does not bring it back.
#[test]
fn stored_devops_category_mapping_is_ignored_and_not_resaved() {
    fn stored(app: &App) -> Value {
        let raw: String = app
            .db
            .conn()
            .query_row(
                "SELECT value FROM meta WHERE key = 'library_settings'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        serde_json::from_str(&raw).unwrap()
    }
    let has_devops = |v: &Value| {
        v["presentation"]["category_map"]
            .as_object()
            .unwrap()
            .keys()
            .any(|k| k.trim().eq_ignore_ascii_case("devops"))
    };

    let mut app = app();
    let mut settings = LibrarySettings::default();
    settings.presentation.skill_headings =
        vec!["Languages".into(), "Ops Stuff".into(), "Other".into()];
    let mut raw = serde_json::to_value(&settings).unwrap();
    raw["presentation"]["category_map"] = json!({ "DevOps": "Ops Stuff", "cloud": "Languages" });
    app.db
        .conn()
        .execute(
            "INSERT INTO meta (key, value) VALUES ('library_settings', ?1)",
            [raw.to_string()],
        )
        .unwrap();

    // Opening warns but leaves the stored row alone.
    let warnings = app.db.migrate_stored_settings().unwrap();
    assert!(
        warnings.iter().any(|w| w.contains("category_map.devops")),
        "{warnings:?}"
    );
    assert!(has_devops(&stored(&app)), "open must not rewrite the row");

    // The runtime view drops the key, so it cannot decide a skill's heading; other mappings stay.
    let loaded = app.db.get_settings().unwrap();
    assert!(!loaded
        .presentation
        .category_map
        .keys()
        .any(|k| k.eq_ignore_ascii_case("devops")));
    let heading = |category: &str| {
        let mut s = skill("skills/ops/x", "X");
        s.category = Some(category.into());
        crate::presentation::resolve_skill_heading(
            &s,
            &PresentationOverrides::default(),
            &loaded.presentation,
        )
    };
    assert_ne!(heading("devops"), "Ops Stuff");
    assert_ne!(heading("DevOps"), "Ops Stuff");
    assert_eq!(heading("cloud"), "Languages");
    let got = call(&mut app, "settings.get", json!({})).unwrap();
    assert!(!has_devops(&got), "settings.get must not return devops");

    // Saving settings replaces the stored value without the retired key.
    call(
        &mut app,
        "settings.patch",
        json!({ "render": { "accent_color": "#112233" } }),
    )
    .unwrap();
    let saved = stored(&app);
    assert!(!has_devops(&saved), "{saved}");
    assert_eq!(saved["presentation"]["category_map"]["cloud"], "Languages");
    assert_eq!(saved["render"]["accent_color"], "#112233");
}

#[test]
fn library_repair_migrates_retired_devops_category_map_to_skill_overrides() {
    let mut app = app();
    let mut cicd = skill("skills/devops/ci-cd", "CI/CD");
    cicd.category = Some("devops".into());
    app.db.upsert_skill(cicd).unwrap();

    let mut settings = LibrarySettings::preset("tech-starter").unwrap();
    let mut raw = serde_json::to_value(&settings).unwrap();
    raw["presentation"]["category_map"]["devops"] = json!("Tools");
    app.db
        .conn()
        .execute(
            "INSERT INTO meta (key, value) VALUES ('library_settings', ?1)",
            [raw.to_string()],
        )
        .unwrap();

    // Open-time migration warns without rewriting.
    let before = app.db.migrate_stored_settings().unwrap();
    assert!(before.iter().any(|w| w.contains("category_map.devops")));

    // `library.repair` migrates existing devops skills into `skill_heading_overrides` and
    // drops `category_map.devops` so warnings stop on future opens.
    let repaired = call(&mut app, "library.repair", json!({})).unwrap();
    assert_eq!(repaired["warnings"], json!([]), "{repaired}");
    assert!(app.db.migration_warnings().is_empty());

    settings = app.db.get_settings().unwrap();
    assert_eq!(
        settings
            .presentation
            .skill_heading_overrides
            .get("skills/devops/ci-cd")
            .map(String::as_str),
        Some("Tools")
    );
    assert!(!settings
        .presentation
        .category_map
        .keys()
        .any(|k| k.eq_ignore_ascii_case("devops")));
    let changes = repaired["settings_changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{repaired}");
    let note = changes[0].as_str().unwrap();
    assert!(
        note.contains("Tools") && note.contains("skills/devops/ci-cd"),
        "{note}"
    );

    // A second repair has nothing left to do.
    let again = call(&mut app, "library.repair", json!({})).unwrap();
    assert_eq!(again["settings_changes"], json!([]), "{again}");
}

fn store_devops_settings(app: &App, heading: &str, edit: impl FnOnce(&mut Value)) {
    let settings = LibrarySettings::preset("tech-starter").unwrap();
    let mut raw = serde_json::to_value(&settings).unwrap();
    raw["presentation"]["category_map"]["devops"] = json!(heading);
    edit(&mut raw);
    app.db
        .conn()
        .execute(
            "INSERT INTO meta (key, value) VALUES ('library_settings', ?1)",
            [raw.to_string()],
        )
        .unwrap();
}

fn stored_settings(app: &App) -> Value {
    let s: String = app
        .db
        .conn()
        .query_row(
            "SELECT value FROM meta WHERE key = 'library_settings'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    serde_json::from_str(&s).unwrap()
}

#[test]
fn library_repair_warns_when_devops_heading_is_missing() {
    let mut app = app();
    let mut cicd = skill("skills/devops/ci-cd", "CI/CD");
    cicd.category = Some("devops".into());
    app.db.upsert_skill(cicd).unwrap();
    store_devops_settings(&app, "Ops Stuff", |_| {});

    let repaired = call(&mut app, "library.repair", json!({})).unwrap();
    let warnings = repaired["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1, "{repaired}");
    let w = warnings[0].as_str().unwrap();
    assert!(
        w.contains("Ops Stuff") && w.contains("skills/devops/ci-cd"),
        "{w}"
    );
    assert_eq!(repaired["settings_changes"].as_array().unwrap().len(), 1);

    let settings = app.db.get_settings().unwrap();
    assert!(settings.presentation.skill_heading_overrides.is_empty());
    assert!(!settings
        .presentation
        .category_map
        .keys()
        .any(|k| k.eq_ignore_ascii_case("devops")));
    // Open-time warnings stop once the key is gone.
    assert!(app.db.migrate_stored_settings().unwrap().is_empty());
}

#[test]
fn library_repair_skips_devops_migration_when_settings_fail_validation() {
    let mut app = app();
    let mut cicd = skill("skills/devops/ci-cd", "CI/CD");
    cicd.category = Some("devops".into());
    app.db.upsert_skill(cicd).unwrap();
    store_devops_settings(&app, "Tools", |raw| {
        raw["pack"]["page_target"] = json!(42.0);
    });
    let before = stored_settings(&app);

    let repaired = call(&mut app, "library.repair", json!({})).unwrap();
    assert_eq!(repaired["settings_changes"], json!([]), "{repaired}");
    let warnings: Vec<&str> = repaired["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        warnings.iter().any(|w| w.contains("was not migrated")),
        "{repaired}"
    );
    assert_eq!(stored_settings(&app), before, "nothing may be written");
}

#[test]
fn settings_key_tables_match_serialized_fields() {
    // Populate every skip-if-empty field so serialization shows the full key set.
    let mut s = LibrarySettings::default();
    s.rules.duplicate_skill_groups = vec![vec!["a".into(), "b".into()]];
    let v = serde_json::to_value(&s).unwrap();
    let top: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    let mut expected_top: Vec<&str> = SETTINGS_TOP_KEYS.to_vec();
    expected_top.sort_unstable();
    let mut top_sorted = top.clone();
    top_sorted.sort_unstable();
    assert_eq!(top_sorted, expected_top);
    for (section, keys) in SETTINGS_SECTION_KEYS {
        let mut have: Vec<&str> = v[*section]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        have.sort_unstable();
        let mut want: Vec<&str> = keys.iter().map(|(k, _)| *k).collect();
        want.sort_unstable();
        assert_eq!(have, want, "section {section}");
    }
    for (section, field, _) in SETTINGS_MAP_FIELDS {
        assert!(v[*section][*field].is_object(), "{section}.{field}");
    }
}

// ---------------------------------------------------------------------------
// settings.patch
// ---------------------------------------------------------------------------

#[test]
fn settings_patch_deep_merges_maps_and_null_deletes_entries() {
    let mut app = app();
    call(
        &mut app,
        "settings.preset",
        json!({ "preset": "tech-starter" }),
    )
    .unwrap();

    // Adding an alias preserves the others.
    let patched = call(
        &mut app,
        "settings.patch",
        json!({ "scoring": { "aliases": { " Rs ": "Rust" } } }),
    )
    .unwrap();
    let aliases = patched["scoring"]["aliases"].as_object().unwrap();
    assert_eq!(aliases["rs"], "rust");
    assert_eq!(aliases["py"], "python");
    assert_eq!(aliases["k8s"], "kubernetes");

    // `null` deletes exactly one entry.
    let patched = call(
        &mut app,
        "settings.patch",
        json!({ "scoring": { "aliases": { "PY": null } } }),
    )
    .unwrap();
    let aliases = patched["scoring"]["aliases"].as_object().unwrap();
    assert!(!aliases.contains_key("py"));
    assert_eq!(aliases["rs"], "rust");
    assert_eq!(aliases["k8s"], "kubernetes");
    assert_eq!(
        app.db.get_settings().unwrap().scoring.aliases.len(),
        aliases.len()
    );

    // Other map fields merge the same way.
    let patched = call(
        &mut app,
        "settings.patch",
        json!({ "presentation": {
            "category_map": { "Cloud": "Platforms" },
            "section_titles": { "Experience": "Work" },
            "skill_heading_overrides": { "skills/x": "Tools" }
        } }),
    )
    .unwrap();
    assert_eq!(
        patched["presentation"]["category_map"]["languages"],
        "Languages"
    );
    assert_eq!(
        patched["presentation"]["category_map"]["cloud"],
        "Platforms"
    );
    assert_eq!(
        patched["presentation"]["section_titles"]["experience"],
        "Work"
    );
    let patched = call(
        &mut app,
        "settings.patch",
        json!({ "presentation": {
            "category_map": { "cloud": null },
            "skill_heading_overrides": { "skills/x": null }
        } }),
    )
    .unwrap();
    assert!(patched["presentation"]["category_map"]
        .get("cloud")
        .is_none());
    assert_eq!(
        patched["presentation"]["category_map"]["languages"],
        "Languages"
    );
    assert!(patched["presentation"]["skill_heading_overrides"]
        .as_object()
        .unwrap()
        .is_empty());

    // Maps take entry objects, not wholesale replacement values.
    for bad in [json!(null), json!("x"), json!([1])] {
        let res = call(
            &mut app,
            "settings.patch",
            json!({ "scoring": { "aliases": bad } }),
        );
        assert!(is_invalid_params(&res), "{res:?}");
    }
}

#[test]
fn settings_patch_scalar_null_keeps_meaning() {
    let mut app = app();
    assert_eq!(
        app.db.get_settings().unwrap().presentation.max_skills,
        Some(16)
    );
    let patched = call(
        &mut app,
        "settings.patch",
        json!({ "presentation": { "max_skills": null } }),
    )
    .unwrap();
    // The field stays present as an explicit null (= no cap); it is not "removed".
    let presentation = patched["presentation"].as_object().unwrap();
    assert!(presentation.contains_key("max_skills"));
    assert!(presentation["max_skills"].is_null());
    assert_eq!(app.db.get_settings().unwrap().presentation.max_skills, None);
    // A later unrelated patch does not resurrect the default cap.
    call(
        &mut app,
        "settings.patch",
        json!({ "render": { "accent_color": "#010203" } }),
    )
    .unwrap();
    assert_eq!(app.db.get_settings().unwrap().presentation.max_skills, None);

    // Other nullable scalars behave the same way.
    call(
        &mut app,
        "settings.patch",
        json!({ "rules": { "max_skills_per_heading": 4 } }),
    )
    .unwrap();
    call(
        &mut app,
        "settings.patch",
        json!({ "rules": { "max_skills_per_heading": null } }),
    )
    .unwrap();
    assert_eq!(
        app.db.get_settings().unwrap().rules.max_skills_per_heading,
        None
    );

    // Non-nullable scalars reject null rather than silently dropping.
    let res = call(
        &mut app,
        "settings.patch",
        json!({ "pack": { "page_target": null } }),
    );
    assert!(is_invalid_params(&res), "{res:?}");
}

#[test]
fn settings_patch_rejects_unknown_keys_and_bad_shapes() {
    let mut app = app();
    for patch in [
        json!({ "bogus": 1 }),
        json!({ "rules": { "enforce_rulez": true } }),
        json!({ "scoring": { "aliasess": {} } }),
        json!({ "presentation": { "max_skils": 3 } }),
        json!({ "rules": 5 }),
        json!({ "settings_version": { "x": 1 } }),
        json!({ "settings": { "bogus": 1 } }),
        json!({ "settings": { "rules": {} }, "render": {} }),
        json!(["not", "an", "object"]),
    ] {
        let res = call(&mut app, "settings.patch", patch.clone());
        assert!(is_invalid_params(&res), "{patch}: {res:?}");
    }
    assert!(
        !app.db.has_settings().unwrap(),
        "rejected patches must not write"
    );

    // Both the bare and wrapped forms are accepted.
    call(
        &mut app,
        "settings.patch",
        json!({ "rules": { "enforce_rules": true } }),
    )
    .unwrap();
    call(
        &mut app,
        "settings.patch",
        json!({ "settings": { "rules": { "enforce_rules": false } } }),
    )
    .unwrap();
    assert!(!app.db.get_settings().unwrap().rules.enforce_rules);
}

// ---------------------------------------------------------------------------
// Settings validation
// ---------------------------------------------------------------------------

#[test]
fn settings_validation_rules() {
    let ok = LibrarySettings::default();

    let mut s = ok.clone();
    s.presentation.min_skills = 0;
    assert!(
        s.normalize_and_validate().is_err(),
        "min_skills 0 must reject"
    );

    let mut s = ok.clone();
    s.presentation
        .skill_heading_overrides
        .insert("skills/a".into(), "Nonexistent".into());
    assert!(s.normalize_and_validate().is_err());
    let mut s = ok.clone();
    s.presentation
        .skill_heading_overrides
        .insert("skills/a".into(), "Skills".into());
    s.normalize_and_validate().unwrap();

    let mut s = ok.clone();
    s.scoring.sparse_fade_pcts = [50, 60, 10];
    assert!(
        s.normalize_and_validate().is_err(),
        "fade must be non-increasing"
    );

    // Empty stop_terms / umbrella_clouds are intentional and never reset.
    let mut s = LibrarySettings::preset("tech-starter").unwrap();
    s.scoring.stop_terms.clear();
    s.rules.umbrella_clouds.clear();
    s.normalize_and_validate().unwrap();
    assert!(s.scoring.stop_terms.is_empty());
    assert!(s.rules.umbrella_clouds.is_empty());
    let app = app();
    let saved = app.db.upsert_settings(&s).unwrap();
    assert!(saved.scoring.stop_terms.is_empty());
    let reloaded = app.db.get_settings().unwrap();
    assert!(reloaded.scoring.stop_terms.is_empty());
    assert!(reloaded.rules.umbrella_clouds.is_empty());
}

// ---------------------------------------------------------------------------
// Skill duplicates on upsert
// ---------------------------------------------------------------------------

#[test]
fn skill_upsert_duplicate_guard_follows_flag_and_ignores_subsets() {
    let mut app = app();
    upsert(
        &mut app,
        "skill",
        json!({ "id": "skills/aws", "name": "AWS" }),
    )
    .unwrap();
    upsert(
        &mut app,
        "skill",
        json!({ "id": "skills/react", "name": "React" }),
    )
    .unwrap();

    // Flag off (default): even exact near-copies are accepted on upsert.
    upsert(
        &mut app,
        "skill",
        json!({ "id": "skills/aws-2", "name": "aws" }),
    )
    .unwrap();
    app.db
        .delete_entity(EntityKind::Skill, "skills/aws-2")
        .unwrap();

    let mut s = LibrarySettings::default();
    s.rules.detect_duplicate_skills = true;
    s.rules.duplicate_skill_groups = vec![vec!["containerization".into(), "docker".into()]];
    s.scoring
        .aliases
        .insert("amazon web services".into(), "aws".into());
    app.db.upsert_settings(&s).unwrap();

    // Token subsets are distinct skills.
    upsert(
        &mut app,
        "skill",
        json!({ "id": "skills/aws-amplify", "name": "AWS Amplify" }),
    )
    .unwrap();
    upsert(
        &mut app,
        "skill",
        json!({ "id": "skills/react-native", "name": "React Native" }),
    )
    .unwrap();

    // Equal normalized tokens, alias equivalence, groups, case-only and lookalikes conflict.
    for (id, name) in [
        ("skills/aws-upper", "AWS"),
        ("skills/aws-lower", "aws"),
        ("skills/aws-long", "Amazon Web Services"),
        ("skills/react-cyr", "R\u{0435}act"),  // Cyrillic e
        ("skills/react-wide", "\u{FF32}eact"), // full-width R
        ("skills/react-punct", "React."),
    ] {
        let res = upsert(&mut app, "skill", json!({ "id": id, "name": name }));
        assert!(matches!(res, Err(Error::Conflict(_))), "{name}: {res:?}");
    }
    upsert(
        &mut app,
        "skill",
        json!({ "id": "skills/docker", "name": "Docker" }),
    )
    .unwrap();
    let res = upsert(
        &mut app,
        "skill",
        json!({ "id": "skills/containerization", "name": "Containerization" }),
    );
    assert!(matches!(res, Err(Error::Conflict(_))), "{res:?}");

    // Re-saving an existing skill under the same (folded) name is not a self-conflict.
    upsert(
        &mut app,
        "skill",
        json!({ "id": "skills/aws", "name": "AWS", "notes": "n" }),
    )
    .unwrap();
}

// ---------------------------------------------------------------------------
// Skill ids & entity validation
// ---------------------------------------------------------------------------

#[test]
fn new_skill_ids_must_be_ascii_lowercase_slugs() {
    let mut app = app();
    for id in [
        "skills/Rust",
        "skills/Languages/rust",
        "tools/Git",
        "skills/caf\u{e9}",
        "skills/\u{4e2d}\u{6587}",
        "skills//rust",
        "skills/rust/",
        "skills/a b",
        "skills/a_b+c",
        "skills/../x",
        "skills/",
        "skills",
        "",
    ] {
        let res = upsert(&mut app, "skill", json!({ "id": id, "name": "Thing" }));
        assert!(is_invalid_params(&res), "{id:?} -> {res:?}");
    }
    for id in [
        "skills/rust",
        "skills/lang/c-sharp",
        "tools/git",
        "skills/node.js",
        "skills/a_b-1",
    ] {
        upsert(&mut app, "skill", json!({ "id": id, "name": id })).unwrap();
    }
    // `//` is rejected for every kind.
    let res = upsert(
        &mut app,
        "project",
        json!({ "id": "projects//x", "name": "X" }),
    );
    assert!(is_invalid_params(&res), "{res:?}");
}

#[test]
fn entity_validation_rejects_bad_names_years_and_skill_links() {
    let mut app = app();
    let long = "x".repeat(501);
    for (kind, entity) in [
        ("skill", json!({ "id": "skills/a", "name": "Line\nBreak" })),
        (
            "skill",
            json!({ "id": "skills/a", "name": "Carriage\rReturn" }),
        ),
        ("skill", json!({ "id": "skills/a", "name": long })),
        (
            "skill",
            json!({ "id": "skills/a", "name": "A", "years": -1.0 }),
        ),
        (
            "project",
            json!({ "id": "projects/a", "name": "Multi\nLine" }),
        ),
        (
            "experience",
            json!({ "id": "experience/a", "title": "T\n", "organization": "O" }),
        ),
    ] {
        let res = upsert(&mut app, kind, entity.clone());
        assert!(is_invalid_params(&res), "{entity}: {res:?}");
    }
    upsert(
        &mut app,
        "skill",
        json!({ "id": "skills/ok", "name": "x".repeat(500), "years": 0 }),
    )
    .unwrap();

    upsert(&mut app, "skill", json!({ "id": "skills/a", "name": "A" })).unwrap();
    upsert(&mut app, "skill", json!({ "id": "skills/b", "name": "B" })).unwrap();
    upsert(
        &mut app,
        "project",
        json!({ "id": "projects/p", "name": "P" }),
    )
    .unwrap();
    let res = call(
        &mut app,
        "link.upsert",
        json!({ "from_id": "skills/a", "to_id": "skills/b", "rel": "skills" }),
    );
    assert!(is_invalid_params(&res), "{res:?}");
    let res = call(
        &mut app,
        "link.upsert",
        json!({ "from_id": "skills/a", "to_id": "tools//x", "rel": "skills" }),
    );
    assert!(is_invalid_params(&res), "{res:?}");
    call(
        &mut app,
        "link.upsert",
        json!({ "from_id": "skills/a", "to_id": "projects/p", "rel": "skills" }),
    )
    .unwrap();
}

#[test]
fn migrate_skill_ids_rewrites_refs_and_skips_collisions_with_warning() {
    let db = Db::open_in_memory().unwrap();
    // Legacy rows bypass API validation (as they would have in an older DB).
    db.upsert_skill(skill("skills/Languages/Rust", "Rust"))
        .unwrap();
    db.upsert_skill(skill("tools/G\u{ef}t", "Git")).unwrap();
    db.upsert_skill(skill("skills/python", "Python")).unwrap();
    db.upsert_project(Project {
        id: "projects/demo".into(),
        name: "Demo".into(),
        project_type: None,
        status: None,
        date: None,
        url: None,
        github: None,
        notes: None,
        keywords: vec![],
        tags: vec![],
        exclude: false,
        exclude_from_portfolio: None,
        sort_hint: 0,
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();
    db.upsert_entity_link(EntityLink {
        from_id: "skills/Languages/Rust".into(),
        to_id: "projects/demo".into(),
        rel: "skills".into(),
    })
    .unwrap();
    db.upsert_entity_link(EntityLink {
        from_id: "projects/demo".into(),
        to_id: "tools/G\u{ef}t".into(),
        rel: "skills".into(),
    })
    .unwrap();
    db.upsert_job(Job {
        id: "job/j".into(),
        title: None,
        company: None,
        source_url: None,
        jd_text: "x".into(),
        mode: "job".into(),
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();
    let mut presentation = PresentationOverrides::default();
    presentation
        .skill_categories
        .insert("skills/Languages/Rust".into(), "Languages".into());
    presentation.text.insert(
        "skills/Languages/Rust".into(),
        "skills/Languages/Rust".into(),
    );
    presentation.hidden.push("tools/G\u{ef}t".into());
    db.upsert_selection(Selection {
        id: "selection/s".into(),
        job_id: "job/j".into(),
        label: None,
        page_target: 1.0,
        included: Included {
            section_order: vec![],
            entities: vec!["projects/demo".into()],
            bullets: vec![],
            skills: vec!["skills/Languages/Rust".into(), "tools/G\u{ef}t".into()],
        },
        score_snapshot: Some(json!({ "skill_scores": { "skills/Languages/Rust": 0.5 } })),
        presentation,
        created_at: String::new(),
        updated_at: String::new(),
        confirmed_skills: None,
    })
    .unwrap();
    let mut settings = LibrarySettings::preset("tech-starter").unwrap();
    settings
        .presentation
        .skill_heading_overrides
        .insert("skills/Languages/Rust".into(), "Languages".into());
    db.upsert_settings(&settings).unwrap();

    let report = db.migrate_skill_ids().unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(
        report.renames,
        vec![
            (
                "skills/Languages/Rust".to_string(),
                "skills/languages/rust".to_string()
            ),
            ("tools/G\u{ef}t".to_string(), "tools/git".to_string()),
        ]
    );
    assert!(db.get_skill("skills/Languages/Rust").is_err());
    assert_eq!(db.get_skill("skills/languages/rust").unwrap().name, "Rust");
    assert_eq!(db.get_skill("tools/git").unwrap().name, "Git");

    let links = db.list_entity_links(None).unwrap();
    assert!(links
        .iter()
        .any(|l| l.from_id == "skills/languages/rust" && l.to_id == "projects/demo"));
    assert!(links
        .iter()
        .any(|l| l.from_id == "tools/git" && l.to_id == "projects/demo"));

    let sel = db.get_selection("selection/s").unwrap();
    assert_eq!(
        sel.included.skills,
        vec!["skills/languages/rust", "tools/git"]
    );
    assert_eq!(
        sel.presentation
            .skill_categories
            .get("skills/languages/rust")
            .map(String::as_str),
        Some("Languages")
    );
    // Display-text *values* are user prose and are not rewritten; keys (ids) are.
    assert_eq!(
        sel.presentation
            .text
            .get("skills/languages/rust")
            .map(String::as_str),
        Some("skills/Languages/Rust")
    );
    assert_eq!(sel.presentation.hidden, vec!["tools/git"]);
    assert!(sel.score_snapshot.unwrap()["skill_scores"]
        .get("skills/languages/rust")
        .is_some());
    assert!(db
        .get_settings()
        .unwrap()
        .presentation
        .skill_heading_overrides
        .contains_key("skills/languages/rust"));

    // Idempotent.
    assert_eq!(db.migrate_skill_ids().unwrap(), Default::default());

    // Collision: never merged silently, but the library stays usable. Unrelated legacy ids
    // in the same pass still migrate.
    db.upsert_skill(skill("skills/Python", "Python Again"))
        .unwrap();
    db.upsert_skill(skill("skills/Go", "Go")).unwrap();
    let report = db.migrate_skill_ids().unwrap();
    assert_eq!(
        report.renames,
        vec![("skills/Go".to_string(), "skills/go".to_string())]
    );
    assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
    assert!(
        report.warnings[0].contains("skills/Python"),
        "{:?}",
        report.warnings
    );
    assert_eq!(db.get_skill("skills/Python").unwrap().name, "Python Again");
    assert_eq!(db.get_skill("skills/python").unwrap().name, "Python");

    // Two legacy ids mapping to one new id: both skipped.
    db.upsert_skill(skill("skills/Rust-Lang", "Rust A"))
        .unwrap();
    db.upsert_skill(skill("skills/RUST-LANG", "Rust B"))
        .unwrap();
    let report = db.migrate_skill_ids().unwrap();
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("skills/rust-lang")),
        "{:?}",
        report.warnings
    );
    assert!(db.get_skill("skills/Rust-Lang").is_ok());
    assert!(db.get_skill("skills/RUST-LANG").is_ok());
}

/// Skill-id migration snapshots next to `lib.db`, sorted by name.
fn id_migrate_backups(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("lib.db.bak-id-migrate-"))
        })
        .collect();
    out.sort();
    out
}

fn count_skill(path: &std::path::Path, id: &str) -> i64 {
    rusqlite::Connection::open(path)
        .unwrap()
        .query_row(
            "SELECT COUNT(1) FROM entry WHERE preset='skill' AND id = ?1",
            [id],
            |r| r.get(0),
        )
        .unwrap()
}

#[test]
fn db_open_runs_skill_id_migration_with_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lib.db");
    {
        let db = Db::open(&path).unwrap();
        db.upsert_skill(skill("skills/Legacy", "Legacy")).unwrap();
    }
    assert!(id_migrate_backups(dir.path()).is_empty());
    let db = Db::open(&path).unwrap();
    assert!(
        db.migration_warnings().is_empty(),
        "{:?}",
        db.migration_warnings()
    );
    assert!(db.get_skill("skills/legacy").is_ok());
    assert!(db.get_skill("skills/Legacy").is_err());
    db.upsert_skill(skill("skills/Second", "Second")).unwrap();
    drop(db);

    // The pre-migration snapshot keeps the legacy id.
    let first = id_migrate_backups(dir.path());
    assert_eq!(
        first.len(),
        1,
        "backup written before the rewrite: {first:?}"
    );
    assert_eq!(count_skill(&first[0], "skills/Legacy"), 1);

    // A later migration writes its own snapshot and keeps the earlier one.
    let db = Db::open(&path).unwrap();
    assert!(db.get_skill("skills/second").is_ok());
    drop(db);
    let both = id_migrate_backups(dir.path());
    assert_eq!(both.len(), 2, "{both:?}");
    assert!(both.contains(&first[0]));
    let newer = both.iter().find(|p| **p != first[0]).unwrap();
    assert_eq!(count_skill(newer, "skills/Second"), 1);
    assert_eq!(count_skill(&first[0], "skills/Legacy"), 1);
}

#[test]
fn db_open_with_skill_id_collision_succeeds_with_warning_and_repairs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lib.db");
    {
        let db = Db::open(&path).unwrap();
        db.upsert_skill(skill("skills/python", "Python")).unwrap();
        db.upsert_skill(skill("skills/Python", "Python Again"))
            .unwrap();
    }
    let mut app = App {
        db: Db::open(&path).unwrap(),
    };
    assert_eq!(
        app.db.migration_warnings().len(),
        1,
        "{:?}",
        app.db.migration_warnings()
    );
    assert!(app.db.migration_warnings()[0].contains("already exists"));
    assert_eq!(app.db.list_skills().unwrap().len(), 2);
    // No rename ran, so no backup was needed.
    assert!(id_migrate_backups(dir.path()).is_empty());

    // Repair before fixing anything reports the same problem and renames nothing.
    let report = call(&mut app, "library.repair", json!({})).unwrap();
    assert_eq!(report["renames"], json!([]));
    assert_eq!(report["warnings"].as_array().unwrap().len(), 1, "{report}");

    // After the user removes the colliding skill, repair finishes the rename with a backup.
    call(
        &mut app,
        "entity.delete",
        json!({ "kind": "skill", "id": "skills/python" }),
    )
    .unwrap();
    let report = call(&mut app, "library.repair", json!({})).unwrap();
    assert_eq!(
        report["renames"],
        json!([{ "from": "skills/Python", "to": "skills/python" }])
    );
    assert_eq!(report["warnings"], json!([]));
    assert!(app.db.migration_warnings().is_empty());
    assert_eq!(
        app.db.get_skill("skills/python").unwrap().name,
        "Python Again"
    );
    let backups = id_migrate_backups(dir.path());
    assert_eq!(backups.len(), 1, "{backups:?}");
    assert_eq!(
        report["backup_path"],
        json!(backups[0].display().to_string())
    );
}

// ---------------------------------------------------------------------------
// Fabricated text
// ---------------------------------------------------------------------------

#[test]
fn library_edits_never_invent_names() {
    let mut app = app();
    // Blank required fields are refused, not replaced with placeholders.
    let res = upsert(&mut app, "profile", json!({ "full_name": "  " }));
    assert!(is_invalid_params(&res), "{res:?}");

    // resume.edit at library scope cannot conjure a "Candidate" profile or blank a name.
    let res = app
        .db
        .apply_entity_primary_edit("profile.summary", "text", "Hello");
    assert!(matches!(res, Err(Error::InvalidParams(_))), "{res:?}");
    assert!(app.db.get_profile().is_err());
    let res = app.db.apply_entity_primary_edit("profile", "text", "   ");
    assert!(matches!(res, Err(Error::InvalidParams(_))), "{res:?}");
    assert!(app.db.get_profile().is_err());
    app.db
        .apply_entity_primary_edit("profile.full_name", "text", "Ada Lovelace")
        .unwrap();
    assert_eq!(app.db.get_profile().unwrap().full_name, "Ada Lovelace");
}

// ---------------------------------------------------------------------------
// job.load
// ---------------------------------------------------------------------------

fn job_load(app: &mut App, yaml: &str, extra: Value) -> crate::Result<Value> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("jobs.yaml");
    std::fs::write(&path, yaml).unwrap();
    let mut params = json!({ "path": path.to_string_lossy() });
    for (k, v) in extra.as_object().unwrap() {
        params[k] = v.clone();
    }
    call(app, "job.load", params)
}

#[test]
fn job_load_reports_listing_index_and_rejects_duplicates() {
    let mut app = app();

    let res = job_load(
        &mut app,
        "listings:\n  - id: a\n    jd: x\n  - id: b\n    mode: bogus\n    jd: y\n",
        json!({ "all": true }),
    );
    let err = res.unwrap_err();
    assert!(matches!(err, Error::InvalidParams(_)));
    assert!(err.to_string().contains("listings[1]"), "{err}");

    let res = job_load(
        &mut app,
        "listings:\n  - id: a\n    jd: x\n  - title: no id\n    jd: y\n",
        json!({ "all": true }),
    );
    assert!(res.unwrap_err().to_string().contains("listings[1]"));

    let res = job_load(
        &mut app,
        "listings:\n  - id: a\n    jd: x\n  - id: has space\n    jd: y\n",
        json!({ "all": true }),
    );
    assert!(res.unwrap_err().to_string().contains("listings[1]"));

    // Duplicate ids (including the `job/` prefixed spelling) are an error, even when only one
    // listing would be loaded.
    for yaml in [
        "listings:\n  - id: a\n    jd: x\n  - id: a\n    jd: y\n",
        "listings:\n  - id: a\n    jd: x\n  - id: job/a\n    jd: y\n",
    ] {
        for extra in [json!({ "all": true }), json!({ "listing_id": "a" })] {
            let err = job_load(&mut app, yaml, extra).unwrap_err();
            assert!(matches!(err, Error::InvalidParams(_)), "{err:?}");
            let msg = err.to_string();
            assert!(msg.contains("duplicate"), "{msg}");
            assert!(
                msg.contains("listings[1]") && msg.contains("listings[0]"),
                "{msg}"
            );
        }
    }
    assert!(
        app.db.list_jobs().unwrap().is_empty(),
        "failed loads must not write"
    );

    // Empty JD skipped under --all keeps its index-free `skipped` contract.
    let ok = job_load(
        &mut app,
        "listings:\n  - id: a\n    jd: x\n  - id: b\n",
        json!({ "all": true }),
    )
    .unwrap();
    assert_eq!(ok["count"], 1);
    assert_eq!(ok["skipped"], json!(["job/b"]));
}

// ---------------------------------------------------------------------------
// interchange
// ---------------------------------------------------------------------------

#[test]
fn corrupt_import_zip_is_invalid_params() {
    let mut app = app();
    let dir = tempfile::tempdir().unwrap();

    let garbage = dir.path().join("garbage.zip");
    std::fs::write(&garbage, b"this is not a zip archive").unwrap();
    let missing = dir.path().join("missing.zip");

    // A valid export with its tail chopped off (truncated download).
    let good = dir.path().join("good.zip");
    crate::interchange::export_zip(&app.db, &good, false).unwrap();
    let bytes = std::fs::read(&good).unwrap();
    let truncated = dir.path().join("truncated.zip");
    std::fs::write(&truncated, &bytes[..bytes.len() / 2]).unwrap();

    // A zip that is valid but holds an unparseable manifest.
    let bad_manifest = dir.path().join("bad_manifest.zip");
    {
        use std::io::Write;
        let file = std::fs::File::create(&bad_manifest).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        zip.start_file(
            "ablebase-library.json",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"{ not json").unwrap();
        zip.finish().unwrap();
    }

    for path in [garbage, missing, truncated, bad_manifest] {
        let res = call(
            &mut app,
            "library.import",
            json!({ "path": path.to_string_lossy(), "mode": "merge" }),
        );
        assert!(is_invalid_params(&res), "{}: {res:?}", path.display());
    }
}

#[test]
fn undirected_links_revision_revert_and_skill_migration_dedup() {
    let db = Db::open_in_memory().unwrap();
    db.upsert_entity_from_value_with_options(
        EntityKind::Skill,
        &json!({ "id": "skills/Languages/Rust", "name": "Rust" }),
        false,
    )
    .unwrap();
    db.upsert_entity_from_value(
        EntityKind::Project,
        &json!({ "id": "projects/demo", "name": "Demo" }),
    )
    .unwrap();

    // Inject raw dual-direction links before running skill ID migration.
    db.conn()
        .execute_batch(
            "INSERT INTO entity_link (from_id, to_id, rel) VALUES
             ('skills/Languages/Rust', 'projects/demo', 'skills'),
             ('projects/demo', 'skills/Languages/Rust', 'tools');",
        )
        .unwrap();

    let report = db.migrate_skill_ids().unwrap();
    assert!(report.warnings.is_empty());
    let raw_count: i64 = db
        .conn()
        .query_row("SELECT COUNT(*) FROM entity_link", [], |r| r.get(0))
        .unwrap();
    assert_eq!(raw_count, 1);
    assert_eq!(
        db.list_entity_links(None).unwrap(),
        vec![EntityLink {
            from_id: "skills/languages/rust".into(),
            to_id: "projects/demo".into(),
            rel: "skills".into(),
        }]
    );

    // Reverting a legacy DeleteSnapshot with dual-direction links stores 1 canonical row.
    db.delete_entity(EntityKind::Project, "projects/demo")
        .unwrap();
    let legacy_snap = json!({
        "entity": { "id": "projects/demo", "name": "Demo" },
        "bullets": [],
        "links": [
            { "from_id": "projects/demo", "to_id": "skills/languages/rust", "rel": "tools" },
            { "from_id": "skills/languages/rust", "to_id": "projects/demo", "rel": "skills" }
        ]
    })
    .to_string();
    let rev_id = db
        .record_revision(crate::revision::NewRevision {
            action: "delete",
            target_kind: "project",
            target_id: "projects/demo",
            field: None,
            old_value: Some(&legacy_snap),
            new_value: None,
            source: "test",
        })
        .unwrap();
    db.revert_revision(rev_id).unwrap();

    let after_revert_count: i64 = db
        .conn()
        .query_row("SELECT COUNT(*) FROM entity_link", [], |r| r.get(0))
        .unwrap();
    assert_eq!(after_revert_count, 1);
    assert_eq!(
        db.list_entity_links(None).unwrap(),
        vec![EntityLink {
            from_id: "skills/languages/rust".into(),
            to_id: "projects/demo".into(),
            rel: "skills".into(),
        }]
    );
}
