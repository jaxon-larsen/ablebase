//! API 3 generation never persists a job, selection or intermediate draft.
pub(crate) mod snapshot;

use ablebase_core::document::Document;
use ablebase_core::{
    builder, matching, scoring, validate::RuleContext, Db, Error, Result, ResumeFileKind,
};
use ablebase_optimize::{PageMetrics, PageOracle};
use ablebase_render::ResolvedDocument;

use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub(crate) struct DocumentOracle;
impl PageOracle<Document> for DocumentOracle {
    fn measure(&self, document: &Document) -> Result<PageMetrics> {
        let (page_count, fill_ratio) = ResolvedDocument::resolve(document)?.measure()?;
        Ok(PageMetrics {
            page_count,
            fill_ratio,
        })
    }
}
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Posting {
    Text(String),
    Inline {
        #[serde(alias = "jd_text")]
        text: String,
    },
    File {
        #[serde(alias = "file")]
        path: PathBuf,
    },
}

// Missing means general. Explicit null is never a confirmation or posting.
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

fn posting(input: Option<Posting>) -> Result<Option<String>> {
    let text = match input {
        None => return Ok(None),
        Some(Posting::Text(text) | Posting::Inline { text }) => text,
        Some(Posting::File { path }) => {
            let body = std::fs::read_to_string(&path)
                .map_err(|e| Error::InvalidParams(format!("{}: {e}", path.display())))?;
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            {
                #[derive(Deserialize)]
                struct FilePosting {
                    #[serde(alias = "jd_text")]
                    text: String,
                }
                serde_json::from_str::<FilePosting>(&body)
                    .map_err(|e| Error::InvalidParams(e.to_string()))?
                    .text
            } else {
                body
            }
        }
    };
    if text.trim().is_empty() {
        return Err(Error::InvalidParams("posting cannot be blank".into()));
    }
    Ok(Some(text))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Match {
    #[serde(default, deserialize_with = "present")]
    posting: Option<Posting>,
}

impl Match {
    pub fn run(self, path: &Path) -> Result<Value> {
        let text = posting(self.posting)?;
        let proposal = matching::match_posting(&Db::read_current(path)?, text.as_deref())?;
        Ok(
            json!({"matched":proposal.matched,"unresolved":proposal.unresolved,"unmatched_jd_terms":proposal.unmatched_jd_terms}),
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Score {
    #[serde(default, deserialize_with = "present")]
    posting: Option<Posting>,
    #[serde(default, deserialize_with = "present")]
    confirmed_skills: Option<Vec<String>>,
    #[serde(default)]
    accept_matches: bool,
}

fn confirm(
    db: &Db,
    text: Option<&str>,
    accept: bool,
    ids: Option<Vec<String>>,
) -> Result<Option<Vec<String>>> {
    match (text,accept,ids) {
        (None,false,None)=>Ok(None),
        (Some(text),true,None)=>Ok(Some(matching::match_posting(db,Some(text))?.matched_ids())),
        (Some(_),false,Some(ids))=>{
            let mut result=Vec::new();
            for id in ids {
                let skill=db.get_skill(&id).map_err(|e|match e {
                    Error::NotFound(_)=>Error::InvalidParams(format!("unknown skill: {id}")),
                    other=>other,
                })?;
                if skill.exclude {return Err(Error::InvalidParams(format!("excluded skill: {id}")));}
                if !result.contains(&id){result.push(id);}
            }
            Ok(Some(result))
        }
        _=>Err(Error::InvalidParams("provide exactly one of accept_matches: true or confirmed_skills for a posting, neither for general ranking".into()))
    }
}

impl Score {
    pub fn run(self, path: &Path) -> Result<Value> {
        let text = posting(self.posting)?;
        let db = Db::read_current(path)?;
        let confirmed = confirm(
            &db,
            text.as_deref(),
            self.accept_matches,
            self.confirmed_skills,
        )?;
        let scores = scoring::score_posting(&db, text.as_deref(), confirmed.as_deref())?;
        let mut result = serde_json::to_value(scores)?;
        result["confirmed_skills"] = json!(confirmed);
        Ok(result)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Build {
    #[serde(default, deserialize_with = "present")]
    posting: Option<Posting>,
    #[serde(default, deserialize_with = "present")]
    confirmed_skills: Option<Vec<String>>,
    #[serde(default)]
    accept_matches: bool,
    label: Option<String>,
    template_id: Option<String>,
    sections: Option<Vec<builder::Section>>,
    page_target: Option<f64>,
    #[serde(default, alias = "strict")]
    strict_fit: bool,
    #[serde(default, alias = "file_kind")]
    format: ResumeFileKind,
}

impl Build {
    pub fn run(mut self, path: &Path) -> Result<Value> {
        let text = posting(self.posting.take())?;
        let db = Db::open_documents(path)?;
        db.with_immediate_tx(|| self.save(&db, text))
    }
    fn save(self, db: &Db, text: Option<String>) -> Result<Value> {
        let (mut outline, pages) =
            crate::manual::outline(db, self.template_id, self.sections, self.page_target)?;
        let pdf = self.format == ResumeFileKind::Pdf;
        if self.strict_fit && (!pdf || pages == 0) {
            return Err(Error::InvalidParams(
                "strict fitting requires a positive PDF page target".into(),
            ));
        }
        let mut document = crate::manual::empty_document(outline.clone(), pages)?;
        let confirmed = confirm(
            db,
            text.as_deref(),
            self.accept_matches,
            self.confirmed_skills,
        )?;
        let scores = scoring::score_posting(db, text.as_deref(), confirmed.as_deref())?;
        document.posting = text;
        document.confirmed_skills = confirmed;
        document.required_skills = scores.required_skills.clone();
        let records = db.records()?;

        let rules = RuleContext::load(db)?;
        let mut warnings = scores.warnings.clone();
        let mut report = json!({"engine":scores.engine,"fit_summary":scores.fit_summary,
                "low_fit_fallback":scores.low_fit_fallback,"required_skills":scores.required_skills,
                "confirmed_skills":document.confirmed_skills});
        let ranked = ablebase_optimize::select_document(
            &records,
            &mut outline,
            scores,
            document.confirmed_skills.as_deref(),
            &rules,
            None,
        )?;
        snapshot::populate(&mut document, &outline, &records, &rules, &mut warnings)?;
        if pdf {
            let (fitted, metrics, trimmed) =
                ablebase_optimize::fit_document(document, &ranked, &DocumentOracle)?;
            document = fitted;
            report["page_count"] = json!(metrics.page_count);
            report["fill_ratio"] = json!(metrics.fill_ratio);
            report["trimmed"] = json!(trimmed);
            report["overflow_pages"] = json!(if pages == 0 {
                0
            } else {
                metrics.page_count.saturating_sub(pages as usize)
            });
            if pages > 0 && metrics.page_count > pages as usize {
                if self.strict_fit {
                    return Err(Error::Overflow {
                        pages: metrics.page_count,
                        target: pages as usize,
                        protected: vec!["profile".into()],
                    });
                }
                warnings.push(format!("PDF exceeds the {pages} page target"));
            }
        }
        for section in document.sections.iter().filter(|s| !s.hidden) {
            if let Some(target) = section.skill_target {
                let count: usize = section
                    .placements
                    .iter()
                    .filter(|p| p.kind == "skill_group")
                    .map(|p| p.children.len())
                    .sum();
                if count < target {
                    warnings.push(format!("{}: selected {count} of {target} requested skills after confirmation, eligibility and fitting",section.title));
                }
            }
        }
        let view = ResolvedDocument::resolve(&document)?;
        report["omitted_required_skills"] = json!(view.omitted_skills(&document.required_skills));
        report["printed"] = view.printed();
        report["warnings"] = json!(warnings);
        let saved = db.create_resume(self.label.unwrap_or_else(|| "Resume".into()), document)?;
        Ok(json!({"resume_id":saved.resume_id,"revision":saved.revision,"report":report}))
    }
}
