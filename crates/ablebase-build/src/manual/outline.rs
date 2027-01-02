use super::*;
use ablebase_core::document::Section;
use serde::{Deserializer, Serialize};

fn limit<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Option<T>>, D::Error> {
    Option::deserialize(d).map(Some)
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Patch {
    section_id: String,
    title: Option<String>,
    hidden: Option<bool>,
    manual_only: Option<bool>,
    linked_only: Option<bool>,
    sources: Option<Vec<String>>,
    tags: Option<Vec<String>>,
    exclude_tags: Option<Vec<String>>,
    order: Option<String>,
    #[serde(default, deserialize_with = "limit")]
    max_entries: Option<Option<usize>>,
    #[serde(default, deserialize_with = "limit")]
    max_bullets: Option<Option<usize>>,
    #[serde(default, deserialize_with = "limit", alias = "max_bullets_per_entry")]
    per_entry: Option<Option<usize>>,
    #[serde(default, deserialize_with = "limit")]
    max_skills_per_heading: Option<Option<usize>>,
    #[serde(default, deserialize_with = "limit")]
    skill_target: Option<Option<usize>>,
    #[serde(default, deserialize_with = "limit")]
    min_course_number: Option<Option<u32>>,
}
impl Patch {
    pub(super) fn apply(self, doc: &mut Document) -> Result<()> {
        let section = section_mut(doc, &self.section_id)?;
        macro_rules! patch { ($($field:ident),*)=>{$(if let Some(value)=self.$field{section.$field=value;})*}; }
        patch!(
            title,
            hidden,
            manual_only,
            linked_only,
            sources,
            tags,
            exclude_tags,
            order,
            max_entries,
            max_bullets,
            per_entry,
            max_skills_per_heading,
            skill_target,
            min_course_number
        );
        if !matches!(section.order.as_str(), "" | "name" | "rank" | "date") {
            return Err(Error::InvalidParams("invalid section order".into()));
        }
        section.validate_limits()
    }
}

pub(super) fn section_mut<'a>(doc: &'a mut Document, id: &str) -> Result<&'a mut Section> {
    doc.sections
        .iter_mut()
        .find(|s| s.id == id)
        .ok_or_else(|| Error::InvalidParams(format!("unknown section_id: {id}")))
}

pub(super) fn move_section(
    doc: &mut Document,
    id: &str,
    index: Option<usize>,
    remove: bool,
) -> Result<()> {
    let pos = doc
        .sections
        .iter()
        .position(|s| s.id == id)
        .ok_or_else(|| Error::InvalidParams(format!("unknown section_id: {id}")))?;
    let section = doc.sections.remove(pos);
    if let Some(i) = index {
        if i > doc.sections.len() {
            return Err(Error::InvalidParams("invalid section index".into()));
        }
        doc.sections.insert(i, section);
    } else if !remove && !section.placements.is_empty() {
        return Err(Error::InvalidParams(
            "set remove_placements to remove a populated section".into(),
        ));
    }
    Ok(())
}

pub(super) fn siblings<'a>(
    doc: &'a mut Document,
    id: &str,
) -> Result<(&'a mut Vec<Placement>, usize)> {
    for s in &mut doc.sections {
        if let Some(i) = s.placements.iter().position(|p| p.id == id) {
            return Ok((&mut s.placements, i));
        }
        for p in &mut s.placements {
            if let Some(i) = p.children.iter().position(|p| p.id == id) {
                return Ok((&mut p.children, i));
            }
        }
    }
    Err(Error::InvalidParams(format!("unknown placement_id: {id}")))
}

pub(super) fn move_item(
    doc: &mut Document,
    id: &str,
    index: usize,
    section: Option<String>,
    parent: Option<String>,
) -> Result<()> {
    let (items, i) = siblings(doc, id)?;
    let mut p = items.remove(i);
    p.manual = true;
    let items = match (section, parent) {
        (Some(s), None) => &mut section_mut(doc, &s)?.placements,
        (None, Some(key)) => {
            let dest = placement_mut(doc, &key)?;
            check_parent(&p, dest)?;
            &mut dest.children
        }
        (None, None) => items,
        _ => return Err(Error::InvalidParams("specify one destination".into())),
    };
    if index > items.len() {
        return Err(Error::InvalidParams("invalid placement index".into()));
    }
    items.insert(index, p);
    Ok(())
}

fn copy_field(from: &Fields, to: &mut Fields, key: &str) {
    if let Some(v) = from.get(key) {
        to.insert(key.into(), v.clone());
    } else {
        to.remove(key);
    }
}

pub(super) fn use_library(
    catalog: &crate::review::Catalog,
    doc: &mut Document,
    id: &str,
    field: &str,
) -> Result<()> {
    let link = field.strip_prefix("links.");
    if id == "profile" {
        let p = catalog
            .items
            .get(id)
            .ok_or_else(|| Error::NotFound(id.into()))?;
        let base = doc.contact_baseline.get_or_insert_with(Default::default);
        if let Some(key) = link {
            copy_field(&p.links, &mut doc.profile_links, key);
            copy_field(&p.links, &mut base.links, key);
        } else {
            copy_field(&p.fields, &mut doc.profile, field);
            copy_field(&p.fields, &mut base.fields, field);
        }
    } else {
        let presentation = doc.presentation;
        let p = placement_mut(doc, id)?;
        let source = p
            .source_id
            .as_deref()
            .ok_or_else(|| Error::InvalidParams("no source".into()))?;
        let current = catalog
            .current(p, presentation)
            .ok_or_else(|| Error::NotFound(source.into()))?;
        if let Some(key) = link {
            copy_field(&current.links, &mut p.links, key);
        } else {
            copy_field(&current.fields, &mut p.fields, field);
        }
        p.manual = true;
    }
    Ok(())
}
