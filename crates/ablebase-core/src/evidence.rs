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
                                let ref_id = format!("{}:{}", id, bullet.position);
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

/// Apply `include` (object or flat id list), `exclude`, and `unhide` to a selection.
/// Returns newly added `(bullets, entities)` so callers can pin them if desired.
pub(crate) fn apply_selection_patch_fields(
    sel: &mut crate::models::Selection,
    patch: &Value,
) -> Result<(Vec<String>, Vec<String>)> {
    let mut added_bullets = Vec::new();
    let mut added_entities = Vec::new();
    let include = patch.get("include");

    if let Some(typed) = include.filter(|value| value.is_object()) {
        let typed: Included = serde_json::from_value(typed.clone())
            .map_err(|e| Error::InvalidParams(e.to_string()))?;
        for id in typed.entities {
            if !sel.included.entities.contains(&id) {
                sel.included.entities.push(id.clone());
            }
            added_entities.push(id);
        }
        for id in typed.bullets {
            if !sel.included.bullets.contains(&id) {
                sel.included.bullets.push(id.clone());
            }
            added_bullets.push(id);
        }
        for id in typed.skills {
            if !sel.included.skills.contains(&id) {
                sel.included.skills.push(id);
            }
        }
    } else if let Some(inc) = include.and_then(Value::as_array) {
        for item in inc {
            if let Some(s) = item.as_str() {
                if crate::BulletRef::entity_id_of(s).is_some() {
                    if !sel.included.bullets.iter().any(|b| b == s) {
                        sel.included.bullets.push(s.to_string());
                    }
                    added_bullets.push(s.to_string());
                } else if EntityKind::Skill.id_matches(s)
                    || s.contains("/skills/")
                    || s.contains("/tools/")
                {
                    if !sel.included.skills.iter().any(|b| b == s) {
                        sel.included.skills.push(s.to_string());
                    }
                } else {
                    if !sel.included.entities.iter().any(|b| b == s) {
                        sel.included.entities.push(s.to_string());
                    }
                    added_entities.push(s.to_string());
                }
            }
        }
    }

    if let Some(exc) = patch.get("exclude").and_then(|v| v.as_array()) {
        for item in exc {
            if let Some(s) = item.as_str() {
                sel.included.bullets.retain(|b| b != s);
                sel.included.skills.retain(|b| b != s);
                sel.included.entities.retain(|b| b != s);
            }
        }
    }
    if let Some(unhide) = patch.get("unhide").and_then(Value::as_array) {
        sel.presentation.hidden.retain(|id| {
            !unhide
                .iter()
                .any(|value| value.as_str() == Some(id.as_str()))
        });
    }
    for (key, slot) in [
        ("bullet_order", &mut sel.presentation.bullet_order),
        ("entity_order", &mut sel.presentation.entity_order),
    ] {
        match patch.get(key) {
            None => {}
            Some(Value::Null) => slot.clear(),
            Some(v) => {
                *slot = serde_json::from_value(v.clone()).map_err(|_| {
                    Error::InvalidParams(format!("{key} must be an array of ids"))
                })?;
            }
        }
    }

    Ok((added_bullets, added_entities))
}

/// Apply evidence include/exclude/unhide and pin newly included items (Desktop Choose evidence).
pub fn apply_evidence(db: &Db, selection_id: &str, patch: &Value) -> Result<Value> {
    db.with_immediate_tx(|| {
        let mut sel = db.get_selection(selection_id)?;
        let (pin_bullets, pin_entities) = apply_selection_patch_fields(&mut sel, patch)?;

        // Prune orphaned parent entities whose kind requires bullets (e.g., if user unchecked all bullets).
        let active_bullet_parents: HashSet<&str> = sel
            .included
            .bullets
            .iter()
            .filter_map(|b| crate::BulletRef::entity_id_of(b))
            .collect();
        sel.included.entities.retain(|id| {
            let needs_bullets =
                EntityKind::from_id(id).is_some_and(|k| k.requires_included_bullets());
            !needs_bullets || active_bullet_parents.contains(id.as_str())
        });

        let pinned = &mut sel.presentation.pinned_bullets;
        pinned.retain(|id| sel.included.bullets.contains(id));
        for id in &pin_bullets {
            if sel.included.bullets.contains(id) && !pinned.contains(id) {
                pinned.push(id.clone());
            }
        }
        let pinned_entities = &mut sel.presentation.pinned_entities;
        pinned_entities.retain(|id| sel.included.entities.contains(id));
        for id in &pin_entities {
            if sel.included.entities.contains(id) && !pinned_entities.contains(id) {
                pinned_entities.push(id.clone());
            }
        }

        db.upsert_selection(sel)?;
        let saved = db.get_selection(selection_id)?;
        Ok(serde_json::to_value(saved)?)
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
