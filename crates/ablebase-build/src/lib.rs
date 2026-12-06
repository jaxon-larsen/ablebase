//! Shared resume build: resolve job → pack → optional PDF fit → merge dropped.
//! Desktop and CLI call this instead of re-implementing the pipeline.
//!
//! [`dispatch`] is the unified JSON protocol entry (pack/render/site.export + core commands).

mod dispatch;

pub use dispatch::{dispatch, execute, handle_request, pack, render, site_export};

use std::collections::HashSet;

use ablebase_core::models::{Included, Job, ResumeFileKind, ScoreResult};
use ablebase_core::{Db, Error, Result};
use ablebase_optimize::{collect_omitted_required_skills, DroppedItem, OmittedSkill, PackOptions};
use ablebase_render::FitReport;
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

/// Pack a job into a selection and, unless the draft is Word-only, run PDF fit.
/// Always runs inside an immediate SQLite transaction.
pub fn build_resume(db: &Db, mut req: BuildRequest) -> Result<BuildReport> {
    prepare_job_source(&mut req)?;
    let page_target = req.page_target;
    let selection_override = req.selection_id.clone();
    let options = req.options.clone();
    let fit_pdf = should_fit_pdf(&options);
    let job = req.job;

    db.with_immediate_tx(|| {
        let job_id = match job {
            JobSource::Upsert(job) => db.upsert_job(job)?,
            JobSource::Existing { job_id, general } => {
                ensure_pack_job(db, job_id.as_deref(), general)?
            }
        };
        let pack_out = ablebase_optimize::pack_job_with_options(
            db,
            &job_id,
            page_target,
            selection_override.as_deref(),
            options,
        )?;
        let selection_id = selection_override.unwrap_or_else(|| format!("selection/{job_id}"));
        let (fit, dropped) = maybe_fit_and_merge(db, &selection_id, pack_out.dropped, fit_pdf)?;
        let final_sel = db.get_selection(&selection_id)?;
        let trimmed = fit.as_ref().map(|f| f.trimmed.clone()).unwrap_or_default();
        let settings = db.get_settings()?;
        let rule_ctx =
            ablebase_core::validate::RuleContext::load(db, &settings, &final_sel.presentation)?;
        let score = final_sel
            .score_snapshot
            .as_ref()
            .and_then(|v| serde_json::from_value::<ScoreResult>(v.clone()).ok());
        let required_skills = score
            .as_ref()
            .map(|s| s.required_skills.clone())
            .unwrap_or_default();
        let omitted_required_skills = collect_omitted_required_skills(
            &required_skills,
            &final_sel.included.skills,
            &final_sel.presentation.hidden,
            &dropped,
            &trimmed,
            &rule_ctx,
        );
        Ok(BuildReport {
            selection_id,
            included: final_sel.included,
            used_units: pack_out.used_units,
            budget_units: pack_out.budget_units,
            dropped,
            omitted_required_skills,
            warnings: pack_out.warnings,
            trimmed,
            overflow_pages: fit.as_ref().map(|f| f.overflow_pages).unwrap_or(0),
            fill_ratio: fit.as_ref().and_then(|f| f.fill_ratio),
            calibration_version: pack_out.calibration_version,
            scored: true,
            embedding_model: score.as_ref().and_then(|s| s.embedding_model.clone()),
            embedding_checksum: score.as_ref().and_then(|s| s.embedding_checksum.clone()),
        })
    })
}

fn should_fit_pdf(options: &PackOptions) -> bool {
    options.file_kind != Some(ResumeFileKind::Docx)
}

fn prepare_job_source(req: &mut BuildRequest) -> Result<()> {
    let JobSource::Upsert(job) = &mut req.job else {
        return Ok(());
    };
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

fn maybe_fit_and_merge(
    db: &Db,
    selection_id: &str,
    mut dropped: Vec<DroppedItem>,
    fit_pdf: bool,
) -> Result<(Option<FitReport>, Vec<DroppedItem>)> {
    if !fit_pdf {
        return Ok((None, dropped));
    }
    let mut sel = db.get_selection(selection_id)?;
    if sel.presentation.file_kind == Some(ResumeFileKind::Docx) {
        return Ok((None, dropped));
    }
    let fit = if let Some(snap) = sel.score_snapshot.take() {
        if let Ok(scores) = serde_json::from_value::<ScoreResult>(snap) {
            Some(ablebase_render::fit_selection_pdf(
                db,
                selection_id,
                &scores,
            )?)
        } else {
            None
        }
    } else {
        None
    };
    if let Some(ref f) = fit {
        if !f.added.is_empty() {
            let added_set: HashSet<&str> = f.added.iter().map(String::as_str).collect();
            dropped.retain(|d| !added_set.contains(d.id.as_str()));
        }
        for id in &f.trimmed {
            if !dropped.iter().any(|d| d.id == *id) {
                dropped.push(DroppedItem {
                    id: id.clone(),
                    reason: "over_budget".into(),
                });
            }
        }
    }
    Ok((fit, dropped))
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
}
