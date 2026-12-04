//! Demo seed → pack → render → assert page_count (CI-safe; lexical-only).

use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::Command;

use ablebase_core::{
    App, Db, Density, LibrarySettings, PaperSize, Request, ResumeFileKind,
};
use ablebase_optimize::{collect_omitted_required_skills, pack_job_with_options, PackOptions};
use tempfile::tempdir;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn demo_app(db: Db) -> App {
    let mut app = App { db };
    let seed = fs::read_to_string(workspace_root().join("fixtures/demo/seed.jsonl"))
        .expect("read demo fixture");
    for line in seed.lines().filter(|line| !line.trim().is_empty()) {
        app.handle(serde_json::from_str::<Request>(line).expect("parse demo request"))
            .expect("seed demo database");
    }
    app
}

#[test]
fn demo_pack_render_is_one_page() {
    // Keep CI offline and free of ONNX Runtime / model downloads.
    std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");

    let app = demo_app(Db::open_in_memory().expect("open in-memory db"));

    let pack = ablebase_optimize::pack_job(&app.db, "job/demo-data-engineer", 1.0, None)
        .expect("pack demo job");
    assert!(
        !pack.included.bullets.is_empty(),
        "demo pack should include bullets"
    );
    assert!(
        !pack.included.skills.is_empty(),
        "demo pack should reserve skills"
    );

    let out = tempdir().expect("tempdir");
    let rendered =
        ablebase_render::render_selection(&app.db, "selection/job/demo-data-engineer", out.path())
            .expect("render demo selection");

    assert_eq!(
        rendered.page_count, 1,
        "demo persona must fit one page (got {} pages, {} bytes)",
        rendered.page_count, rendered.pdf_bytes
    );
    assert!(rendered.pdf_bytes > 1000, "PDF should not be empty");
    assert!(
        !rendered.document_map.is_empty(),
        "document map should list editable blocks"
    );
    assert!(rendered.document_map_path.is_file());

    let compact_id = "selection/compact-review";
    let compact = pack_job_with_options(
        &app.db,
        "job/demo-data-engineer",
        1.0,
        Some(compact_id),
        PackOptions {
            density: Some(Density::Compact),
            label: Some("Compact draft".into()),
            accept_matches: true,
            ..PackOptions::default()
        },
    )
    .expect("pack with draft layout");
    assert!(compact.budget_units > pack.budget_units);
    let mut draft = app
        .db
        .get_selection(compact_id)
        .expect("reopen compact draft");
    assert_eq!(draft.label.as_deref(), Some("Compact draft"));
    assert_eq!(draft.presentation.density, Some(Density::Compact));
    assert_eq!(
        app.db.get_settings().unwrap().render.density,
        Density::Standard
    );

    let compact_preview = ablebase_render::render_selection(&app.db, compact_id, out.path())
        .expect("render compact draft");
    let exported = out.path().join("compact.pdf");
    assert_eq!(
        ablebase_render::render_to_pdf_file(&app.db, compact_id, &exported).expect("save PDF"),
        compact_preview.page_count,
    );
    assert!(fs::read(exported).unwrap().starts_with(b"%PDF-"));

    draft.id = "selection/standard-review".into();
    draft.presentation.density = None;
    app.db
        .upsert_selection(draft)
        .expect("save matching standard draft");
    let standard_preview =
        ablebase_render::render_selection(&app.db, "selection/standard-review", out.path())
            .expect("render matching standard draft");
    assert_ne!(compact_preview.svg, standard_preview.svg);
}

#[test]
fn docx_cli_exports_the_reviewed_draft_as_editable_word_content() {
    std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");
    let out = tempdir().unwrap();
    let db_path = out.path().join("demo.db");
    let app = demo_app(Db::open(&db_path).unwrap());
    let selection_id = "selection/word-review";
    pack_job_with_options(
        &app.db,
        "job/demo-data-engineer",
        1.0,
        Some(selection_id),
        PackOptions {
            density: Some(Density::Compact),
            file_kind: Some(ResumeFileKind::Docx),
            accept_matches: true,
            ..PackOptions::default()
        },
    )
    .unwrap();
    let saved_bullet = "experience/northwind:0";
    let hidden_bullet = "experience/northwind:1";
    let mut selection = app.db.get_selection(selection_id).unwrap();
    selection.included.bullets = vec![saved_bullet.into(), hidden_bullet.into()];
    selection.presentation.hidden.push(hidden_bullet.into());
    selection.presentation.text.insert(
        saved_bullet.into(),
        "Built Python <ETL> & reviewed Café data".into(),
    );
    app.db.upsert_selection(selection).unwrap();
    let mut settings = app.db.get_settings().unwrap();
    settings.render.paper_size = PaperSize::A4;
    settings
        .presentation
        .section_titles
        .insert("experience".into(), "Selected Research & Work".into());
    app.db.upsert_settings(&settings).unwrap();
    assert_eq!(
        app.db
            .get_selection(selection_id)
            .unwrap()
            .presentation
            .file_kind,
        Some(ResumeFileKind::Docx)
    );
    let preview = ablebase_render::preview_docx(&app.db, selection_id).unwrap();
    assert_eq!(preview.density, Density::Compact);
    assert!(preview.document_map.iter().any(|b| b.id == saved_bullet));
    assert!(preview.document_map.iter().all(|b| b.id != hidden_bullet));
    drop(app);

    let rendered = Command::new(env!("CARGO_BIN_EXE_ablebase"))
        .args([
            "render",
            "--selection",
            selection_id,
            "--format",
            "docx",
            "--db",
        ])
        .arg(&db_path)
        .arg("--out")
        .arg(out.path())
        .output()
        .unwrap();
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let envelope: serde_json::Value = serde_json::from_slice(&rendered.stdout).unwrap();
    let path = envelope["result"]["docx_path"].as_str().unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut part = |name| {
        let mut xml = String::new();
        zip.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
        xml
    };
    let document = part("word/document.xml");
    assert!(document.contains("Selected Research &amp; Work"));
    assert!(document.contains("Built Python &lt;ETL&gt; &amp; reviewed Café data"));
    assert!(!document.contains("Cut dashboard query latency"));
    assert!(document.contains("Northwind Analytics · Remote · Jun 2025 – Aug 2025"));
    assert!(document.contains("<w:numPr>"));
    assert!(document.contains(r#"w:w="11906" w:h="16838""#));
    let rels = part("word/_rels/document.xml.rels");
    assert!(rels.contains("https://github.com/alex-rivera-demo"));
    assert!(part("word/styles.xml").contains(r#"w:styleId="Heading1""#));
}

#[test]
fn paired_posting_layout_education_methods_density_general_and_omitted_skills() {
    std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");

    let dir = tempdir().unwrap();
    let db_path = dir.path().join("paired.db");
    let mut app = App {
        db: Db::open(&db_path).unwrap(),
    };
    let mut settings = LibrarySettings::preset("tech-starter").unwrap();
    settings.rules.require_evidence = true;
    settings.rules.min_course_number = Some(3000);
    settings.rules.enforce_rules = true;
    app.db.upsert_settings(&settings).unwrap();

    // Profile + in-progress Education (GPA + Expected graduation)
    app.handle(Request {
        schema_version: ablebase_core::SCHEMA_VERSION,
        id: None,
        command: "entity.upsert".into(),
        params: serde_json::json!({
            "kind": "profile",
            "entity": {
                "id": "profile",
                "full_name": "Alex Rivera",
                "email": "alex@example.com",
                "links": { "github": "https://github.com/alex-rivera-demo" }
            }
        }),
    })
    .unwrap();
    app.handle(Request {
        schema_version: ablebase_core::SCHEMA_VERSION,
        id: None,
        command: "entity.upsert".into(),
        params: serde_json::json!({
            "kind": "education",
            "entity": {
                "id": "education/bs-cs",
                "institution": "State University",
                "location": "Test City, ST",
                "degree": "B.S. Computer Science",
                "gpa": "3.85 / 4.0",
                "graduation": "May 2027",
                "status": "in-progress"
            }
        }),
    })
    .unwrap();

    // Experience + Project (with URL + multiple bullets) + <3000 class with bullet
    app.handle(Request {
        schema_version: ablebase_core::SCHEMA_VERSION,
        id: None,
        command: "entity.upsert".into(),
        params: serde_json::json!({
            "kind": "experience",
            "entity": {
                "id": "experience/intern",
                "title": "Software Intern",
                "organization": "Acme Systems",
                "location": "Remote",
                "start_date": "2025-05",
                "end_date": "present",
                "keywords": ["python", "docker", "linux", "ci/cd", "pytest", "sql"]
            }
        }),
    })
    .unwrap();
    for (idx, text) in [
        "Built automated Python and Pytest test suites for container verification pipelines.",
        "Maintained Linux CI/CD build runners and Docker regression harnesses.",
        "Automated SQL telemetry validation across staging environments.",
        "Reduced flaky integration test runtime by isolating container networks.",
    ]
    .into_iter()
    .enumerate()
    {
        app.handle(Request {
            schema_version: ablebase_core::SCHEMA_VERSION,
            id: None,
            command: "entity.upsert".into(),
            params: serde_json::json!({
                "kind": "bullet",
                "entity": {
                    "id": format!("experience/intern:{idx}"),
                    "entity_id": "experience/intern",
                    "entity_kind": "experience",
                    "position": idx,
                    "text": text
                }
            }),
        })
        .unwrap();
    }

    app.handle(Request {
        schema_version: ablebase_core::SCHEMA_VERSION,
        id: None,
        command: "entity.upsert".into(),
        params: serde_json::json!({
            "kind": "project",
            "entity": {
                "id": "projects/telemetry",
                "name": "Telemetry Inspector",
                "project_type": "tool",
                "date": "2025",
                "url": "https://example.com/telemetry",
                "keywords": ["python", "docker"]
            }
        }),
    })
    .unwrap();
    app.handle(Request {
        schema_version: ablebase_core::SCHEMA_VERSION,
        id: None,
        command: "entity.upsert".into(),
        params: serde_json::json!({
            "kind": "bullet",
            "entity": {
                "id": "projects/telemetry:0",
                "entity_id": "projects/telemetry",
                "entity_kind": "project",
                "position": 0,
                "text": "Built REST API diagnostics dashboard with automated container checks."
            }
        }),
    })
    .unwrap();

    // < 3000 class that has a bullet in DB (regression for lower-division headroom leak)
    app.handle(Request {
        schema_version: ablebase_core::SCHEMA_VERSION,
        id: None,
        command: "entity.upsert".into(),
        params: serde_json::json!({
            "kind": "class",
            "entity": {
                "id": "classes/cs2600",
                "code": "CS 2100",
                "name": "Intro Algorithms",
                "institution": "State University"
            }
        }),
    })
    .unwrap();
    app.handle(Request {
        schema_version: ablebase_core::SCHEMA_VERSION,
        id: None,
        command: "entity.upsert".into(),
        params: serde_json::json!({
            "kind": "bullet",
            "entity": {
                "id": "classes/cs2600:0",
                "entity_id": "classes/cs2600",
                "entity_kind": "class",
                "position": 0,
                "text": "Completed discrete math proofs and combinatorics labs."
            }
        }),
    })
    .unwrap();

    // Seed 14 backed skills + 1 method under category="devops" + 1 unbacked required skill
    let backed_skills = [
        ("skills/languages/python", "Python", "languages", "skill"),
        ("skills/languages/sql", "SQL", "languages", "skill"),
        ("skills/languages/bash", "Bash", "languages", "skill"),
        ("skills/languages/go", "Go", "languages", "skill"),
        ("skills/libraries/pytest", "Pytest", "libraries", "skill"),
        ("skills/libraries/fastapi", "FastAPI", "libraries", "skill"),
        ("skills/libraries/pydantic", "Pydantic", "libraries", "skill"),
        ("skills/tools/docker", "Docker", "tools", "tool"),
        ("skills/tools/linux", "Linux", "tools", "tool"),
        ("skills/tools/git", "Git", "tools", "tool"),
        ("skills/devops/cicd", "CI/CD", "devops", "skill"),
        (
            "skills/testing/unit-testing",
            "Unit Testing",
            "testing",
            "skill",
        ),
        (
            "skills/testing/integration-testing",
            "Integration Testing",
            "testing",
            "skill",
        ),
        (
            "skills/cloud/aws",
            "AWS",
            "cloud",
            "tool",
        ),
    ];
    for (id, name, cat, kind) in backed_skills {
        app.handle(Request {
            schema_version: ablebase_core::SCHEMA_VERSION,
            id: None,
            command: "entity.upsert".into(),
            params: serde_json::json!({
                "kind": "skill",
                "entity": {
                    "id": id,
                    "name": name,
                    "category": cat,
                    "skill_kind": kind,
                    "years": 2.0,
                    "started": "2024"
                }
            }),
        })
        .unwrap();
        app.handle(Request {
            schema_version: ablebase_core::SCHEMA_VERSION,
            id: None,
            command: "link.upsert".into(),
            params: serde_json::json!({
                "from_id": id,
                "to_id": "experience/intern",
                "rel": "skills"
            }),
        })
        .unwrap();
    }
    app.handle(Request {
        schema_version: ablebase_core::SCHEMA_VERSION,
        id: None,
        command: "entity.upsert".into(),
        params: serde_json::json!({
            "kind": "skill",
            "entity": {
                "id": "skills/cloud/kubernetes",
                "name": "Kubernetes",
                "category": "tools",
                "skill_kind": "tool"
            }
        }),
    })
    .unwrap();

    // Job with required skills including unbacked Kubernetes + Python + CI/CD
    app.handle(Request {
        schema_version: ablebase_core::SCHEMA_VERSION,
        id: None,
        command: "job.upsert".into(),
        params: serde_json::json!({
            "job": {
                "id": "job/test-eng",
                "title": "Software Test Engineering Intern",
                "company": "Aerospace Corp",
                "jd_text": "Requirements: Python, SQL, Bash, Go, Pytest, FastAPI, Pydantic, \
                            Docker, Linux, Git, CI/CD, Unit Testing, Integration Testing, \
                            Amazon Web Services, Kubernetes.",
                "mode": "job"
            }
        }),
    })
    .unwrap();

    // Verify omitted_required_skills (post-pack, via build helper) catches unbacked Kubernetes
    // + presentation min/max skills keeps count in range.
    let compact_pack = pack_job_with_options(
        &app.db,
        "job/test-eng",
        1.0,
        None,
        PackOptions {
            density: Some(Density::Compact),
            accept_matches: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        compact_pack.included.skills.len() >= 10 && compact_pack.included.skills.len() <= 16,
        "compact density should keep skills within bounded range 10..=16, got {}",
        compact_pack.included.skills.len()
    );
    let settings = app.db.get_settings().unwrap();
    let sel = app.db.get_selection("selection/job/test-eng").unwrap();
    let rule_ctx =
        ablebase_core::validate::RuleContext::load(&app.db, &settings, &sel.presentation).unwrap();
    let required = sel
        .score_snapshot
        .as_ref()
        .and_then(|v| serde_json::from_value::<ablebase_core::models::ScoreResult>(v.clone()).ok())
        .map(|s| s.required_skills)
        .unwrap_or_default();
    let omitted = collect_omitted_required_skills(
        &required,
        &compact_pack.included.skills,
        &sel.presentation.hidden,
        &compact_pack.dropped,
        &[],
        &rule_ctx,
    );
    assert!(
        !required.is_empty(),
        "expected JD-required skills in score snapshot; got none"
    );
    assert!(
        !compact_pack
            .included
            .skills
            .iter()
            .any(|id| id == "skills/cloud/kubernetes"),
        "unbacked Kubernetes should not be packed when require_evidence is on; included={:?}",
        compact_pack.included.skills
    );
    assert!(
        omitted.iter().any(|s| s.id == "skills/cloud/kubernetes" || s.name == "Kubernetes")
            || compact_pack
                .dropped
                .iter()
                .any(|d| d.id == "skills/cloud/kubernetes"),
        "expected Kubernetes omitted or dropped; required={required:?} omitted={omitted:?} dropped={:?}",
        compact_pack.dropped
    );

    // Check rendered PDF (1 page) + DOCX (education Expected/GPA, devops method -> Other, inline project links)
    let out = tempdir().unwrap();
    let pdf_rendered =
        ablebase_render::render_selection(&app.db, "selection/job/test-eng", out.path()).unwrap();
    assert_eq!(pdf_rendered.page_count, 1);

    let rendered_docx = Command::new(env!("CARGO_BIN_EXE_ablebase"))
        .args([
            "render",
            "--selection",
            "selection/job/test-eng",
            "--format",
            "docx",
            "--db",
        ])
        .arg(&db_path)
        .arg("--out")
        .arg(out.path())
        .output()
        .unwrap();
    assert!(
        rendered_docx.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered_docx.stderr)
    );
    let docx_env: serde_json::Value = serde_json::from_slice(&rendered_docx.stdout).unwrap();
    let docx_path = docx_env["result"]["docx_path"].as_str().unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(docx_path).unwrap()).unwrap();
    let mut document_xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut document_xml)
        .unwrap();
    let mut rels_xml = String::new();
    zip.by_name("word/_rels/document.xml.rels")
        .unwrap()
        .read_to_string(&mut rels_xml)
        .unwrap();
    assert!(document_xml.contains("Expected May 2027"));
    assert!(document_xml.contains("GPA: 3.85 / 4.0"));
    assert!(
        document_xml
            .split("</w:p>")
            .any(|p| p.contains("Other:") && p.contains("CI/CD")),
        "method skill (skill_kind='skill', category='devops') must render under Other:, not Tools:"
    );
    assert!(rels_xml.contains("https://example.com/telemetry"));
    assert!(
        document_xml.split("</w:p>").any(|p| {
            p.contains("<w:pStyle w:val=\"ResumeEntry\"/>")
                && p.contains("Telemetry Inspector")
                && p.contains("<w:hyperlink ")
        }),
        "DOCX project entry should render title and inline hyperlink on the same ResumeEntry paragraph"
    );
    assert!(
        !document_xml
            .split("</w:p>")
            .any(|p| p.contains("<w:pStyle w:val=\"ResumeDetail\"/>")
                && p.contains("<w:hyperlink ")),
        "DOCX project link should be inline on ResumeEntry, not on a separate ResumeDetail paragraph"
    );

    // Comprehensive/general mode with enforce_rules passes cleanly without leaking <3000 class bullets
    let gen_pack = Command::new(env!("CARGO_BIN_EXE_ablebase"))
        .args(["pack", "--general", "--enforce-rules", "--db"])
        .arg(&db_path)
        .output()
        .unwrap();
    assert!(
        gen_pack.status.success(),
        "{}",
        String::from_utf8_lossy(&gen_pack.stderr)
    );
    let val_out = Command::new(env!("CARGO_BIN_EXE_ablebase"))
        .args([
            "validate",
            "--selection",
            "selection/job/general",
            "--db",
        ])
        .arg(&db_path)
        .output()
        .unwrap();
    assert!(val_out.status.success());
    let val_json: serde_json::Value = serde_json::from_slice(&val_out.stdout).unwrap();
    assert_eq!(val_json["result"]["ok"], true, "{val_json}");
    assert_eq!(val_json["result"]["errors"], serde_json::json!([]), "{val_json}");
}
