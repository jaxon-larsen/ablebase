//! Format-neutral resume document built once from library + selection.

use std::collections::BTreeMap;

use ablebase_core::error::Result;
use ablebase_core::models::{
    is_valid_hex_color, Award, Certification, Class, Density, DocumentBlock, Education, Experience,
    FontPreset, Included, LibrarySettings, PaperSize, PresentationOverrides, PresentationSettings,
    Profile,
};
use ablebase_core::presentation::{
    apply_manual_order, is_hidden, resolve_field, resolve_section_order, resolve_section_title,
    resolve_show_project_type, resolve_skill_heading, resolve_text, SKILL_HEADINGS,
};
use ablebase_core::timeutil::now_iso;
use ablebase_core::Db;

#[derive(Debug, Clone)]
pub struct ResumeDocument {
    pub style: Option<ablebase_core::builder::Style>,
    pub layout: DocumentLayout,
    pub header: DocumentHeader,
    pub sections: Vec<ResumeSection>,
    pub document_map: Vec<DocumentBlock>,
}

#[derive(Debug, Clone)]
pub struct DocumentLayout {
    pub paper: &'static str,
    pub body_size: &'static str,
    pub name_size: &'static str,
    pub margin_x: &'static str,
    pub margin_y: &'static str,
    pub font_stack: &'static str,
    pub accent: String,
    pub show_gpa: bool,
}

#[derive(Debug, Clone)]
pub struct DocumentHeader {
    pub display_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub location: Option<String>,
    pub links: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub enum ResumeSection {
    Education {
        title: String,
        entries: Vec<EducationEntry>,
    },
    Skills {
        title: String,
        rows: Vec<SkillRow>,
    },
    Experience {
        title: String,
        entries: Vec<ExperienceEntry>,
    },
    Projects {
        title: String,
        entries: Vec<ProjectEntry>,
    },
    Publications {
        title: String,
        entries: Vec<PublicationEntry>,
    },
    Certifications {
        title: String,
        entries: Vec<CredentialEntry>,
    },
    Classes {
        title: String,
        entries: Vec<ClassEntry>,
    },
    Awards {
        title: String,
        entries: Vec<CredentialEntry>,
    },
}

#[derive(Debug, Clone)]
pub struct EducationEntry {
    pub id: String,
    pub institution: String,
    pub location: Option<String>,
    pub degree: Option<String>,
    pub minor: Option<String>,
    pub gpa: Option<String>,
    pub graduation: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SkillRow {
    pub heading: String,
    pub skills: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct ExperienceEntry {
    pub id: String,
    pub title: String,
    pub organization: String,
    pub location: String,
    pub dates: String,
    pub bullets: Vec<DocumentBlock>,
}

#[derive(Debug, Clone)]
pub struct ProjectEntry {
    pub id: String,
    pub name: String,
    pub stack: String,
    pub dates: String,
    pub links: Vec<(String, String)>,
    pub bullets: Vec<DocumentBlock>,
}

#[derive(Debug, Clone)]
pub struct PublicationEntry {
    pub id: String,
    pub title: String,
    pub venue: Option<String>,
    pub dates: Option<String>,
    pub authors: Option<String>,
    pub url: Option<String>,
    pub bullets: Vec<DocumentBlock>,
}

#[derive(Debug, Clone)]
pub struct CredentialEntry {
    pub id: String,
    pub name: String,
    pub issuer: Option<String>,
    pub date: Option<String>,
    /// Library bullets selected for this entry (`included.bullets`), in position order.
    /// Library `notes` are private commentary and never print.
    pub bullets: Vec<DocumentBlock>,
}

#[derive(Debug, Clone)]
pub struct ClassEntry {
    pub id: String,
    pub code: String,
    pub name: String,
}

pub(crate) fn load_profile(db: &Db) -> Profile {
    db.get_profile().unwrap_or(Profile {
        id: "profile".into(),
        // Never invent a name: a library without a profile renders with an empty header.
        full_name: String::new(),
        headline: None,
        email: None,
        phone: None,
        location: None,
        links: serde_json::json!({}),
        summary: None,
        updated_at: now_iso(),
    })
}

pub(crate) fn format_month_year(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    let low = t.to_lowercase();
    if low == "present" || low == "current" {
        return "Present".into();
    }
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    if let Some((y, m)) = t.split_once('-') {
        if let Ok(mi) = m.parse::<usize>() {
            if (1..=12).contains(&mi) {
                return format!("{} {}", months[mi - 1], y);
            }
        }
    }
    t.to_string()
}

pub(crate) fn format_range(start: &Option<String>, end: &Option<String>) -> String {
    let s = start.as_deref().map(format_month_year).unwrap_or_default();
    let e = end.as_deref().map(format_month_year).unwrap_or_default();
    match (s.is_empty(), e.is_empty()) {
        (true, true) => String::new(),
        (false, true) => s,
        (true, false) => e,
        (false, false) => format!("{s} – {e}"),
    }
}

pub(crate) fn format_education_graduation(
    graduation: Option<&str>,
    status: Option<&str>,
) -> String {
    let grad = graduation.map(format_month_year).unwrap_or_default();
    if grad.is_empty() {
        return String::new();
    }
    let is_expected = status.map(str::trim).is_some_and(|s| {
        s.eq_ignore_ascii_case("in-progress")
            || s.eq_ignore_ascii_case("in_progress")
            || s.eq_ignore_ascii_case("expected")
    });
    if is_expected && !grad.to_lowercase().starts_with("expected") {
        format!("Expected {grad}")
    } else {
        grad
    }
}

/// Pass through stored GPA text. Scale formatting belongs in presentation/content, not render.
pub(crate) fn format_education_gpa(gpa: Option<&str>) -> String {
    gpa.map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("")
        .to_string()
}

pub(crate) fn join_parts(parts: &[Option<&str>]) -> String {
    parts
        .iter()
        .flatten()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn profile_links(profile: &Profile) -> Vec<(String, String)> {
    let mut parts = Vec::new();
    if let Some(obj) = profile.links.as_object() {
        let order = [
            ("website", "Portfolio"),
            ("portfolio", "Portfolio"),
            ("github", "GitHub"),
            ("linkedin", "LinkedIn"),
        ];
        let mut seen = std::collections::HashSet::new();
        for (key, label) in order {
            if let Some(url) = obj.get(key).and_then(|v| v.as_str()) {
                if !url.is_empty() && seen.insert(label) {
                    parts.push((label.to_owned(), url.to_owned()));
                }
            }
        }
        for (k, v) in obj {
            if ["website", "portfolio", "github", "linkedin"].contains(&k.as_str()) {
                continue;
            }
            if let Some(url) = v.as_str() {
                if !url.is_empty() {
                    let mut chars = k.chars();
                    let Some(first) = chars.next() else {
                        continue;
                    };
                    let label = format!("{}{}", first.to_uppercase(), chars.as_str());
                    parts.push((label, url.to_owned()));
                }
            }
        }
    }
    parts
}

fn push_block(map: &mut Vec<DocumentBlock>, id: &str, kind: &str, section: &str, text: &str) {
    map.push(DocumentBlock {
        id: id.into(),
        kind: kind.into(),
        section: section.into(),
        text: text.into(),
        group: None,
    });
}

fn section_title_block(
    section: &str,
    prefs: &PresentationSettings,
    map: &mut Vec<DocumentBlock>,
) -> String {
    let title = resolve_section_title(section, prefs);
    let id = format!("section/{section}");
    push_block(map, &id, "section", section, &title);
    title
}

fn bullets_for(
    included: &Included,
    entity_id: &str,
    db: &Db,
    presentation: &PresentationOverrides,
    section: &str,
) -> Vec<DocumentBlock> {
    let mut refs: Vec<_> = included
        .bullets
        .iter()
        .filter(|b| ablebase_core::BulletRef::entity_id_of(b) == Some(entity_id))
        .cloned()
        .collect();
    let Ok(all) = db.list_bullets(Some(entity_id)) else {
        return vec![];
    };
    refs.sort_by_key(|id| all.iter().position(|b| &b.id == id));
    apply_manual_order(&mut refs, &presentation.bullet_order, String::as_str);
    refs.into_iter()
        .filter_map(|bref| {
            if is_hidden(presentation, &bref) {
                return None;
            }
            let b = all.iter().find(|b| b.id == bref && !b.exclude)?;
            let text = resolve_text(presentation, &bref, &b.text).to_string();
            Some(DocumentBlock {
                id: bref,
                kind: "bullet".into(),
                section: section.into(),
                text,
                group: None,
            })
        })
        .collect()
}

fn compare_experience_recency_desc(a: &Experience, b: &Experience) -> std::cmp::Ordering {
    fn key(e: &Experience) -> (u8, String, String) {
        let end_norm = e.end_date.as_deref().map(str::trim).unwrap_or("");
        let end_low = end_norm.to_lowercase();
        let start_norm = e
            .start_date
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if end_low == "present" || end_low == "current" {
            (0, String::new(), start_norm)
        } else if !end_norm.is_empty() {
            (1, end_norm.to_string(), start_norm)
        } else {
            (2, String::new(), start_norm)
        }
    }
    let ka = key(a);
    let kb = key(b);
    ka.0.cmp(&kb.0)
        .then_with(|| kb.1.cmp(&ka.1))
        .then_with(|| kb.2.cmp(&ka.2))
}

fn collect_section_ids(
    included: &Included,
    kind: ablebase_core::EntityKind,
    presentation: &PresentationOverrides,
) -> Vec<String> {
    let mut ids: Vec<String> = included
        .bullets
        .iter()
        .filter_map(|b| ablebase_core::BulletRef::entity_id_of(b).map(str::to_string))
        .chain(included.entities.iter().cloned())
        .filter(|id| kind.id_matches(id))
        .collect();
    ids.sort();
    ids.dedup();
    ids.into_iter()
        .filter(|id| !is_hidden(presentation, id))
        .collect()
}

/// Build a format-neutral resume document from library + selection.
pub fn build_document(
    db: &Db,
    profile: &Profile,
    included: &Included,
    presentation: &PresentationOverrides,
    settings: &LibrarySettings,
) -> Result<ResumeDocument> {
    let prefs = &settings.presentation;
    let render = &settings.render;

    let paper = match render.paper_size {
        PaperSize::UsLetter => "us-letter",
        PaperSize::A4 => "a4",
    };
    let (body_size, name_size, margin_x, margin_y) =
        match presentation.density.unwrap_or(render.density) {
            Density::Compact => ("9.5pt", "18.5pt", "0.45in", "0.42in"),
            Density::Standard => ("10.5pt", "20pt", "0.6in", "0.5in"),
            Density::Spacious => ("11pt", "21pt", "0.75in", "0.65in"),
        };
    let font_stack = match render.font_preset {
        FontPreset::Sans => r#""Liberation Sans""#,
        FontPreset::Serif => r#""Libertinus Serif""#,
    };
    let accent = if is_valid_hex_color(render.accent_color.trim()) {
        render.accent_color.trim().to_owned()
    } else {
        "#0B57D0".into()
    };

    let mut document_map = Vec::new();
    let display_name = resolve_text(presentation, "profile", &profile.full_name).to_string();
    push_block(
        &mut document_map,
        "profile",
        "header",
        "header",
        &display_name,
    );

    let header = DocumentHeader {
        display_name,
        email: profile.email.clone(),
        phone: profile.phone.clone(),
        location: profile.location.clone(),
        links: profile_links(profile),
    };

    let layout = DocumentLayout {
        paper,
        body_size,
        name_size,
        margin_x,
        margin_y,
        font_stack,
        accent,
        show_gpa: prefs.show_gpa,
    };

    let mut sections = Vec::new();
    if let Some(outline) = &presentation.outline {
        crate::compose::compose(
            db,
            outline.clone(),
            included,
            presentation,
            settings,
            &mut document_map,
        )?;
        return Ok(ResumeDocument {
            style: Some(outline.style.clone()),
            layout,
            header,
            sections,
            document_map,
        });
    }
    // Migrated Original documents retain the calibrated renderer until customized.
    let mut filtered = included.clone();
    let visible: std::collections::HashSet<_> = db
        .records()?
        .into_iter()
        .filter(|e| !e.excluded())
        .map(|e| e.id)
        .collect();
    filtered.entities.retain(|id| visible.contains(id));
    filtered.skills.retain(|id| visible.contains(id));
    filtered.bullets.retain(|id| {
        id.split_once(':')
            .is_some_and(|(parent, _)| visible.contains(parent))
    });
    let included = &filtered;
    let order = resolve_section_order(presentation, prefs);
    for section in &order {
        match section.as_str() {
            "education" => {
                if let Some(s) =
                    build_education_section(db, included, presentation, prefs, &mut document_map)
                {
                    sections.push(s);
                }
            }
            "skills" => {
                if let Some(s) =
                    build_skills_section(db, included, presentation, prefs, &mut document_map)
                {
                    sections.push(s);
                }
            }
            "experience" => {
                if let Some(s) =
                    build_experience_section(db, included, presentation, prefs, &mut document_map)
                {
                    sections.push(s);
                }
            }
            "projects" => {
                if let Some(s) =
                    build_projects_section(db, included, presentation, prefs, &mut document_map)
                {
                    sections.push(s);
                }
            }
            "publications" => {
                if let Some(s) =
                    build_publications_section(db, included, presentation, prefs, &mut document_map)
                {
                    sections.push(s);
                }
            }
            "certifications" => {
                if let Some(s) =
                    build_certs_section(db, included, presentation, prefs, &mut document_map)
                {
                    sections.push(s);
                }
            }
            "awards" => {
                if let Some(s) =
                    build_awards_section(db, included, presentation, prefs, &mut document_map)
                {
                    sections.push(s);
                }
            }
            "classes" => {
                if let Some(s) =
                    build_classes_section(db, included, presentation, prefs, &mut document_map)
                {
                    sections.push(s);
                }
            }
            _ => {}
        }
    }

    Ok(ResumeDocument {
        style: None,
        layout,
        header,
        sections,
        document_map,
    })
}

fn build_education_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    map: &mut Vec<DocumentBlock>,
) -> Option<ResumeSection> {
    let mut edu: Vec<Education> = included
        .entities
        .iter()
        .filter(|id| ablebase_core::EntityKind::Education.id_matches(id))
        .filter(|id| !is_hidden(presentation, id))
        .filter_map(|id| db.get_education(id).ok())
        .collect();
    apply_manual_order(&mut edu, &presentation.entity_order, |e| &e.id);
    if edu.is_empty() {
        return None;
    }
    let title = section_title_block("education", prefs, map);
    let mut entries = Vec::with_capacity(edu.len());
    for e in &edu {
        let field = |key: &str, value: Option<&str>| {
            resolve_field(presentation, &e.id, key, value)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
        };
        let inst = resolve_text(presentation, &e.id, &e.institution);
        let entry = EducationEntry {
            id: e.id.clone(),
            institution: field("institution", Some(inst)).unwrap_or_else(|| inst.into()),
            location: field("location", e.location.as_deref()),
            degree: field("degree", e.degree.as_deref()),
            minor: field("minor", e.minor.as_deref()),
            gpa: field("gpa", e.gpa.as_deref()),
            graduation: field("graduation", e.graduation.as_deref()),
            status: field("status", e.status.as_deref()),
        };
        push_block(map, &e.id, "entity", "education", &entry.institution);
        let date =
            format_education_graduation(entry.graduation.as_deref(), entry.status.as_deref());
        let minor = entry.minor.as_ref().map(|v| format!("Minor in {v}"));
        let gpa = entry
            .gpa
            .as_ref()
            .filter(|_| prefs.show_gpa)
            .map(|v| format!("GPA: {v}"));
        for (key, text) in [
            ("location", entry.location.as_deref()),
            ("degree", entry.degree.as_deref()),
            ("minor", minor.as_deref()),
            ("graduation", Some(date.as_str())),
            ("gpa", gpa.as_deref()),
        ] {
            if let Some(text) = text.filter(|s| !s.is_empty()) {
                push_block(map, &format!("{}/{key}", e.id), "detail", "education", text);
            }
        }
        entries.push(entry);
    }
    Some(ResumeSection::Education { title, entries })
}

fn build_skills_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    map: &mut Vec<DocumentBlock>,
) -> Option<ResumeSection> {
    if included.skills.is_empty() {
        return None;
    }

    let allowed: Vec<String> = if prefs.skill_headings.is_empty() {
        SKILL_HEADINGS.iter().map(|s| (*s).to_string()).collect()
    } else {
        prefs.skill_headings.clone()
    };

    let mut by_cat: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut skill_blocks: Vec<DocumentBlock> = Vec::new();
    let mut skill_ids: Vec<&String> = included.skills.iter().collect();
    apply_manual_order(&mut skill_ids, &presentation.entity_order, |s| s.as_str());
    for sid in skill_ids {
        if is_hidden(presentation, sid) {
            continue;
        }
        if let Ok(s) = db.get_skill(sid) {
            let heading = resolve_skill_heading(&s, presentation, prefs);
            let display = resolve_text(presentation, sid, &s.name).to_string();
            skill_blocks.push(DocumentBlock {
                id: sid.clone(),
                kind: "skill".into(),
                section: "skills".into(),
                text: display.clone(),
                group: Some(heading.clone()),
            });
            by_cat
                .entry(heading)
                .or_default()
                .push((sid.clone(), display));
        }
    }

    if by_cat.is_empty() {
        return None;
    }
    let title = section_title_block("skills", prefs, map);
    map.extend(skill_blocks);

    let mut rows = Vec::new();
    for cat in &allowed {
        if let Some(skills) = by_cat.remove(cat) {
            rows.push(SkillRow {
                heading: cat.clone(),
                skills,
            });
        }
    }
    for (heading, skills) in by_cat {
        rows.push(SkillRow { heading, skills });
    }
    Some(ResumeSection::Skills { title, rows })
}

fn build_experience_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    map: &mut Vec<DocumentBlock>,
) -> Option<ResumeSection> {
    let exp_ids = collect_section_ids(
        included,
        ablebase_core::EntityKind::Experience,
        presentation,
    );
    let mut experiences: Vec<_> = exp_ids
        .into_iter()
        .filter_map(|id| {
            let e = db.get_experience(&id).ok()?;
            let bullets = bullets_for(included, &id, db, presentation, "experience");
            if bullets.is_empty() {
                return None;
            }
            Some((e, bullets))
        })
        .collect();
    experiences.sort_by(|a, b| compare_experience_recency_desc(&a.0, &b.0));
    apply_manual_order(&mut experiences, &presentation.entity_order, |e| &e.0.id);

    if experiences.is_empty() {
        return None;
    }
    let title = section_title_block("experience", prefs, map);
    let mut entries = Vec::with_capacity(experiences.len());
    for (e, bullets) in experiences {
        let title_text = resolve_text(presentation, &e.id, &e.title).to_string();
        push_block(map, &e.id, "entity", "experience", &title_text);
        map.extend(bullets.iter().cloned());
        entries.push(ExperienceEntry {
            id: e.id.clone(),
            title: title_text,
            organization: e.organization.clone(),
            location: e.location.clone().unwrap_or_default(),
            dates: format_range(&e.start_date, &e.end_date),
            bullets,
        });
    }
    Some(ResumeSection::Experience { title, entries })
}

fn build_projects_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    map: &mut Vec<DocumentBlock>,
) -> Option<ResumeSection> {
    let show_project_type = resolve_show_project_type(presentation, prefs);
    let proj_ids = collect_section_ids(included, ablebase_core::EntityKind::Project, presentation);
    let mut projects: Vec<_> = proj_ids
        .into_iter()
        .filter_map(|id| {
            let p = db.get_project(&id).ok()?;
            let bullets = bullets_for(included, &id, db, presentation, "projects");
            if bullets.is_empty() {
                return None;
            }
            Some((p, bullets))
        })
        .collect();
    projects.sort_by(|a, b| b.0.date.cmp(&a.0.date));
    apply_manual_order(&mut projects, &presentation.entity_order, |p| &p.0.id);

    if projects.is_empty() {
        return None;
    }
    let title = section_title_block("projects", prefs, map);
    let mut entries = Vec::with_capacity(projects.len());
    for (p, bullets) in projects {
        let name = resolve_text(presentation, &p.id, &p.name).to_string();
        push_block(map, &p.id, "entity", "projects", &name);
        map.extend(bullets.iter().cloned());
        let stack = if show_project_type {
            p.project_type.clone().unwrap_or_default()
        } else {
            String::new()
        };
        let dates = p.date.as_deref().map(format_month_year).unwrap_or_default();
        let links = [
            ("GitHub", p.github.as_deref()),
            ("Website", p.url.as_deref()),
        ]
        .into_iter()
        .filter_map(|(label, url)| {
            url.filter(|url| !url.is_empty())
                .map(|url| (label.to_owned(), url.to_owned()))
        })
        .collect();
        entries.push(ProjectEntry {
            id: p.id.clone(),
            name,
            stack,
            dates,
            links,
            bullets,
        });
    }
    Some(ResumeSection::Projects { title, entries })
}

/// Selected library bullets under a certification/award, appended to the document map.
/// Library `notes` are private commentary and are never rendered.
fn credential_detail(
    included: &Included,
    entity_id: &str,
    db: &Db,
    presentation: &PresentationOverrides,
    section: &str,
    map: &mut Vec<DocumentBlock>,
) -> Vec<DocumentBlock> {
    let bullets = bullets_for(included, entity_id, db, presentation, section);
    map.extend(bullets.iter().cloned());
    bullets
}

fn build_certs_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    map: &mut Vec<DocumentBlock>,
) -> Option<ResumeSection> {
    let mut certs: Vec<Certification> = included
        .entities
        .iter()
        .filter(|id| ablebase_core::EntityKind::Certification.id_matches(id))
        .filter(|id| !is_hidden(presentation, id))
        .filter_map(|id| db.get_certification(id).ok())
        .collect();
    apply_manual_order(&mut certs, &presentation.entity_order, |c| &c.id);
    if certs.is_empty() {
        return None;
    }
    let title = section_title_block("certifications", prefs, map);
    let mut entries = Vec::with_capacity(certs.len());
    for c in &certs {
        let name = resolve_text(presentation, &c.id, &c.name).to_string();
        push_block(map, &c.id, "entity", "certifications", &name);
        let bullets = credential_detail(included, &c.id, db, presentation, "certifications", map);
        entries.push(CredentialEntry {
            id: c.id.clone(),
            name,
            issuer: c.issuer.clone(),
            date: c.date.clone(),
            bullets,
        });
    }
    Some(ResumeSection::Certifications { title, entries })
}

fn build_publications_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    map: &mut Vec<DocumentBlock>,
) -> Option<ResumeSection> {
    let pub_ids = collect_section_ids(
        included,
        ablebase_core::EntityKind::Publication,
        presentation,
    );
    let mut pubs: Vec<_> = pub_ids
        .into_iter()
        .filter_map(|id| {
            let p = db.get_publication(&id).ok()?;
            let bullets = bullets_for(included, &id, db, presentation, "publications");
            Some((p, bullets))
        })
        .collect();
    pubs.sort_by(|a, b| b.0.date.cmp(&a.0.date));
    apply_manual_order(&mut pubs, &presentation.entity_order, |p| &p.0.id);

    if pubs.is_empty() {
        return None;
    }
    let title = section_title_block("publications", prefs, map);
    let mut entries = Vec::with_capacity(pubs.len());
    for (p, bullets) in pubs {
        let title_text = resolve_text(presentation, &p.id, &p.title).to_string();
        push_block(map, &p.id, "entity", "publications", &title_text);
        map.extend(bullets.iter().cloned());
        let venue = p
            .venue
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let dates = p
            .date
            .as_deref()
            .map(format_month_year)
            .filter(|s| !s.is_empty());
        let authors = (!p.coauthors.is_empty()).then(|| format!("With {}", p.coauthors.join(", ")));
        let url = p
            .url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        entries.push(PublicationEntry {
            id: p.id.clone(),
            title: title_text,
            venue,
            dates,
            authors,
            url,
            bullets,
        });
    }
    Some(ResumeSection::Publications { title, entries })
}

fn build_classes_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    map: &mut Vec<DocumentBlock>,
) -> Option<ResumeSection> {
    let mut classes: Vec<Class> = included
        .entities
        .iter()
        .filter(|id| ablebase_core::EntityKind::Class.id_matches(id))
        .filter(|id| !is_hidden(presentation, id))
        .filter_map(|id| db.get_class(id).ok())
        .collect();
    classes.sort_by(|a, b| a.code.cmp(&b.code));
    apply_manual_order(&mut classes, &presentation.entity_order, |c| &c.id);
    if classes.is_empty() {
        return None;
    }
    let title = section_title_block("classes", prefs, map);
    let mut entries = Vec::with_capacity(classes.len());
    for cls in &classes {
        let name = resolve_text(presentation, &cls.id, &cls.name).to_string();
        push_block(map, &cls.id, "entity", "classes", &name);
        entries.push(ClassEntry {
            id: cls.id.clone(),
            code: cls.code.clone(),
            name,
        });
    }
    Some(ResumeSection::Classes { title, entries })
}

fn build_awards_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    map: &mut Vec<DocumentBlock>,
) -> Option<ResumeSection> {
    let mut awards: Vec<Award> = included
        .entities
        .iter()
        .filter(|id| ablebase_core::EntityKind::Award.id_matches(id))
        .filter(|id| !is_hidden(presentation, id))
        .filter_map(|id| db.get_award(id).ok())
        .collect();
    apply_manual_order(&mut awards, &presentation.entity_order, |a| &a.id);
    if awards.is_empty() {
        return None;
    }
    let title = section_title_block("awards", prefs, map);
    let mut entries = Vec::with_capacity(awards.len());
    for a in &awards {
        let name = resolve_text(presentation, &a.id, &a.name).to_string();
        push_block(map, &a.id, "entity", "awards", &name);
        let bullets = credential_detail(included, &a.id, db, presentation, "awards", map);
        entries.push(CredentialEntry {
            id: a.id.clone(),
            name,
            issuer: a.issuer.clone(),
            date: a.date.clone(),
            bullets,
        });
    }
    Some(ResumeSection::Awards { title, entries })
}
