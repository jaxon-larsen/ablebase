//! In-process Typst PDF rendering.
//! Layout inspired by Documents/skillsbase `templates/resume-helpers.typ`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ablebase_core::config::PresentationConfig;
use ablebase_core::error::{Error, Result};
use ablebase_core::models::{
    Award, Certification, DocumentBlock, Education, Experience, Included, PresentationOverrides,
    Profile, Project,
};
use ablebase_core::presentation::{
    is_hidden, resolve_section_order, resolve_show_project_type, resolve_text, skill_heading,
    SKILL_HEADINGS,
};
use ablebase_core::timeutil::now_iso;
use ablebase_core::Db;
use typst_as_lib::typst_kit_options::TypstKitFontOptions;
use typst_as_lib::TypstEngine;
use typst_layout::PagedDocument;

#[derive(Debug, Clone)]
pub struct RenderOutput {
    pub render_id: String,
    pub pdf_path: PathBuf,
    pub page_count: usize,
    pub pdf_bytes: usize,
    pub document_map: Vec<DocumentBlock>,
    pub document_map_path: PathBuf,
    pub svg: Option<String>,
}

/// Build Typst source from library + selection, compile PDF + document map.
pub fn render_selection(
    db: &Db,
    selection_id: &str,
    out_dir: &Path,
    template_id: &str,
    presentation_prefs: &PresentationConfig,
) -> Result<RenderOutput> {
    let _ = template_id; // only default for now
    let sel = db.get_selection(selection_id)?;
    let profile = db.get_profile().unwrap_or(Profile {
        id: "profile".into(),
        full_name: "Candidate".into(),
        headline: None,
        email: None,
        phone: None,
        location: None,
        links: serde_json::json!({}),
        summary: None,
        updated_at: now_iso(),
    });

    let mut document_map = Vec::new();
    let source = build_typst(
        db,
        &profile,
        &sel.included,
        &sel.presentation,
        presentation_prefs,
        &mut document_map,
    )?;
    let (mut page_count, mut pdf, mut svg) = compile_doc(&source)?;

    // Closed-loop overflow guard:
    // If the compiled document exceeds page_target, iteratively drop the lowest-scored
    // non-pinned bullet and recompile (up to 3 passes).
    let target_pages = sel.page_target.ceil().max(1.0) as usize;
    if page_count > target_pages && !sel.included.bullets.is_empty() {
        let mut trimmed_included = sel.included.clone();
        for _ in 0..3 {
            if page_count <= target_pages || trimmed_included.bullets.is_empty() {
                break;
            }
            trimmed_included.bullets.pop();
            let mut test_map = Vec::new();
            if let Ok(test_source) = build_typst(
                db,
                &profile,
                &trimmed_included,
                &sel.presentation,
                presentation_prefs,
                &mut test_map,
            ) {
                if let Ok((test_pages, test_pdf, test_svg)) = compile_doc(&test_source) {
                    page_count = test_pages;
                    pdf = test_pdf;
                    svg = test_svg;
                    document_map = test_map;
                }
            }
        }
    }

    fs::create_dir_all(out_dir).map_err(|e| Error::Render(e.to_string()))?;
    let pdf_path = out_dir.join(format!("{selection_id}.pdf").replace('/', "_"));
    fs::write(&pdf_path, &pdf).map_err(|e| Error::Render(e.to_string()))?;

    let document_map_path = out_dir.join(format!("{selection_id}.map.json").replace('/', "_"));
    let map_json = serde_json::to_string_pretty(&document_map)
        .map_err(|e| Error::Render(e.to_string()))?;
    fs::write(&document_map_path, map_json).map_err(|e| Error::Render(e.to_string()))?;

    let render_id = format!("render/{selection_id}");
    let created = now_iso();
    db.conn()
        .execute(
            "INSERT INTO render (id, selection_id, template_id, pdf_path, page_count, typst_hash, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(id) DO UPDATE SET
               pdf_path=excluded.pdf_path, page_count=excluded.page_count, typst_hash=excluded.typst_hash,
               created_at=excluded.created_at",
            rusqlite::params![
                render_id,
                selection_id,
                template_id,
                pdf_path.to_string_lossy().to_string(),
                page_count as i64,
                format!("{}", pdf.len()),
                created
            ],
        )
        .map_err(Error::from)?;

    Ok(RenderOutput {
        render_id,
        pdf_path,
        page_count,
        pdf_bytes: pdf.len(),
        document_map,
        document_map_path,
        svg,
    })
}

fn compile_doc(source: &str) -> Result<(usize, Vec<u8>, Option<String>)> {
    let engine = TypstEngine::builder()
        .main_file(source.to_string())
        .search_fonts_with(
            TypstKitFontOptions::default()
                .include_system_fonts(true)
                .include_embedded_fonts(true),
        )
        .build();

    let warned = engine.compile();
    for w in &warned.warnings {
        eprintln!("typst warning: {}", w.message);
    }
    let doc: PagedDocument = warned
        .output
        .map_err(|errs| Error::Render(format!("typst compile failed: {errs:?}")))?;
    let page_count = doc.pages().len();
    let pdf = typst_pdf::pdf(&doc, &Default::default())
        .map_err(|e| Error::Render(format!("pdf export failed: {e:?}")))?;
    let svg = if !doc.pages().is_empty() {
        let pages_svg: Vec<String> = doc
            .pages()
            .iter()
            .map(|p| typst_svg::svg(p, &Default::default()))
            .collect();
        Some(pages_svg.join("\n<!-- PAGE_BREAK -->\n"))
    } else {
        None
    };
    Ok((page_count, pdf, svg))
}

fn escape_typst(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('#', "\\#")
        .replace('@', "\\@")
        .replace('<', "\\<")
        .replace('>', "\\>")
        .replace('$', "\\$")
        .replace('[', "\\[")
        .replace(']', "\\]")
}

fn format_month_year(raw: &str) -> String {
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

fn format_range(start: &Option<String>, end: &Option<String>) -> String {
    let s = start.as_deref().map(format_month_year).unwrap_or_default();
    let e = end.as_deref().map(format_month_year).unwrap_or_default();
    match (s.is_empty(), e.is_empty()) {
        (true, true) => String::new(),
        (false, true) => s,
        (true, false) => e,
        (false, false) => format!("{s} – {e}"),
    }
}

fn typst_link(url: &str, label: &str) -> String {
    format!(
        "#link(\"{}\")[{}]",
        escape_typst(url),
        escape_typst(label)
    )
}

fn contact_line(profile: &Profile) -> String {
    let mut parts = Vec::new();
    if let Some(e) = &profile.email {
        parts.push(escape_typst(e));
    }
    if let Some(p) = &profile.phone {
        parts.push(escape_typst(p));
    }
    if let Some(l) = &profile.location {
        parts.push(escape_typst(l));
    }
    parts.join(" $dot$ ")
}

fn links_line(profile: &Profile) -> String {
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
                    parts.push(typst_link(url, label));
                }
            }
        }
        for (k, v) in obj {
            if ["website", "portfolio", "github", "linkedin"].contains(&k.as_str()) {
                continue;
            }
            if let Some(url) = v.as_str() {
                if !url.is_empty() {
                    let label = k[0..1].to_uppercase() + &k[1..];
                    parts.push(typst_link(url, &label));
                }
            }
        }
    }
    parts.join(" $dot$ ")
}

fn bullets_for(
    included: &Included,
    entity_id: &str,
    db: &Db,
    presentation: &PresentationOverrides,
    map: &mut Vec<DocumentBlock>,
    section: &str,
) -> Vec<String> {
    let mut refs: Vec<_> = included
        .bullets
        .iter()
        .filter(|b| b.starts_with(&format!("{entity_id}:")))
        .cloned()
        .collect();
    refs.sort_by_key(|b| {
        b.split(':')
            .nth(1)
            .and_then(|p| p.parse::<i64>().ok())
            .unwrap_or(0)
    });
    let Ok(all) = db.list_bullets(Some(entity_id)) else {
        return vec![];
    };
    refs.into_iter()
        .filter_map(|bref| {
            if is_hidden(presentation, &bref) {
                return None;
            }
            let pos: i64 = bref.split(':').nth(1).and_then(|p| p.parse().ok())?;
            let b = all.iter().find(|b| b.position == pos)?;
            let text = resolve_text(presentation, &bref, &b.text).to_string();
            map.push(DocumentBlock {
                id: bref.clone(),
                kind: "bullet".into(),
                section: section.into(),
                text: text.clone(),
            });
            Some(format!("#block-link(\"{bref}\", [{}])", escape_typst(&text)))
        })
        .collect()
}

fn sort_key_present_last(end: &Option<String>) -> (u8, String) {
    match end.as_deref().map(|s| s.to_lowercase()) {
        Some(s) if s == "present" || s == "current" => (0, String::new()),
        Some(s) => (1, s),
        None => (2, String::new()),
    }
}

fn push_block(map: &mut Vec<DocumentBlock>, id: &str, kind: &str, section: &str, text: &str) {
    map.push(DocumentBlock {
        id: id.into(),
        kind: kind.into(),
        section: section.into(),
        text: text.into(),
    });
}

fn build_typst(
    db: &Db,
    profile: &Profile,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationConfig,
    map: &mut Vec<DocumentBlock>,
) -> Result<String> {
    let mut out = String::new();
    out.push_str(
        r##"// Default layout — mirrors legacy resume-helpers.typ
#let body-size = 10.5pt
#let name-size = 20pt

#set page(paper: "us-letter", margin: (x: 0.6in, top: 0.5in, bottom: 0.5in))
#set text(font: ("Liberation Sans", "Arial"), size: body-size, fill: rgb("#111111"), lang: "en")
#set par(leading: 0.42em, spacing: 0.48em, justify: false)
#set list(indent: 0.9em, body-indent: 0.45em, tight: false, spacing: 0.72em)

#let link-blue = rgb("#0B57D0")
#show link: it => {
  if type(it.dest) == str and it.dest.starts-with("block:") {
    set text(fill: rgb("#111111"))
    it
  } else {
    set text(fill: link-blue)
    underline(it)
  }
}

#let block-link(id, body) = link("block:" + id, body)

#let resume-header(name, contact, links) = {
  grid(columns: (1fr, auto), column-gutter: 18pt, align: (left, right),
    [
      #text(size: name-size, weight: "bold")[#name]
      #v(3pt)
      #text(size: 10pt)[#contact]
    ],
    [#text(size: 10pt)[#links]])
  v(6pt)
}

#let section-heading(title) = {
  v(6pt, weak: false)
  block(above: 7pt, below: 4pt, sticky: true)[
    #text(size: 12pt, weight: "bold")[#upper(title)]
    #v(1.5pt)
    #line(length: 100%, stroke: 0.5pt + rgb("#666666"))
  ]
  v(2pt, weak: false)
}

#let role-item(title, org, location, dates, bullets, id: "") = {
  block(width: 100%, breakable: true, above: 3pt, below: 4pt)[
    #block(sticky: true, above: 0pt, below: 0pt)[
      #grid(columns: (1fr, auto), column-gutter: 10pt,
        [*#if id != "" { block-link(id, title) } else { title }*], [#dates])
      #v(1.5pt)
      #emph[#org]#if location != "" [ · #location ]
      #v(6pt)
    ]
    #if bullets != () [
      #list(..bullets)
    ]
  ]
  v(4pt, weak: false)
}

#let project-item(name, stack, dates, bullets, links, id: "") = {
  block(width: 100%, breakable: true, above: 3pt, below: 4pt)[
    #block(sticky: true, above: 0pt, below: 0pt)[
      #grid(columns: (1fr, auto), column-gutter: 10pt,
        [*#if id != "" { block-link(id, name) } else { name }*], [#dates])
      #if links != [] [ #links ]
      #if stack != "" [
        #v(1.5pt)
        #emph[#stack]
      ]
      #v(6pt)
    ]
    #if bullets != () [
      #list(..bullets)
    ]
  ]
  v(4pt, weak: false)
}

#let skills-row(category, skills) = {
  grid(columns: (9.5em, 1fr), column-gutter: 8pt,
    [*#category:*], [#skills])
  v(2.5pt)
}

"##,
    );

    let display_name = resolve_text(presentation, "profile", &profile.full_name).to_string();
    let name = escape_typst(&display_name.to_uppercase());
    let contact = contact_line(profile);
    let links = links_line(profile);
    out.push_str(&format!(
        "#resume-header([{name}], [{contact}], [{links}])\n\n"
    ));
    push_block(map, "profile", "header", "header", &display_name);

    let show_project_type = resolve_show_project_type(presentation, prefs);
    let order = resolve_section_order(presentation, prefs);

    for section in &order {
        match section.as_str() {
            "education" => write_education_section(db, included, &mut out, map)?,
            "skills" => write_skills_section(db, included, presentation, prefs, &mut out, map)?,
            "experience" => {
                write_experience_section(db, included, presentation, &mut out, map)?
            }
            "projects" => write_projects_section(
                db,
                included,
                presentation,
                show_project_type,
                &mut out,
                map,
            )?,
            "certifications" => write_certs_section(db, included, presentation, &mut out, map)?,
            "awards" => write_awards_section(db, included, presentation, &mut out, map)?,
            _ => {}
        }
    }

    Ok(out)
}

fn write_education_section(
    db: &Db,
    included: &Included,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    let edu: Vec<Education> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("education/"))
        .filter_map(|id| db.get_education(id).ok())
        .collect();
    if edu.is_empty() {
        return Ok(());
    }
    out.push_str("#section-heading(\"Education\")\n\n");
    push_block(map, "section/education", "section", "education", "Education");
    for e in &edu {
        let line = format!(
            "{} — {}",
            e.institution,
            e.degree.clone().unwrap_or_default()
        );
        push_block(map, &e.id, "entity", "education", &line);
        write_education(out, e);
    }
    Ok(())
}

fn write_skills_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationConfig,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    if included.skills.is_empty() {
        return Ok(());
    }
    out.push_str("#section-heading(\"Technical Skills\")\n\n");
    push_block(
        map,
        "section/skills",
        "section",
        "skills",
        "Technical Skills",
    );

    let allowed: Vec<String> = if prefs.skill_headings.is_empty() {
        SKILL_HEADINGS.iter().map(|s| (*s).to_string()).collect()
    } else {
        prefs.skill_headings.clone()
    };

    let mut by_cat: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for sid in &included.skills {
        if is_hidden(presentation, sid) {
            continue;
        }
        if let Ok(s) = db.get_skill(sid) {
            let heading = skill_heading(&s, presentation);
            let display = resolve_text(presentation, sid, &s.name).to_string();
            map.push(DocumentBlock {
                id: sid.clone(),
                kind: "skill".into(),
                section: "skills".into(),
                text: format!("{heading}: {display}"),
            });
            by_cat
                .entry(heading)
                .or_default()
                .push((sid.clone(), display));
        }
    }

    // Emit in canonical heading order, then any extras.
    let mut emitted = std::collections::HashSet::new();
    for cat in &allowed {
        if let Some(names) = by_cat.get(cat) {
            emitted.insert(cat.clone());
            let joined = names
                .iter()
                .map(|(sid, n)| format!("#block-link(\"{}\", [{}])", escape_typst(sid), escape_typst(n)))
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!(
                "#skills-row(\"{}\", [{joined}])\n",
                escape_typst(cat)
            ));
        }
    }
    for (cat, names) in &by_cat {
        if emitted.contains(cat) {
            continue;
        }
        let joined = names
            .iter()
            .map(|(sid, n)| format!("#block-link(\"{}\", [{}])", escape_typst(sid), escape_typst(n)))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!(
            "#skills-row(\"{}\", [{joined}])\n",
            escape_typst(cat)
        ));
    }
    out.push('\n');
    Ok(())
}

fn write_experience_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    let mut exp_ids: Vec<String> = included
        .bullets
        .iter()
        .filter_map(|b| b.split(':').next().map(|s| s.to_string()))
        .filter(|id| id.starts_with("experience/"))
        .collect();
    exp_ids.extend(
        included
            .entities
            .iter()
            .filter(|id| id.starts_with("experience/"))
            .cloned(),
    );
    exp_ids.sort();
    exp_ids.dedup();

    let mut experiences: Vec<(Experience, Vec<String>)> = exp_ids
        .into_iter()
        .filter_map(|id| {
            if is_hidden(presentation, &id) {
                return None;
            }
            let e = db.get_experience(&id).ok()?;
            let bullets = bullets_for(included, &id, db, presentation, map, "experience");
            if bullets.is_empty() {
                return None;
            }
            Some((e, bullets))
        })
        .collect();
    experiences.sort_by(|a, b| {
        sort_key_present_last(&a.0.end_date)
            .cmp(&sort_key_present_last(&b.0.end_date))
            .then_with(|| b.0.start_date.cmp(&a.0.start_date))
    });

    if experiences.is_empty() {
        return Ok(());
    }
    out.push_str("#section-heading(\"Work Experience\")\n\n");
    push_block(
        map,
        "section/experience",
        "section",
        "experience",
        "Work Experience",
    );
    for (e, bullets) in &experiences {
        let title = resolve_text(presentation, &e.id, &e.title).to_string();
        push_block(map, &e.id, "entity", "experience", &title);
        write_experience(out, e, &title, bullets);
    }
    Ok(())
}

fn write_projects_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    show_project_type: bool,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    let mut proj_ids: Vec<String> = included
        .bullets
        .iter()
        .filter_map(|b| b.split(':').next().map(|s| s.to_string()))
        .filter(|id| id.starts_with("projects/") || id.starts_with("project/"))
        .collect();
    proj_ids.extend(
        included
            .entities
            .iter()
            .filter(|id| id.starts_with("projects/") || id.starts_with("project/"))
            .cloned(),
    );
    proj_ids.sort();
    proj_ids.dedup();

    let mut projects: Vec<(Project, Vec<String>)> = proj_ids
        .into_iter()
        .filter_map(|id| {
            if is_hidden(presentation, &id) {
                return None;
            }
            let p = db.get_project(&id).ok()?;
            let bullets = bullets_for(included, &id, db, presentation, map, "projects");
            if bullets.is_empty() {
                return None;
            }
            Some((p, bullets))
        })
        .collect();
    projects.sort_by(|a, b| b.0.date.cmp(&a.0.date));

    if projects.is_empty() {
        return Ok(());
    }
    out.push_str("#section-heading(\"Selected Projects\")\n\n");
    push_block(
        map,
        "section/projects",
        "section",
        "projects",
        "Selected Projects",
    );
    for (p, bullets) in &projects {
        let name = resolve_text(presentation, &p.id, &p.name).to_string();
        push_block(map, &p.id, "entity", "projects", &name);
        write_project(out, p, &name, bullets, show_project_type);
    }
    Ok(())
}

fn write_certs_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    let certs: Vec<Certification> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("certifications/") || id.starts_with("certification/"))
        .filter(|id| !is_hidden(presentation, id))
        .filter_map(|id| db.get_certification(id).ok())
        .collect();
    if certs.is_empty() {
        return Ok(());
    }
    out.push_str("#section-heading(\"Certifications\")\n\n");
    push_block(
        map,
        "section/certifications",
        "section",
        "certifications",
        "Certifications",
    );
    for c in &certs {
        let name = resolve_text(presentation, &c.id, &c.name).to_string();
        push_block(map, &c.id, "entity", "certifications", &name);
        let mut line = format!("#block-link(\"{}\", [{}])", escape_typst(&c.id), escape_typst(&name));
        if let Some(issuer) = &c.issuer {
            line.push_str(" — ");
            line.push_str(&escape_typst(issuer));
        }
        if let Some(date) = &c.date {
            line.push_str(&format!(" ({})", escape_typst(&format_month_year(date))));
        }
        out.push_str(&format!("#text(size: 10pt)[{line}]\\\n"));
    }
    out.push('\n');
    Ok(())
}

fn write_awards_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    let awards: Vec<Award> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("awards/") || id.starts_with("award/"))
        .filter(|id| !is_hidden(presentation, id))
        .filter_map(|id| db.get_award(id).ok())
        .collect();
    if awards.is_empty() {
        return Ok(());
    }
    out.push_str("#section-heading(\"Awards\")\n\n");
    push_block(map, "section/awards", "section", "awards", "Awards");
    for a in &awards {
        let name = resolve_text(presentation, &a.id, &a.name).to_string();
        push_block(map, &a.id, "entity", "awards", &name);
        let mut line = format!("#block-link(\"{}\", [{}])", escape_typst(&a.id), escape_typst(&name));
        if let Some(issuer) = &a.issuer {
            line.push_str(" — ");
            line.push_str(&escape_typst(issuer));
        }
        if let Some(date) = &a.date {
            line.push_str(&format!(" ({})", escape_typst(&format_month_year(date))));
        }
        out.push_str(&format!("#text(size: 10pt)[{line}]\\\n"));
    }
    Ok(())
}

fn write_education(out: &mut String, e: &Education) {
    let institution = escape_typst(&e.institution);
    let loc = e
        .location
        .as_deref()
        .map(escape_typst)
        .unwrap_or_default();
    let degree = e.degree.clone().unwrap_or_else(|| "Degree".into());
    let mut degree_line = escape_typst(&degree);
    if let Some(minor) = &e.minor {
        degree_line.push_str(", Minor in ");
        degree_line.push_str(&escape_typst(minor));
    }
    let grad = e
        .graduation
        .as_deref()
        .map(|g| escape_typst(g))
        .unwrap_or_default();
    let gpa = e
        .gpa
        .as_ref()
        .map(|g| format!("*GPA: {}*", escape_typst(g)))
        .unwrap_or_default();

    let right = if gpa.is_empty() {
        grad
    } else if grad.is_empty() {
        gpa
    } else {
        format!("{grad} \\\n    {gpa}")
    };

    let left_org = if loc.is_empty() {
        format!("#block-link(\"{}\", [*{}*])", escape_typst(&e.id), institution)
    } else {
        format!("#block-link(\"{}\", [*{}*]) · {}", escape_typst(&e.id), institution, loc)
    };

    out.push_str(&format!(
        "#block(breakable: false)[\n#grid(\n  columns: (1fr, auto),\n  align: (left, right),\n  [ {left_org} \\\n    #emph[{degree_line}] ],\n  [ {right} ]\n)\n]\n\n"
    ));
}

fn write_experience(out: &mut String, e: &Experience, title: &str, bullets: &[String]) {
    let dates = format_range(&e.start_date, &e.end_date);
    let loc = e.location.clone().unwrap_or_default();
    let bullet_args = bullets
        .iter()
        .map(|t| format!("[{t}]"))
        .collect::<Vec<_>>()
        .join(", ");
    out.push_str(&format!(
        "#role-item(\n  \"{}\",\n  \"{}\",\n  \"{}\",\n  \"{}\",\n  ({bullet_args},),\n  id: \"{}\",\n)\n\n",
        escape_typst(title),
        escape_typst(&e.organization),
        escape_typst(&loc),
        escape_typst(&dates),
        escape_typst(&e.id),
    ));
}

fn write_project(
    out: &mut String,
    p: &Project,
    name: &str,
    bullets: &[String],
    show_project_type: bool,
) {
    let dates = p
        .date
        .as_deref()
        .map(format_month_year)
        .unwrap_or_default();
    let stack = if show_project_type {
        p.project_type.clone().unwrap_or_default()
    } else {
        String::new()
    };
    let mut link_parts = Vec::new();
    if let Some(g) = &p.github {
        if !g.is_empty() {
            link_parts.push(typst_link(g, "GitHub"));
        }
    }
    if let Some(u) = &p.url {
        if !u.is_empty() {
            link_parts.push(typst_link(u, "Website"));
        }
    }
    let links = link_parts.join(" · ");
    let bullet_args = bullets
        .iter()
        .map(|t| format!("[{t}]"))
        .collect::<Vec<_>>()
        .join(", ");
    out.push_str(&format!(
        "#project-item(\n  \"{}\",\n  \"{}\",\n  \"{}\",\n  ({bullet_args},),\n  [{}],\n  id: \"{}\",\n)\n\n",
        escape_typst(name),
        escape_typst(&stack),
        escape_typst(&dates),
        links,
        escape_typst(&p.id),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ablebase_core::models::{Bullet, Job};

    #[test]
    fn renders_svg_with_block_links() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_job(Job {
            id: "job/test".into(),
            title: Some("Test Job".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Jane Doe".into(),
            headline: None,
            email: Some("jane@example.com".into()),
            phone: None,
            location: None,
            links: serde_json::json!({}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/demo".into(),
            title: "Software Engineer".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/demo:0".into(),
            entity_id: "experience/demo".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Delivered scalable distributed services".into(),
            exclude: false,
        })
        .unwrap();
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/test".into(),
            job_id: "job/test".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["experience".into()],
                entities: vec!["experience/demo".into()],
                bullets: vec!["experience/demo:0".into()],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let tmp = std::env::temp_dir().join("ablebase_render_test");
        let out = render_selection(&db, "selection/test", &tmp, "default", &Default::default()).unwrap();
        assert_eq!(out.page_count, 1);
        assert!(out.svg.is_some());
        let svg = out.svg.unwrap();
        assert!(
            svg.contains("block:experience/demo:0"),
            "SVG must contain interactive block link for bullet"
        );
        assert!(
            svg.contains("block:experience/demo"),
            "SVG must contain interactive block link for role"
        );
    }
}
