use ablebase_core::{
    builder::{Outline, Record},
    document::{Document, Placement},
    store::new_id,
    validate::RuleContext,
    Error, Result,
};

use std::collections::HashMap;

pub(crate) fn item(kind: &str, source: Option<&str>, key: &str, value: &str) -> Placement {
    Placement {
        id: new_id(),
        kind: kind.into(),
        source_id: source.map(str::to_owned),
        fields: [(key.into(), value.into())].into(),
        ..Default::default()
    }
}

/// presentation is the document's version, so older drafts compare with the text they copied.
pub(crate) fn entry(
    record: &Record,
    skills: &HashMap<String, String>,
    presentation: u32,
) -> Placement {
    let data = &record.data;
    let kind = if record.preset == "experience" {
        "role"
    } else {
        "entry"
    };
    let mut result = item(kind, Some(&record.id), "title", &record.primary());
    for key in [
        "organization",
        "location",
        "degree",
        "gpa",
        "project_type",
        "minor",
        "graduation",
        "issuer",
        "code",
        "semester",
        "venue",
        "status",
    ] {
        if let Some(value) = data[key].as_str().filter(|s| !s.trim().is_empty()) {
            result.fields.insert(key.into(), value.into());
        }
    }
    let dates = ["start_date", "end_date", "date"]
        .iter()
        .filter_map(|k| data[*k].as_str())
        .collect::<Vec<_>>()
        .join(" - ");
    if !dates.is_empty() {
        result.fields.insert("dates".into(), dates);
    }
    if presentation > 0 {
        super::display::apply(record, &mut result.fields);
    }
    let extra = record.resume_field_text(skills);
    if !extra.trim().is_empty() {
        result.fields.insert("details".into(), extra);
    }
    result.links = record
        .display_links()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    result
}

pub(crate) fn populate(
    document: &mut Document,
    outline: &Outline,
    records: &[Record],
    rules: &RuleContext,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let by_id: HashMap<_, _> = records.iter().map(|r| (r.id.as_str(), r)).collect();
    let skills = rules
        .skill_details
        .iter()
        .map(|(id, s)| (id.clone(), s.name.clone()))
        .collect();
    let bullets: HashMap<_, _> = records
        .iter()
        .flat_map(|r| r.bullets.iter())
        .map(|b| (b.id.as_str(), b.text.as_str()))
        .collect();
    let bullet = |id: &str| -> Result<Placement> {
        let text = bullets.get(id).ok_or_else(|| Error::NotFound(id.into()))?;
        Ok(item("bullet", Some(id), "text", text))
    };
    if let Some(profile) = by_id.get("profile") {
        let contact = contact(profile);
        document.profile = contact.fields.clone();
        document.profile_links = contact.links.clone();
        document.contact_baseline = Some(contact);
    }
    for (section, selected) in document.sections.iter_mut().zip(&outline.sections) {
        if let Some(min) = section.min_course_number {
            for r in records.iter().filter(|r| {
                !selected.manual_only
                    && selected.accepts(r)
                    && !selected.course_allowed(&r.id, rules)
            }) {
                warnings.push(format!(
                    "{}: {} below course number {min}",
                    section.title, r.id
                ));
            }
        }
        let mut groups = HashMap::<&str, usize>::new();
        for pick in &selected.placements {
            let id = pick.source.as_str();
            let Some(record) = by_id.get(id) else {
                section.placements.push(bullet(id)?);
                continue;
            };
            if id == "profile" {
                if let Some(text) = record.data["summary"].as_str() {
                    section
                        .placements
                        .push(item("paragraph", Some(id), "text", text));
                }
            } else if record.preset == "skill" {
                let heading = rules
                    .skill_headings
                    .get(id)
                    .map(String::as_str)
                    .unwrap_or("Skills");
                let index = *groups.entry(heading).or_insert_with(|| {
                    section
                        .placements
                        .push(item("skill_group", None, "title", heading));
                    section.placements.len() - 1
                });
                section.placements[index].children.push(item(
                    "skill",
                    Some(id),
                    "name",
                    &record.primary(),
                ));
            } else {
                let mut parent = entry(record, &skills, document.presentation);
                parent.children = pick
                    .bullets
                    .iter()
                    .map(|b| bullet(b))
                    .collect::<Result<_>>()?;
                section.placements.push(parent);
            }
        }
    }
    document.validate()
}

use ablebase_core::document::Contact;
pub(crate) fn contact(profile: &Record) -> Contact {
    let mut contact = Contact::default();
    for key in ["full_name", "headline", "location", "email", "phone"] {
        if let Some(text) = profile.data[key].as_str() {
            contact.fields.insert(key.into(), text.into());
        }
    }
    if let Some(links) = profile.data["links"].as_object() {
        for (label, url) in links {
            if let Some(url) = url.as_str().filter(|s| !s.trim().is_empty()) {
                contact.links.insert(label.clone(), url.into());
            }
        }
    }
    for f in profile.published("resume").filter(|f| f["kind"] == "link") {
        if let (Some(label), Some(url)) = (f["label"].as_str(), f["content"].as_str()) {
            contact.links.insert(label.into(), url.into());
        }
    }
    contact
}
