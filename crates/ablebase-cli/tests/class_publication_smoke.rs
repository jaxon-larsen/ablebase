use ablebase_core::db::Db;
use ablebase_core::models::{Bullet, Class, Job, Profile, Publication};
use ablebase_core::scoring::score_job;
use ablebase_optimize::pack_job;
use ablebase_render::{preview_docx, render_selection};
use serde_json::json;

#[test]
fn class_and_publication_score_pack_and_render_with_exclude_and_general_mode() {
    std::env::set_var("ABLEBASE_LEXICAL_ONLY", "1");

    let db = Db::open_in_memory().expect("open in-memory db");
    db.upsert_profile(Profile {
        id: "profile".into(),
        full_name: "Ada Lovelace".into(),
        headline: Some("Systems & Data Researcher".into()),
        email: Some("ada@example.com".into()),
        phone: None,
        location: Some("Orem, UT".into()),
        links: json!({}),
        summary: None,
        updated_at: String::new(),
    })
    .unwrap();

    db.upsert_publication(Publication {
        id: "publications/vector-paper".into(),
        title: "Filtered Vector Retrieval at Scale".into(),
        pub_type: Some("paper".into()),
        venue: Some("Undergraduate Research Symposium".into()),
        date: Some("2026-04".into()),
        url: Some("https://example.com/paper".into()),
        coauthors: vec!["Ada Lovelace".into(), "Grace Hopper".into()],
        notes: Some("Evaluated HNSW graph filtering in Rust.".into()),
        keywords: vec!["rust".into(), "hnsw".into(), "retrieval".into()],
        tags: vec![],
        exclude: false,
        exclude_from_portfolio: None,
        sort_hint: 0,
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();

    db.upsert_bullet(Bullet {
        id: "publications/vector-paper:0".into(),
        entity_id: "publications/vector-paper".into(),
        entity_kind: "publication".into(),
        position: 0,
        text: "Benchmarked Rust HNSW vector retrieval across filtered datasets.".into(),
        exclude: false,
        exclude_from_portfolio: None,
    })
    .unwrap();

    db.upsert_class(Class {
        id: "classes/cs3520".into(),
        code: "CS 3520".into(),
        name: "Database Theory".into(),
        semester: Some("Fall 2025".into()),
        institution: Some("Example University".into()),
        notes: Some("Relational algebra, indexing, query planning.".into()),
        keywords: vec!["sql".into(), "indexing".into(), "databases".into()],
        tags: vec![],
        exclude: false,
        exclude_from_portfolio: None,
        sort_hint: 0,
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();

    db.upsert_class(Class {
        id: "classes/hidden-course".into(),
        code: "CS 0000".into(),
        name: "Excluded Databases Seminar".into(),
        semester: None,
        institution: None,
        notes: None,
        keywords: vec!["sql".into(), "databases".into(), "rust".into()],
        tags: vec![],
        exclude: true,
        exclude_from_portfolio: None,
        sort_hint: 0,
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();

    let mut retrieval_course = db.get_class("classes/cs3520").unwrap();
    retrieval_course.id = "classes/cs4620".into();
    retrieval_course.code = "CS 4620".into();
    retrieval_course.name = "Vector Retrieval".into();
    db.upsert_class(retrieval_course).unwrap();

    db.upsert_job(Job {
        id: "job/systems".into(),
        title: Some("Systems Engineer".into()),
        company: Some("Example Corp".into()),
        source_url: None,
        jd_text: "Required: Rust, SQL databases, indexing, and HNSW vector retrieval.".into(),
        mode: "job".into(),
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();

    let scores = score_job(&db, "job/systems").expect("score_job");
    assert!(scores
        .entity_scores
        .contains_key("publications/vector-paper"));
    assert!(scores
        .bullet_scores
        .contains_key("publications/vector-paper:0"));
    assert!(scores.entity_scores.contains_key("classes/cs3520"));
    assert!(!scores.entity_scores.contains_key("classes/hidden-course"));

    let packed =
        pack_job(&db, "job/systems", 1.0, Some("selection/job/systems")).expect("pack_job");
    assert!(packed
        .included
        .entities
        .contains(&"publications/vector-paper".to_string()));
    assert!(packed
        .included
        .bullets
        .contains(&"publications/vector-paper:0".to_string()));
    assert!(packed
        .included
        .entities
        .contains(&"classes/cs3520".to_string()));
    assert!(!packed
        .included
        .entities
        .contains(&"classes/hidden-course".to_string()));

    let out_dir = tempfile::tempdir().expect("tempdir");
    let rendered =
        render_selection(&db, "selection/job/systems", out_dir.path()).expect("render_selection");
    assert_eq!(rendered.page_count, 1);
    assert!(rendered.pdf_bytes > 0);
    let doc_map_json = serde_json::to_string(&rendered.document_map).unwrap();
    assert!(doc_map_json.contains("publications/vector-paper"));
    assert!(doc_map_json.contains("classes/cs3520"));

    let word = preview_docx(&db, "selection/job/systems").expect("Word preview");
    let class_rows: Vec<_> = word
        .paragraphs
        .iter()
        .filter(|paragraph| {
            paragraph.runs.iter().any(|run| {
                run.block_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("classes/"))
            })
        })
        .collect();
    assert_eq!(class_rows.len(), 1, "classes should share a Word paragraph");
    let row_text: String = class_rows[0]
        .runs
        .iter()
        .map(|run| run.text.as_str())
        .collect();
    assert_eq!(
        row_text,
        "CS 3520: Database Theory, CS 4620: Vector Retrieval"
    );
    let editable_classes: Vec<_> = word
        .document_map
        .iter()
        .filter(|block| block.section == "classes" && block.kind == "entity")
        .map(|block| (block.id.as_str(), block.text.as_str()))
        .collect();
    assert_eq!(
        editable_classes,
        vec![
            ("classes/cs3520", "Database Theory"),
            ("classes/cs4620", "Vector Retrieval"),
        ]
    );

    // General mode scores non-excluded classes and publications uniformly and still omits excluded ones.
    db.upsert_job(Job {
        id: "job/general".into(),
        title: Some("General Resume".into()),
        company: None,
        source_url: None,
        jd_text: String::new(),
        mode: "general".into(),
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();
    let general_scores = score_job(&db, "job/general").expect("score general");
    let pub_score = general_scores
        .entity_scores
        .get("publications/vector-paper")
        .copied()
        .unwrap_or(0.0);
    let cls_score = general_scores
        .entity_scores
        .get("classes/cs3520")
        .copied()
        .unwrap_or(0.0);
    assert!((0.1..=1.0).contains(&pub_score) && pub_score > 0.1);
    assert!((0.1..=1.0).contains(&cls_score) && cls_score > 0.1);
    assert!(!general_scores
        .entity_scores
        .contains_key("classes/hidden-course"));
}
