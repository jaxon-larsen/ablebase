//! Rebuild a reviewed proposal under the write lock. No draft is used as scratch space.
use super::{notes::Notes, posting, present, Build, Posting};
use crate::{manual, review::Sources};
use ablebase_core::{
    builder::{self, Record, Section},
    document::Resume,
    validate::RuleContext,
    Db, Error, Result, ResumeFileKind,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Automatic,
    Manual,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Assembly {
    mode: Mode,
    label: String,
    template_id: Option<String>,
    page_target: Option<f64>,
    #[serde(default)]
    strict_fit: bool,
    #[serde(default, deserialize_with = "definitions")]
    sections: Option<Vec<Section>>,
    #[serde(default, deserialize_with = "present")]
    posting: Option<Posting>,
    #[serde(default, deserialize_with = "present")]
    confirmed_skills: Option<Vec<String>>,
    #[serde(default)]
    confirm: bool,
    preview_id: Option<String>,
    basis_id: Option<String>,
    #[serde(default)]
    edits: manual::AssemblyEdits,
}

// Built-in section defaults use random IDs. A replay needs the same IDs in both processes.
fn definitions<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Vec<Section>>, D::Error> {
    let mut sections = Vec::<Value>::deserialize(d)?;
    for (i, s) in sections.iter_mut().enumerate() {
        if let Some(o) = s.as_object_mut() {
            o.entry("id")
                .or_insert_with(|| json!(format!("outline-{i}")));
        }
    }
    serde_json::from_value(Value::Array(sections))
        .map(Some)
        .map_err(serde::de::Error::custom)
}

fn suggestions(records: &[Record]) -> Vec<Section> {
    let mut kinds = Vec::new();
    for r in records {
        let kind = if r.id == "profile" {
            if r.data["summary"]
                .as_str()
                .is_none_or(|s| s.trim().is_empty())
            {
                continue;
            }
            "summary"
        } else {
            &r.preset
        };
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    let order = [
        "summary",
        "experience",
        "education",
        "skill",
        "project",
        "certification",
        "publication",
        "class",
        "award",
    ];
    kinds.sort_by_key(|kind| order.iter().position(|k| k == kind).unwrap_or(order.len()));
    kinds
        .into_iter()
        .enumerate()
        .map(|(i, k)| Section {
            id: format!("suggested-{i}"),
            title: builder::title(k),
            sources: vec![k.to_string()],
            ..Default::default()
        })
        .collect()
}

fn digest(value: Value) -> String {
    ablebase_render::sha256_hex(value.to_string().as_bytes())
}

impl Assembly {
    pub fn run(self, path: &Path) -> Result<Value> {
        if self.label.trim().is_empty() || self.confirm != self.preview_id.is_some() {
            return Err(Error::InvalidParams(
                "Provide a name and use confirm with preview_id only when saving".into(),
            ));
        }
        if self.confirm {
            let db = Db::open_documents(path)?;
            db.with_immediate_tx(|| self.review(path, &db))
        } else {
            self.review(path, &Db::read_current(path)?)
        }
    }

    fn review(self, path: &Path, db: &Db) -> Result<Value> {
        let records = db.records()?;
        let suggested = suggestions(&records);
        let infer = self.sections.is_none();
        let sections = self.sections.unwrap_or_else(|| suggested.clone());
        let template_id = match self.template_id {
            Some(id) => id,
            None => db.default_template_id()?,
        };
        let posting = posting(self.posting)?;
        let template = db.template(&template_id)?;
        let basis = digest(json!([
            path.canonicalize()
                .map_err(|e| Error::InvalidParams(e.to_string()))?,
            records,
            db.list_entity_links(None)?,
            db.list_revisions(None, 1)?.first().map(|r| r.id),
            self.mode,
            template_id,
            template.revision,
            template.definition.style,
            self.page_target,
            infer,
            sections,
            posting,
            self.confirmed_skills
        ]));
        let build = Build {
            posting: None,
            confirmed_skills: self.confirmed_skills,
            accept_matches: false,
            label: None,
            template_id: Some(template_id),
            sections: Some(sections),
            page_target: self.page_target,
            strict_fit: false,
            format: ResumeFileKind::Pdf,
        };
        let (mut document, mut report, mut notes) = match self.mode {
            Mode::Automatic => build.propose(db, posting)?,
            Mode::Manual => {
                if posting.is_some() || build.confirmed_skills.is_some() {
                    return Err(Error::InvalidParams(
                        "Manual assembly does not use a posting".into(),
                    ));
                }
                let (outline, pages) =
                    manual::outline(db, build.template_id, build.sections, build.page_target)?;
                let mut doc = manual::empty_document(outline, pages)?;
                if let Some(profile) = records.iter().find(|r| r.id == "profile") {
                    let contact = super::snapshot::contact(profile);
                    doc.profile = contact.fields.clone();
                    doc.profile_links = contact.links.clone();
                    doc.contact_baseline = Some(contact);
                }
                (doc, json!({"trimmed":[]}), Notes::default())
            }
        };
        notes.inferred = infer;
        if infer {
            document.sections.retain(|s| !s.placements.is_empty());
        }
        // Stable, document-local occurrence IDs make a second, independent invocation replayable.
        for (i, s) in document.sections.iter_mut().enumerate() {
            for (j, p) in s.placements.iter_mut().enumerate() {
                p.id = format!("pick-{i}-{j}");
                for (k, c) in p.children.iter_mut().enumerate() {
                    c.id = format!("pick-{i}-{j}-{k}");
                }
            }
        }
        let basis = digest(json!([basis, document]));
        if self.basis_id.as_ref().is_some_and(|id| id != &basis) {
            return Err(Error::Conflict(
                "The source of this selection changed. Review a fresh proposal.".into(),
            ));
        }
        let mut proposal = Resume {
            resume_id: String::new(),
            label: self.label,
            revision: 0,
            created_at: String::new(),
            updated_at: String::new(),
            document,
        };
        let mut sources = Sources::new(db);
        self.edits
            .apply(&mut sources, &mut proposal, self.basis_id.is_some())?;
        if infer {
            proposal.document.sections.retain(|s| {
                !s.placements.is_empty() || !suggested.iter().any(|initial| initial.id == s.id)
            });
        }
        proposal.document.strict_fit = self.strict_fit;
        let target = proposal.document.page_target as usize;
        if self.strict_fit && target == 0 {
            return Err(Error::InvalidParams(
                "Strict fit needs a positive page target".into(),
            ));
        }
        let mut result = manual::preview_resume(&mut sources, &proposal, false)?;
        let pages = result["page_count"].as_u64().unwrap_or_default() as usize;
        let token = digest(json!([
            basis,
            proposal.label,
            proposal.document,
            self.strict_fit,
            pages
        ]));
        report["page_count"] = json!(pages);
        report["warnings"] =
            json!(notes.finish(&proposal.document, &RuleContext::load(db)?, Some(pages)));
        report["overflow_pages"] = result["overflow_pages"].clone();
        report["printed"] = result["printed"].clone();
        report["omitted_required_skills"] = result["omitted_required_skills"].clone();
        if self.confirm {
            if self.preview_id.as_ref() != Some(&token) {
                return Err(Error::Conflict(
                    "The Library or proposal changed. Review the latest selection before saving."
                        .into(),
                ));
            }
            if self.strict_fit && pages > target {
                return Err(Error::Overflow {
                    pages,
                    target,
                    protected: vec!["selection".into()],
                });
            }
            let saved = db.create_resume(proposal.label, proposal.document)?;
            return Ok(
                json!({"resume_id":saved.resume_id,"revision":saved.revision,"label":saved.label,"report":report}),
            );
        }
        let mut picker = proposal.document;
        for s in &suggested {
            if !picker.sections.iter().any(|t| t.id == s.id) {
                picker.sections.push(s.clone().with_placements(Vec::new()));
            }
        }
        result["candidates"] = crate::adjust::candidates(db, &picker, None)?["candidates"].take();
        result["suggestions"] = json!(suggested);
        result["basis_id"] = json!(basis);
        result["preview_id"] = json!(token);
        result["report"] = report;
        Ok(result)
    }
}
