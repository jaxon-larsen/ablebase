//! Shared editor endpoints. All mutation paths run as one immediate transaction.
use ablebase_core::{
    builder::{self, required, Outline, Placement, Section},
    store::new_id,
    validate::RuleContext,
    Db, Error, Result, Selection,
};
use ablebase_optimize::{collect_omitted_required_skills, DroppedItem};
use builder::sync;
use serde_json::{json, Value};

fn parse<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T> {
    serde_json::from_value(v.clone()).map_err(|e| Error::InvalidParams(e.to_string()))
}
fn outline(db: &Db, sel: &Selection) -> Result<Outline> {
    if let Some(o) = &sel.presentation.outline {
        return Ok(o.clone());
    }
    let mut o = builder::original(&db.get_settings()?, &sel.presentation);
    o.fill(db, &sel.included, &sel.presentation)?;
    Ok(o)
}
fn history(db: &Db, sel: &Selection, action: &str) -> Result<Value> {
    let other = if action == "undo" { "redo" } else { "undo" };
    let mut list = db.state(action, &sel.id)?.unwrap_or(json!([]));
    let prior = list
        .as_array_mut()
        .and_then(Vec::pop)
        .ok_or_else(|| Error::Conflict(format!("nothing to {action}")))?;
    let mut other_list = db.state(other, &sel.id)?.unwrap_or(json!([]));
    other_list
        .as_array_mut()
        .ok_or_else(|| Error::Internal("invalid history".into()))?
        .push(json!(sel));
    let next: Selection = parse(&prior)?;
    if next.id != sel.id {
        return Err(Error::Conflict("history mismatch".into()));
    }
    db.set_state(action, &sel.id, &list)?;
    db.set_state(other, &sel.id, &other_list)?;
    db.upsert_selection(next.clone())?;
    Ok(json!(next))
}
fn measure(db: &Db, sel: &Selection) -> Result<usize> {
    Ok(
        ablebase_render::TypstPageOracle::new(db, &db.get_settings()?, sel)
            .measure(&sel.included)?
            .0,
    )
}
fn refit(db: &Db, sel: &mut Selection, o: &mut Outline) -> Result<Value> {
    let original = sel.presentation.outline.is_none();
    let mut removed = vec![];
    loop {
        if !original {
            sel.presentation.outline = Some(o.clone());
        }
        let pages = measure(db, sel)?;
        if sel.page_target == 0. || pages <= sel.page_target as usize {
            return Ok(json!({"page_count":pages,"removed":removed,"outline":o}));
        }
        let score = |id: &str| {
            let Some(snapshot) = sel.score_snapshot.as_ref() else {
                return 0.;
            };
            ["bullet_scores", "entity_scores", "skill_scores"]
                .iter()
                .find_map(|k| snapshot[*k][id].as_f64())
                .unwrap_or(0.)
        };
        let mut lowest = None;
        let mut best = (i32::MAX, f64::INFINITY);
        for (si, s) in o.sections.iter().enumerate().filter(|(_, s)| !s.hidden) {
            for (pi, x) in s.placements.iter().enumerate().filter(|(_, x)| !x.manual) {
                if sel.presentation.pinned_entities.contains(&x.source)
                    || sel.presentation.pinned_bullets.contains(&x.source)
                    || sel.presentation.hidden.contains(&x.source)
                {
                    continue;
                }
                let candidate = x
                    .bullets
                    .iter()
                    .enumerate()
                    .filter(|(_, id)| {
                        !sel.presentation.pinned_bullets.contains(id)
                            && !sel.presentation.hidden.contains(id)
                    })
                    .min_by(|(_, a), (_, b)| score(a).total_cmp(&score(b)));
                if candidate.is_none() && !x.bullets.is_empty() {
                    continue;
                }
                let rank = (s.priority, score(candidate.map_or(&x.source, |(_, id)| id)));
                if rank <= best {
                    lowest = Some((si, pi, candidate.map(|(index, _)| index)));
                    best = rank;
                }
            }
        }
        let Some((si, pi, bullet)) = lowest else {
            return Err(Error::Overflow {
                pages,
                target: sel.page_target as usize,
                protected: sel
                    .presentation
                    .pinned_entities
                    .iter()
                    .chain(&sel.presentation.pinned_bullets)
                    .cloned()
                    .collect(),
            });
        };
        let places = &mut o.sections[si].placements;
        let id = if let Some(i) = bullet {
            places[pi].bullets.remove(i)
        } else {
            places.remove(pi).source
        };
        if original {
            // Measure and save the original format. The temporary outline is only
            // an index for choosing a candidate, never a replacement layout.
            sel.included.bullets.retain(|item| item != &id);
            sel.included.skills.retain(|item| item != &id);
            sel.included.entities.retain(|item| item != &id);
            sel.included.prune_orphaned_parents();
        }
        removed.push(id);
    }
}
pub fn handle(db: &Db, cmd: &str, p: &Value) -> Result<Value> {
    let id = p["selection_id"]
        .as_str()
        .or_else(|| p["id"].as_str())
        .unwrap_or("");
    match cmd {
        "entry.list" => return Ok(json!({"items":db.records()?})),
        "preset.list" => {
            return Ok(
                json!({"starters":builder::STARTERS.iter().map(|(key,label,_,_)|{let(o,pages)=builder::starter(key).unwrap();json!({"id":key,"name":label,"outline":o,"pages":pages})}).collect::<Vec<_>>(),"styles":({let mut styles=builder::styles();styles.push(builder::original(&db.get_settings()?,&Default::default()).style);styles}),"saved":db.states("preset")?}),
            )
        }
        "preset.save" => {
            let mut saved = p.clone();
            if let Some(obj) = saved.as_object_mut() {
                obj.remove("selection_id");
            }
            let key = new_id();
            required(p, "name")?;
            match required(p, "kind")? {
                "starter" => {
                    let mut o: Outline = parse(&p["outline"])?;
                    o.validate()?;
                    for s in &mut o.sections {
                        s.placements.clear();
                        s.id = new_id()
                    }
                    saved =
                        json!({"name":p["name"],"kind":"starter","outline":o,"pages":p["pages"]});
                }
                "style" => {
                    let mut o = Outline {
                        style: parse(&p["style"])?,
                        ..Default::default()
                    };
                    o.validate()?;
                    saved["style"]["name"] = p["name"].clone();
                }
                "entry" => {
                    for f in saved["fields"]
                        .as_array_mut()
                        .ok_or_else(|| Error::InvalidParams("fields required".into()))?
                    {
                        f["value"] = Value::Null;
                    }
                }
                _ => return Err(Error::InvalidParams("unknown preset type".into())),
            }
            saved["id"] = json!(key);
            db.set_state("preset", &key, &saved)?;
            return Ok(saved);
        }
        "preset.delete" => {
            db.remove_state("preset", required(p, "id")?)?;
            return Ok(json!({"deleted":true}));
        }
        "resume.list" => return Ok(json!({"items":db.list_selections()?})),
        "history.exports" => {
            return Ok(
                json!({"items":db.states("export")?.into_iter().filter(|x|x["selection_id"]==id).collect::<Vec<_>>()}),
            )
        }
        _ => {}
    }
    let created = match cmd {
        "bullet.create" => Some(db.create_bullet(
            required(p, "entity_id")?,
            required(p, "text")?,
            p["exclude"] == true,
            p["exclude_from_portfolio"] == true,
        )?),
        "entry.create" | "entry.update" => Some(db.entry_write(p, cmd == "entry.create")?),
        _ => None,
    };
    if let Some(key) = &created {
        if !p["selection_id"].is_string() {
            return Ok(json!({"id":key}));
        }
    }
    let mut sel = db.get_selection(id)?;
    let prior = sel.clone();
    let mut o = outline(db, &sel)?;
    let mut placement_id = None;
    match cmd {
        "resume.get" | "review.get" => {
            for section in &mut o.sections {
                section.apply_order(&sel.presentation);
            }
            let mut warnings = sync(db, &mut sel, &o)?;
            let mut report = db.state("report", id)?.unwrap_or(json!({}));
            let settings = db.get_settings()?;
            if let Some(messages) = report["warnings"].as_array_mut() {
                let was_short = messages
                    .iter()
                    .any(|m| m.as_str().is_some_and(builder::is_skill_warning));
                messages.retain(|m| !m.as_str().is_some_and(builder::is_skill_warning));
                if was_short {
                    if let Some(message) =
                        builder::draft_skill_warning(&sel, &o, settings.presentation.min_skills)
                    {
                        messages.push(json!(message));
                    }
                }
            }
            let required_skills = sel
                .score_snapshot
                .as_ref()
                .and_then(|v| v["required_skills"].as_array())
                .map(|list| {
                    list.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let dropped: Vec<DroppedItem> =
                serde_json::from_value(report.get("dropped").cloned().unwrap_or(json!([])))
                    .unwrap_or_default();
            let trimmed: Vec<String> =
                serde_json::from_value(report.get("trimmed").cloned().unwrap_or(json!([])))
                    .unwrap_or_default();
            let rule_ctx = RuleContext::load(db, &settings, &sel.presentation)?;
            let omissions = collect_omitted_required_skills(
                &required_skills,
                &sel.printed().skills,
                &sel.presentation.hidden,
                &dropped,
                &trimmed,
                &rule_ctx,
            );
            let required = omissions
                .iter()
                .map(|skill| skill.id.clone())
                .collect::<Vec<_>>();
            report["omitted_required_skills"] = json!(omissions);
            let exports = db.states("export")?;
            if let Some(last) = exports
                .iter()
                .filter(|v| v["selection_id"] == id)
                .max_by_key(|v| v["time"].as_str())
            {
                if last["evidence"] != ablebase_render::evidence_digest(db, &prior)? {
                    warnings.push("Library evidence has changed since the last export.".into())
                }
            }
            return Ok(
                json!({"selection":sel,"printed":sel.printed(),"outline":o,"report":report,"warnings":warnings,"missing":required,"undo":db.state("undo",id)?.is_some_and(|v|v.as_array().is_some_and(|a|!a.is_empty())),"redo":db.state("redo",id)?.is_some_and(|v|v.as_array().is_some_and(|a|!a.is_empty()))}),
            );
        }
        "history.undo" | "history.redo" => return history(db, &sel, &cmd[8..]),
        "resume.duplicate" => {
            sel.id = format!("selection/{}", new_id());
            sel.label = Some(p["label"].as_str().unwrap_or("Copy").into());
            sel.created_at.clear();
            if let Some(outline) = sel.presentation.outline.as_mut() {
                for s in &mut outline.sections {
                    s.id = new_id();
                    for x in &mut s.placements {
                        x.id = new_id();
                    }
                }
                let next = outline.clone();
                sync(db, &mut sel, &next)?;
            }
            db.upsert_selection(sel.clone())?;
            return Ok(json!(sel));
        }
        "resume.refit" => {
            let preview = refit(db, &mut sel, &mut o)?;
            if p["apply"] != true {
                return Ok(preview);
            }
            if prior.presentation.outline.is_none() {
                builder::save_draft(db, &mut sel, Some(&prior))?;
                return Ok(json!({"selection":sel,"warnings":[]}));
            }
        }
        "resume.update" => {
            if let Some(v) = p.get("text") {
                for (key, t) in v.as_object().ok_or_else(|| {
                    Error::InvalidParams("text overrides must be an object".into())
                })? {
                    let edits = &mut sel.presentation.text;
                    let text = t.as_str().filter(|v| !v.trim().is_empty());
                    // Allow clearing a stale key even if its source no longer exists.
                    if text.is_none() && edits.remove(key).is_some() {
                        continue;
                    }
                    let id = if key.contains(':') {
                        db.resolve_bullet_id(key)?
                    } else {
                        key.clone()
                    };
                    if let Some(text) = text {
                        edits.remove(key);
                        edits.insert(id, text.into());
                    } else {
                        edits.remove(&id);
                    }
                }
            }
            if let Some(fields) = p.get("fields") {
                for (key, value) in fields
                    .as_object()
                    .ok_or_else(|| Error::InvalidParams("fields must be an object".into()))?
                {
                    if ablebase_core::EntityKind::Education.id_matches(key) {
                        let next = match value {
                            Value::Null => None,
                            Value::String(s) => Some(s.as_str()),
                            _ => {
                                return Err(Error::InvalidParams(
                                    "Expected field text or null to reset".into(),
                                ))
                            }
                        };
                        ablebase_core::presentation::set_education_override(
                            &mut sel.presentation,
                            key,
                            next,
                        )?;
                        continue;
                    }
                    match value {
                        Value::Null => {
                            sel.presentation.fields.remove(key);
                        }
                        Value::String(text) => {
                            sel.presentation.fields.insert(key.clone(), text.clone());
                        }
                        _ => {
                            return Err(Error::InvalidParams(
                                "Expected field text or null to reset".into(),
                            ))
                        }
                    }
                }
            }
            if let Some(v) = p.get("outline") {
                o = parse(v)?
            }
            if let Some(v) = p["label"].as_str() {
                sel.label = (!v.trim().is_empty()).then(|| v.trim().to_owned());
            }
            if let Some(v) = p.get("density") {
                sel.presentation.density = parse(v)?;
            }
            if let Some(v) = p["page_target"].as_u64() {
                sel.page_target = v as f32;
                o.unlimited = v == 0;
            }
            if p.get("outline").is_none() && p["restore_original"] != true {
                if let Some(outline) = &mut sel.presentation.outline {
                    outline.unlimited = sel.page_target == 0.;
                }
                builder::save_draft(db, &mut sel, Some(&prior))?;
                return Ok(json!({"selection":sel,"warnings":[]}));
            }
            if p["restore_original"] == true {
                sel.presentation.outline = None;
                builder::save_draft(db, &mut sel, Some(&prior))?;
                return Ok(json!(sel));
            }
        }
        "section.add" => o.sections.push(parse::<Section>(&p["section"])?),
        "section.remove" => {
            let key = required(p, "section_id")?;
            let pos = o
                .sections
                .iter()
                .position(|s| s.id == key)
                .ok_or_else(|| Error::NotFound(key.into()))?;
            o.sections.remove(pos);
        }
        "section.update" => {
            let next: Section = parse(&p["section"])?;
            *o.sections
                .iter_mut()
                .find(|s| s.id == next.id)
                .ok_or_else(|| Error::NotFound(next.id.clone()))? = next.clone()
        }
        "entry.create" | "entry.update" | "bullet.create" | "placement.add" => {
            let s = o
                .sections
                .iter_mut()
                .find(|s| p["section_id"] == s.id)
                .ok_or_else(|| Error::NotFound("section".into()))?;
            let source = if let Some(k) = created {
                k
            } else {
                required(p, "source")?.into()
            };
            if cmd == "bullet.create" && p["placement_id"].is_string() {
                let x = s
                    .placements
                    .iter_mut()
                    .find(|x| x.id == p["placement_id"])
                    .ok_or_else(|| Error::NotFound("placement".into()))?;
                x.bullets.push(source);
                x.manual = true;
            } else {
                let key = new_id();
                if cmd == "placement.add" {
                    placement_id = Some(key.clone());
                }
                let bullets = match p.get("bullets") {
                    Some(value) => parse(value)?,
                    None if cmd == "placement.add" && !source.contains(':') => {
                        let saved = sel.presentation.removed_bullets.get(&source);
                        db.list_bullets(Some(&source))?
                            .into_iter()
                            .filter(|b| {
                                !b.exclude
                                    && !sel.presentation.hidden.contains(&b.id)
                                    && saved.is_none_or(|ids| ids.contains(&b.id))
                            })
                            .map(|b| b.id)
                            .collect()
                    }
                    None => vec![],
                };
                s.placements.push(Placement {
                    id: key,
                    source,
                    manual: true,
                    bullets,
                    ..Default::default()
                });
            }
        }
        "placement.remove" => {
            let key = required(p, "placement_id")?;
            let s = o
                .sections
                .iter_mut()
                .find(|s| s.placements.iter().any(|x| x.id == key))
                .ok_or_else(|| Error::NotFound(key.into()))?;
            s.placements.retain(|x| x.id != key);
        }
        _ => return Err(Error::UnknownCommand(cmd.into())),
    }
    // Normalize incoming positions before sync compares them with stable IDs.
    // Existing unavailable UUID placements remain visible as sync warnings.
    for placement in o.sections.iter_mut().flat_map(|s| &mut s.placements) {
        for id in std::iter::once(&mut placement.source).chain(&mut placement.bullets) {
            if ablebase_core::BulletRef::parse(id).is_some() {
                *id = db.resolve_bullet_id(id)?;
            }
        }
    }
    o.validate()?;
    if cmd == "resume.update" && p.get("outline").is_some() || cmd == "section.update" {
        for section in &o.sections {
            if cmd == "resume.update" || p["section"]["id"] == section.id {
                section.reconcile_order(&mut sel.presentation);
            }
        }
    }
    let mut warnings = sync(db, &mut sel, &o)?;
    let mut result = json!({});
    if let Some(placement_id) = placement_id {
        let (section, place) = o
            .sections
            .iter()
            .find_map(|s| {
                s.placements
                    .iter()
                    .find(|x| x.id == placement_id)
                    .map(|x| (s, x))
            })
            .unwrap();
        let parent = ablebase_core::BulletRef::entity_id_of(&place.source).unwrap_or(&place.source);
        let hidden = &sel.presentation.hidden;
        let reason = if section.hidden {
            Some("section_hidden")
        } else if hidden.iter().any(|id| id == parent) {
            Some("entry_hidden")
        } else if hidden.contains(&place.source) {
            Some("bullet_hidden")
        } else if !db.records()?.iter().any(|r| {
            r.id == parent
                && !r.excluded()
                && (parent == place.source
                    || r.bullets.iter().any(|b| b.id == place.source && !b.exclude))
        }) {
            Some("library_excluded")
        } else {
            None
        };
        if let Some(reason) = reason {
            warnings.push(format!("Placement saved but hidden ({reason})."));
        }
        result = json!({"placed":true,"placement_id":placement_id,"visible":reason.is_none(),"visibility_reason":reason});
    }
    sel.presentation.outline = Some(o);
    builder::save_draft(db, &mut sel, Some(&prior))?;
    result["selection"] = json!(sel);
    result["warnings"] = json!(warnings);
    Ok(result)
}
