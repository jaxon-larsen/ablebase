//! Selection evidence catalog for Desktop "Choose evidence".
//! Owns eligibility, effective hidden (including parent-hidden bullets), and include buckets.

use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

use crate::db::Db;
use crate::entity::BulletRef;
use crate::error::{Error, Result};
use crate::models::{EntityKind, Included, PresentationOverrides};
use crate::presentation::{is_hidden, resolve_text};

#[derive(Debug, Clone, Serialize)]
pub struct EvidenceChoice {
    pub id: String,
    pub text: String,
    /// `entities` | `bullets` | `skills`
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EvidenceGroup {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choice: Option<EvidenceChoice>,
    pub bullets: Vec<EvidenceChoice>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EvidenceSection {
    pub title: &'static str,
    pub kind: &'static str,
    pub groups: Vec<EvidenceGroup>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EvidenceCatalog {
    pub selection_id: String,
    pub included_ids: Vec<String>,
    pub sections: Vec<EvidenceSection>,
}

fn effective_hidden(presentation: &PresentationOverrides, id: &str) -> bool {
    if is_hidden(presentation, id) {
        return true;
    }
    if let Some(parent) = BulletRef::entity_id_of(id) {
        return is_hidden(presentation, parent);
    }
    false
}

fn bucket_for(kind: EntityKind) -> &'static str {
    if kind == EntityKind::Skill {
        "skills"
    } else {
        "entities"
    }
}

fn entity_title(kind: EntityKind, value: &Value) -> String {
    match kind {
        EntityKind::Experience => format!(
            "{} · {}",
            value
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Role"),
            value
                .get("organization")
                .and_then(|v| v.as_str())
                .unwrap_or("")
        )
        .trim()
        .to_string(),
        EntityKind::Education => {
            let inst = value
                .get("institution")
                .and_then(|v| v.as_str())
                .unwrap_or("School");
            match value.get("degree").and_then(|v| v.as_str()) {
                Some(d) if !d.is_empty() => format!("{inst} — {d}"),
                _ => inst.to_string(),
            }
        }
        EntityKind::Class => format!(
            "{} — {}",
            value.get("code").and_then(|v| v.as_str()).unwrap_or(""),
            value
                .get("name")
                .or_else(|| value.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("Class")
        )
        .trim()
        .to_string(),
        EntityKind::Publication => value
            .get("title")
            .or_else(|| value.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or("Publication")
            .to_string(),
        EntityKind::Profile => value
            .get("full_name")
            .and_then(|v| v.as_str())
            .unwrap_or("Profile")
            .to_string(),
        _ => value
            .get("name")
            .or_else(|| value.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or("Item")
            .to_string(),
    }
}

fn list_kind_values(db: &Db, kind: EntityKind) -> Result<Vec<Value>> {
    let v = match kind {
        EntityKind::Experience => serde_json::to_value(db.list_experience()?)?,
        EntityKind::Education => serde_json::to_value(db.list_education()?)?,
        EntityKind::Project => serde_json::to_value(db.list_projects()?)?,
        EntityKind::Skill => serde_json::to_value(db.list_skills()?)?,
        EntityKind::Award => serde_json::to_value(db.list_awards()?)?,
        EntityKind::Certification => serde_json::to_value(db.list_certifications()?)?,
        EntityKind::Class => serde_json::to_value(db.list_classes()?)?,
        EntityKind::Publication => serde_json::to_value(db.list_publications()?)?,
        other => {
            return Err(Error::InvalidParams(format!(
                "unsupported evidence kind {}",
                other.as_str()
            )))
        }
    };
    Ok(v.as_array().cloned().unwrap_or_default())
}

/// Build the evidence picker catalog for a selection.
pub fn selection_evidence(db: &Db, selection_id: &str) -> Result<EvidenceCatalog> {
    let sel = db.get_selection(selection_id)?;
    let presentation = &sel.presentation;

    let mut included_ids = Vec::new();
    for id in sel
        .included
        .entities
        .iter()
        .chain(sel.included.bullets.iter())
        .chain(sel.included.skills.iter())
    {
        if !effective_hidden(presentation, id) {
            included_ids.push(id.clone());
        }
    }
    let included_set: HashSet<&str> = included_ids.iter().map(String::as_str).collect();

    let all_bullets = db.list_bullets(None)?;
    let mut by_parent: HashMap<String, Vec<_>> = HashMap::new();
    for b in all_bullets {
        by_parent.entry(b.entity_id.clone()).or_default().push(b);
    }

    let evidence_kinds = [
        EntityKind::Experience,
        EntityKind::Education,
        EntityKind::Project,
        EntityKind::Skill,
        EntityKind::Award,
        EntityKind::Certification,
        EntityKind::Class,
        EntityKind::Publication,
    ];

    let mut sections = Vec::new();
    for kind in evidence_kinds {
        let entities = list_kind_values(db, kind)?;
        let mut groups = Vec::new();
        for entity_val in entities {
            let id = entity_val
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if id.is_empty() {
                continue;
            }
            let exclude = entity_val
                .get("exclude")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let needs_bullet = kind.requires_included_bullets();
            let title =
                resolve_text(presentation, &id, &entity_title(kind, &entity_val)).to_string();

            let bullets: Vec<EvidenceChoice> = if needs_bullet || kind == EntityKind::Publication {
                by_parent
                    .get(&id)
                    .map(|list| {
                        list.iter()
                            .filter_map(|bullet| {
                                let ref_id = bullet.id.clone();
                                if (exclude || bullet.exclude)
                                    && !included_set.contains(ref_id.as_str())
                                {
                                    return None;
                                }
                                let text =
                                    resolve_text(presentation, &ref_id, &bullet.text).to_string();
                                Some(EvidenceChoice {
                                    id: ref_id,
                                    text,
                                    kind: "bullets",
                                    parent_id: Some(id.clone()),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

            let choice = if !needs_bullet && (!exclude || included_set.contains(id.as_str())) {
                Some(EvidenceChoice {
                    id: id.clone(),
                    text: title.clone(),
                    kind: bucket_for(kind),
                    parent_id: None,
                })
            } else {
                None
            };

            if choice.is_some() || !bullets.is_empty() {
                groups.push(EvidenceGroup {
                    id,
                    title,
                    choice,
                    bullets,
                });
            }
        }
        if !groups.is_empty() {
            sections.push(EvidenceSection {
                title: kind.label(),
                kind: kind.as_str(),
                groups,
            });
        }
    }

    Ok(EvidenceCatalog {
        selection_id: selection_id.to_string(),
        included_ids,
        sections,
    })
}

fn ids(value: &Value, key: &str) -> Result<Vec<String>> {
    if value.is_null() {
        return Ok(Vec::new());
    }
    serde_json::from_value(value.clone())
        .map_err(|_| Error::InvalidParams(format!("{key} must be an array of ids")))
}

fn push_unique(list: &mut Vec<String>, id: &str) {
    if !list.iter().any(|item| item == id) {
        list.push(id.to_owned());
    }
}

fn resolve_refs(db: &Db, mut list: Vec<String>, bullets_only: bool) -> Result<Vec<String>> {
    for id in &mut list {
        if bullets_only || id.contains(':') {
            *id = db.resolve_bullet_id(id)?;
        }
    }
    Ok(list)
}

fn additions(db: &Db, value: &Value) -> Result<Included> {
    let mut add = if value.is_object() {
        serde_json::from_value::<Included>(value.clone())
            .map_err(|e| Error::InvalidParams(e.to_string()))?
    } else {
        let mut add = Included::default();
        for id in ids(value, "include")? {
            if id.contains(':') {
                add.bullets.push(id);
            } else if EntityKind::Skill.id_matches(&id)
                || id.contains("/skills/")
                || id.contains("/tools/")
            {
                add.skills.push(id);
            } else {
                add.entities.push(id);
            }
        }
        add
    };
    if add
        .entities
        .iter()
        .chain(&add.skills)
        .any(|id| id.contains(':'))
    {
        return Err(Error::InvalidParams(
            "put bullet references in include.bullets".into(),
        ));
    }
    add.bullets = resolve_refs(db, add.bullets, true)?;
    Ok(add)
}

/// Restore exactly the chosen children unless the caller supplied a new subset.
/// New entries use all available children. Explicit empty lists request a title only.
fn restore_children(
    db: &Db,
    sel: &mut crate::Selection,
    add: &mut Included,
    title_only: bool,
) -> Result<()> {
    for parent in &add.entities {
        let saved = sel.presentation.removed_bullets.remove(parent);
        let needs_bullets = sel.presentation.outline.is_none()
            && EntityKind::from_id(parent).is_some_and(|k| k.requires_included_bullets());
        if title_only {
            if needs_bullets {
                return Err(Error::InvalidParams(format!(
                    "{parent} requires bullets in an original draft"
                )));
            }
            continue;
        }
        // Including an already selected title-only entry is idempotent.
        if sel.included.entities.contains(parent) && !sel.presentation.hidden.contains(parent) {
            continue;
        }
        if add
            .bullets
            .iter()
            .chain(&sel.included.bullets)
            .any(|id| BulletRef::entity_id_of(id) == Some(parent))
        {
            continue;
        }
        if sel.presentation.outline.is_none()
            && !EntityKind::from_id(parent).is_some_and(|kind| kind.has_bullets())
        {
            continue;
        }
        let mut found = false;
        for b in db.list_bullets(Some(parent))? {
            if !b.exclude
                && !sel.presentation.hidden.contains(&b.id)
                && saved.as_ref().is_none_or(|ids| ids.contains(&b.id))
            {
                add.bullets.push(b.id);
                found = true;
            }
        }
        if !found && needs_bullets {
            return Err(Error::InvalidParams(format!(
                "{parent} needs at least one available bullet. Include its full ID."
            )));
        }
    }
    Ok(())
}

/// Explicit includes use a unique matching section. Never re-fill the outline
/// to make a single edit, since doing so could rearrange other placements.
fn place_additions(db: &Db, prefs: &mut PresentationOverrides, add: &Included) -> Result<()> {
    let Some(mut outline) = prefs.outline.take() else {
        return Ok(());
    };
    let mut records = None;
    for id in add.entities.iter().chain(&add.skills).chain(&add.bullets) {
        if outline
            .sections
            .iter()
            .filter(|s| !s.hidden)
            .flat_map(|s| &s.placements)
            .any(|x| x.source == *id || x.bullets.contains(id))
        {
            continue;
        }
        let parent = BulletRef::entity_id_of(id).unwrap_or(id);
        // A repeated entry can have a different bullet list at each placement.
        // Never pick a destination based on section order.
        let destinations: Vec<_> = outline
            .sections
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.hidden)
            .flat_map(|(si, s)| {
                s.placements
                    .iter()
                    .enumerate()
                    .filter(move |(_, x)| x.source == parent)
                    .map(move |(pi, _)| (si, pi))
            })
            .collect();
        match destinations.as_slice() {
            [] => {}
            [(si, pi)] => {
                push_unique(&mut outline.sections[*si].placements[*pi].bullets, id);
                continue;
            }
            _ => {
                return Err(Error::Placement {
                    entry: parent.into(),
                    sections: destinations
                        .iter()
                        .map(|(si, _)| outline.sections[*si].id.clone())
                        .collect(),
                })
            }
        }
        if records.is_none() {
            records = Some(db.records()?);
        }
        let record = records
            .iter()
            .flatten()
            .find(|r| r.id == parent)
            .ok_or_else(|| Error::InvalidParams(format!("unknown entry: {parent}")))?;
        let mut matching: Vec<_> = outline
            .sections
            .iter_mut()
            .filter(|s| {
                s.accepts(record, prefs)
                    && (s.sources.contains(&record.preset)
                        || (parent.starts_with("custom/")
                            && s.sources.iter().any(|src| src == "other")))
            })
            .collect();
        if matching.len() != 1 {
            return Err(Error::Placement {
                entry: parent.into(),
                sections: matching.iter().map(|s| s.id.clone()).collect(),
            });
        }
        let section = matching.pop().unwrap();
        section.placements.push(crate::builder::Placement {
            id: crate::store::new_id(),
            source: parent.into(),
            manual: true,
            bullets: if id == parent {
                vec![]
            } else {
                vec![id.clone()]
            },
            ..Default::default()
        });
    }
    prefs.outline = Some(outline);
    Ok(())
}

/// Desktop Choose evidence pins new choices. Selection patch pins only explicit requests.
pub fn apply_evidence(db: &Db, selection_id: &str, patch: &Value) -> Result<Value> {
    patch_selection(db, selection_id, patch, true)
}

pub(crate) fn patch_selection(
    db: &Db,
    selection_id: &str,
    patch: &Value,
    pin_added: bool,
) -> Result<Value> {
    db.with_immediate_tx(|| {
        let prior = db.get_selection(selection_id)?;
        let mut sel = prior.clone();
        let mut add = additions(db, &patch["include"])?;
        let title_only = patch
            .get("title_only")
            .map(|v| {
                v.as_bool()
                    .ok_or_else(|| Error::InvalidParams("title_only must be boolean".into()))
            })
            .transpose()?
            .unwrap_or(false)
            || patch["include"]["bullets"]
                .as_array()
                .is_some_and(Vec::is_empty);
        if title_only && !add.bullets.is_empty() {
            return Err(Error::InvalidParams(
                "title_only conflicts with explicit bullets".into(),
            ));
        }
        let requested_bullets = add.bullets.clone();
        restore_children(db, &mut sel, &mut add, title_only)?;
        // An explicit replacement subset supersedes children kept on a hidden placement.
        // Plain re-inclusion leaves the placement and its order alone.
        let mut replace = Vec::new();
        if title_only {
            replace.extend(add.entities.iter().cloned());
        }
        for id in &requested_bullets {
            if let Some(parent) = BulletRef::entity_id_of(id) {
                if sel.presentation.hidden.iter().any(|h| h == parent) {
                    push_unique(&mut replace, parent);
                    sel.presentation.removed_bullets.remove(parent);
                }
            }
        }
        for parent in replace {
            sel.included
                .bullets
                .retain(|b| BulletRef::entity_id_of(b) != Some(&parent));
            if let Some(outline) = &mut sel.presentation.outline {
                for section in &mut outline.sections {
                    section.placements.retain(|p| {
                        BulletRef::entity_id_of(&p.source) != Some(&parent)
                            || add.bullets.contains(&p.source)
                    });
                    for place in section.placements.iter_mut().filter(|x| x.source == parent) {
                        place.bullets.retain(|b| add.bullets.contains(b));
                    }
                }
            }
        }
        let exclude = resolve_refs(db, ids(&patch["exclude"], "exclude")?, false)?;
        // A deleted bullet may still have a saved hide that needs clearing.
        let mut unhide = ids(&patch["unhide"], "unhide")?;
        for id in &mut unhide {
            if id.contains(':') && !sel.presentation.hidden.contains(id) {
                *id = db.resolve_bullet_id(id)?;
            }
        }
        let picks = &mut sel.included;
        let prefs = &mut sel.presentation;
        prefs.hidden.retain(|id| !unhide.contains(id));
        for (bucket, additions) in [
            (&mut picks.entities, &add.entities),
            (&mut picks.skills, &add.skills),
            (&mut picks.bullets, &add.bullets),
        ] {
            for id in additions {
                push_unique(bucket, id);
                prefs
                    .hidden
                    .retain(|key| key != id && BulletRef::entity_id_of(id) != Some(key.as_str()));
            }
        }
        if !add.entities.is_empty() || !add.skills.is_empty() || !add.bullets.is_empty() {
            place_additions(db, prefs, &add)?;
        }
        for id in &add.bullets {
            if let Some(parent) = BulletRef::entity_id_of(id) {
                push_unique(&mut picks.entities, parent);
            }
        }
        // A selected child can create its own parent header at render time.
        // Keep the exclusion as a draft override so re-ranking cannot undo it.
        for id in &exclude {
            push_unique(&mut prefs.hidden, id);
            if !id.contains(':') {
                let children: Vec<_> = picks
                    .bullets
                    .iter()
                    .filter(|item| BulletRef::entity_id_of(item) == Some(id.as_str()))
                    .cloned()
                    .collect();
                if !children.is_empty() || (prefs.outline.is_some() && picks.entities.contains(id))
                {
                    prefs.removed_bullets.insert(id.clone(), children);
                }
            }
            picks.entities.retain(|item| item != id);
            picks.skills.retain(|item| item != id);
            picks
                .bullets
                .retain(|item| item != id && BulletRef::entity_id_of(item) != Some(id.as_str()));
        }
        if prefs.outline.is_none() && !exclude.is_empty() {
            picks.prune_orphaned_parents();
        }
        if let Some(value) = patch.get("bullet_order") {
            prefs.bullet_order = resolve_refs(db, ids(value, "bullet_order")?, true)?;
        }
        if let Some(value) = patch.get("entity_order") {
            prefs.entity_order = ids(value, "entity_order")?;
        }
        let mut bullets = resolve_refs(db, ids(&patch["pin_bullets"], "pin_bullets")?, true)?;
        let mut entities = ids(&patch["pin_entities"], "pin_entities")?;
        if pin_added {
            bullets.extend(add.bullets);
            entities.extend(add.entities);
        }
        for (pinned, selected, requested) in [
            (&mut prefs.pinned_bullets, &picks.bullets, bullets),
            (&mut prefs.pinned_entities, &picks.entities, entities),
        ] {
            pinned.retain(|id| selected.contains(id));
            for id in requested {
                if selected.contains(&id) {
                    push_unique(pinned, &id);
                }
            }
        }
        // Desktop protects a placement as a unit. Make explicit CLI pins visible
        // to the same section budget and refit logic on a template.
        if let Some(outline) = &mut prefs.outline {
            for place in outline.sections.iter_mut().flat_map(|s| &mut s.placements) {
                if prefs.pinned_entities.contains(&place.source)
                    || prefs.pinned_bullets.contains(&place.source)
                    || place
                        .bullets
                        .iter()
                        .any(|id| prefs.pinned_bullets.contains(id))
                {
                    place.manual = true;
                }
            }
        }
        crate::builder::save_draft(db, &mut sel, Some(&prior))?;
        Ok(serde_json::to_value(db.get_selection(selection_id)?)?)
    })
}

/// Set or clear a library skill heading override.
pub fn skill_set_heading(db: &Db, skill_id: &str, heading: Option<&str>) -> Result<Value> {
    if !EntityKind::Skill.id_matches(skill_id) {
        return Err(Error::InvalidParams(format!(
            "skill_id must be a skill id, got {skill_id}"
        )));
    }
    db.with_immediate_tx(|| {
        let mut settings = db.get_settings()?;
        let heading = heading.map(str::trim).filter(|s| !s.is_empty());
        if let Some(h) = heading {
            db.get_skill(skill_id)?;
            if !settings.presentation.skill_headings.iter().any(|x| x == h) {
                return Err(Error::InvalidParams(format!(
                    "heading must be one of {:?}",
                    settings.presentation.skill_headings
                )));
            }
            settings
                .presentation
                .skill_heading_overrides
                .insert(skill_id.to_string(), h.to_string());
        } else {
            settings
                .presentation
                .skill_heading_overrides
                .remove(skill_id);
        }
        let saved = db.upsert_settings(&settings)?;
        Ok(json!({
            "skill_id": skill_id,
            "heading": heading,
            "skill_headings": saved.presentation.skill_headings,
            "skill_heading_overrides": saved.presentation.skill_heading_overrides,
        }))
    })
}

/// Merge a partial settings object into the stored settings.
///
/// * Unknown top-level and nested keys are rejected (typos are errors, not no-ops).
/// * Section objects (`presentation`, `scoring`, `rules`, …) merge field-by-field.
/// * String-map fields (`scoring.aliases`, `presentation.category_map`,
///   `presentation.section_titles`, `presentation.skill_heading_overrides`) deep-merge entry by
///   entry; a `null` entry **deletes** that key.
/// * For every other field, `null` is a value (e.g. `presentation.max_skills: null` = no cap),
///   never a removal.
pub fn settings_patch(db: &Db, patch: &Value) -> Result<Value> {
    let raw = match patch.get("settings") {
        Some(inner) => {
            if patch.as_object().is_some_and(|o| o.len() > 1) {
                return Err(Error::InvalidParams(
                    "settings.patch: pass either `settings: {…}` or the fields directly, not both"
                        .into(),
                ));
            }
            inner
        }
        None => patch,
    };
    crate::models::reject_unknown_settings_keys(raw, "settings.patch")?;
    let patch = raw
        .as_object()
        .ok_or_else(|| Error::InvalidParams("settings.patch requires an object".into()))?;
    db.with_immediate_tx(|| {
        let current = db.get_settings()?;
        let mut value = serde_json::to_value(&current)?;
        let obj = value
            .as_object_mut()
            .ok_or_else(|| Error::Internal("settings serialize failed".into()))?;
        for (key, part) in patch {
            match part {
                Value::Object(src) => {
                    if !crate::models::SETTINGS_SECTION_KEYS
                        .iter()
                        .any(|(name, _)| name == key)
                    {
                        return Err(Error::InvalidParams(format!(
                            "settings.patch: '{key}' must not be an object"
                        )));
                    }
                    let dst = obj
                        .entry(key.clone())
                        .or_insert_with(|| Value::Object(Default::default()))
                        .as_object_mut()
                        .ok_or_else(|| Error::Internal(format!("settings.{key} not an object")))?;
                    merge_settings_section(key, dst, src)?;
                }
                other => {
                    if crate::models::SETTINGS_SECTION_KEYS
                        .iter()
                        .any(|(name, _)| name == key)
                    {
                        return Err(Error::InvalidParams(format!(
                            "settings.patch: '{key}' must be a JSON object"
                        )));
                    }
                    obj.insert(key.clone(), other.clone());
                }
            }
        }
        let parsed: crate::models::LibrarySettings =
            serde_json::from_value(value).map_err(|e| Error::InvalidParams(e.to_string()))?;
        let saved = db.upsert_settings(&parsed)?;
        Ok(serde_json::to_value(saved)?)
    })
}

fn merge_settings_section(
    section: &str,
    dst: &mut serde_json::Map<String, Value>,
    src: &serde_json::Map<String, Value>,
) -> Result<()> {
    for (field, part) in src {
        let map_rule = crate::models::SETTINGS_MAP_FIELDS
            .iter()
            .find(|(s, f, _)| *s == section && f == field);
        let Some((_, _, lowercase_keys)) = map_rule else {
            // Scalars and arrays replace wholesale; `null` is a legitimate value.
            dst.insert(field.clone(), part.clone());
            continue;
        };
        let entries = part.as_object().ok_or_else(|| {
            Error::InvalidParams(format!(
                "settings.patch: '{section}.{field}' must be an object of entries (null deletes an entry)"
            ))
        })?;
        let target = dst
            .entry(field.clone())
            .or_insert_with(|| Value::Object(Default::default()))
            .as_object_mut()
            .ok_or_else(|| Error::Internal(format!("settings.{section}.{field} not an object")))?;
        for (raw_key, entry) in entries {
            let key = if *lowercase_keys {
                raw_key.trim().to_lowercase()
            } else {
                raw_key.trim().to_string()
            };
            if key.is_empty() {
                return Err(Error::InvalidParams(format!(
                    "settings.patch: '{section}.{field}' has an empty key"
                )));
            }
            if entry.is_null() {
                target.remove(&key);
            } else {
                target.insert(key, entry.clone());
            }
        }
    }
    Ok(())
}
