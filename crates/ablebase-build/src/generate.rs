//! API 3 generation never persists a job, selection or intermediate draft.
pub(crate) mod assembly;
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
        let db = Db::read_current(path)?;
        let proposal = matching::match_posting(&db, text.as_deref())?;
        let rules = RuleContext::load(&db)?;
        let mut peers = rules.possible_duplicates();
        let general = scoring::score_posting(&db, None, None)?.skill_scores;
        let skills:serde_json::Map<_,_>=rules.skill_details.values().filter(|s|!s.exclude).map(|s|{
            (s.id.clone(),json!({"name":s.name,"aliases":s.aliases,"category":s.category,
                "linked":rules.linked_skills.contains(&s.id),"possible_duplicates":peers.remove(s.id.as_str()).unwrap_or_default(),
                "general_score":general.get(&s.id).copied().unwrap_or_default()}))
        }).collect();
        Ok(
            json!({"skills":skills,"matched":proposal.matched,"unresolved":proposal.unresolved,"unmatched_jd_terms":proposal.unmatched_jd_terms}),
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
        db.with_immediate_tx(|| {
            let label = self.label.take().unwrap_or_else(|| "Resume".into());
            let (document, report) = self.propose(&db, text)?;
            let saved = db.create_resume(label, document)?;
            Ok(json!({"resume_id":saved.resume_id,"revision":saved.revision,"report":report}))
        })
    }
    fn propose(self, db: &Db, text: Option<String>) -> Result<(Document, Value)> {
        let (mut outline, pages) =
            crate::manual::outline(db, self.template_id, self.sections, self.page_target)?;
        let pdf = self.format == ResumeFileKind::Pdf;
        if self.strict_fit && (!pdf || pages == 0) {
            return Err(Error::InvalidParams(
                "strict fitting requires a positive PDF page target".into(),
            ));
        }
        let mut document = crate::manual::empty_document(outline.clone(), pages)?;
        document.strict_fit = self.strict_fit;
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
        let printed: std::collections::HashSet<_> = document
            .visible()
            .filter(|p| p.kind == "skill")
            .filter_map(|p| p.source_id.as_deref())
            .collect();
        for (id, others) in rules.possible_duplicates() {
            if printed.contains(id) {
                for other in others
                    .into_iter()
                    .filter(|other| id < *other && printed.contains(other))
                {
                    warnings.push(format!(
                        "Check possible duplicate skills {} and {}",
                        rules.skill_details[id].name, rules.skill_details[other].name
                    ));
                }
            }
        }
        report["warnings"] = json!(warnings);
        Ok((document, report))
    }
}

/// Exercise the actual layout with sample text. No library records, drafts or receipts.
pub(crate) fn template_preview(db: &Db, id: &str) -> Result<Value> {
    use snapshot::item;
    let (outline, pages) = db.template(id)?.definition.into_outline()?;
    let mut doc = crate::manual::empty_document(outline, pages)?;
    doc.profile.insert("full_name".into(), "Alex Rivera".into());
    doc.profile
        .insert("email".into(), "alex@example.org".into());
    doc.profile.insert("location".into(), "Portland, OR".into());
    for section in &mut doc.sections {
        let source = section
            .sources
            .first()
            .map(String::as_str)
            .unwrap_or_default();
        let example=match source{
            "summary"=>item("paragraph",None,"text","Operations specialist who helps community teams deliver programs and measure results."),
            "skill"=>item("paragraph",None,"text","Data analysis, project planning, facilitation, public speaking"),
            "education"=>item("entry",None,"title","Northwest College · B.A. in Economics"),
            "publication"=>item("entry",None,"title","Community access to public services · Journal of Regional Studies"),
            "class"=>item("paragraph",None,"text","Statistics, public policy, program evaluation"),
            "experience"|"project"|"research"=>{
                let mut role=item("role",None,"title",match source{"project"=>"Community survey","research"=>"Research associate",_=>"Program coordinator"});
                role.fields.insert("organization".into(),"River Center".into());
                role.fields.insert("dates".into(),"2023 – 2025".into());
                role.children.push(item("bullet",None,"text","Analyzed 500 survey responses to identify gaps in local services."));
                role.children.push(item("bullet",None,"text","Led workshops with six community partners."));
                role
            }
            _=>item("paragraph",None,"text","Regional education initiative · Community partnerships"),
        };
        section.placements.push(example);
    }
    let view = ResolvedDocument::resolve(&doc)?;
    let mut result = serde_json::to_value(&view)?;
    result["svg"] = json!(view.thumbnail()?);
    Ok(result)
}
