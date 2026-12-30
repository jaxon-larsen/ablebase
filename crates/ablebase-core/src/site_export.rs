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
    /// Portfolio tab order and labels (the site falls back to its own defaults when absent).
    pub tabs: Vec<SiteTab>,
    /// Display metadata per collection id: label, optional section heading, owning tab, order.
    pub collections: BTreeMap<String, SiteCollection>,
    pub entities: BTreeMap<String, SiteEntity>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SiteTab {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SiteCollection {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section_title: Option<String>,
    pub tab: String,
    pub order: u32,
}

/// Default portfolio tabs, in display order.
fn default_site_tabs() -> Vec<SiteTab> {
    [
        ("projects", "Projects"),
        ("skills-tools", "Skills & Tools"),
        ("experience", "Experience"),
        ("academics", "Academics"),
    ]
    .into_iter()
    .map(|(id, label)| SiteTab {
        id: id.into(),
        label: label.into(),
    })
    .collect()
}

/// Default collection labels. Keys cover every collection id `build_site_export` emits.
fn default_site_collections() -> BTreeMap<String, SiteCollection> {
    [
        ("projects", "Projects", None, "projects"),
        ("skills", "Skills", None, "skills-tools"),
        (
            "tools",
            "Tools",
            Some("Tools & Technologies"),
            "skills-tools",
        ),
        ("experience", "Experience", None, "experience"),
        ("education", "Education", None, "academics"),
        ("classes", "Classes", Some("Coursework"), "academics"),
        ("awards", "Awards", Some("Awards & Honors"), "academics"),
        ("publications", "Publications", None, "academics"),
        ("certifications", "Certifications", None, "academics"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (id, title, section, tab))| {
        (
            id.to_string(),
            SiteCollection {
                title: title.into(),
                section_title: section.map(str::to_string),
                tab: tab.into(),
                order: i as u32 + 1,
            },
        )
    })
    .collect()
}

#[derive(Debug, Serialize)]
pub struct PublicProfile {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Value>,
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Value>,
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
        if !include_excluded && b.exclude_from_portfolio.unwrap_or(b.exclude) {
            continue;
        }
        map.entry(b.entity_id).or_default().push(b.text);
    }
    Ok(map)
}

pub fn build_site_export(db: &Db, include_excluded: bool) -> Result<SiteExport> {
    collect_site_export(db, include_excluded, None)
}

#[derive(Default)]
struct Visibility {
    entries: Vec<Value>,
    custom_count: usize,
    omitted_bullets: usize,
}

pub fn preview_site_export(db: &Db) -> Result<Value> {
    let tx = db.conn().unchecked_transaction()?;
    let mut visibility = Visibility::default();
    let portfolio = collect_site_export(db, false, Some(&mut visibility))?;
    tx.commit()?;
    Ok(json!({
        "preview": true,
        "preview_id": portfolio.preview_id()?,
        "entity_count": portfolio.entities.len(),
        "excluded_count": visibility.entries.len() - portfolio.entities.len(),
        "has_profile": portfolio.profile.is_some(),
        "entries": visibility.entries,
        "custom_count": visibility.custom_count,
        "omitted_bullets": visibility.omitted_bullets,
        "portfolio": portfolio,
    }))
}

impl SiteExport {
    fn preview_id(&self) -> Result<String> {
        use sha2::{Digest, Sha256};
        Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(self)?)))
    }
}

fn collect_site_export(
    db: &Db,
    include_excluded: bool,
    mut visibility: Option<&mut Visibility>,
) -> Result<SiteExport> {
    let skip_excluded = !include_excluded && visibility.is_none();
    let mut profile = db.get_profile().ok().map(|p| PublicProfile {
        fields: Vec::new(),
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
        let exclude_from_portfolio = e.exclude_from_portfolio.unwrap_or(e.exclude);
        if skip_excluded && exclude_from_portfolio {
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
                id: e.id.clone(),
                collection: "experience".into(),
                name: display_name,
                kind: "experience".into(),
                title: Some(e.title),
                organization: Some(e.organization),
                location: e.location,
                entity_type: e.employment_type,
                start: e.start_date,
                end: e.end_date,
                notes: db.portfolio_description(&e.id)?,
                bullets,
                tags: e.tags,
                keywords: e.keywords,
                exclude: exclude_from_portfolio,
                ..Default::default()
            },
        );
    }

    for ed in db.list_education()? {
        let exclude_from_portfolio = ed.exclude_from_portfolio.unwrap_or(ed.exclude);
        if skip_excluded && exclude_from_portfolio {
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
                id: ed.id.clone(),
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
                notes: db.portfolio_description(&ed.id)?,
                bullets,
                tags: ed.tags,
                keywords: ed.keywords,
                exclude: exclude_from_portfolio,
                ..Default::default()
            },
        );
    }

    for p in db.list_projects()? {
        let exclude_from_portfolio = p.exclude_from_portfolio.unwrap_or(p.exclude);
        if skip_excluded && exclude_from_portfolio {
            continue;
        }
        let bullets = bullets_by_entity.get(&p.id).cloned().unwrap_or_default();
        let web = web_map(p.url.as_deref(), p.github.as_deref(), "website");
        entities.insert(
            p.id.clone(),
            SiteEntity {
                slug: entity_slug(&p.id),
                id: p.id.clone(),
                collection: "projects".into(),
                name: p.name,
                kind: "project".into(),
                entity_type: p.project_type,
                status: p.status,
                date: p.date,
                notes: db.portfolio_description(&p.id)?,
                web,
                bullets,
                tags: p.tags,
                keywords: p.keywords,
                exclude: exclude_from_portfolio,
                ..Default::default()
            },
        );
    }

    for s in db.list_skills()? {
        let exclude_from_portfolio = s.exclude_from_portfolio.unwrap_or(s.exclude);
        if skip_excluded && exclude_from_portfolio {
            continue;
        }
        let is_tool = s.skill_kind == "tool" || s.id.starts_with("tools/");
        let collection = if is_tool { "tools" } else { "skills" };
        let kind = if is_tool { "tool" } else { "skill" };
        entities.insert(
            s.id.clone(),
            SiteEntity {
                slug: entity_slug(&s.id),
                id: s.id.clone(),
                collection: collection.into(),
                name: s.name,
                kind: kind.into(),
                skill_kind: Some(s.skill_kind),
                category: s.category,
                years: s.years,
                started: s.started,
                notes: db.portfolio_description(&s.id)?,
                tags: s.tags,
                keywords: s.keywords,
                exclude: exclude_from_portfolio,
                ..Default::default()
            },
        );
    }

    for a in db.list_awards()? {
        let exclude_from_portfolio = a.exclude_from_portfolio.unwrap_or(a.exclude);
        if skip_excluded && exclude_from_portfolio {
            continue;
        }
        let bullets = bullets_by_entity.get(&a.id).cloned().unwrap_or_default();
        entities.insert(
            a.id.clone(),
            SiteEntity {
                slug: entity_slug(&a.id),
                id: a.id.clone(),
                collection: "awards".into(),
                name: a.name,
                kind: "award".into(),
                date: a.date,
                issuer: a.issuer,
                notes: db.portfolio_description(&a.id)?,
                bullets,
                tags: a.tags,
                keywords: a.keywords,
                exclude: exclude_from_portfolio,
                ..Default::default()
            },
        );
    }

    for c in db.list_certifications()? {
        let exclude_from_portfolio = c.exclude_from_portfolio.unwrap_or(c.exclude);
        if skip_excluded && exclude_from_portfolio {
            continue;
        }
        let bullets = bullets_by_entity.get(&c.id).cloned().unwrap_or_default();
        let web = web_map(c.url.as_deref(), None, "website");
        entities.insert(
            c.id.clone(),
            SiteEntity {
                slug: entity_slug(&c.id),
                id: c.id.clone(),
                collection: "certifications".into(),
                name: c.name,
                kind: "certification".into(),
                date: c.date,
                issuer: c.issuer,
                expires: c.expires,
                credential_id: c.credential_id,
                notes: db.portfolio_description(&c.id)?,
                web,
                bullets,
                tags: c.tags,
                keywords: c.keywords,
                exclude: exclude_from_portfolio,
                ..Default::default()
            },
        );
    }

    for cls in db.list_classes()? {
        let exclude_from_portfolio = cls.exclude_from_portfolio.unwrap_or(cls.exclude);
        if skip_excluded && exclude_from_portfolio {
            continue;
        }
        let bullets = bullets_by_entity.get(&cls.id).cloned().unwrap_or_default();
        entities.insert(
            cls.id.clone(),
            SiteEntity {
                slug: entity_slug(&cls.id),
                id: cls.id.clone(),
                collection: "classes".into(),
                name: cls.name,
                kind: "class".into(),
                institution: cls.institution,
                code: Some(cls.code),
                semester: cls.semester,
                notes: db.portfolio_description(&cls.id)?,
                bullets,
                tags: cls.tags,
                keywords: cls.keywords,
                exclude: exclude_from_portfolio,
                ..Default::default()
            },
        );
    }

    for pub_row in db.list_publications()? {
        let exclude_from_portfolio = pub_row.exclude_from_portfolio.unwrap_or(pub_row.exclude);
        if skip_excluded && exclude_from_portfolio {
            continue;
        }
        let bullets = bullets_by_entity
            .get(&pub_row.id)
            .cloned()
            .unwrap_or_default();
        let web = web_map(pub_row.url.as_deref(), None, "website");
        entities.insert(
            pub_row.id.clone(),
            SiteEntity {
                slug: entity_slug(&pub_row.id),
                id: pub_row.id.clone(),
                collection: "publications".into(),
                name: pub_row.title.clone(),
                kind: "publication".into(),
                title: Some(pub_row.title),
                entity_type: pub_row.pub_type,
                date: pub_row.date,
                venue: pub_row.venue,
                coauthors: pub_row.coauthors,
                notes: db.portfolio_description(&pub_row.id)?,
                web,
                bullets,
                tags: pub_row.tags,
                keywords: pub_row.keywords,
                exclude: exclude_from_portfolio,
                ..Default::default()
            },
        );
    }

    // Keep the legacy preview index separate from the public graph. Remove
    // excluded parents before resolving fields or either direction of a link.
    if let Some(summary) = &mut visibility {
        summary.entries = entities
            .values()
            .map(|e| json!({"id":e.id,"kind":e.kind,"name":e.name,"excluded":e.exclude}))
            .collect();
        entities.retain(|_, e| !e.exclude);
    }

    for record in db.records()? {
        if let Some(summary) = &mut visibility {
            summary.custom_count += usize::from(record.id.starts_with("custom/"));
            let published = entities.get(&record.id).map_or(0, |e| e.bullets.len());
            summary.omitted_bullets += record.bullets.len().saturating_sub(published);
        }
        for f in record.published("portfolio") {
            let (Some(label), Some(value)) = (f["label"].as_str(), f["content"].as_str()) else {
                continue;
            };
            if let Some(entity) = entities.get_mut(&record.id) {
                if f["kind"] == "link" {
                    entity.web.insert(label.into(), value.into());
                } else {
                    entity.fields.push(json!({"label":label,"value":value}));
                }
            } else if record.id == "profile" {
                if let Some(contact) = profile.as_mut() {
                    if f["kind"] == "link" {
                        contact.links[label] = json!(value);
                    } else {
                        contact.fields.push(json!({"label":label,"value":value}));
                    }
                }
            }
        }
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
        for (owner_id, other_id, owner_ref, other_ref) in [
            (&link.from_id, &link.to_id, &from_ref, &to_ref),
            (&link.to_id, &link.from_id, &to_ref, &from_ref),
        ] {
            let group = &other_ref.collection;
            if let Some(owner_ent) = entities.get_mut(owner_id) {
                if seen_forward.insert((owner_id.clone(), group.clone(), other_id.clone())) {
                    owner_ent
                        .links
                        .entry(group.clone())
                        .or_default()
                        .push(other_ref.clone());
                }
            }
            if let Some(other_ent) = entities.get_mut(other_id) {
                if seen_backlinks.insert((other_id.clone(), owner_id.clone())) {
                    other_ent.backlinks.push(owner_ref.clone());
                }
            }
        }
    }
    for ent in entities.values_mut() {
        for group_refs in ent.links.values_mut() {
            group_refs.sort_by(|a, b| a.id.cmp(&b.id));
        }
        ent.backlinks.sort_by(|a, b| a.id.cmp(&b.id));
    }

    Ok(SiteExport {
        generated: chrono::Utc::now().format("%Y-%m-%d").to_string(),
        profile,
        tabs: default_site_tabs(),
        collections: default_site_collections(),
        entities,
    })
}

pub fn write_site_export(db: &Db, out_path: &Path, include_excluded: bool) -> Result<SiteExport> {
    write_reviewed_site_export(db, out_path, include_excluded, None)
}

pub fn write_reviewed_site_export(
    db: &Db,
    out_path: &Path,
    include_excluded: bool,
    preview_id: Option<&str>,
) -> Result<SiteExport> {
    db.check_export_path(out_path)?;
    let tx = db.conn().unchecked_transaction()?;
    let export = build_site_export(db, include_excluded)?;
    tx.commit()?;
    if let Some(expected) = preview_id {
        if export.preview_id()? != expected {
            return Err(Error::Conflict(
                "Portfolio changed. Refresh the preview before exporting.".into(),
            ));
        }
    }
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| Error::Internal(format!("create site export dir: {e}")))?;
        }
    }
    let json = serde_json::to_string_pretty(&export)?;
    crate::files::write_atomic(out_path, format!("{json}\n").as_bytes())
        .map_err(|e| Error::Internal(format!("write site export: {e}")))?;
    Ok(export)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interchange::{export_zip, import_zip, ImportMode};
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
            exclude_from_portfolio: None,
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
            exclude_from_portfolio: None,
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
            exclude_from_portfolio: None,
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

    #[test]
    fn site_export_emits_collection_and_tab_metadata() {
        let db = Db::open_in_memory().unwrap();
        let export = build_site_export(&db, false).unwrap();
        let value = serde_json::to_value(&export).unwrap();

        assert_eq!(value["collections"]["tools"]["title"], "Tools");
        assert_eq!(
            value["collections"]["tools"]["section_title"],
            "Tools & Technologies"
        );
        assert_eq!(value["collections"]["tools"]["tab"], "skills-tools");
        assert!(value["collections"]["projects"]
            .get("section_title")
            .is_none());

        let tab_ids: Vec<&str> = export.tabs.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(
            tab_ids,
            ["projects", "skills-tools", "experience", "academics"]
        );
        for id in [
            "experience",
            "education",
            "projects",
            "skills",
            "tools",
            "awards",
            "certifications",
            "classes",
            "publications",
        ] {
            let c = export
                .collections
                .get(id)
                .unwrap_or_else(|| panic!("missing collection {id}"));
            assert!(export.tabs.iter().any(|t| t.id == c.tab), "{id} tab");
        }
    }

    #[test]
    fn portfolio_export_and_resume_scoring_honor_independent_visibility() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_entity_from_value(
            EntityKind::Project,
            &json!({
                "id": "projects/demo", "name": "Demo"
            }),
        )
        .unwrap();
        db.upsert_entity_from_value(
            EntityKind::Skill,
            &json!({
                "id": "skills/resume-only", "name": "Resume only", "exclude_from_portfolio": true
            }),
        )
        .unwrap();
        db.upsert_entity_from_value(
            EntityKind::Skill,
            &json!({
                "id": "skills/portfolio-only", "name": "Portfolio only", "exclude": true,
                "exclude_from_portfolio": false
            }),
        )
        .unwrap();
        db.upsert_entity_from_value(
            EntityKind::Skill,
            &json!({
                "id": "skills/resume-only", "name": "Edited by an older client"
            }),
        )
        .unwrap();
        for (position, exclude) in [(0, false), (1, true)] {
            db.upsert_entity_from_value(EntityKind::Bullet, &json!({
                "id": format!("projects/demo:{position}"), "entity_id": "projects/demo",
                "entity_kind": "project", "position": position, "text": format!("Bullet {position}"),
                "exclude": exclude, "exclude_from_portfolio": !exclude
            })).unwrap();
        }
        db.upsert_entity_link(EntityLink {
            from_id: "projects/demo".into(),
            to_id: "skills/resume-only".into(),
            rel: "skills".into(),
        })
        .unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let zip = tmp.path().join("library.zip");
        export_zip(&db, &zip, true).unwrap();
        let restored = Db::open_in_memory().unwrap();
        import_zip(&restored, &zip, ImportMode::Replace).unwrap();

        let path = tmp.path().join("ablebase.json");
        write_site_export(&restored, &path, false).unwrap();
        let export: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        let entities = export["entities"].as_object().unwrap();
        assert!(!entities.contains_key("skills/resume-only"));
        assert_eq!(entities["skills/portfolio-only"]["exclude"], false);
        assert_eq!(entities["projects/demo"]["bullets"], json!(["Bullet 1"]));
        assert_eq!(entities["projects/demo"]["links"], json!({}));

        let scores = crate::scoring::score_posting(&restored, None, None).unwrap();
        assert!(scores.skill_scores.contains_key("skills/resume-only"));
        assert!(!scores.skill_scores.contains_key("skills/portfolio-only"));
        assert!(scores.bullet_scores.contains_key("projects/demo:0"));
        assert!(!scores.bullet_scores.contains_key("projects/demo:1"));
    }

    #[test]
    fn site_export_bidirectional_and_parity_with_single_canonical_rows() {
        let populate = |db: &Db, dual_sql: bool| {
            db.upsert_entity_from_value(
                EntityKind::Skill,
                &json!({ "id": "skills/languages/rust", "name": "Rust" }),
            )
            .unwrap();
            db.upsert_entity_from_value(
                EntityKind::Skill,
                &json!({ "id": "tools/powershell", "name": "PowerShell" }),
            )
            .unwrap();
            db.upsert_entity_from_value(
                EntityKind::Project,
                &json!({ "id": "projects/demo", "name": "Demo" }),
            )
            .unwrap();
            db.upsert_entity_from_value(
                EntityKind::Class,
                &json!({
                    "id": "classes/cs3520",
                    "code": "CS 3520",
                    "name": "Database Theory"
                }),
            )
            .unwrap();

            if dual_sql {
                db.conn()
                    .execute_batch(
                        "INSERT INTO entity_link (from_id, to_id, rel) VALUES
                         ('skills/languages/rust', 'projects/demo', 'skills'),
                         ('projects/demo', 'skills/languages/rust', 'skills'),
                         ('tools/powershell', 'projects/demo', 'skills'),
                         ('projects/demo', 'tools/powershell', 'tools'),
                         ('projects/demo', 'classes/cs3520', 'classes'),
                         ('classes/cs3520', 'projects/demo', 'projects');",
                    )
                    .unwrap();
            } else {
                db.upsert_entity_link(EntityLink {
                    from_id: "skills/languages/rust".into(),
                    to_id: "projects/demo".into(),
                    rel: "skills".into(),
                })
                .unwrap();
                db.upsert_entity_link(EntityLink {
                    from_id: "tools/powershell".into(),
                    to_id: "projects/demo".into(),
                    rel: "skills".into(),
                })
                .unwrap();
                db.upsert_entity_link(EntityLink {
                    from_id: "classes/cs3520".into(),
                    to_id: "projects/demo".into(),
                    rel: "classes".into(),
                })
                .unwrap();
            }
        };

        let db_dual = Db::open_in_memory().unwrap();
        populate(&db_dual, true);
        let db_single = Db::open_in_memory().unwrap();
        populate(&db_single, false);

        let dual_export = build_site_export(&db_dual, false).unwrap();
        let single_export = build_site_export(&db_single, false).unwrap();
        assert_eq!(
            serde_json::to_value(&dual_export.entities).unwrap(),
            serde_json::to_value(&single_export.entities).unwrap(),
        );

        let demo = &single_export.entities["projects/demo"];
        let demo_skill_ids: Vec<&str> =
            demo.links["skills"].iter().map(|r| r.id.as_str()).collect();
        assert_eq!(demo_skill_ids, ["skills/languages/rust"]);
        let demo_tool_ids: Vec<&str> = demo.links["tools"].iter().map(|r| r.id.as_str()).collect();
        assert_eq!(demo_tool_ids, ["tools/powershell"]);
        let demo_class_ids: Vec<&str> = demo.links["classes"]
            .iter()
            .map(|r| r.id.as_str())
            .collect();
        assert_eq!(demo_class_ids, ["classes/cs3520"]);
        let demo_backlink_ids: Vec<&str> = demo.backlinks.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            demo_backlink_ids,
            [
                "classes/cs3520",
                "skills/languages/rust",
                "tools/powershell"
            ]
        );

        let rust = &single_export.entities["skills/languages/rust"];
        assert_eq!(rust.links["projects"].len(), 1);
        assert_eq!(rust.links["projects"][0].id, "projects/demo");
        assert_eq!(rust.backlinks.len(), 1);
        assert_eq!(rust.backlinks[0].id, "projects/demo");
    }
}
