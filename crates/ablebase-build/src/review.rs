//! Live comparisons never substitute library values in the submitted document.
use crate::generate::snapshot::{contact, entry, item};
use ablebase_core::{
    builder::Record,
    document::{Placement, Resume, PRESENTATION},
    links::{self, LinkRef, LinkStatus},
    Db, Error, Result,
};
use ablebase_render::{sha256_hex, ResolvedDocument};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::Path,
};

// One lazy catalog per request, shared by edits and their dry-run review.
pub(crate) struct Sources<'a> {
    db: &'a Db,
    loaded: Option<Catalog>,
}
impl<'a> Sources<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db, loaded: None }
    }
    pub fn get(&mut self) -> Result<&Catalog> {
        if let Some(ref loaded) = self.loaded {
            return Ok(loaded);
        }
        Ok(self.loaded.insert(Catalog::load(self.db)?))
    }
}

type Variants = HashMap<String, std::collections::BTreeMap<String, String>>;
pub(crate) fn variants(db: &Db) -> Result<Variants> {
    let mut by_bullet = Variants::new();
    for (id, bullet, text) in db.variant_rows(None)? {
        by_bullet.entry(bullet).or_default().insert(id, text);
    }
    Ok(by_bullet)
}

pub(crate) struct Catalog {
    variants: Variants,
    pub items: HashMap<String, Placement>,
    pub excluded: HashSet<String>,
    pub parents: HashMap<String, String>,
    records: HashMap<String, Record>,
    skills: HashMap<String, String>,
}
impl Catalog {
    pub fn load(db: &Db) -> Result<Self> {
        let records = db.records()?;
        let names = records
            .iter()
            .filter(|r| r.preset == "skill")
            .map(|r| (r.id.clone(), r.primary()))
            .collect();
        let mut items = HashMap::new();
        let mut excluded = HashSet::new();
        let mut parents = HashMap::new();
        let mut by_id = HashMap::new();
        for r in records {
            if r.excluded() {
                excluded.insert(r.id.clone());
            }
            let value = match r.preset.as_str() {
                "skill" => item("skill", Some(&r.id), "name", &r.primary()),
                "profile" => {
                    let data = contact(&r);
                    let mut p = item(
                        "paragraph",
                        Some(&r.id),
                        "text",
                        r.data["summary"].as_str().unwrap_or_default(),
                    );
                    p.fields.extend(data.fields);
                    p.links = data.links;
                    p
                }
                _ => entry(&r, &names, PRESENTATION),
            };
            items.insert(r.id.clone(), value);
            for b in &r.bullets {
                if b.exclude || excluded.contains(&r.id) {
                    excluded.insert(b.id.clone());
                }
                parents.insert(b.id.clone(), r.id.clone());
                items.insert(b.id.clone(), item("bullet", Some(&b.id), "text", &b.text));
            }
            by_id.insert(r.id.clone(), r);
        }
        Ok(Self {
            variants: variants(db)?,
            items,
            excluded,
            parents,
            records: by_id,
            skills: names,
        })
    }
    pub fn source(&self, id: &str, variant: Option<&str>, presentation: u32) -> Option<Placement> {
        let mut p = self.items.get(id)?.clone();
        if presentation != PRESENTATION && matches!(p.kind.as_str(), "role" | "entry") {
            p = entry(self.records.get(id)?, &self.skills, presentation);
        }
        if let Some(key) = variant {
            let text = self.variants.get(id)?.get(key)?.clone();
            p.fields.insert("text".into(), text);
            p.variant_id = Some(key.into());
        }
        if id == "profile" {
            p.fields.retain(|k, _| k == "text");
            p.links.clear();
        }
        Some(p)
    }

    /// What the Library now offers this placement. Formatted drafts leave out a
    /// project's status, but one added by hand still compares with the real value.
    pub fn current(&self, p: &Placement, presentation: u32) -> Option<Placement> {
        let id = p.source_id.as_deref()?;
        let mut now = self.source(id, p.variant_id.as_deref(), presentation)?;
        if presentation > 0 && p.fields.contains_key("status") {
            if let Some(record) = self.records.get(id).filter(|r| r.preset == "project") {
                if let Some(status) = record.data["status"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                {
                    now.fields.insert("status".into(), status.into());
                }
            }
        }
        Some(now)
    }
}

#[derive(Serialize)]
struct Issue {
    id: String,
    code: &'static str,
    placement_id: Option<String>,
    source_id: Option<String>,
    field: String,
    draft: Value,
    library: Value,
    allowed_actions: Vec<&'static str>,
}
#[derive(Default, Serialize)]
struct Review {
    warnings: Vec<Issue>,
    differences: Vec<Issue>,
}

impl Review {
    fn add(&mut self, r: &Resume, mut issue: Issue, variant: Option<&str>) {
        issue.id = sha256_hex(
            json!([
                r.resume_id,
                variant,
                issue.code,
                issue.placement_id,
                issue.source_id,
                issue.field,
                issue.draft,
                issue.library
            ])
            .to_string()
            .as_bytes(),
        );
        if issue.allowed_actions.contains(&"acknowledge")
            && r.document.acknowledgments.contains(&issue.id)
        {
            return;
        }
        if issue.code == "library_difference" {
            self.differences.push(issue)
        } else {
            self.warnings.push(issue)
        }
    }
    fn warning(
        &mut self,
        r: &Resume,
        code: &'static str,
        id: Option<String>,
        field: &str,
        value: Value,
        expected: Value,
    ) {
        self.add(
            r,
            Issue {
                id: String::new(),
                code,
                placement_id: None,
                source_id: id,
                field: field.into(),
                draft: value,
                library: expected,
                allowed_actions: vec!["edit"],
            },
            None,
        );
    }

    fn hidden_copy(
        &mut self,
        r: &Resume,
        p: &Placement,
        record: &Record,
        skills: &HashMap<String, String>,
    ) -> bool {
        let details = p.fields.get("details").map(String::as_str).unwrap_or("");
        if !leaks_hidden(details, record, skills) {
            return false;
        }
        let filtered = record.resume_field_text(skills);
        let exact = details == record.field_text(skills);
        self.add(
            r,
            Issue {
                id: String::new(),
                code: "hidden_fields",
                placement_id: Some(p.id.clone()),
                source_id: p.source_id.clone(),
                field: "details".into(),
                draft: json!("Private Library fields are still in this draft"),
                library: json!(filtered),
                allowed_actions: if exact {
                    vec!["use_library", "edit"]
                } else {
                    vec!["edit"]
                },
            },
            p.variant_id.as_deref(),
        );
        true
    }
    fn compare(
        &mut self,
        r: &Resume,
        p: &Placement,
        source: &Placement,
        is_contact: bool,
        skip_details: bool,
    ) {
        for (prefix, a, b) in [
            ("", &p.fields, &source.fields),
            ("links.", &p.links, &source.links),
        ] {
            for key in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
                if skip_details && prefix.is_empty() && key == "details" {
                    continue;
                }
                if a.get(key) == b.get(key) {
                    continue;
                }
                let mut issue = Issue {
                    id: String::new(),
                    code: "library_difference",
                    placement_id: Some(p.id.clone()),
                    source_id: p.source_id.clone(),
                    field: format!("{prefix}{key}"),
                    draft: json!(a.get(key)),
                    library: json!(b.get(key)),
                    allowed_actions: vec!["acknowledge", "use_library"],
                };
                if is_contact {
                    issue.code = "contact_changed";
                    let actual = if prefix.is_empty() {
                        &r.document.profile
                    } else {
                        &r.document.profile_links
                    };
                    issue.draft = json!(actual.get(key));
                }
                self.add(r, issue, p.variant_id.as_deref());
            }
        }
    }
    fn sources(&mut self, sources: &mut Sources, r: &Resume) -> Result<()> {
        if r.document.contact_baseline.is_none()
            && !r.document.visible().any(|p| p.source_id.is_some())
        {
            return Ok(());
        }
        let catalog = sources.get()?;
        if let Some(base) = &r.document.contact_baseline {
            let saved = Placement {
                id: "profile".into(),
                source_id: Some("profile".into()),
                fields: base.fields.clone(),
                links: base.links.clone(),
                ..Default::default()
            };
            if let Some(mut now) = catalog.items.get("profile").cloned() {
                now.fields.remove("text");
                self.compare(r, &saved, &now, true, false);
            } else {
                self.unavailable(r, &saved, "missing_source");
            }
        }
        for p in r.document.visible() {
            let Some(id) = p.source_id.as_deref() else {
                continue;
            };
            // Exclusion only affects automatic selection, so check private text first.
            let leaked = catalog
                .records
                .get(id)
                .is_some_and(|record| self.hidden_copy(r, p, record, &catalog.skills));
            if catalog.excluded.contains(id) {
                self.unavailable(r, p, "excluded_source");
                continue;
            }
            if let Some(now) = catalog.current(p, r.document.presentation) {
                self.compare(r, p, &now, false, leaked);
            } else {
                self.unavailable(r, p, "missing_source");
            }
        }
        Ok(())
    }
    fn unavailable(&mut self, r: &Resume, p: &Placement, code: &'static str) {
        self.add(
            r,
            Issue {
                id: String::new(),
                code,
                placement_id: Some(p.id.clone()),
                source_id: p.source_id.clone(),
                field: "source".into(),
                draft: json!({"fields":p.fields,"links":p.links}),
                library: Value::Null,
                allowed_actions: vec!["acknowledge", "remove_placement"],
            },
            p.variant_id.as_deref(),
        );
    }
}

fn inspect(
    sources: &mut Sources,
    r: &Resume,
    view: &ResolvedDocument,
    pages: usize,
    check_links: bool,
) -> Result<Review> {
    let mut review = Review::default();
    if let Err(e) = review.sources(sources, r) {
        review.warning(
            r,
            "library_unavailable",
            None,
            "source",
            json!(e.to_string()),
            Value::Null,
        );
    }
    let target = r.document.page_target as usize;
    if target > 0 && pages > target {
        review.warning(
            r,
            "page_overflow",
            None,
            "page_target",
            json!(pages),
            json!(target),
        );
    }
    for id in view.omitted_skills(&r.document.required_skills) {
        review.warning(
            r,
            "omitted_required_skill",
            Some(id.into()),
            "skills",
            json!(false),
            json!(true),
        );
    }
    if check_links {
        let refs = view
            .external_links()
            .filter(|(_, _, url)| !url.to_ascii_lowercase().starts_with("mailto:"))
            .map(|(id, label, url)| LinkRef {
                target: id.into(),
                field: label.into(),
                url: url.into(),
            })
            .collect();
        for link in links::check_refs(refs, true)?.items {
            if link.status != LinkStatus::Reachable {
                review.add(
                    r,
                    Issue {
                        id: String::new(),
                        code: "link_check_failed",
                        placement_id: Some(link.target),
                        source_id: None,
                        field: link.field,
                        draft: json!(link.url),
                        library: json!(link.status),
                        allowed_actions: vec!["edit", "retry"],
                    },
                    None,
                );
            }
        }
    }
    Ok(review)
}

fn leaks_hidden(details: &str, record: &Record, skills: &HashMap<String, String>) -> bool {
    let filtered = record.resume_field_text(skills);
    record
        .hidden_resume_tokens(skills)
        .iter()
        .any(|token| details.contains(token) && !filtered.contains(token))
}

pub(crate) fn attach(
    sources: &mut Sources,
    r: &Resume,
    view: &ResolvedDocument,
    pages: usize,
    check_links: bool,
    result: &mut Value,
) -> Result<()> {
    let review = inspect(sources, r, view, pages, check_links)?;
    result["warning_count"] = json!(review.warnings.len());
    result["warnings"] = json!(review.warnings);
    // Display names can change without changing warning identity or source IDs.
    for (issue, warning) in review.warnings.iter().enumerate() {
        if warning.code == "omitted_required_skill" {
            if let Some(name) = warning
                .source_id
                .as_ref()
                .and_then(|id| sources.get().ok()?.items.get(id))
                .and_then(|skill| skill.fields.get("name"))
            {
                result["warnings"][issue]["source_name"] = json!(name);
            }
        }
    }
    result["differences"] = json!(review.differences);
    Ok(())
}

pub(crate) fn review(path: &Path, id: &str, check_links: bool) -> Result<Value> {
    let db = Db::read_current(path)?;
    let r = db.resume(id)?;
    let view = ResolvedDocument::resolve(&r.document)?;
    let pages = view.measure()?.0;
    let mut result =
        json!({"resume_id":id,"revision":r.revision,"page_count":pages,"printed":view.printed()});
    attach(
        &mut Sources::new(&db),
        &r,
        &view,
        pages,
        check_links,
        &mut result,
    )?;
    Ok(result)
}

pub(crate) fn verify_use_library(
    sources: &mut Sources,
    r: &Resume,
    placement_id: &str,
    field: &str,
    expected_issue_id: &str,
) -> Result<()> {
    let view = ResolvedDocument::resolve(&r.document)?;
    let review = inspect(sources, r, &view, 0, false)?;
    let matched = review.differences.iter().chain(&review.warnings).any(|i| {
        i.placement_id.as_deref() == Some(placement_id)
            && i.field == field
            && i.allowed_actions.contains(&"use_library")
            && i.id == expected_issue_id
    });
    if !matched {
        return Err(Error::Conflict(
            "Library content changed since comparison. Refresh review before applying.".into(),
        ));
    }
    Ok(())
}

pub(crate) fn acknowledge(path: &Path, id: &str, expected: u64, ids: Vec<String>) -> Result<Value> {
    if ids.is_empty() || ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return Err(Error::InvalidParams("expected distinct issue_ids".into()));
    }
    let db = Db::open_documents(path)?;
    let saved = db.change_resume(id, expected, |r| {
        let view = ResolvedDocument::resolve(&r.document)?;
        let review = inspect(&mut Sources::new(&db), r, &view, view.measure()?.0, false)?;
        let eligible: HashSet<_> = review
            .differences
            .iter()
            .chain(&review.warnings)
            .filter(|i| i.allowed_actions.contains(&"acknowledge"))
            .map(|i| &i.id)
            .collect();
        if ids.iter().any(|id| !eligible.contains(id)) {
            return Err(Error::InvalidParams("stale or ineligible issue_ids".into()));
        }
        r.document.acknowledgments.extend(ids);
        Ok(())
    })?;
    Ok(serde_json::to_value(saved)?)
}
