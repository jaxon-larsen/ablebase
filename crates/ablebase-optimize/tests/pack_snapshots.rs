//! Range-based golden snapshots for score + pack (docs/scoring.md, docs/packer.md).
//!
//! The library is a small synthetic SQLite DB (no personal data). Assertions are ranges /
//! membership rather than exact score vectors, so tuning weights does not churn the tests.
//!
//! Most cases force lexical ranking for CI determinism (no ONNX Runtime /
//! model download), so `embedding_model` must be `None`. The opt-in hybrid golden exercises
//! an already populated cache and forces semantic scoring.

use std::collections::HashSet;

use ablebase_core::models::{Bullet, EntityLink, Experience, Job, LibrarySettings, Project, Skill};
use ablebase_core::scoring::score_job;
// Hold the desired scoring override for the whole test body.
use ablebase_core::test_env::{fail_embeddings_guard, hybrid_embeddings_guard, lexical_only_guard};
use ablebase_core::Db;
use ablebase_optimize::{pack_job, PackOutput};

const JD_DENSE: &str = include_str!("fixtures/jd_dense.txt");
const JD_SPARSE: &str = include_str!("fixtures/jd_sparse.txt");
const JD_PREFERRED: &str = include_str!("fixtures/jd_preferred.txt");
const JD_REQUIREMENTS_LINE: &str = include_str!("fixtures/jd_requirements_line.txt");
const JD_GENERAL_OPS: &str = include_str!("fixtures/jd_general_ops.txt");

const SK_PYTHON: &str = "skills/languages/python";
const SK_PYTEST: &str = "skills/tools/pytest";
const SK_JS: &str = "skills/languages/javascript";
const SK_AWS: &str = "skills/platforms/aws";
const EXP_ACME: &str = "experience/acme-intern";
const PROJ_CARD_SET: &str = "projects/sample-alpha";
const PROJ_GOOD: &str = "projects/good-project";

const MIN_SKILLS: usize = 2;
const MAX_SKILLS: usize = 4;

fn skill(id: &str, name: &str, category: &str, keywords: &[&str]) -> Skill {
    Skill {
        id: id.into(),
        name: name.into(),
        category: Some(category.into()),
        skill_kind: "skill".into(),
        years: Some(2.0),
        started: Some("2023".into()),
        notes: None,
        keywords: keywords.iter().map(|s| (*s).to_string()).collect(),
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

fn project(id: &str, name: &str, keywords: &[&str], exclude: bool) -> Project {
    Project {
        id: id.into(),
        name: name.into(),
        project_type: None,
        status: None,
        date: Some("2025".into()),
        url: None,
        github: None,
        notes: None,
        keywords: keywords.iter().map(|s| (*s).to_string()).collect(),
        tags: vec![],
        exclude,
        exclude_from_portfolio: None,
        sort_hint: 0,
        created_at: String::new(),
        updated_at: String::new(),
    }
}

fn bullet(entity_id: &str, kind: &str, position: i64, text: &str) -> Bullet {
    Bullet {
        id: format!("{entity_id}:{position}"),
        entity_id: entity_id.into(),
        entity_kind: kind.into(),
        position,
        text: text.into(),
        exclude: false,
        exclude_from_portfolio: None,
    }
}

fn link(from: &str, to: &str) -> EntityLink {
    EntityLink {
        from_id: from.into(),
        to_id: to.into(),
        rel: "skills".into(),
    }
}

/// Synthetic in-memory library: 4 skills, 1 experience, 2 projects (one flagged `exclude`).
fn fixture_db() -> Db {
    let db = Db::open_in_memory().unwrap();

    let mut settings = LibrarySettings::preset("tech-starter").unwrap();
    settings.presentation.min_skills = MIN_SKILLS;
    settings.presentation.max_skills = Some(MAX_SKILLS);
    db.upsert_settings(&settings).unwrap();

    db.upsert_skill(skill(SK_PYTHON, "Python", "languages", &["scripting"]))
        .unwrap();
    db.upsert_skill(skill(SK_PYTEST, "Pytest", "tools", &["automated testing"]))
        .unwrap();
    db.upsert_skill(skill(SK_JS, "JavaScript", "languages", &["frontend"]))
        .unwrap();
    db.upsert_skill(skill(SK_AWS, "AWS", "platforms", &["cloud"]))
        .unwrap();

    db.upsert_experience(Experience {
        id: EXP_ACME.into(),
        title: "Software Intern".into(),
        organization: "Acme Labs".into(),
        location: None,
        start_date: Some("2024-06".into()),
        end_date: Some("2024-08".into()),
        employment_type: None,
        notes: None,
        keywords: vec!["python".into(), "pytest".into(), "cloud".into()],
        tags: vec![],
        exclude: false,
        exclude_from_portfolio: None,
        sort_hint: 0,
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();
    db.upsert_bullet(bullet(
        EXP_ACME,
        "experience",
        0,
        "Wrote Python tooling and Pytest suites for an internal service",
    ))
    .unwrap();
    db.upsert_bullet(bullet(
        EXP_ACME,
        "experience",
        1,
        "Helped migrate a service to AWS and a JavaScript dashboard",
    ))
    .unwrap();

    // Flagged `exclude` even though its keywords match the dense JD: the flag must win.
    db.upsert_project(project(
        PROJ_CARD_SET,
        "Sample Alpha Project",
        &["python", "pytest", "retrieval"],
        true,
    ))
    .unwrap();
    db.upsert_bullet(bullet(
        PROJ_CARD_SET,
        "project",
        0,
        "Built a Python retrieval pipeline over a demo catalog",
    ))
    .unwrap();

    db.upsert_project(project(
        PROJ_GOOD,
        "Good Project",
        &["python", "pytest"],
        false,
    ))
    .unwrap();
    db.upsert_bullet(bullet(
        PROJ_GOOD,
        "project",
        0,
        "Built a Python CLI with a Pytest regression suite",
    ))
    .unwrap();

    for (skill_id, to) in [
        (SK_PYTHON, EXP_ACME),
        (SK_PYTEST, EXP_ACME),
        (SK_JS, EXP_ACME),
        (SK_AWS, EXP_ACME),
        (SK_PYTHON, PROJ_GOOD),
        (SK_PYTEST, PROJ_GOOD),
    ] {
        db.upsert_entity_link(link(skill_id, to)).unwrap();
    }

    db
}

fn add_job(db: &Db, id: &str, jd: &str) {
    db.upsert_job(Job {
        id: id.into(),
        title: Some("Fixture".into()),
        company: None,
        source_url: None,
        jd_text: jd.into(),
        mode: "job".into(),
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();
}

fn assert_skill_range(out: &PackOutput) {
    let n = out.included.skills.len();
    assert!(
        (MIN_SKILLS..=MAX_SKILLS).contains(&n),
        "skill count {n} outside {MIN_SKILLS}..={MAX_SKILLS}: {:?}",
        out.included.skills
    );
}

fn ids(v: &[String]) -> HashSet<&str> {
    v.iter().map(String::as_str).collect()
}

#[test]
fn dense_jd_includes_named_skills_and_good_project() {
    let _env = lexical_only_guard();
    let db = fixture_db();
    add_job(&db, "job/dense", JD_DENSE);

    let scores = score_job(&db, "job/dense").unwrap();
    assert!(
        scores.embedding_model.is_none(),
        "lexical mode must not report an embedding model"
    );
    assert_eq!(scores.engine, "local-heuristic");
    for sid in [SK_PYTHON, SK_PYTEST] {
        assert!(
            scores.required_skills.iter().any(|s| s == sid),
            "{sid} should be a required skill: {:?}",
            scores.required_skills
        );
    }
    let best_other = scores
        .skill_scores
        .iter()
        .filter(|(id, _)| ![SK_PYTHON, SK_PYTEST].contains(&id.as_str()))
        .map(|(_, s)| *s)
        .fold(0.0_f32, f32::max);
    for sid in [SK_PYTHON, SK_PYTEST] {
        assert!(
            scores.skill_scores[sid] > best_other,
            "named skill {sid} must outrank unnamed skills: {:?}",
            scores.skill_scores
        );
    }

    let out = pack_job(&db, "job/dense", 1.0, None).unwrap();
    let skills = ids(&out.included.skills);
    let entities = ids(&out.included.entities);

    assert_skill_range(&out);
    for sid in [SK_PYTHON, SK_PYTEST] {
        assert!(skills.contains(sid), "must include {sid}: {skills:?}");
    }
    assert!(
        entities.contains(PROJ_GOOD),
        "must include Good Project: {entities:?}"
    );
    assert!(
        entities.contains(EXP_ACME),
        "must include experience: {entities:?}"
    );

    assert!(
        !entities.contains(PROJ_CARD_SET),
        "excluded Sample Alpha Project must not be packed: {entities:?}"
    );
    assert!(
        !out.included
            .bullets
            .iter()
            .any(|b| b.starts_with(PROJ_CARD_SET)),
        "excluded project bullets must not be packed: {:?}",
        out.included.bullets
    );
    assert!(out.used_units <= out.budget_units + 0.01);
}

#[test]
fn sparse_jd_keeps_skill_range_and_exclusions() {
    let _env = lexical_only_guard();
    let db = fixture_db();
    add_job(&db, "job/sparse", JD_SPARSE);

    let scores = score_job(&db, "job/sparse").unwrap();
    assert!(
        scores.embedding_model.is_none(),
        "lexical mode: no embedding model"
    );
    assert!(
        !scores.skill_scores.contains_key(PROJ_CARD_SET)
            && !scores.entity_scores.contains_key(PROJ_CARD_SET),
        "excluded project must not be scored"
    );

    let out = pack_job(&db, "job/sparse", 1.0, None).unwrap();
    let skills = ids(&out.included.skills);
    let entities = ids(&out.included.entities);

    assert!(
        out.included.skills.is_empty(),
        "accepting no matches must not expand the selection"
    );
    assert!(
        !skills.contains(SK_AWS),
        "cloud wording alone cannot confirm AWS"
    );
    assert!(
        !entities.contains(PROJ_CARD_SET),
        "excluded Sample Alpha Project must not be packed: {entities:?}"
    );
    assert!(out.used_units <= out.budget_units + 0.01);
}

#[test]
fn pack_is_deterministic_in_lexical_mode() {
    let _env = lexical_only_guard();
    let db = fixture_db();
    add_job(&db, "job/dense", JD_DENSE);
    let a = pack_job(&db, "job/dense", 1.0, Some("selection/a")).unwrap();
    let b = pack_job(&db, "job/dense", 1.0, Some("selection/b")).unwrap();
    assert_eq!(a.included.skills, b.included.skills);
    assert_eq!(a.included.entities, b.included.entities);
    assert_eq!(a.included.bullets, b.included.bullets);
}

#[test]
fn preferred_jd_ranks_bonus_skills_without_required_list() {
    let _env = lexical_only_guard();
    let db = fixture_db();
    add_job(&db, "job/preferred", JD_PREFERRED);

    let scores = score_job(&db, "job/preferred").unwrap();
    assert!(
        scores.required_skills.is_empty(),
        "{:?}",
        scores.required_skills
    );
    assert!(
        scores.skill_scores.get(SK_JS).copied().unwrap_or(0.0)
            > scores.skill_scores.get(SK_PYTEST).copied().unwrap_or(0.0),
        "preferred JavaScript should outrank unmentioned Pytest: {:?}",
        scores.skill_scores
    );

    let out = pack_job(&db, "job/preferred", 1.0, None).unwrap();
    assert_skill_range(&out);
    assert!(
        ids(&out.included.skills).contains(SK_JS),
        "must include JavaScript: {:?}",
        out.included.skills
    );
}

#[test]
fn long_requirements_line_still_marks_named_skills_required() {
    let _env = lexical_only_guard();
    let db = fixture_db();
    add_job(&db, "job/req-line", JD_REQUIREMENTS_LINE);

    let scores = score_job(&db, "job/req-line").unwrap();
    for sid in [SK_PYTHON, SK_PYTEST] {
        assert!(
            scores.required_skills.iter().any(|s| s == sid),
            "{sid} should be required from the long Requirements: line: {:?}",
            scores.required_skills
        );
    }

    let out = pack_job(&db, "job/req-line", 1.0, None).unwrap();
    assert_skill_range(&out);
    let skills = ids(&out.included.skills);
    assert!(skills.contains(SK_PYTHON), "{skills:?}");
    assert!(skills.contains(SK_PYTEST), "{skills:?}");
}

#[test]
fn general_ops_jd_stays_within_skill_bounds_without_fake_requireds() {
    let _env = lexical_only_guard();
    let db = fixture_db();
    add_job(&db, "job/ops", JD_GENERAL_OPS);

    let scores = score_job(&db, "job/ops").unwrap();
    assert!(
        scores.required_skills.is_empty(),
        "soft ops JD must not invent required skills: {:?}",
        scores.required_skills
    );

    let out = pack_job(&db, "job/ops", 1.0, None).unwrap();
    assert!(
        out.included.skills.is_empty(),
        "accepting no matches must not expand the selection"
    );
    assert!(out.used_units <= out.budget_units + 0.01);
}

#[test]
fn one_page_general_includes_at_least_two_projects() {
    let _env = lexical_only_guard();
    let db = Db::open_in_memory().unwrap();
    let mut settings = LibrarySettings::preset("tech-starter").unwrap();
    settings.presentation.min_skills = 2;
    settings.presentation.max_skills = Some(4);
    db.upsert_settings(&settings).unwrap();

    db.upsert_skill(skill(SK_PYTHON, "Python", "languages", &[]))
        .unwrap();
    db.upsert_skill(skill(SK_PYTEST, "Pytest", "tools", &[]))
        .unwrap();

    db.upsert_experience(Experience {
        id: "experience/current".into(),
        title: "Current Role".into(),
        organization: "NowCo".into(),
        location: None,
        start_date: Some("2025-01".into()),
        end_date: Some("present".into()),
        employment_type: None,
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
    for position in 0..6 {
        db.upsert_bullet(bullet(
            "experience/current",
            "experience",
            position,
            &format!("Shipped feature {position} with measurable impact"),
        ))
        .unwrap();
    }

    for (id, name) in [("projects/alpha", "Alpha"), ("projects/beta", "Beta")] {
        db.upsert_project(project(id, name, &[], false)).unwrap();
        db.upsert_bullet(bullet(id, "project", 0, &format!("{name} outcome")))
            .unwrap();
    }

    db.upsert_job(Job {
        id: "job/general".into(),
        title: Some("General".into()),
        company: None,
        source_url: None,
        jd_text: String::new(),
        mode: "general".into(),
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();

    let out = pack_job(&db, "job/general", 1.0, None).unwrap();
    let projects: Vec<_> = out
        .included
        .entities
        .iter()
        .filter(|id| id.starts_with("projects/"))
        .collect();
    assert!(
        projects.len() >= 2,
        "1-page general must include â‰¥2 projects, got {:?}; bullets {:?}",
        projects,
        out.included.bullets
    );
}

/// Hybrid golden: exercises the cached ORT / model / checksum path.
#[test]
#[ignore = "requires a prepared Lightweight cross-encoder cache and ONNX Runtime"]
fn dense_jd_hybrid_embeddings_report_model_and_checksum() {
    let _env = hybrid_embeddings_guard();
    let db = fixture_db();
    add_job(&db, "job/dense-hybrid", JD_DENSE);

    let scores = score_job(&db, "job/dense-hybrid").unwrap_or_else(|e| {
        panic!("hybrid golden requires working embeddings (ORT + model): {e}");
    });
    assert!(
        scores.engine.starts_with("hybrid-"),
        "expected hybrid engine, got {}",
        scores.engine
    );
    assert!(
        scores
            .embedding_model
            .as_deref()
            .is_some_and(|m| !m.is_empty()),
        "hybrid score must record embedding_model"
    );
    assert!(
        scores
            .embedding_checksum
            .as_deref()
            .is_some_and(|c| c.len() == 64 && c.chars().all(|ch| ch.is_ascii_hexdigit())),
        "hybrid score must record a 64-hex embedding_checksum: {:?}",
        scores.embedding_checksum
    );
    for sid in [SK_PYTHON, SK_PYTEST] {
        assert!(
            scores.required_skills.iter().any(|s| s == sid),
            "{sid} should remain required under hybrid: {:?}",
            scores.required_skills
        );
    }

    let out = pack_job(&db, "job/dense-hybrid", 1.0, None).unwrap();
    assert_skill_range(&out);
}

/// A scoring lexical-fallback warning is copied onto the pack output, ahead of pack warnings.
#[test]
fn embedding_failure_warning_reaches_pack_output() {
    let _env = hybrid_embeddings_guard();
    let _fail = fail_embeddings_guard("onnxruntime not found");
    let db = fixture_db();
    add_job(&db, "job/dense-fallback", JD_DENSE);

    let out = pack_job(&db, "job/dense-fallback", 1.0, None)
        .expect("missing embeddings must not fail pack");
    assert!(
        out.warnings.first().is_some_and(|w| {
            w.contains("Lexical-only fallback") && w.contains("onnxruntime not found")
        }),
        "scoring warning must lead pack warnings: {:?}",
        out.warnings
    );
    assert_skill_range(&out);
}

#[test]
fn tailored_confirm_does_not_top_up_unconfirmed_skills_above_confirmed_set() {
    let _env = lexical_only_guard();
    let db = fixture_db();

    // Raise min_skills above the 2 skills matched by JD_DENSE (Python, Pytest) and give an
    // unconfirmed skill (AWS) a keyword hit so both auxiliary scoring and min_skills top-up
    // would pull it in unless restricted to confirmed skills.
    let mut settings = db.get_settings().unwrap();
    settings.presentation.min_skills = 4;
    settings.presentation.max_skills = Some(10);
    db.upsert_settings(&settings).unwrap();

    let mut aws = db.get_skill(SK_AWS).unwrap();
    aws.keywords = vec!["platform".into()];
    db.upsert_skill(aws).unwrap();

    add_job(&db, "job/dense-strict", JD_DENSE);
    let out = ablebase_optimize::pack_job_with_options(
        &db,
        "job/dense-strict",
        1.0,
        None,
        ablebase_optimize::PackOptions {
            accept_matches: true,
            ..Default::default()
        },
    )
    .unwrap();

    let skills = ids(&out.included.skills);
    assert_eq!(skills, HashSet::from([SK_PYTHON, SK_PYTEST]));
    assert!(
        out.warnings
            .iter()
            .any(|w| w.contains("Skills included: 2. Your minimum is 4.")
                && w.contains("Confirm more skills")),
        "expected transparent min_skills warning without injecting unconfirmed skills: {:?}",
        out.warnings
    );
}

#[test]
fn tailored_empty_confirmation_prints_no_unconfirmed_skills() {
    let _env = lexical_only_guard();
    let db = fixture_db();

    // `--skills=` confirms nothing: the confirmed set is empty (not "confirmation off"), so
    // neither matched skills nor the min_skills top-up may add anything that isn't pinned.
    let mut settings = db.get_settings().unwrap();
    settings.presentation.min_skills = 4;
    settings.presentation.max_skills = Some(10);
    db.upsert_settings(&settings).unwrap();

    add_job(&db, "job/dense-none", JD_DENSE);
    let out = ablebase_optimize::pack_job_with_options(
        &db,
        "job/dense-none",
        1.0,
        None,
        ablebase_optimize::PackOptions {
            confirmed_skills: Some(vec![]),
            ..Default::default()
        },
    )
    .unwrap();

    assert!(
        out.included.skills.is_empty(),
        "empty confirmation must not print unpinned skills: {:?}",
        out.included.skills
    );
    assert!(
        !out.warnings
            .iter()
            .any(|w| ablebase_core::builder::is_skill_warning(w)),
        "an explicit empty confirmation should not prompt for more skills: {:?}",
        out.warnings
    );
}
