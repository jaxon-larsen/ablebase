//! Resolve placements once, including exclusion and text overrides, for both formats.
use crate::document::{format_month_year, format_range};
use ablebase_core::builder::{Outline, Record};
use ablebase_core::presentation::{resolve_skill_heading, resolve_text};
use ablebase_core::{Db, DocumentBlock, Included, LibrarySettings, PresentationOverrides, Result};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

fn line(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(line).collect::<Vec<_>>().join(", "),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
fn joined(parts: Vec<String>, sep: &str) -> String {
    parts
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join(sep)
}
fn entry_text(
    e: &Record,
    p: &PresentationOverrides,
    layout: &str,
    settings: &LibrarySettings,
) -> String {
    let field = |k: &str| {
        p.fields
            .get(&format!("{}/{k}", e.id))
            .cloned()
            .unwrap_or_else(|| line(&e.data[k]))
    };
    let dates = format_range(&Some(field("start_date")), &Some(field("end_date")));
    let name = resolve_text(p, &e.id, &e.primary()).to_string();
    if e.id == "profile" {
        return resolve_text(p, "profile/summary", &field("summary")).into();
    }
    if layout == "citation" || (layout.is_empty() && e.preset == "publication") {
        let role = |r: &str, k: &str| {
            e.fields
                .as_array()
                .into_iter()
                .flatten()
                .find(|f| f["hidden"] != true && f["role"] == r)
                .map(|f| line(&f["value"]))
                .unwrap_or_else(|| field(k))
        };
        return joined(
            vec![
                role("authors", "coauthors"),
                name,
                role("venue", "venue"),
                role("year", "date"),
                field("volume"),
                field("issue"),
                field("pages"),
                field("doi"),
            ],
            ". ",
        );
    }
    if layout == "paragraph" {
        return name;
    }
    if layout == "compact" {
        return joined(
            vec![name, field("organization"), field("date"), dates],
            " · ",
        );
    }
    if layout == "labeled" {
        return joined(
            vec![
                format!("{}: {}", ablebase_core::builder::title(&e.preset), name),
                field("organization"),
                field("degree"),
                field("date"),
                dates,
            ],
            " · ",
        );
    }
    let mut parts = vec![
        name,
        field("organization"),
        field("location"),
        field("degree"),
        field("minor"),
    ];
    if settings.presentation.show_gpa && !field("gpa").is_empty() {
        parts.push(format!("GPA {}", field("gpa")))
    }
    if settings.presentation.show_project_type {
        parts.push(field("project_type"))
    }
    parts.extend([field("issuer"), field("code")]);
    let when = joined(
        vec![
            format_month_year(&field("graduation")),
            format_month_year(&field("date")),
            field("semester"),
            dates,
        ],
        " · ",
    );
    let body = joined(parts, " · ");
    if !when.is_empty() && matches!(layout, "" | "dated") && e.preset != "skill" {
        format!("{body}\t{when}")
    } else {
        joined(vec![body, when], " · ")
    }
}

pub fn compose(
    db: &Db,
    mut outline: Outline,
    included: &Included,
    p: &PresentationOverrides,
    settings: &LibrarySettings,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    outline.validate()?;
    if outline.filling {
        outline.fill(db, included, p)?;
    }
    let records = db.records()?;
    let lookup: HashMap<_, _> = records
        .iter()
        .filter(|e| !e.excluded() && !p.hidden.contains(&e.id))
        .map(|e| (e.id.as_str(), e))
        .collect();
    for section in outline.sections.iter().filter(|s| !s.hidden) {
        let mut blocks = Vec::new();
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        let mut emitted = HashSet::new();
        let mut push = |key: &str, kind: &str, text: String, group: Option<String>| {
            if !text.trim().is_empty() {
                blocks.push(DocumentBlock {
                    id: key.into(),
                    kind: kind.into(),
                    section: section.id.clone(),
                    text,
                    group,
                });
            }
        };
        for x in &section.placements {
            let source = x.source.as_str();
            let (parent, single) = source
                .split_once(':')
                .map_or((source, false), |(id, _)| (id, true));
            let Some(&e) = lookup.get(parent) else {
                continue;
            };
            let arrangement = if x.arrangement.is_empty() {
                &section.arrangement
            } else {
                &x.arrangement
            };
            let text = entry_text(e, p, arrangement, settings);
            let bullet = |id: &str| {
                e.bullets
                    .iter()
                    .find(|b| b.id == id && !b.exclude && !p.hidden.contains(&b.id))
                    .map(|b| resolve_text(p, &b.id, &b.text).to_string())
            };
            if single {
                if section.hide_source {
                    if let Some(t) = bullet(source) {
                        push(source, "bullet", t, Some(x.id.clone()))
                    }
                } else if emitted.insert(parent) {
                    let mut items = section
                        .placements
                        .iter()
                        .filter(|b| b.source.split_once(':').is_some_and(|(id, _)| id == parent))
                        .filter_map(|b| Some((b, bullet(&b.source)?)))
                        .peekable();
                    if items.peek().is_some() {
                        push(parent, "detail", text, Some(x.id.clone()))
                    }
                    for (b, t) in items {
                        push(&b.source, "bullet", t, Some(b.id.clone()))
                    }
                }
                continue;
            }
            if (e.preset == "skill" && arrangement.is_empty())
                || (arrangement == "grouped" && x.bullets.is_empty())
            {
                let label = if e.preset == "skill" {
                    resolve_skill_heading(&db.get_skill(parent)?, p, &settings.presentation)
                } else {
                    String::new()
                };
                if let Some(g) = groups.iter_mut().find(|g| g.0 == label) {
                    g.1.push(text)
                } else {
                    groups.push((label, vec![text]))
                }
                continue;
            }
            let kind = match arrangement.as_str() {
                "bullet" => "bullet",
                "paragraph" | "citation" | "compact" => "body",
                _ if parent == "profile" || e.preset == "publication" => "body",
                _ => "entity",
            };
            push(
                if parent == "profile" {
                    "profile/summary"
                } else {
                    parent
                },
                kind,
                text,
                Some(x.id.clone()),
            );
            for k in ["url", "github"] {
                if let Some(url) = e.data[k]
                    .as_str()
                    .filter(|v| v.starts_with("https://") || v.starts_with("http://"))
                {
                    push(&format!("{parent}/{k}"), "link", url.into(), None)
                }
            }
            for f in e.fields.as_array().into_iter().flatten().filter(|f| {
                f["hidden"] != true
                    && !((arrangement == "citation"
                        || (arrangement.is_empty() && e.preset == "publication"))
                        && matches!(f["role"].as_str(), Some("authors" | "year" | "venue")))
            }) {
                let v = if f["role"] == "skills" {
                    line(&f["value"])
                        .split(',')
                        .filter_map(|s| lookup.get(s.trim()).map(|r| r.primary()))
                        .collect::<Vec<_>>()
                        .join(", ")
                } else {
                    line(&f["value"])
                };
                if !v.is_empty() {
                    push(
                        &format!("{parent}/{}", line(&f["label"])),
                        "detail",
                        format!("{}: {v}", line(&f["label"])),
                        Some(x.id.clone()),
                    )
                }
            }
            for id in &x.bullets {
                if let Some(t) = bullet(id) {
                    push(id, "bullet", t, Some(x.id.clone()))
                }
            }
        }
        for (heading, items) in groups {
            let text = if heading.is_empty() || heading == section.title {
                items.join(", ")
            } else {
                format!("{heading}: {}", items.join(", "))
            };
            push(
                &format!("group/{}/{heading}", section.id),
                "body",
                text,
                None,
            );
        }
        if !blocks.is_empty() {
            map.push(DocumentBlock {
                id: format!("section/{}", section.id),
                kind: "section".into(),
                section: section.id.clone(),
                text: if outline.style.uppercase {
                    section.title.to_uppercase()
                } else {
                    section.title.clone()
                },
                group: None,
            });
            map.extend(blocks);
        }
    }
    Ok(())
}
