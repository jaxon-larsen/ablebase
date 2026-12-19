//! Compare resolved output from the same command that would save the edit.
use ablebase_core::{App, Db, DocumentBlock, Error, Request, Result, Selection};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

fn pages(db: &Db, sel: &Selection) -> Result<usize> {
    Ok(
        ablebase_render::TypstPageOracle::new(db, &db.get_settings()?, sel)
            .measure(&sel.included)?
            .0,
    )
}

// The same evidence may be placed in more than one section. Compare each occurrence.
fn index(blocks: &[DocumentBlock]) -> BTreeMap<(&str, &str, usize), usize> {
    let mut counts = BTreeMap::new();
    let mut map = BTreeMap::new();
    for (i, b) in blocks.iter().enumerate() {
        let key = (b.section.as_str(), b.id.as_str());
        let n = counts.entry(key).or_insert(0);
        map.insert((key.0, key.1, *n), i);
        *n += 1;
    }
    map
}

pub fn preview(app: &App, mut req: Request) -> Result<Value> {
    match req.command.as_str() {
        "selection.patch"
        | "selection.apply_evidence"
        | "resume.update"
        | "placement.add"
        | "placement.remove"
        | "section.add"
        | "section.update"
        | "section.remove" => (),
        "resume.edit" if req.params["scope"] == "once" => (),
        _ => {
            return Err(Error::InvalidParams(
                "dry_run requires a draft-only edit".into(),
            ))
        }
    }
    req.params.as_object_mut().unwrap().remove("dry_run");
    let id = if req.command.starts_with("selection.") {
        &req.params["id"]
    } else {
        req.params.get("selection_id").unwrap_or(&req.params["id"])
    };
    let id = id
        .as_str()
        .ok_or_else(|| Error::InvalidParams("missing selection ID".into()))?
        .to_owned();
    let mut copy = App {
        db: app.db.preview_copy()?,
    };
    let old = copy.db.get_selection(&id)?;
    let before = ablebase_render::selection_document_map(&copy.db, &old)?;
    let result = super::handle_request(&mut copy, req)?;
    let new = copy.db.get_selection(&id)?;
    let after = ablebase_render::selection_document_map(&copy.db, &new)?;
    let a = index(&before);
    let b = index(&after);
    let mut changed = vec![];
    let mut order = vec![];
    for (key, i) in &a {
        if let Some(j) = b.get(key) {
            order.push((*i, *j));
            if before[*i].text != after[*j].text {
                changed.push(json!({"id":key.1,"section":key.0,"before":before[*i].text,"after":after[*j].text}));
            }
        }
    }
    order.sort_unstable();
    let reordered = order.windows(2).any(|pair| pair[0].1 > pair[1].1);
    let mut entries = HashSet::new();
    let mut bullets = HashSet::new();
    for r in copy.db.records()? {
        entries.insert(r.id);
        bullets.extend(r.bullets.into_iter().map(|b| b.id));
    }
    let added: Vec<_> = b
        .keys()
        .filter(|k| !a.contains_key(*k))
        .map(|k| k.1)
        .collect();
    let removed: Vec<_> = a
        .keys()
        .filter(|k| !b.contains_key(*k))
        .map(|k| k.1)
        .collect();
    let filter = |ids: &[&str], set: &HashSet<String>| {
        ids.iter()
            .filter(|id| set.contains(**id))
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
    };
    let added_bullets = filter(&added, &bullets);
    let removed_bullets = filter(&removed, &bullets);
    Ok(json!({
        "saved":false,"selection_id":id,"before":before,"after":after,
        "page_count_before":pages(&copy.db,&old)?,"page_count_after":pages(&copy.db,&new)?,
        "warnings":result.get("warnings").cloned().unwrap_or(json!([])),
        "changes":{"added_entries":filter(&added,&entries),"removed_entries":filter(&removed,&entries),
            "added_bullets":added_bullets.len(),"removed_bullets":removed_bullets.len(),
            "added_bullet_ids":added_bullets,"removed_bullet_ids":removed_bullets,
            "changed_text":changed, "reordered":reordered,
            "added_blocks":added,"removed_blocks":removed}
    }))
}
