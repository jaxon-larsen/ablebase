//! Phase 4: settings-version migration (pre-v2 tech defaults) and neutral new-library defaults.

use serde_json::{json, Value};

use crate::db::Db;
use crate::interchange::{ImportMode, LibraryBundle};
use crate::models::*;
use crate::presentation::{resolve_skill_heading, SKILL_HEADINGS};

fn put_raw_settings(db: &Db, raw: Value) {
    db.conn()
        .execute(
            "INSERT INTO meta (key, value) VALUES ('library_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [raw.to_string()],
        )
        .unwrap();
}

fn stored_raw(db: &Db) -> Value {
    let raw: String = db
        .conn()
        .query_row(
            "SELECT value FROM meta WHERE key = 'library_settings'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    serde_json::from_str(&raw).unwrap()
}

fn skill(id: &str, name: &str, category: Option<&str>, kind: &str) -> Skill {
    Skill {
        id: id.into(),
        name: name.into(),
        category: category.map(str::to_string),
        skill_kind: kind.into(),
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

/// Pre-v2 library: `settings_version: 1` and the tech defaults left implicit (omitted keys).
fn v1_fixture() -> Value {
    json!({
        "settings_version": 1,
        "pack": { "page_target": 1.0 },
        "presentation": { "min_skills": 8, "category_map": { "languages": "Languages" } },
        "scoring": { "aliases": { "py": "python" } },
        "rules": { "max_skills_per_heading": 4 }
    })
}

#[test]
fn fresh_libraries_get_neutral_defaults() {
    let db = Db::open_in_memory().unwrap();
    let fresh = db.get_settings().unwrap();
    assert_eq!(fresh.settings_version, LIBRARY_SETTINGS_VERSION);
    assert_eq!(
        fresh.presentation.skill_headings,
        vec!["Skills".to_string()]
    );
    assert!(fresh.rules.umbrella_clouds.is_empty());
    assert!(!fresh.scoring.stop_terms.is_empty());
    for tech in ["data", "software", "engineer", "experience"] {
        assert!(
            !fresh.scoring.stop_terms.iter().any(|t| t == tech),
            "slim neutral stop list must not contain '{tech}'"
        );
    }
    // Deserializing partial JSON directly (no stored library) also stays neutral.
    let partial: LibrarySettings = serde_json::from_str("{}").unwrap();
    assert_eq!(
        partial.presentation.skill_headings,
        vec!["Skills".to_string()]
    );
    assert!(partial.rules.umbrella_clouds.is_empty());
}

#[test]
fn old_version_settings_materialize_previous_tech_defaults() {
    let db = Db::open_in_memory().unwrap();
    put_raw_settings(&db, v1_fixture());
    let migrated = db.get_settings().unwrap();

    assert_eq!(migrated.settings_version, LIBRARY_SETTINGS_VERSION);
    assert_eq!(
        migrated.presentation.skill_headings,
        SKILL_HEADINGS
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        migrated.rules.umbrella_clouds,
        vec!["aws".to_string(), "azure".into(), "gcp".into()]
    );
    let tech = LibrarySettings::preset("tech-starter").unwrap();
    assert_eq!(migrated.scoring.stop_terms, tech.scoring.stop_terms);
    // Explicit pre-existing values are untouched.
    assert_eq!(migrated.presentation.min_skills, 8);
    assert_eq!(migrated.rules.max_skills_per_heading, Some(4));
    assert_eq!(migrated.scoring.aliases["py"], "python");

    // Reads never write: the stored value is still v1.
    assert_eq!(stored_raw(&db)["settings_version"], 1);
    assert_eq!(db.get_settings().unwrap(), migrated);

    // The open-time migration persists the upgrade once: keys explicit, version bumped.
    db.migrate_stored_settings().unwrap();
    let raw = stored_raw(&db);
    assert_eq!(raw["settings_version"], LIBRARY_SETTINGS_VERSION);
    assert!(raw["presentation"]["skill_headings"].is_array());
    assert!(raw["scoring"]["stop_terms"].is_array());
    assert_eq!(
        raw["rules"]["umbrella_clouds"],
        json!(["aws", "azure", "gcp"])
    );
    assert_eq!(db.get_settings().unwrap(), migrated);
}

#[test]
fn db_open_persists_settings_migration() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lib.db");
    {
        let db = Db::open(&path).unwrap();
        put_raw_settings(&db, v1_fixture());
    }
    let db = Db::open(&path).unwrap();
    assert!(
        db.migration_warnings().is_empty(),
        "{:?}",
        db.migration_warnings()
    );
    assert_eq!(
        stored_raw(&db)["settings_version"],
        LIBRARY_SETTINGS_VERSION
    );
}

#[test]
fn migrated_settings_build_same_headings_before_and_after() {
    // "Before": the old implicit default presentation (five tech headings).
    let before = PresentationSettings {
        skill_headings: SKILL_HEADINGS.iter().map(|s| s.to_string()).collect(),
        ..PresentationSettings::default()
    };
    let db = Db::open_in_memory().unwrap();
    put_raw_settings(&db, v1_fixture());
    let after = db.get_settings().unwrap().presentation;
    assert_eq!(after.skill_headings, before.skill_headings);

    let overrides = PresentationOverrides::default();
    let skills = [
        skill("skills/lang/rust", "Rust", Some("languages"), "skill"),
        skill("tools/git", "Git", Some("developer-tools"), "tool"),
        skill("skills/lib/react", "React", Some("frameworks"), "skill"),
        skill(
            "skills/db/postgres",
            "PostgreSQL",
            Some("databases"),
            "skill",
        ),
        skill("skills/misc/ml", "Machine Learning", Some("ai-ml"), "skill"),
        skill("skills/plain", "Plain", None, "skill"),
    ];
    for s in &skills {
        // `before` needs the same category_map the fixture carries to be comparable.
        let mut before = before.clone();
        before.category_map = after.category_map.clone();
        assert_eq!(
            resolve_skill_heading(s, &overrides, &before),
            resolve_skill_heading(s, &overrides, &after),
            "heading drift for {}",
            s.id
        );
    }
    assert_eq!(
        resolve_skill_heading(&skills[0], &overrides, &after),
        "Languages"
    );
    assert_eq!(
        resolve_skill_heading(&skills[4], &overrides, &after),
        "Other"
    );
    // A brand-new library flattens everything onto "Skills".
    let fresh = Db::open_in_memory()
        .unwrap()
        .get_settings()
        .unwrap()
        .presentation;
    assert_eq!(
        resolve_skill_heading(&skills[0], &overrides, &fresh),
        "Skills"
    );
}

#[test]
fn explicit_values_survive_and_incomplete_current_version_is_filled() {
    let db = Db::open_in_memory().unwrap();
    // Explicit custom headings / empty stop terms / empty umbrella on an old version stay put.
    put_raw_settings(
        &db,
        json!({
            "settings_version": 1,
            "presentation": { "skill_headings": ["Core", "Other"] },
            "scoring": { "stop_terms": [] },
            "rules": { "umbrella_clouds": [] }
        }),
    );
    let s = db.get_settings().unwrap();
    assert_eq!(s.presentation.skill_headings, vec!["Core", "Other"]);
    assert!(s.scoring.stop_terms.is_empty());
    assert!(s.rules.umbrella_clouds.is_empty());
    assert_eq!(s.settings_version, LIBRARY_SETTINGS_VERSION);

    // Even a current-version row with a missing key is treated as incomplete (v1 semantics).
    put_raw_settings(
        &db,
        json!({
            "settings_version": LIBRARY_SETTINGS_VERSION,
            "presentation": { "skill_headings": ["Skills"] },
            "scoring": {},
            "rules": {}
        }),
    );
    let s = db.get_settings().unwrap();
    assert_eq!(s.presentation.skill_headings, vec!["Skills"]);
    assert!(s.scoring.stop_terms.iter().any(|t| t == "software"));
    assert_eq!(s.rules.umbrella_clouds.len(), 3);

    // A complete current-version round-trip is not rewritten.
    let complete = LibrarySettings::default();
    db.upsert_settings(&complete).unwrap();
    assert_eq!(db.get_settings().unwrap(), complete);
    assert!(db.get_settings().unwrap().rules.umbrella_clouds.is_empty());
}

#[test]
fn future_settings_versions_still_rejected() {
    let db = Db::open_in_memory().unwrap();
    put_raw_settings(
        &db,
        json!({ "settings_version": LIBRARY_SETTINGS_VERSION + 1 }),
    );
    assert!(db.get_settings().is_err());
}

#[test]
fn old_library_bundles_import_with_previous_defaults() {
    let bundle: LibraryBundle = serde_json::from_value(json!({
        "format_version": 1,
        "settings": v1_fixture()
    }))
    .unwrap();
    let settings = bundle.settings.as_ref().unwrap();
    assert_eq!(settings.settings_version, LIBRARY_SETTINGS_VERSION);
    assert_eq!(settings.presentation.skill_headings.len(), 5);
    assert_eq!(settings.rules.umbrella_clouds.len(), 3);

    let db = Db::open_in_memory().unwrap();
    db.import_library_bundle(&bundle, ImportMode::Replace, None)
        .unwrap();
    let loaded = db.get_settings().unwrap();
    assert_eq!(loaded.presentation.skill_headings.len(), 5);
    assert_eq!(loaded.presentation.min_skills, 8);
}

#[test]
fn resume_edit_sets_and_clears_field_overrides() {
    use crate::api::{App, Request, SCHEMA_VERSION};

    let mut app = App {
        db: Db::open_in_memory().unwrap(),
    };
    app.db
        .upsert_job(Job {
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
    app.db
        .upsert_selection(Selection {
            id: "selection/s".into(),
            job_id: "job/j".into(),
            label: None,
            page_target: 1.0,
            included: Included::default(),
            score_snapshot: None,
            presentation: PresentationOverrides::default(),
            created_at: String::new(),
            updated_at: String::new(),
            confirmed_skills: None,
        })
        .unwrap();
    let mut edit = |target: &str, field: &str, text: Option<&str>| {
        let mut params = json!({
            "selection_id": "selection/s",
            "target": target,
            "scope": "once",
            "field": field,
        });
        if let Some(t) = text {
            params["text"] = json!(t);
        }
        app.handle(Request {
            schema_version: SCHEMA_VERSION,
            id: None,
            command: "resume.edit".into(),
            params,
        })
    };

    let out = edit(
        "education/bs/graduation",
        "field_override",
        Some(" Dec 2028 "),
    )
    .unwrap();
    assert_eq!(
        out["selection"]["presentation"]["fields"]["education/bs/graduation"],
        "Dec 2028"
    );
    assert!(edit("experience/x/title", "field_override", Some("x")).is_err());
    assert!(edit("education/bs/graduation", "field_override", None).is_err());
    let out = edit("education/bs/graduation", "clear_field_override", None).unwrap();
    assert!(out["selection"]["presentation"].get("fields").is_none());
}
