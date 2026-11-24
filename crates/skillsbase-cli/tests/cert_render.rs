//! Certification enter → include → render shows Certifications section.

use skillsbase_core::{
    App, Certification, Config, Db, Included, Job, PresentationOverrides, Profile, Selection,
};
use tempfile::tempdir;

#[test]
fn certification_appears_on_pdf_document_map() {
    std::env::set_var("SKILLSBASE_LEXICAL_ONLY", "1");

    let db = Db::open_in_memory().expect("db");
    db.upsert_profile(Profile {
        id: "profile".into(),
        full_name: "Cert Tester".into(),
        headline: None,
        email: Some("cert@example.com".into()),
        phone: None,
        location: None,
        links: serde_json::json!([]),
        summary: None,
        updated_at: String::new(),
    })
    .unwrap();
    db.upsert_certification(Certification {
        id: "certifications/demo-cloud".into(),
        name: "Cloud Practitioner".into(),
        issuer: Some("Example Cloud".into()),
        date: Some("2024-01".into()),
        expires: None,
        credential_id: None,
        url: None,
        keywords: vec!["cloud".into()],
        tags: vec![],
        exclude: false,
        sort_hint: 0,
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();
    db.upsert_job(Job {
        id: "job/cert-smoke".into(),
        title: Some("Cloud Intern".into()),
        company: Some("Example".into()),
        source_url: None,
        jd_text: "Need cloud certification experience.".into(),
        mode: "job".into(),
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();
    db.upsert_selection(Selection {
        id: "selection/job/cert-smoke".into(),
        job_id: "job/cert-smoke".into(),
        label: None,
        page_target: 1.0,
        included: Included {
            section_order: vec![
                "education".into(),
                "skills".into(),
                "experience".into(),
                "projects".into(),
                "certifications".into(),
                "awards".into(),
            ],
            entities: vec!["certifications/demo-cloud".into()],
            bullets: vec![],
            skills: vec![],
        },
        score_snapshot: None,
        presentation: PresentationOverrides::default(),
        created_at: String::new(),
        updated_at: String::new(),
    })
    .unwrap();

    let app = App {
        config: Config::default(),
        db,
    };
    let out = tempdir().expect("tempdir");
    let prefs = app.config.render.presentation.clone();
    let rendered = skillsbase_render::render_selection(
        &app.db,
        "selection/job/cert-smoke",
        out.path(),
        "default",
        &prefs,
    )
    .expect("render with certification");

    assert!(rendered.pdf_bytes > 500, "PDF should not be empty");
    assert!(
        rendered
            .document_map
            .iter()
            .any(|b| b.id == "section/certifications"),
        "document map missing certifications section: {:?}",
        rendered.document_map
    );
    assert!(
        rendered
            .document_map
            .iter()
            .any(|b| b.id == "certifications/demo-cloud"),
        "document map missing cert entity"
    );
}
