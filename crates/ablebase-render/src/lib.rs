//! Resume rendering to PDF and editable Word documents.

mod compose;
mod document;
mod docx;
mod fit;
mod output;
mod typst;

/// The same resolved blocks supplied to Typst, without compiling or recording an export.
pub fn selection_document_map(
    db: &ablebase_core::Db,
    sel: &ablebase_core::Selection,
) -> ablebase_core::Result<Vec<ablebase_core::DocumentBlock>> {
    Ok(document::build_document(
        db,
        &document::load_profile(db),
        &sel.included,
        &sel.presentation,
        &db.get_settings()?,
    )?
    .document_map)
}

pub use docx::{DocxPreview, Paragraph, ParagraphKind, TextRun};
pub use fit::{FitReport, TypstPageOracle};
pub use output::{
    evidence_digest, preview_docx, record_export, render_docx_selection, render_selection,
    render_selection_with_options, render_to_docx_file, render_to_pdf_file,
    render_to_pdf_file_with_options, sha256_hex, DocxRenderOutput, RenderOutput,
};

#[cfg(test)]
use document::{build_document, load_profile};
#[cfg(test)]
use typst::emit_typst;

#[cfg(test)]
mod phase3_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use ablebase_core::models::{
        Bullet, Density, Education, Experience, FontPreset, Included, Job, LibrarySettings,
        PaperSize, PresentationOverrides, Profile,
    };
    use ablebase_core::Db;

    #[test]
    fn renders_svg_with_block_links() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_job(Job {
            id: "job/test".into(),
            title: Some("Test Job".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Jane Doe".into(),
            headline: None,
            email: Some("jane@example.com".into()),
            phone: None,
            location: None,
            links: serde_json::json!({}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/demo".into(),
            title: "Software Engineer".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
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
        db.upsert_bullet(Bullet {
            id: "experience/demo:0".into(),
            entity_id: "experience/demo".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Delivered scalable distributed services".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/test".into(),
            job_id: "job/test".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["experience".into()],
                entities: vec!["experience/demo".into()],
                bullets: vec!["experience/demo:0".into()],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
            confirmed_skills: None,
        })
        .unwrap();

        let tmp = std::env::temp_dir().join("ablebase_render_test");
        let out = render_selection(&db, "selection/test", &tmp).unwrap();
        assert_eq!(out.page_count, 1);
        assert!(out.svg.is_some());
        let svg = out.svg.unwrap();
        assert!(
            svg.contains("block:experience/demo:0"),
            "SVG must contain interactive block link for bullet"
        );
        assert!(
            svg.contains("block:experience/demo"),
            "SVG must contain interactive block link for role"
        );
    }

    #[test]
    fn renders_presets_custom_titles_and_escaped_quotes() {
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::neutral_default();
        settings.render.paper_size = PaperSize::A4;
        settings.render.density = Density::Compact;
        settings.render.font_preset = FontPreset::Serif;
        settings.render.accent_color = "#1A73E8".into();
        settings
            .presentation
            .section_titles
            .insert("experience".into(), r#"Core "Field" Experience"#.into());
        db.upsert_settings(&settings).unwrap();

        db.upsert_job(Job {
            id: "job/test".into(),
            title: Some("Role".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Alex Morgan".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!({"website": "https://example.com"}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/field".into(),
            title: r#"Lead "Ops" Specialist"#.into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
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
        db.upsert_bullet(Bullet {
            id: "experience/field:0".into(),
            entity_id: "experience/field".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Managed $100K budgets & #1 client accounts".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/custom".into(),
            job_id: "job/test".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["experience".into()],
                entities: vec!["experience/field".into()],
                bullets: vec!["experience/field:0".into()],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
            confirmed_skills: None,
        })
        .unwrap();

        let tmp = std::env::temp_dir().join("ablebase_render_custom_test");
        let out = render_selection(&db, "selection/custom", &tmp).unwrap();
        assert_eq!(out.page_count, 1);
        assert!(out.pdf_bytes > 500);
        assert!(out
            .document_map
            .iter()
            .any(|b| b.id == "section/experience" && b.text == r#"Core "Field" Experience"#));
    }

    #[test]
    fn renders_safe_utf8_links_escaped_comments_and_education_overrides() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_job(Job {
            id: "job/edge".into(),
            title: Some("Role".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Ada // Lovelace".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!({"": "https://skip.example", "résumé": "https://example.com/cv", "🔗": "https://example.com/emoji"}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_education(Education {
            id: "education/visible".into(),
            institution: "State University".into(),
            location: None,
            degree: Some("B.S.".into()),
            minor: None,
            gpa: None,
            graduation: None,
            status: None,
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
        db.upsert_education(Education {
            id: "education/hidden".into(),
            institution: "Hidden College".into(),
            location: None,
            degree: None,
            minor: None,
            gpa: None,
            graduation: None,
            status: None,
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
        db.upsert_experience(Experience {
            id: "experience/edge".into(),
            title: "Engineer".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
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
        db.upsert_bullet(Bullet {
            id: "experience/edge:0".into(),
            entity_id: "experience/edge".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Built C++ // Rust /* parser */ with `backticks` and a_b*c=d~e".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        let mut pres = PresentationOverrides::default();
        pres.hidden.push("education/hidden".into());
        pres.text
            .insert("education/visible".into(), "State U (Edited)".into());
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/edge".into(),
            job_id: "job/edge".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["education".into(), "experience".into()],
                entities: vec![
                    "education/visible".into(),
                    "education/hidden".into(),
                    "experience/edge".into(),
                ],
                bullets: vec!["experience/edge:0".into()],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: pres,
            created_at: String::new(),
            updated_at: String::new(),
            confirmed_skills: None,
        })
        .unwrap();

        let tmp = std::env::temp_dir().join("ablebase_render_edge_test");
        let out = render_selection(&db, "selection/edge", &tmp).unwrap();
        assert_eq!(out.page_count, 1);
        assert!(out
            .document_map
            .iter()
            .any(|b| b.id == "education/visible" && b.text == "State U (Edited)"));
        assert!(!out.document_map.iter().any(|b| b.id == "education/hidden"));
    }

    #[test]
    fn show_gpa_false_omits_gpa_from_pdf_and_docx() {
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::neutral_default();
        settings.presentation.show_gpa = false;
        db.upsert_settings(&settings).unwrap();

        db.upsert_job(Job {
            id: "job/gpa".into(),
            title: Some("Role".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_education(Education {
            id: "education/state".into(),
            institution: "State University".into(),
            location: None,
            degree: Some("B.S. CS".into()),
            minor: None,
            gpa: Some("3.95".into()),
            graduation: Some("2026".into()),
            status: None,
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
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/gpa".into(),
            job_id: "job/gpa".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["education".into()],
                entities: vec!["education/state".into()],
                bullets: vec![],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
            confirmed_skills: None,
        })
        .unwrap();

        let tmp = std::env::temp_dir().join("ablebase_render_gpa_test");
        let sel = db.get_selection("selection/gpa").unwrap();
        let typst_src = {
            let doc = build_document(
                &db,
                &load_profile(&db),
                &sel.included,
                &sel.presentation,
                &settings,
            )
            .unwrap();
            emit_typst(&doc)
        };
        assert!(!typst_src.contains("3.95"));
        let pdf_out = render_selection(&db, "selection/gpa", &tmp).unwrap();
        assert_eq!(pdf_out.page_count, 1);

        let docx = preview_docx(&db, "selection/gpa").unwrap();
        let all_text: String = docx
            .paragraphs
            .into_iter()
            .flat_map(|p| p.runs)
            .map(|r| r.text)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(!all_text.contains("3.95"));
    }

    #[test]
    fn strict_overflow_fails_and_warn_preserves_content() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Fit Tester".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!({}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/big".into(),
            title: "Engineer".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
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
        let mut bullet_ids = Vec::new();
        for i in 0..25 {
            let bid = format!("experience/big:{i}");
            db.upsert_bullet(ablebase_core::models::Bullet {
                id: bid.clone(),
                entity_id: "experience/big".into(),
                entity_kind: "experience".into(),
                position: i,
                text: "Built distributed data pipelines and improved throughput across services. "
                    .repeat(2),
                exclude: false,
                exclude_from_portfolio: None,
            })
            .unwrap();
            bullet_ids.push(bid);
        }
        db.upsert_job(Job {
            id: "job/fit".into(),
            title: Some("Role".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/fit".into(),
            job_id: "job/fit".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["experience".into()],
                entities: vec!["experience/big".into()],
                bullets: bullet_ids,
                skills: vec![],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
            confirmed_skills: None,
        })
        .unwrap();

        let err = render_selection_with_options(
            &db,
            "selection/fit",
            &std::env::temp_dir().join("ablebase_no_trim"),
            true,
        )
        .unwrap_err();
        assert_eq!(err.code(), "page_overflow");

        let out = render_selection(
            &db,
            "selection/fit",
            &std::env::temp_dir().join("ablebase_fit_ok"),
        )
        .unwrap();
        assert!(out.page_count > 1);
        assert!(out.trimmed.is_empty());
        assert!(out.fill_ratio.is_some());
    }

    #[test]
    fn experiences_sort_most_recent_first_and_graduation_formats_month_year() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Order Tester".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!({}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_education(Education {
            id: "education/state".into(),
            institution: "State University".into(),
            location: None,
            degree: Some("B.S. Computer Science".into()),
            minor: Some("Data Science".into()),
            gpa: Some("3.90".into()),
            graduation: Some("2027-05".into()),
            status: None,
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
        for (id, title, start, end) in [
            (
                "experience/older",
                "Old Role",
                Some("2023-01"),
                Some("2024-05"),
            ),
            (
                "experience/recent",
                "Recent Role",
                Some("2025-01"),
                Some("2025-08"),
            ),
            (
                "experience/current",
                "Current Role",
                Some("2025-09"),
                Some("present"),
            ),
        ] {
            db.upsert_experience(Experience {
                id: id.into(),
                title: title.into(),
                organization: "Acme".into(),
                location: None,
                start_date: start.map(str::to_string),
                end_date: end.map(str::to_string),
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
            db.upsert_bullet(ablebase_core::models::Bullet {
                id: format!("{id}:0"),
                entity_id: id.into(),
                entity_kind: "experience".into(),
                position: 0,
                text: "Shipped code".into(),
                exclude: false,
                exclude_from_portfolio: None,
            })
            .unwrap();
        }
        db.upsert_job(Job {
            id: "job/order".into(),
            title: Some("Role".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/order".into(),
            job_id: "job/order".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["education".into(), "experience".into()],
                entities: vec![
                    "education/state".into(),
                    "experience/older".into(),
                    "experience/recent".into(),
                    "experience/current".into(),
                ],
                bullets: vec![
                    "experience/older:0".into(),
                    "experience/recent:0".into(),
                    "experience/current:0".into(),
                ],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
            confirmed_skills: None,
        })
        .unwrap();

        let sel = db.get_selection("selection/order").unwrap();
        db.upsert_settings(&LibrarySettings::preset("tech-starter").unwrap())
            .unwrap();
        let settings = db.get_settings().unwrap();
        let doc = build_document(
            &db,
            &load_profile(&db),
            &sel.included,
            &sel.presentation,
            &settings,
        )
        .unwrap();
        let map = doc.document_map.clone();
        let typst = emit_typst(&doc);
        assert!(typst.contains("May 2027"), "typst graduation: {typst}");
        assert!(typst.contains("Minor in Data Science"));
        let exp_order: Vec<&str> = map
            .iter()
            .filter(|b| b.kind == "entity" && b.section == "experience")
            .map(|b| b.id.as_str())
            .collect();
        assert_eq!(
            exp_order,
            vec![
                "experience/current",
                "experience/recent",
                "experience/older"
            ]
        );
        // Verify document_map emits section heading -> sorted entity -> bullet in visual order.
        let exp_map_ids: Vec<&str> = map
            .iter()
            .filter(|b| b.section == "experience")
            .map(|b| b.id.as_str())
            .collect();
        assert_eq!(
            exp_map_ids,
            vec![
                "section/experience",
                "experience/current",
                "experience/current:0",
                "experience/recent",
                "experience/recent:0",
                "experience/older",
                "experience/older:0",
            ]
        );

        // Hidden-only skills must not emit an orphan Skills section heading.
        db.upsert_skill(ablebase_core::models::Skill {
            id: "skills/languages/rust".into(),
            name: "Rust".into(),
            category: Some("languages".into()),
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
        })
        .unwrap();
        let mut hidden_inc = sel.included.clone();
        hidden_inc.skills = vec!["skills/languages/rust".into()];
        let mut hidden_pres = sel.presentation.clone();
        hidden_pres.hidden = vec!["skills/languages/rust".into()];
        let doc_hidden = build_document(
            &db,
            &load_profile(&db),
            &hidden_inc,
            &hidden_pres,
            &settings,
        )
        .unwrap();
        assert!(
            !doc_hidden
                .document_map
                .iter()
                .any(|b| b.id == "section/skills"),
            "hidden skills must not emit orphan section/skills"
        );

        let mut vis_inc = sel.included.clone();
        vis_inc.skills = vec!["skills/languages/rust".into()];
        let doc_vis = build_document(
            &db,
            &load_profile(&db),
            &vis_inc,
            &sel.presentation,
            &settings,
        )
        .unwrap();
        let rust_block = doc_vis
            .document_map
            .iter()
            .find(|b| b.id == "skills/languages/rust")
            .unwrap();
        assert_eq!(rust_block.group.as_deref(), Some("Languages"));
    }
}
