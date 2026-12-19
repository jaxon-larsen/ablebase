//! Shared resume build: resolve job → pack → optional PDF fit → merge dropped.
//! Desktop and CLI call this instead of re-implementing the pipeline.
//!
//! [`dispatch`] is the unified JSON protocol entry (pack/render/site.export + core commands).

mod dispatch;
mod editor;
mod preview;

pub use dispatch::{dispatch, execute, handle_request, pack, render, site_export};

use ablebase_core::models::{Included, Job, LibrarySettings, ResumeFileKind, Selection};
use ablebase_core::{Db, Error, Result};
use ablebase_optimize::{
    collect_omitted_required_skills, DroppedItem, OmittedSkill, PackOptions, PageMetrics,
    PageOracle,
};
use serde::{Deserialize, Serialize};

/// How the build obtains a `job_id`.
#[derive(Debug, Clone)]
pub enum JobSource {
    /// Upsert the job row (Desktop Build flow). Validates JD / page ranges when
    /// [`BuildRequest::strict_page_target`] is set.
    Upsert(Job),
    /// Use an existing job id; optionally create/ensure a general job.
    Existing {
        job_id: Option<String>,
        general: bool,
    },
}

#[derive(Debug, Clone)]
pub struct BuildRequest {
    pub job: JobSource,
    pub page_target: f32,
    pub selection_id: Option<String>,
    pub options: PackOptions,
    /// Enforce Desktop page-target ranges (general 2..=10, tailored 1|2) and JD presence.
    pub strict_page_target: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildReport {
    pub selection_id: String,
    pub included: Included,
    pub used_units: f32,
    pub budget_units: f32,
    pub dropped: Vec<DroppedItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted_required_skills: Vec<OmittedSkill>,
    /// Non-fatal pack notes (e.g. fewer printed skills than `presentation.min_skills`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub trimmed: Vec<String>,
    pub overflow_pages: usize,
    pub fill_ratio: Option<f32>,
    pub calibration_version: String,
    pub scored: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_model: Option<String>,
    /// SHA-256 of the embedding model weights when embeddings ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_checksum: Option<String>,
}

struct RenderOracle<'a>(ablebase_render::TypstPageOracle<'a>);

impl PageOracle for RenderOracle<'_> {
    fn measure(&self, included: &Included) -> Result<PageMetrics> {
        let (page_count, fill_ratio) = self.0.measure(included)?;
        Ok(PageMetrics {
            page_count,
            fill_ratio,
        })
    }
}

/// Pack a job into a selection and, unless the draft is Word-only, run PDF fit.
/// Always runs inside an immediate SQLite transaction.
pub fn build_resume(db: &Db, mut req: BuildRequest) -> Result<BuildReport> {
    prepare_job_source(&mut req)?;
    let page_target = req.page_target;
    let selection_override = req.selection_id.clone();
    let options = req.options.clone();
    let fit_pdf = should_fit_pdf(&options);
    let strict = options.strict_fit;
    if !page_target.is_finite()
        || page_target < 0.0
        || (strict && (!fit_pdf || page_target < 1.0 || page_target.fract() != 0.0))
    {
        return Err(Error::InvalidParams(
            "strict fitting requires a positive integer PDF target".into(),
        ));
    }
    let job = req.job;

    db.with_immediate_tx(|| {
        let job_id = match job {
            JobSource::Upsert(job) => db.upsert_job(job)?,
            JobSource::Existing { job_id, general } => {
                ensure_pack_job(db, job_id.as_deref(), general)?
            }
        };
        let make_oracle = fit_pdf.then_some(
            |settings: &LibrarySettings, sel: &Selection| -> Result<RenderOracle<'_>> {
                Ok(RenderOracle(ablebase_render::TypstPageOracle::new(
                    db, settings, sel,
                )))
            },
        );
        let out = ablebase_optimize::pack_and_fit(
            db,
            &job_id,
            page_target,
            selection_override.as_deref(),
            options,
            make_oracle,
        )?;
        if strict {
            let oracle =
                ablebase_render::TypstPageOracle::new(db, &db.get_settings()?, &out.selection);
            let (pages, _) = oracle.measure(&out.selection.included)?;
            if pages > page_target as usize {
                let p = &out.selection.presentation;
                return Err(Error::Overflow {
                    pages,
                    target: page_target as usize,
                    protected: p
                        .pinned_bullets
                        .iter()
                        .chain(&p.pinned_entities)
                        .cloned()
                        .collect(),
                });
            }
        }
        let trimmed = out
            .fit
            .as_ref()
            .map(|f| f.trimmed.clone())
            .unwrap_or_default();
        let omitted_required_skills = collect_omitted_required_skills(
            &out.scores.required_skills,
            &out.selection.printed().skills,
            &out.selection.presentation.hidden,
            &out.pack.dropped,
            &trimmed,
            &out.rule_ctx,
        );
        let report = BuildReport {
            selection_id: out.selection.id,
            included: out.selection.included,
            used_units: out.pack.used_units,
            budget_units: out.pack.budget_units,
            dropped: out.pack.dropped,
            omitted_required_skills,
            warnings: out.pack.warnings,
            trimmed,
            overflow_pages: out.fit.as_ref().map(|f| f.overflow_pages).unwrap_or(0),
            fill_ratio: out.fit.as_ref().and_then(|f| f.fill_ratio),
            calibration_version: out.pack.calibration_version,
            scored: true,
            embedding_model: out.scores.embedding_model,
            embedding_checksum: out.scores.embedding_checksum,
        };
        db.set_state("report", &report.selection_id, &serde_json::json!(report))?;
        Ok(report)
    })
}

fn should_fit_pdf(options: &PackOptions) -> bool {
    options.file_kind != Some(ResumeFileKind::Docx)
}

fn prepare_job_source(req: &mut BuildRequest) -> Result<()> {
    let JobSource::Upsert(job) = &mut req.job else {
        return Ok(());
    };
    job.validate_and_normalize()?;
    if job.mode == "general" {
        job.jd_text.clear();
        if req.strict_page_target && !page_in_range(req.page_target, 2, 10) {
            return Err(Error::InvalidParams(
                "Choose a target from two to ten pages.".into(),
            ));
        }
    } else {
        job.jd_text = job.jd_text.trim().to_owned();
        if job.jd_text.is_empty() {
            return Err(Error::InvalidParams(
                "Paste a job description first.".into(),
            ));
        }
        if req.strict_page_target && !page_in_range(req.page_target, 1, 2) {
            return Err(Error::InvalidParams(
                "Choose a one- or two-page target.".into(),
            ));
        }
    }
    Ok(())
}

fn page_in_range(page_target: f32, lo: u8, hi: u8) -> bool {
    let pages = page_target.round() as u8;
    (lo..=hi).contains(&pages) && (page_target - f32::from(pages)).abs() <= 0.01
}

/// Ensure a job id exists for CLI/JSON pack (`general` creates `job/general` when needed).
fn ensure_pack_job(db: &Db, job: Option<&str>, general: bool) -> Result<String> {
    if general {
        let gid = job
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("job/general")
            .to_string();
        if db.get_job(&gid).is_err() {
            db.upsert_job(Job {
                id: gid.clone(),
                title: Some("General Resume".into()),
                company: None,
                source_url: None,
                jd_text: String::new(),
                mode: "general".into(),
                created_at: String::new(),
                updated_at: String::new(),
            })?;
        }
        return Ok(gid);
    }
    let raw = job
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::InvalidParams("missing job_id".into()))?;
    db.resolve_job_id(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ablebase_core::models::Skill;
    use ablebase_core::test_env::{fail_embeddings_guard, hybrid_embeddings_guard};

    /// The lexical-fallback warning from scoring reaches `BuildReport.warnings` (Docx skips the
    /// PDF fit, so no render is needed).
    #[test]
    fn build_report_carries_lexical_fallback_warning() {
        let _env = hybrid_embeddings_guard();
        let _fail = fail_embeddings_guard("onnxruntime not found");
        let db = Db::open_in_memory().unwrap();
        db.upsert_skill(Skill {
            id: "skills/python".into(),
            name: "Python".into(),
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
        })
        .unwrap();
        db.upsert_job(Job {
            id: "job/py".into(),
            title: None,
            company: None,
            source_url: None,
            jd_text: "Requirements: Python.".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let report = build_resume(
            &db,
            BuildRequest {
                job: JobSource::Existing {
                    job_id: Some("job/py".into()),
                    general: false,
                },
                page_target: 1.0,
                selection_id: None,
                options: PackOptions {
                    accept_matches: true,
                    file_kind: Some(ResumeFileKind::Docx),
                    ..PackOptions::default()
                },
                strict_page_target: false,
            },
        )
        .expect("missing embeddings must not fail the build");
        assert!(
            report.warnings.first().is_some_and(|w| {
                w.contains("Lexical-only fallback") && w.contains("onnxruntime not found")
            }),
            "{:?}",
            report.warnings
        );
    }

    #[test]
    fn fit_headroom_separates_skills_from_oversized_bullet_and_enforces_rules() {
        use ablebase_core::models::{
            Bullet, EntityLink, Experience, Profile, RulesSettings, ScoreResult,
        };
        use std::collections::BTreeMap;

        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::preset("tech-starter").unwrap();
        settings.rules = RulesSettings {
            require_evidence: true,
            max_skills_per_heading: Some(10),
            detect_duplicate_skills: true,
            duplicate_skill_groups: vec![vec!["linux".into(), "linux administration".into()]],
            min_course_number: Some(3000),
            enforce_rules: true,
            ..Default::default()
        };
        db.upsert_settings(&settings).unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Test User".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!([]),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/eng".into(),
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
            id: "experience/eng:0".into(),
            entity_id: "experience/eng".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Built Rust backend services and REST APIs.".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/eng:1".into(),
            entity_id: "experience/eng".into(),
            entity_kind: "experience".into(),
            position: 1,
            text: "Very long architectural achievement spanning multiple subsystems and operational initiatives. ".repeat(95),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/eng:2".into(),
            entity_id: "experience/eng".into(),
            entity_kind: "experience".into(),
            position: 2,
            text: "Automated CI deployment checks.".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        for (id, name) in [
            ("skills/languages/rust", "Rust"),
            ("skills/devops/linux-admin", "Linux Administration"),
            ("tools/platforms/linux", "Linux"),
            ("skills/languages/unlinked", "Haskell"),
        ] {
            db.upsert_skill(Skill {
                id: id.into(),
                name: name.into(),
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
        }
        for sid in [
            "skills/languages/rust",
            "skills/devops/linux-admin",
            "tools/platforms/linux",
        ] {
            db.upsert_entity_link(EntityLink {
                from_id: sid.into(),
                to_id: "experience/eng".into(),
                rel: "related".into(),
            })
            .unwrap();
        }
        db.upsert_job(Job {
            id: "job/h".into(),
            title: Some("Backend".into()),
            company: None,
            source_url: None,
            jd_text: "rust linux".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        let initial_sel = Selection {
            id: "selection/h".into(),
            job_id: "job/h".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["experience".into(), "skills".into()],
                entities: vec!["experience/eng".into()],
                bullets: vec!["experience/eng:0".into()],
                skills: vec!["skills/languages/rust".into()],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
            confirmed_skills: None,
        };
        db.upsert_selection(initial_sel.clone()).unwrap();

        let mut bullet_scores = BTreeMap::new();
        bullet_scores.insert("experience/eng:0".into(), 0.9);
        bullet_scores.insert("experience/eng:1".into(), 0.8);
        bullet_scores.insert("experience/eng:2".into(), 0.7);
        let mut skill_scores = BTreeMap::new();
        skill_scores.insert("skills/languages/rust".into(), 0.9);
        skill_scores.insert("skills/devops/linux-admin".into(), 0.8);
        skill_scores.insert("tools/platforms/linux".into(), 0.7);
        skill_scores.insert("skills/languages/unlinked".into(), 0.6);

        let scores = ScoreResult {
            engine: "test".into(),
            schema_version: 1,
            bullet_scores,
            entity_scores: BTreeMap::new(),
            skill_scores,
            required_skills: vec![],
            matched_terms: vec![],
            missing_critical_terms: vec![],
            fit_summary: String::new(),
            low_fit_fallback: false,
            confirmed_none: false,
            embedding_model: None,
            embedding_checksum: None,
            warnings: vec![],
        };

        let oracle = RenderOracle(ablebase_render::TypstPageOracle::new(
            &db,
            &settings,
            &initial_sel,
        ));
        let report =
            ablebase_optimize::fit_selection_with_oracle(&db, "selection/h", &scores, &oracle)
                .unwrap();
        assert_eq!(report.page_count, 1);
        let sel = db.get_selection("selection/h").unwrap();
        // Giant bullet 1 did NOT fit, yet shorter bullet 2 and linked non-duplicate skill were rescued.
        assert!(!sel
            .included
            .bullets
            .contains(&"experience/eng:1".to_string()));
        assert!(sel
            .included
            .bullets
            .contains(&"experience/eng:2".to_string()));
        assert!(sel
            .included
            .skills
            .contains(&"skills/devops/linux-admin".to_string()));
        // Duplicate and unlinked skills were filtered out, not crashing validation.
        assert!(!sel
            .included
            .skills
            .contains(&"tools/platforms/linux".to_string()));
        assert!(!sel
            .included
            .skills
            .contains(&"skills/languages/unlinked".to_string()));
        assert!(report.added.contains(&"experience/eng:2".to_string()));
        assert!(report
            .added
            .contains(&"skills/devops/linux-admin".to_string()));
    }

    #[test]
    fn inline_pack_validates_job_id_and_mode() {
        let mut app = ablebase_core::App {
            db: Db::open_in_memory().unwrap(),
        };
        for bad_job in [
            serde_json::json!({ "id": "  ", "jd_text": "rust" }),
            serde_json::json!({ "id": "job/bad id", "jd_text": "rust" }),
            serde_json::json!({ "id": "job/ok", "mode": "bogus", "jd_text": "rust" }),
        ] {
            let err = handle_request(
                &mut app,
                ablebase_core::Request {
                    schema_version: ablebase_core::SCHEMA_VERSION,
                    id: None,
                    command: "pack".into(),
                    params: serde_json::json!({
                        "job": bad_job,
                        "accept_matches": true,
                    }),
                },
            )
            .unwrap_err();
            assert!(
                matches!(err, Error::InvalidParams(_)),
                "expected InvalidParams, got {err}"
            );
        }
        assert!(app.db.get_job("job/ok").is_err());
    }
}
