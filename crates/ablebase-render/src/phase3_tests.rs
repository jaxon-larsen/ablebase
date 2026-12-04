//! Phase 3: per-resume field overrides and award/certification bullet rendering.

use ablebase_core::models::{
    Award, Bullet, Certification, Education, Included, LibrarySettings, PresentationOverrides,
    Profile,
};
use ablebase_core::Db;

use crate::document::{build_document, load_profile, ResumeDocument};
use crate::docx::emit_docx;
use crate::typst::emit_typst;

fn profile(db: &Db) {
    db.upsert_profile(Profile {
        id: "profile".into(),
        full_name: "Synthetic Person".into(),
        headline: None,
        email: None,
        phone: None,
        location: None,
        links: serde_json::json!({}),
        summary: None,
        updated_at: String::new(),
    })
    .unwrap();
}

fn education(db: &Db, status: Option<&str>) {
    db.upsert_education(Education {
        id: "education/bs".into(),
        institution: "Example University".into(),
        location: None,
        degree: Some("B.S. Example Studies".into()),
        minor: None,
        gpa: None,
        graduation: Some("2027-05".into()),
        status: status.map(str::to_string),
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
}

fn docx_text(doc: &ResumeDocument) -> String {
    emit_docx(doc)
        .iter()
        .map(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn build(db: &Db, included: &Included, pres: &PresentationOverrides) -> ResumeDocument {
    build_document(
        db,
        &load_profile(db),
        included,
        pres,
        &LibrarySettings::default(),
    )
    .unwrap()
}

#[test]
fn graduation_override_reaches_pdf_source_and_docx_without_touching_library() {
    let db = Db::open_in_memory().unwrap();
    profile(&db);
    education(&db, None);
    let included = Included {
        section_order: vec!["education".into()],
        entities: vec!["education/bs".into()],
        bullets: vec![],
        skills: vec![],
    };

    // Baseline: the library value renders.
    let base = build(&db, &included, &PresentationOverrides::default());
    assert!(emit_typst(&base).contains("May 2027"));
    assert!(docx_text(&base).contains("May 2027"));

    let mut pres = PresentationOverrides::default();
    pres.fields
        .insert("education/bs/graduation".into(), "Dec 2028".into());
    let doc = build(&db, &included, &pres);
    let typst = emit_typst(&doc);
    let word = docx_text(&doc);
    assert!(typst.contains("Dec 2028"), "typst: {typst}");
    assert!(word.contains("Dec 2028"), "docx: {word}");
    assert!(!typst.contains("May 2027"));
    assert!(!word.contains("May 2027"));

    // Library row is unchanged.
    assert_eq!(
        db.get_education("education/bs")
            .unwrap()
            .graduation
            .as_deref(),
        Some("2027-05")
    );

    // The override still flows through the "Expected" status formatting.
    education(&db, Some("in-progress"));
    let expected = build(&db, &included, &pres);
    assert!(emit_typst(&expected).contains("Expected Dec 2028"));
    assert!(docx_text(&expected).contains("Expected Dec 2028"));

    // An empty override blanks the field for this resume only.
    pres.fields
        .insert("education/bs/graduation".into(), String::new());
    let blank = build(&db, &included, &pres);
    assert!(!emit_typst(&blank).contains("2027"));
    assert!(!docx_text(&blank).contains("2027"));

    // Overrides for other entities do not leak.
    let mut other = PresentationOverrides::default();
    other
        .fields
        .insert("education/ms/graduation".into(), "Dec 2030".into());
    assert!(emit_typst(&build(&db, &included, &other)).contains("May 2027"));
}

#[test]
fn presentation_fields_roundtrip_through_serde() {
    let mut pres = PresentationOverrides::default();
    assert!(!serde_json::to_string(&pres).unwrap().contains("fields"));
    pres.fields
        .insert("education/bs/graduation".into(), "Dec 2028".into());
    let json = serde_json::to_string(&pres).unwrap();
    let back: PresentationOverrides = serde_json::from_str(&json).unwrap();
    assert_eq!(back.fields["education/bs/graduation"], "Dec 2028");
    let legacy: PresentationOverrides = serde_json::from_str("{}").unwrap();
    assert!(legacy.fields.is_empty());
}

#[test]
fn awards_and_certifications_render_selected_bullets_but_never_private_notes() {
    let db = Db::open_in_memory().unwrap();
    profile(&db);
    db.upsert_award(Award {
        id: "awards/bullets".into(),
        name: "Synthetic Prize".into(),
        issuer: Some("Example Org".into()),
        date: Some("2026".into()),
        notes: Some("NOTES-SHOULD-BE-SUPPRESSED".into()),
        keywords: vec![],
        tags: vec![],
        exclude: false,
        exclude_from_portfolio: None,
        sort_hint: 0,
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();
    db.upsert_bullet(Bullet {
        id: "awards/bullets:0".into(),
        entity_id: "awards/bullets".into(),
        entity_kind: "award".into(),
        position: 0,
        text: "Selected from 400 synthetic entrants".into(),
        exclude: false,
        exclude_from_portfolio: None,
    })
    .unwrap();
    db.upsert_award(Award {
        id: "awards/notes".into(),
        name: "Plain Award".into(),
        issuer: None,
        date: None,
        notes: Some("Recognized for synthetic service".into()),
        keywords: vec![],
        tags: vec![],
        exclude: false,
        exclude_from_portfolio: None,
        sort_hint: 0,
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();
    db.upsert_award(Award {
        id: "awards/bare".into(),
        name: "Bare Award".into(),
        issuer: None,
        date: None,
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
    db.upsert_certification(Certification {
        id: "certifications/demo".into(),
        name: "Synthetic Cert".into(),
        issuer: None,
        date: None,
        expires: None,
        credential_id: None,
        url: None,
        notes: Some("Cert note line".into()),
        keywords: vec![],
        tags: vec![],
        exclude: false,
        exclude_from_portfolio: None,
        sort_hint: 0,
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();

    let included = Included {
        section_order: vec!["awards".into(), "certifications".into()],
        entities: vec![
            "awards/bullets".into(),
            "awards/notes".into(),
            "awards/bare".into(),
            "certifications/demo".into(),
        ],
        bullets: vec!["awards/bullets:0".into()],
        skills: vec![],
    };
    let doc = build(&db, &included, &PresentationOverrides::default());
    let typst = emit_typst(&doc);
    let word = docx_text(&doc);

    for text in [&typst, &word] {
        assert!(
            text.contains("Selected from 400 synthetic entrants"),
            "{text}"
        );
        assert!(text.contains("Plain Award"), "{text}");
        assert!(text.contains("Synthetic Cert"), "{text}");
        assert!(text.contains("Bare Award"), "{text}");
        // Library notes are private commentary: never printed, with or without bullets.
        for private in [
            "NOTES-SHOULD-BE-SUPPRESSED",
            "Recognized for synthetic service",
            "Cert note line",
        ] {
            assert!(!text.contains(private), "{private} leaked: {text}");
        }
    }
    assert!(
        typst.contains("#list("),
        "award bullets render as a Typst list"
    );
    assert!(doc
        .document_map
        .iter()
        .any(|b| b.id == "awards/bullets:0" && b.kind == "bullet" && b.section == "awards"));

    // The generated Typst must compile.
    crate::typst::compile_doc(&typst, 1, 36.0, false).expect("awards typst compiles");
}
