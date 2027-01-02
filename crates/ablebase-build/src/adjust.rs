use crate::{
    generate::{snapshot, DocumentOracle},
    manual::preview_resume,
    review::Catalog,
};
use ablebase_core::{
    builder::Outline,
    document::{Document, Resume, Section},
    models::Included,
    scoring, template,
    validate::RuleContext,
    Db, Error, Result,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

pub(crate) fn evidence(path: &Path, id: &str, section: Option<&str>) -> Result<Value> {
    let db = Db::read_current(path)?;
    let doc = db.resume(id)?.document;
    let mut result = candidates(&db, &doc, section)?;
    result["resume_id"] = json!(id);
    Ok(result)
}

pub(crate) fn candidates(db: &Db, doc: &Document, section: Option<&str>) -> Result<Value> {
    let sections: Vec<_> = doc
        .sections
        .iter()
        .filter(|s| section.is_none_or(|id| s.id == id))
        .collect();
    if section.is_some() && sections.is_empty() {
        return Err(Error::InvalidParams("unknown section_id".into()));
    }
    let mut selected = Vec::new();
    for s in &sections {
        if s.hidden {
            continue;
        }
        for p in s.placements.iter().filter(|p| !p.hidden) {
            for child in std::iter::once(p).chain(p.children.iter().filter(|p| !p.hidden)) {
                if let Some(id) = &child.source_id {
                    if !selected.contains(id) {
                        selected.push(id.clone());
                    }
                }
            }
        }
    }
    let rules = RuleContext::load(db)?;
    let mut candidates = Vec::new();
    let mut variants = crate::review::variants(db)?;
    for record in db.records()? {
        let targets: Vec<_> = sections.iter().filter(|s| s.accepts(&record)).collect();
        let confirmed = record.preset != "skill"
            || doc
                .confirmed_skills
                .as_ref()
                .is_none_or(|ids| ids.contains(&record.id));
        let reason = if record.excluded() {
            Some("excluded_source")
        } else if targets.is_empty() {
            Some("no_matching_section")
        } else if !targets.iter().any(|s| s.allowed(&record, &rules)) {
            Some(if record.preset == "skill" {
                "unlinked_skill"
            } else {
                "min_course_number"
            })
        } else {
            None
        };
        let confirmation_reason = (!confirmed).then_some("not_confirmed");
        let ids: Vec<_> = targets
            .iter()
            .filter(|s| s.allowed(&record, &rules))
            .map(|s| &s.id)
            .collect();
        candidates.push(json!({"source_id":record.id,"kind":record.preset,"title":if record.id=="profile" {record.data["summary"].as_str().unwrap_or_default().to_string()} else {record.primary()},"subtitle":record.data["organization"].as_str().or(record.data["category"].as_str()),"eligible":reason.is_none(),"reason":reason,"confirmed":confirmed,"confirmation_reason":confirmation_reason,"section_ids":ids}));
        for b in record.bullets {
            let why = if b.exclude {
                Some("excluded_source")
            } else {
                reason
            };
            candidates.push(json!({"source_id":b.id,"kind":"bullet","parent_id":record.id,"text":b.text,"eligible":why.is_none(),"reason":why,"confirmed":confirmed,"confirmation_reason":confirmation_reason,"section_ids":ids,"variants":variants.remove(&b.id).unwrap_or_default()}));
        }
    }
    Ok(json!({"selected_ids":selected,"candidates":candidates}))
}

pub(crate) fn select(
    catalog: &Catalog,
    presentation: u32,
    section: &mut Section,
    mut ids: Vec<String>,
    parent_id: Option<String>,
    replace: bool,
    mut placement_id: Option<String>,
) -> Result<()> {
    let selected: HashSet<_> = ids.iter().collect();
    if selected.len() != ids.len() {
        return Err(Error::InvalidParams("duplicate source_ids".into()));
    }
    if replace {
        let mut retained = HashSet::new();
        let mut keep = |p: &mut ablebase_core::document::Placement| {
            let Some(id) = &p.source_id else { return true };
            if !selected.contains(id) {
                return false;
            }
            retained.insert(id.clone());
            p.manual = true;
            true
        };
        section.placements.retain_mut(|p| {
            if !keep(p) {
                return false;
            }
            p.children.retain_mut(&mut keep);
            p.kind != "skill_group" || p.manual || !p.children.is_empty()
        });
        ids.retain(|id| !retained.contains(id));
    }
    ids.sort_by_key(|id| catalog.parents.contains_key(id));
    for id in ids {
        let mut p = catalog
            .source(&id, None, presentation)
            .ok_or_else(|| Error::InvalidParams(format!("unknown source_id: {id}")))?;
        p.id = placement_id
            .take()
            .unwrap_or_else(ablebase_core::store::new_id);
        p.manual = true;
        if let Some(key) = &parent_id {
            let parent = section
                .placements
                .iter_mut()
                .find(|p| p.id == *key)
                .ok_or_else(|| Error::InvalidParams("unknown parent_id".into()))?;
            crate::manual::check_parent(&p, parent)?;
            parent.children.push(p);
        } else if let Some(source) = catalog
            .parents
            .get(&id)
            .filter(|_| !section.sources.iter().any(|s| s == "bullet"))
        {
            let mut parents = section
                .placements
                .iter_mut()
                .filter(|p| p.source_id.as_ref() == Some(source));
            let parent = parents.next().ok_or_else(|| {
                Error::InvalidParams(
                    "include the bullet parent or choose a standalone bullet section".into(),
                )
            })?;
            if parents.next().is_some() {
                return Err(Error::InvalidParams(
                    "choose a parent_id for repeated evidence".into(),
                ));
            }
            parent.children.push(p);
        } else {
            section.placements.push(p);
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Adjust {
    resume_id: String,
    expected_revision: u64,
    page_target: Option<f64>,
    #[serde(default)]
    apply: bool,
    preview_id: Option<String>,
}

fn refill(db: &Db, doc: &mut Document) -> Result<(Included, Vec<String>)> {
    let mut outline = Outline {
        sections: doc
            .sections
            .iter()
            .cloned()
            .map(|s| s.with_placements(vec![]))
            .collect(),
        style: doc.style.clone(),
        refilling: true,
    };
    let records = db.records()?;
    let rules = RuleContext::load(db)?;
    let confirmed = doc.confirmed_skills.as_deref();
    let scores = scoring::score_posting(db, doc.posting.as_deref(), confirmed)?;
    let mut warnings = scores.warnings.clone();
    let ranked = ablebase_optimize::select_document(
        &records,
        &mut outline,
        scores,
        confirmed,
        &rules,
        Some(doc),
    )?;
    let mut additions = crate::manual::empty_document(outline.clone(), doc.page_target)?;
    additions.presentation = doc.presentation;
    snapshot::populate(&mut additions, &outline, &records, &rules, &mut warnings)?;
    for (dest, added) in doc.sections.iter_mut().zip(additions.sections) {
        for p in added.placements {
            if let Some(parent) = dest.placements.iter_mut().find(|v| {
                !v.hidden
                    && ((p.kind == "skill_group"
                        && v.kind == p.kind
                        && p.fields["title"] == v.fields["title"])
                        || (p.source_id.is_some() && p.source_id == v.source_id))
            }) {
                parent.children.extend(p.children);
            } else {
                dest.placements.push(p);
            }
        }
    }
    Ok((ranked, warnings))
}

impl Adjust {
    pub fn run(self, path: &Path, add: bool) -> Result<Value> {
        let db = if self.apply {
            Db::open_documents(path)?
        } else {
            Db::read_current(path)?
        };
        let mut changes = Value::Null;
        let update = |r: &mut Resume| -> Result<()> {
            let doc = &mut r.document;
            if let Some(target) = self.page_target {
                doc.page_target = template::pages(target)?;
                if doc.page_target == 0 {
                    doc.strict_fit = false;
                }
            }
            let before: HashMap<_, _> =
                doc.placements().map(|p| (p.id.clone(), p.manual)).collect();
            let (ranked, warnings) = if add {
                let result = refill(&db, doc)?;
                // Protect all existing placements for this fit only.
                for p in doc.sections.iter_mut().flat_map(|s| &mut s.placements) {
                    if before.contains_key(&p.id) {
                        p.manual = true;
                    }
                    for child in &mut p.children {
                        if before.contains_key(&child.id) {
                            child.manual = true;
                        }
                    }
                }
                result
            } else {
                ablebase_optimize::apply_section_limits(doc, &RuleContext::load(&db)?);
                let mut ranked = Included::default();
                for p in doc.visible() {
                    if let Some(id) = &p.source_id {
                        match p.kind.as_str() {
                            "skill" => ranked.skills.push(id.clone()),
                            "bullet" => ranked.bullets.push(id.clone()),
                            _ => ranked.entities.push(id.clone()),
                        }
                    }
                }
                (ranked, vec![])
            };
            let (mut fitted, _, _) =
                ablebase_optimize::fit_document(doc.clone(), &ranked, &DocumentOracle)?;
            for p in fitted.sections.iter_mut().flat_map(|s| &mut s.placements) {
                if let Some(manual) = before.get(&p.id) {
                    p.manual = *manual;
                }
                for child in &mut p.children {
                    if let Some(manual) = before.get(&child.id) {
                        child.manual = *manual;
                    }
                }
            }
            let after: HashSet<_> = fitted.placements().map(|p| &p.id).collect();
            let mut removed: Vec<_> = before.keys().filter(|k| !after.contains(*k)).collect();
            removed.sort();
            let added: Vec<_> = fitted
                .placements()
                .filter(|p| !before.contains_key(&p.id))
                .map(|p| &p.id)
                .collect();
            let mut added_sources: Vec<_> = fitted
                .placements()
                .filter(|p| !before.contains_key(&p.id))
                .map(|p| (p.source_id.clone(), p.kind.clone(), p.fields.clone()))
                .collect();
            added_sources.sort();
            let digest = crate::manual::library_digest(&db)?;
            let token = ablebase_render::sha256_hex(
                json!([
                    self.resume_id,
                    self.expected_revision,
                    self.page_target,
                    add,
                    removed,
                    added_sources,
                    fitted.page_target,
                    digest
                ])
                .to_string()
                .as_bytes(),
            );
            if self.apply {
                if let Some(expected) = &self.preview_id {
                    if expected != &token {
                        return Err(Error::Conflict(
                            "Proposal changed since preview. Preview again.".into(),
                        ));
                    }
                }
            }
            changes =
                json!({"added":added,"removed":removed,"fit_warnings":warnings,"preview_id":token});
            *doc = fitted;
            Ok(())
        };
        let mut result = if self.apply {
            serde_json::to_value(db.change_resume(
                &self.resume_id,
                self.expected_revision,
                update,
            )?)?
        } else {
            let mut r = db.resume(&self.resume_id)?;
            if r.revision != self.expected_revision {
                return Err(Error::Conflict("stale resume revision".into()));
            }
            let mut update = update;
            update(&mut r)?;
            preview_resume(&mut crate::review::Sources::new(&db), &r, false)?
        };
        if let (Some(out), Value::Object(fields)) = (result.as_object_mut(), changes) {
            out.extend(fields);
        }
        Ok(result)
    }
}
