//! One-shot migrator from Documents/skillsbase YAML library.
//! Lossy: tools→skills, classes/publications skipped, profile summaries simplified.
//! Supports `certifications/` when present; legacy library had none.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::json;

use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::*;
use crate::timeutil::now_iso;

#[derive(Debug, Default)]
pub struct MigrateReport {
    pub upserted: usize,
    pub skipped: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct LooseYaml {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    organization: Option<String>,
    #[serde(default)]
    institution: Option<String>,
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    start: Option<String>,
    #[serde(default)]
    end: Option<YamlScalar>,
    #[serde(default)]
    r#type: Option<String>,
    #[serde(default)]
    degree: Option<String>,
    #[serde(default)]
    minor: Option<String>,
    #[serde(default)]
    gpa: Option<YamlScalar>,
    #[serde(default)]
    graduation: Option<YamlScalar>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    date: Option<YamlScalar>,
    #[serde(default)]
    issuer: Option<String>,
    #[serde(default)]
    years: Option<f64>,
    #[serde(default)]
    started: Option<YamlScalar>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    bullets: Vec<YamlScalar>,
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    links: Option<serde_yaml::Value>,
    #[serde(default)]
    web: Option<WebLinks>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    phone: Option<String>,
    #[serde(default)]
    summary_template: Option<String>,
    #[serde(default)]
    approved_summaries: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct WebLinks {
    #[serde(default)]
    github: Option<String>,
    #[serde(default)]
    linkedin: Option<String>,
    #[serde(default)]
    website: Option<String>,
    #[serde(default)]
    url: Option<String>,
}

/// YAML values that may be string or number.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum YamlScalar {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
}

impl YamlScalar {
    fn as_string(&self) -> String {
        match self {
            Self::Str(s) => s.clone(),
            Self::Int(i) => i.to_string(),
            Self::Float(f) => f.to_string(),
            Self::Bool(b) => b.to_string(),
        }
    }
}

/// Migrate legacy `content/` directory into the SQLite library.
pub fn migrate_legacy_content(db: &Db, content_root: &Path) -> Result<MigrateReport> {
    let mut report = MigrateReport::default();
    if !content_root.is_dir() {
        return Err(Error::InvalidParams(format!(
            "content root not a directory: {}",
            content_root.display()
        )));
    }

    let profile_path = content_root.join("profile.yaml");
    if profile_path.is_file() {
        match migrate_profile(db, &profile_path) {
            Ok(()) => report.upserted += 1,
            Err(e) => report.warnings.push(format!("profile: {e}")),
        }
    }

    for yaml in walk_yaml(content_root)? {
        let rel = yaml
            .strip_prefix(content_root)
            .unwrap_or(&yaml)
            .to_string_lossy()
            .replace('\\', "/");
        if rel == "profile.yaml" || rel == "index.yaml" {
            continue;
        }
        // Skip deferred modules
        if rel.starts_with("classes/") || rel.starts_with("publications/") {
            report.skipped.push(rel);
            continue;
        }
        match migrate_entity_file(db, &yaml, &rel, &mut report) {
            Ok(n) => report.upserted += n,
            Err(e) => report.warnings.push(format!("{rel}: {e}")),
        }
    }

    Ok(report)
}

fn walk_yaml(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        for entry in fs::read_dir(dir).map_err(|e| Error::Internal(e.to_string()))? {
            let entry = entry.map_err(|e| Error::Internal(e.to_string()))?;
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out)?;
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e == "yaml" || e == "yml")
            {
                out.push(path);
            }
        }
        Ok(())
    }
    walk(root, &mut out)?;
    out.sort();
    Ok(out)
}

fn migrate_profile(db: &Db, path: &Path) -> Result<()> {
    let text = fs::read_to_string(path).map_err(|e| Error::Internal(e.to_string()))?;
    let y: LooseYaml =
        serde_yaml::from_str(&text).map_err(|e| Error::InvalidParams(e.to_string()))?;
    let summary = y
        .approved_summaries
        .as_ref()
        .and_then(|v| v.first().cloned())
        .or(y.summary_template);
    let name = y
        .name
        .ok_or_else(|| Error::InvalidParams("profile missing name".into()))?;
    let mut links = serde_json::Map::new();
    if let Some(web) = y.web {
        if let Some(v) = web.github {
            links.insert("github".into(), json!(v));
        }
        if let Some(v) = web.linkedin {
            links.insert("linkedin".into(), json!(v));
        }
        if let Some(v) = web.website.or(web.url) {
            links.insert("website".into(), json!(v));
        }
    }
    db.upsert_profile(Profile {
        id: "profile".into(),
        full_name: name,
        headline: None,
        email: y.email,
        phone: y.phone,
        location: y.location,
        links: json!(links),
        summary,
        updated_at: now_iso(),
    })?;
    Ok(())
}

fn migrate_entity_file(
    db: &Db,
    path: &Path,
    rel: &str,
    report: &mut MigrateReport,
) -> Result<usize> {
    let text = fs::read_to_string(path).map_err(|e| Error::Internal(e.to_string()))?;
    let y: LooseYaml =
        serde_yaml::from_str(&text).map_err(|e| Error::InvalidParams(e.to_string()))?;
    let kind = y
        .kind
        .clone()
        .or_else(|| infer_kind(rel))
        .unwrap_or_default();
    let id = y
        .id
        .clone()
        .unwrap_or_else(|| rel.trim_end_matches(".yaml").trim_end_matches(".yml").to_string());

    let mut n = 0usize;
    match kind.as_str() {
        "experience" => {
            db.upsert_experience(Experience {
                id: id.clone(),
                title: y.title.clone().unwrap_or_else(|| "Role".into()),
                organization: y.organization.clone().unwrap_or_else(|| "Org".into()),
                location: y.location.clone(),
                start_date: y.start.clone(),
                end_date: y.end.as_ref().map(|s| s.as_string()),
                employment_type: y.r#type.clone(),
                keywords: y.keywords.clone(),
                tags: y.tags.clone(),
                exclude: false,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })?;
            n += 1;
            n += upsert_bullets(db, &id, "experience", &y.bullets)?;
            n += upsert_links(db, &id, &y.links, report)?;
        }
        "education" => {
            db.upsert_education(Education {
                id: id.clone(),
                institution: y
                    .institution
                    .clone()
                    .or(y.name.clone())
                    .unwrap_or_else(|| "Institution".into()),
                location: y.location.clone(),
                degree: y.degree.clone(),
                minor: y.minor.clone(),
                gpa: y.gpa.as_ref().map(|s| s.as_string()),
                graduation: y.graduation.as_ref().map(|s| s.as_string()),
                status: y.status.clone(),
                keywords: y.keywords.clone(),
                tags: y.tags.clone(),
                exclude: false,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })?;
            n += 1;
            n += upsert_bullets(db, &id, "education", &y.bullets)?;
            n += upsert_links(db, &id, &y.links, report)?;
        }
        "project" => {
            db.upsert_project(Project {
                id: id.clone(),
                name: y.name.clone().or(y.title.clone()).unwrap_or_else(|| "Project".into()),
                project_type: y.r#type.clone(),
                status: y.status.clone(),
                date: y.date.as_ref().map(|s| s.as_string()),
                url: y.web.as_ref().and_then(|w| w.url.clone()),
                github: y.web.as_ref().and_then(|w| w.github.clone()),
                keywords: y.keywords.clone(),
                tags: y.tags.clone(),
                exclude: false,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })?;
            n += 1;
            n += upsert_bullets(db, &id, "project", &y.bullets)?;
            n += upsert_links(db, &id, &y.links, report)?;
        }
        "skill" | "tool" => {
            // tools merge into skill table
            let skill_kind = if kind == "tool" || id.starts_with("tools/") {
                "tool"
            } else {
                "skill"
            };
            let category = id.split('/').nth(1).map(|s| s.to_string());
            db.upsert_skill(Skill {
                id: id.clone(),
                name: y.name.clone().unwrap_or_else(|| id.clone()),
                category,
                skill_kind: skill_kind.into(),
                years: y.years,
                started: y.started.as_ref().map(|s| s.as_string()),
                notes: y.notes.clone(),
                keywords: y.keywords.clone(),
                tags: y.tags.clone(),
                exclude: false,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })?;
            n += 1;
            n += upsert_links(db, &id, &y.links, report)?;
        }
        "award" => {
            db.upsert_award(Award {
                id: id.clone(),
                name: y.name.clone().unwrap_or_else(|| "Award".into()),
                issuer: y.issuer.clone(),
                date: y.date.as_ref().map(|s| s.as_string()),
                keywords: y.keywords.clone(),
                tags: y.tags.clone(),
                exclude: false,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })?;
            n += 1;
            n += upsert_bullets(db, &id, "award", &y.bullets)?;
            n += upsert_links(db, &id, &y.links, report)?;
        }
        "certification" => {
            db.upsert_certification(Certification {
                id: id.clone(),
                name: y.name.clone().unwrap_or_else(|| "Certification".into()),
                issuer: y.issuer.clone(),
                date: y.date.as_ref().map(|s| s.as_string()),
                expires: None,
                credential_id: None,
                url: y.web.as_ref().and_then(|w| w.url.clone()),
                keywords: y.keywords.clone(),
                tags: y.tags.clone(),
                exclude: false,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })?;
            n += 1;
            n += upsert_bullets(db, &id, "certification", &y.bullets)?;
            n += upsert_links(db, &id, &y.links, report)?;
        }
        other => {
            report.skipped.push(format!("{rel} (kind={other})"));
        }
    }
    Ok(n)
}

fn infer_kind(rel: &str) -> Option<String> {
    let top = rel.split('/').next()?;
    Some(match top {
        "experience" => "experience".into(),
        "education" => "education".into(),
        "projects" => "project".into(),
        "skills" => "skill".into(),
        "tools" => "tool".into(),
        "awards" => "award".into(),
        "certifications" => "certification".into(),
        _ => return None,
    })
}

fn upsert_bullets(db: &Db, entity_id: &str, entity_kind: &str, bullets: &[YamlScalar]) -> Result<usize> {
    let mut n = 0;
    for (i, b) in bullets.iter().enumerate() {
        let text = b.as_string();
        if text.trim().is_empty() {
            continue;
        }
        let id = format!("{entity_id}:{i}");
        db.upsert_bullet(Bullet {
            id,
            entity_id: entity_id.into(),
            entity_kind: entity_kind.into(),
            position: i as i64,
            text,
            exclude: false,
        })?;
        n += 1;
    }
    Ok(n)
}

fn upsert_links(
    db: &Db,
    from_id: &str,
    links: &Option<serde_yaml::Value>,
    report: &mut MigrateReport,
) -> Result<usize> {
    let Some(links) = links else {
        return Ok(0);
    };
    let Some(map) = links.as_mapping() else {
        return Ok(0);
    };
    let mut n = 0;
    for (key, val) in map {
        let rel = key.as_str().unwrap_or("related");
        if rel == "classes" || rel == "publications" {
            continue;
        }
        let targets: Vec<String> = match val {
            serde_yaml::Value::Sequence(seq) => seq
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect(),
            serde_yaml::Value::String(s) => vec![s.clone()],
            _ => vec![],
        };
        for to_id in targets {
            if to_id.starts_with("classes/") || to_id.starts_with("publications/") {
                continue;
            }
            match db.conn().execute(
                "INSERT OR IGNORE INTO entity_link (from_id, to_id, rel) VALUES (?1,?2,?3)",
                rusqlite::params![from_id, to_id, rel],
            ) {
                Ok(c) => n += c,
                Err(e) => report.warnings.push(format!("link {from_id}->{to_id}: {e}")),
            }
        }
    }
    Ok(n)
}
