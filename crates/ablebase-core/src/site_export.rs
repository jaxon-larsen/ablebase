//! Export the ablebase library as a clean graph JSON snapshot for the portfolio site.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::Serialize;
use serde_json::{json, Value};

use crate::db::Db;
use crate::error::{Error, Result};

#[derive(Debug, Serialize)]
pub struct SiteExport {
    pub generated: String,
    pub profile: Option<PublicProfile>,
    pub entities: BTreeMap<String, SiteEntity>,
}

#[derive(Debug, Serialize)]
pub struct PublicProfile {
    pub full_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headline: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    pub links: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LinkRef {
    pub id: String,
    pub collection: String,
    pub slug: String,
    pub name: String,
}

#[derive(Debug, Default, Serialize)]
pub struct SiteEntity {
    pub id: String,
    pub collection: String,
    pub slug: String,
    pub name: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organization: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub institution: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub entity_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub degree: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpa: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graduation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credential_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub semester: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub venue: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub coauthors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub years: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    pub web: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bullets: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    pub exclude: bool,
    pub links: BTreeMap<String, Vec<LinkRef>>,
    pub backlinks: Vec<LinkRef>,
}

fn entity_slug(id: &str) -> String {
    id.rsplit('/').next().unwrap_or(id).to_string()
}

fn web_map(url: Option<&str>, github: Option<&str>, site_key: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    if let Some(g) = github.map(str::trim).filter(|s| !s.is_empty()) {
        map.insert("github".into(), g.to_string());
    }
    if let Some(u) = url.map(str::trim).filter(|s| !s.is_empty()) {
        map.insert(site_key.into(), u.to_string());
    }
    map
}

fn collect_bullets(db: &Db, include_excluded: bool) -> Result<BTreeMap<String, Vec<String>>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for b in db.list_bullets(None)? {
        if !include_excluded && b.exclude {
            continue;
        }
        map.entry(b.entity_id).or_default().push(b.text);
    }
    Ok(map)
}

pub fn build_site_export(db: &Db, include_excluded: bool) -> Result<SiteExport> {
    let profile = db.get_profile().ok().map(|p| PublicProfile {
        full_name: p.full_name,
        headline: p.headline,
        email: p.email,
        location: p.location,
        links: if p.links.is_object() {
            p.links
        } else {
            json!({})
        },
        summary: p.summary,
    });

    let bullets_by_entity = collect_bullets(db, include_excluded)?;
    let mut entities: BTreeMap<String, SiteEntity> = BTreeMap::new();

    for e in db.list_experience()? {
        if !include_excluded && e.exclude {
            continue;
        }
        let bullets = bullets_by_entity.get(&e.id).cloned().unwrap_or_default();
        let display_name = if e.organization.trim().is_empty() {
            e.title.clone()
        } else {
            format!("{} — {}", e.title, e.organization)
        };
        entities.insert(
            e.id.clone(),
            SiteEntity {
                slug: entity_slug(&e.id),
                id: e.id,
                collection: "experience".into(),
                name: display_name,
                kind: "experience".into(),
                title: Some(e.title),
                organization: Some(e.organization),
                location: e.location,
                entity_type: e.employment_type,
                start: e.start_date,
                end: e.end_date,
                notes: e.notes,
                bullets,
                tags: e.tags,
                keywords: e.keywords,
                exclude: e.exclude,
                ..Default::default()
            },
        );
    }

    for ed in db.list_education()? {
        if !include_excluded && ed.exclude {
            continue;
        }
        let bullets = bullets_by_entity.get(&ed.id).cloned().unwrap_or_default();
        let display_name = match &ed.degree {
            Some(deg) if !deg.trim().is_empty() => format!("{deg} — {}", ed.institution),
            _ => ed.institution.clone(),
        };
        entities.insert(
            ed.id.clone(),
            SiteEntity {
                slug: entity_slug(&ed.id),
                id: ed.id,
                collection: "education".into(),
                name: display_name,
                kind: "education".into(),
                institution: Some(ed.institution),
                location: ed.location,
                status: ed.status,
                end: ed.graduation.clone(),
                degree: ed.degree,
                minor: ed.minor,
                gpa: ed.gpa,
                graduation: ed.graduation,
                notes: ed.notes,
                bullets,
                tags: ed.tags,
                keywords: ed.keywords,
                exclude: ed.exclude,
                ..Default::default()
            },
        );
    }

    for p in db.list_projects()? {
        if !include_excluded && p.exclude {
            continue;
        }
        let bullets = bullets_by_entity.get(&p.id).cloned().unwrap_or_default();
        let web = web_map(p.url.as_deref(), p.github.as_deref(), "website");
        entities.insert(
            p.id.clone(),
            SiteEntity {
                slug: entity_slug(&p.id),
                id: p.id,
                collection: "projects".into(),
                name: p.name,
                kind: "project".into(),
                entity_type: p.project_type,
                status: p.status,
                date: p.date,
                notes: p.notes,
                web,
                bullets,
                tags: p.tags,
                keywords: p.keywords,
                exclude: p.exclude,
                ..Default::default()
            },
        );
    }

    for s in db.list_skills()? {
        if !include_excluded && s.exclude {
            continue;
        }
        let is_tool = s.skill_kind == "tool" || s.id.starts_with("tools/");
        let collection = if is_tool { "tools" } else { "skills" };
        let kind = if is_tool { "tool" } else { "skill" };
        entities.insert(
            s.id.clone(),
            SiteEntity {
                slug: entity_slug(&s.id),
                id: s.id,
                collection: collection.into(),
                name: s.name,
                kind: kind.into(),
                skill_kind: Some(s.skill_kind),
                category: s.category,
                years: s.years,
                started: s.started,
                notes: s.notes,
                tags: s.tags,
                keywords: s.keywords,
                exclude: s.exclude,
                ..Default::default()
            },
        );
    }

    for a in db.list_awards()? {
        if !include_excluded && a.exclude {
            continue;
        }
        let bullets = bullets_by_entity.get(&a.id).cloned().unwrap_or_default();
        entities.insert(
            a.id.clone(),
            SiteEntity {
                slug: entity_slug(&a.id),
                id: a.id,
                collection: "awards".into(),
                name: a.name,
                kind: "award".into(),
                date: a.date,
                issuer: a.issuer,
                notes: a.notes,
                bullets,
                tags: a.tags,
                keywords: a.keywords,
                exclude: a.exclude,
                ..Default::default()
            },
        );
    }

    for c in db.list_certifications()? {
        if !include_excluded && c.exclude {
            continue;
        }
        let bullets = bullets_by_entity.get(&c.id).cloned().unwrap_or_default();
        let web = web_map(c.url.as_deref(), None, "website");
        entities.insert(
            c.id.clone(),
            SiteEntity {
                slug: entity_slug(&c.id),
                id: c.id,
                collection: "certifications".into(),
                name: c.name,
                kind: "certification".into(),
                date: c.date,
                issuer: c.issuer,
                expires: c.expires,
                credential_id: c.credential_id,
                notes: c.notes,
                web,
                bullets,
                tags: c.tags,
                keywords: c.keywords,
                exclude: c.exclude,
                ..Default::default()
            },
        );
    }

    for cls in db.list_classes()? {
        if !include_excluded && cls.exclude {
            continue;
        }
        let bullets = bullets_by_entity.get(&cls.id).cloned().unwrap_or_default();
        entities.insert(
            cls.id.clone(),
            SiteEntity {
                slug: entity_slug(&cls.id),
                id: cls.id,
                collection: "classes".into(),
                name: cls.name,
                kind: "class".into(),
                institution: cls.institution,
                code: Some(cls.code),
                semester: cls.semester,
                notes: cls.notes,
                bullets,
                tags: cls.tags,
                keywords: cls.keywords,
                exclude: cls.exclude,
                ..Default::default()
            },
        );
    }

    for pub_row in db.list_publications()? {
        if !include_excluded && pub_row.exclude {
            continue;
        }
        let bullets = bullets_by_entity
            .get(&pub_row.id)
            .cloned()
            .unwrap_or_default();
        let url_key = if pub_row
            .url
            .as_deref()
            .is_some_and(|u| u.contains("ieeexplore"))
        {
            "ieee"
        } else {
            "website"
        };
        let web = web_map(pub_row.url.as_deref(), None, url_key);
        entities.insert(
            pub_row.id.clone(),
            SiteEntity {
                slug: entity_slug(&pub_row.id),
                id: pub_row.id,
                collection: "publications".into(),
                name: pub_row.title.clone(),
                kind: "publication".into(),
                title: Some(pub_row.title),
                entity_type: pub_row.pub_type,
                date: pub_row.date,
                venue: pub_row.venue,
                coauthors: pub_row.coauthors,
                notes: pub_row.notes,
                web,
                bullets,
                tags: pub_row.tags,
                keywords: pub_row.keywords,
                exclude: pub_row.exclude,
                ..Default::default()
            },
        );
    }

    // Build bidirectional links + backlinks between visible entities
    let refs: BTreeMap<String, LinkRef> = entities
        .iter()
        .map(|(id, e)| {
            (
                id.clone(),
                LinkRef {
                    id: id.clone(),
                    collection: e.collection.clone(),
                    slug: e.slug.clone(),
                    name: e.name.clone(),
                },
            )
        })
        .collect();

    let mut seen_forward: BTreeSet<(String, String, String)> = BTreeSet::new();
    let mut seen_backlinks: BTreeSet<(String, String)> = BTreeSet::new();

    for link in db.list_entity_links(None)? {
        let Some(from_ref) = refs.get(&link.from_id).cloned() else {
            continue;
        };
        let Some(to_ref) = refs.get(&link.to_id).cloned() else {
            continue;
        };
        let group = to_ref.collection.clone();
        if let Some(from_ent) = entities.get_mut(&link.from_id) {
            if seen_forward.insert((link.from_id.clone(), group.clone(), link.to_id.clone())) {
                from_ent.links.entry(group).or_default().push(to_ref);
            }
        }
        if let Some(to_ent) = entities.get_mut(&link.to_id) {
            if seen_backlinks.insert((link.to_id.clone(), link.from_id.clone())) {
                to_ent.backlinks.push(from_ref);
            }
        }
    }

    Ok(SiteExport {
        generated: chrono::Utc::now().format("%Y-%m-%d").to_string(),
        profile,
        entities,
    })
}

pub fn write_site_export(db: &Db, out_path: &Path, include_excluded: bool) -> Result<SiteExport> {
    let export = build_site_export(db, include_excluded)?;
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| Error::Internal(format!("create site export dir: {e}")))?;
        }
    }
    let json = serde_json::to_string_pretty(&export)?;
    fs::write(out_path, format!("{json}\n"))
        .map_err(|e| Error::Internal(format!("write site export: {e}")))?;
    Ok(export)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::*;

    #[test]
    fn site_export_sanitizes_phone_respects_exclude_and_builds_backlinks() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Alex Rivera".into(),
            headline: None,
            email: Some("alex@example.com".into()),
            phone: Some("555-0100".into()),
            location: Some("Portland, OR".into()),
            links: json!({ "github": "https://github.com/alex-rivera" }),
            summary: Some("CS student".into()),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_project(Project {
            id: "projects/demo".into(),
            name: "Demo".into(),
            project_type: Some("personal".into()),
            status: Some("active".into()),
            date: Some("2026-09".into()),
            url: Some("https://example.com".into()),
            github: None,
            notes: Some("Short summary".into()),
            keywords: vec![],
            tags: vec![],
            exclude: false,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_project(Project {
            id: "projects/secret".into(),
            name: "Secret".into(),
            project_type: None,
            status: None,
            date: None,
            url: None,
            github: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: true,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_class(Class {
            id: "classes/cs3520".into(),
            code: "CS 3520".into(),
            name: "Database Theory".into(),
            semester: None,
            institution: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_entity_link(EntityLink {
            from_id: "projects/demo".into(),
            to_id: "classes/cs3520".into(),
            rel: "classes".into(),
        })
        .unwrap();

        let export = build_site_export(&db, false).unwrap();
        let serialized = serde_json::to_string(&export).unwrap();
        assert!(!serialized.contains("555-0100"));
        assert!(export.entities.contains_key("projects/demo"));
        assert!(!export.entities.contains_key("projects/secret"));
        let cls = &export.entities["classes/cs3520"];
        assert_eq!(cls.backlinks.len(), 1);
        assert_eq!(cls.backlinks[0].id, "projects/demo");

        let export_all = build_site_export(&db, true).unwrap();
        assert!(export_all.entities.contains_key("projects/secret"));
    }
}
