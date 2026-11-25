//! In-process Typst PDF rendering.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ablebase_core::error::{Error, Result};
use ablebase_core::models::{
    is_valid_hex_color, Award, Certification, Class, Density, DocumentBlock, Education,
    Experience, FontPreset, Included, LibrarySettings, PaperSize, PresentationOverrides,
    PresentationSettings, Profile, Project, Publication,
};
use ablebase_core::presentation::{
    is_hidden, resolve_section_order, resolve_section_title, resolve_show_project_type,
    resolve_skill_heading, resolve_text, SKILL_HEADINGS,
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

/// Build Typst source from library + selection + DB settings, compile PDF + document map.
pub fn render_selection(db: &Db, selection_id: &str, out_dir: &Path) -> Result<RenderOutput> {
    let compiled = compile_selection(db, selection_id)?;

    fs::create_dir_all(out_dir).map_err(|e| Error::Render(e.to_string()))?;
    let pdf_path = out_dir.join(format!("{selection_id}.pdf").replace('/', "_"));
    fs::write(&pdf_path, &compiled.pdf).map_err(|e| Error::Render(e.to_string()))?;

    let document_map_path = out_dir.join(format!("{selection_id}.map.json").replace('/', "_"));
    let map_json = serde_json::to_string_pretty(&compiled.document_map)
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
                compiled.template_id,
                pdf_path.to_string_lossy().to_string(),
                compiled.page_count as i64,
                format!("{}", compiled.pdf.len()),
                created
            ],
        )
        .map_err(Error::from)?;

    Ok(RenderOutput {
        render_id,
        pdf_path,
        page_count: compiled.page_count,
        pdf_bytes: compiled.pdf.len(),
        document_map: compiled.document_map,
        document_map_path,
        svg: compiled.svg,
    })
}

/// Compile a selection to PDF and write directly to `dest_pdf` without polluting the `render` table.
pub fn render_to_pdf_file(db: &Db, selection_id: &str, dest_pdf: &Path) -> Result<usize> {
    let compiled = compile_selection(db, selection_id)?;
    if let Some(parent) = dest_pdf.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| Error::Render(e.to_string()))?;
        }
    }
    fs::write(dest_pdf, &compiled.pdf).map_err(|e| Error::Render(e.to_string()))?;
    Ok(compiled.page_count)
}

struct CompiledSelection {
    template_id: String,
    page_count: usize,
    pdf: Vec<u8>,
    svg: Option<String>,
    document_map: Vec<DocumentBlock>,
}

fn compile_selection(db: &Db, selection_id: &str) -> Result<CompiledSelection> {
    let settings = db.get_settings()?;
    let template_id = settings.render.template.clone();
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
        &settings,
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
                &settings,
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

    Ok(CompiledSelection {
        template_id,
        page_count,
        pdf,
        svg,
        document_map,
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
        .replace('/', "\\/")
        .replace('`', "\\`")
        .replace('*', "\\*")
        .replace('_', "\\_")
        .replace('=', "\\=")
        .replace('~', "\\~")
}

fn escape_typst_string(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn typst_link(url: &str, label: &str) -> String {
    format!(
        "#link(\"{}\")[{}]",
        escape_typst_string(url),
        escape_typst(label)
    )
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
                    let mut chars = k.chars();
                    let Some(first) = chars.next() else {
                        continue;
                    };
                    let label = format!("{}{}", first.to_uppercase(), chars.as_str());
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
            Some(format!(
                "#block-link(\"{}\", [{}])",
                escape_typst_string(&bref),
                escape_typst(&text)
            ))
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
    settings: &LibrarySettings,
    map: &mut Vec<DocumentBlock>,
) -> Result<String> {
    let prefs = &settings.presentation;
    let render = &settings.render;

    let paper = match render.paper_size {
        PaperSize::UsLetter => "us-letter",
        PaperSize::A4 => "a4",
    };
    let (body_size, name_size, margin_x, margin_y) = match render.density {
        Density::Compact => ("9.5pt", "18.5pt", "0.45in", "0.42in"),
        Density::Standard => ("10.5pt", "20pt", "0.6in", "0.5in"),
        Density::Spacious => ("11pt", "21pt", "0.75in", "0.65in"),
    };
    let font_stack = match render.font_preset {
        FontPreset::Sans => r#"("Liberation Sans", "Arial")"#,
        FontPreset::Serif => r#"("Libertinus Serif", "Georgia", "Times New Roman")"#,
    };
    let accent = if is_valid_hex_color(render.accent_color.trim()) {
        render.accent_color.trim()
    } else {
        "#0B57D0"
    };

    let mut out = format!(
        r##"// Default resume layout
#let body-size = {body_size}
#let name-size = {name_size}

#set page(paper: "{paper}", margin: (x: {margin_x}, top: {margin_y}, bottom: {margin_y}))
#set text(font: {font_stack}, size: body-size, fill: rgb("#111111"), lang: "en")
#set par(leading: 0.42em, spacing: 0.48em, justify: false)
#set list(indent: 0.9em, body-indent: 0.45em, tight: false, spacing: 0.72em)

#let link-blue = rgb("{accent}")
"##
    );
    out.push_str(
        r##"#show link: it => {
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
            "education" => write_education_section(db, included, presentation, prefs, &mut out, map)?,
            "skills" => write_skills_section(db, included, presentation, prefs, &mut out, map)?,
            "experience" => {
                write_experience_section(db, included, presentation, prefs, &mut out, map)?
            }
            "projects" => write_projects_section(
                db,
                included,
                presentation,
                prefs,
                show_project_type,
                &mut out,
                map,
            )?,
            "publications" => {
                write_publications_section(db, included, presentation, prefs, &mut out, map)?
            }
            "certifications" => {
                write_certs_section(db, included, presentation, prefs, &mut out, map)?
            }
            "awards" => write_awards_section(db, included, presentation, prefs, &mut out, map)?,
            "classes" => write_classes_section(db, included, presentation, prefs, &mut out, map)?,
            _ => {}
        }
    }

    Ok(out)
}

fn emit_section_heading(
    section: &str,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) {
    let title = resolve_section_title(section, prefs);
    out.push_str(&format!(
        "#section-heading(\"{}\")\n\n",
        escape_typst_string(&title)
    ));
    push_block(
        map,
        &format!("section/{section}"),
        "section",
        section,
        &title,
    );
}

fn write_education_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    let edu: Vec<Education> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("education/"))
        .filter(|id| !is_hidden(presentation, id))
        .filter_map(|id| db.get_education(id).ok())
        .collect();
    if edu.is_empty() {
        return Ok(());
    }
    emit_section_heading("education", prefs, out, map);
    for e in &edu {
        let inst = resolve_text(presentation, &e.id, &e.institution);
        let line = format!(
            "{} — {}",
            inst,
            e.degree.clone().unwrap_or_default()
        );
        push_block(map, &e.id, "entity", "education", &line);
        write_education(out, e, inst);
    }
    Ok(())
}

fn emit_skills_row(out: &mut String, heading: &str, names: &[(String, String)]) {
    let joined = names
        .iter()
        .map(|(sid, n)| {
            format!(
                "#block-link(\"{}\", [{}])",
                escape_typst_string(sid),
                escape_typst(n)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    out.push_str(&format!(
        "#skills-row(\"{}\", [{joined}])\n",
        escape_typst_string(heading)
    ));
}

fn collect_section_ids(
    included: &Included,
    prefixes: &[&str],
    presentation: &PresentationOverrides,
) -> Vec<String> {
    let mut ids: Vec<String> = included
        .bullets
        .iter()
        .filter_map(|b| b.split(':').next().map(str::to_string))
        .chain(included.entities.iter().cloned())
        .filter(|id| prefixes.iter().any(|p| id.starts_with(p)))
        .collect();
    ids.sort();
    ids.dedup();
    ids.into_iter()
        .filter(|id| !is_hidden(presentation, id))
        .collect()
}

fn write_credential_line(
    out: &mut String,
    id: &str,
    name: &str,
    issuer: Option<&str>,
    date: Option<&str>,
) {
    let mut line = format!(
        "#block-link(\"{}\", [{}])",
        escape_typst_string(id),
        escape_typst(name)
    );
    if let Some(iss) = issuer {
        line.push_str(" — ");
        line.push_str(&escape_typst(iss));
    }
    if let Some(d) = date {
        line.push_str(&format!(" ({})", escape_typst(&format_month_year(d))));
    }
    out.push_str(&format!("#text(size: 10pt)[{line}]\\\n"));
}

fn write_skills_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    if included.skills.is_empty() {
        return Ok(());
    }
    emit_section_heading("skills", prefs, out, map);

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
            let heading = resolve_skill_heading(&s, presentation, prefs);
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
    for cat in &allowed {
        if let Some(names) = by_cat.remove(cat) {
            emit_skills_row(out, cat, &names);
        }
    }
    for (cat, names) in &by_cat {
        emit_skills_row(out, cat, names);
    }
    out.push('\n');
    Ok(())
}

fn write_experience_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    let exp_ids = collect_section_ids(included, &["experience/"], presentation);
    let mut experiences: Vec<(Experience, Vec<String>)> = exp_ids
        .into_iter()
        .filter_map(|id| {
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
    emit_section_heading("experience", prefs, out, map);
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
    prefs: &PresentationSettings,
    show_project_type: bool,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    let proj_ids = collect_section_ids(included, &["projects/", "project/"], presentation);
    let mut projects: Vec<(Project, Vec<String>)> = proj_ids
        .into_iter()
        .filter_map(|id| {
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
    emit_section_heading("projects", prefs, out, map);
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
    prefs: &PresentationSettings,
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
    emit_section_heading("certifications", prefs, out, map);
    for c in &certs {
        let name = resolve_text(presentation, &c.id, &c.name).to_string();
        push_block(map, &c.id, "entity", "certifications", &name);
        write_credential_line(out, &c.id, &name, c.issuer.as_deref(), c.date.as_deref());
    }
    out.push('\n');
    Ok(())
}

fn write_publications_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    let pub_ids = collect_section_ids(included, &["publications/", "publication/"], presentation);
    let mut pubs: Vec<(Publication, Vec<String>)> = pub_ids
        .into_iter()
        .filter_map(|id| {
            let p = db.get_publication(&id).ok()?;
            let bullets = bullets_for(included, &id, db, presentation, map, "publications");
            Some((p, bullets))
        })
        .collect();
    pubs.sort_by(|a, b| b.0.date.cmp(&a.0.date));

    if pubs.is_empty() {
        return Ok(());
    }
    emit_section_heading("publications", prefs, out, map);
    for (p, bullets) in &pubs {
        let title = resolve_text(presentation, &p.id, &p.title).to_string();
        push_block(map, &p.id, "entity", "publications", &title);
        if !bullets.is_empty() {
            let mut stack_parts = Vec::new();
            if let Some(venue) = &p.venue {
                if !venue.trim().is_empty() {
                    stack_parts.push(venue.clone());
                }
            }
            if !p.coauthors.is_empty() {
                stack_parts.push(format!("With {}", p.coauthors.join(", ")));
            }
            let stack = stack_parts.join(" · ");
            let dates = p
                .date
                .as_deref()
                .map(format_month_year)
                .unwrap_or_default();
            let links = p
                .url
                .as_deref()
                .filter(|u| !u.trim().is_empty())
                .map(|u| typst_link(u, "Paper"))
                .unwrap_or_default();
            let bullet_args = bullets
                .iter()
                .map(|t| format!("[{t}]"))
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!(
                "#project-item(\n  \"{}\",\n  \"{}\",\n  \"{}\",\n  ({bullet_args},),\n  [{}],\n  id: \"{}\",\n)\n\n",
                escape_typst_string(&title),
                escape_typst_string(&stack),
                escape_typst_string(&dates),
                links,
                escape_typst_string(&p.id),
            ));
        } else {
            let mut line = format!(
                "#block-link(\"{}\", [{}])",
                escape_typst_string(&p.id),
                escape_typst(&title)
            );
            if let Some(venue) = &p.venue {
                if !venue.trim().is_empty() {
                    line.push_str(" — ");
                    line.push_str(&escape_typst(venue));
                }
            }
            if let Some(date) = &p.date {
                line.push_str(&format!(" ({})", escape_typst(&format_month_year(date))));
            }
            if let Some(u) = p.url.as_deref().filter(|u| !u.trim().is_empty()) {
                line.push_str(" · ");
                line.push_str(&typst_link(u, "Paper"));
            }
            out.push_str(&format!("#text(size: 10pt)[{line}]\\\n"));
        }
    }
    out.push('\n');
    Ok(())
}

fn write_classes_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
) -> Result<()> {
    let mut classes: Vec<Class> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("classes/") || id.starts_with("class/"))
        .filter(|id| !is_hidden(presentation, id))
        .filter_map(|id| db.get_class(id).ok())
        .collect();
    classes.sort_by(|a, b| a.code.cmp(&b.code));
    if classes.is_empty() {
        return Ok(());
    }
    emit_section_heading("classes", prefs, out, map);
    let items: Vec<String> = classes
        .iter()
        .map(|cls| {
            let name = resolve_text(presentation, &cls.id, &cls.name).to_string();
            let label = if cls.code.trim().is_empty() {
                name.clone()
            } else {
                format!("{}: {name}", cls.code)
            };
            push_block(map, &cls.id, "entity", "classes", &name);
            format!(
                "#block-link(\"{}\", [{}])",
                escape_typst_string(&cls.id),
                escape_typst(&label)
            )
        })
        .collect();
    out.push_str(&format!("#text(size: 10pt)[{}]\n\n", items.join(", ")));
    Ok(())
}

fn write_awards_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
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
    emit_section_heading("awards", prefs, out, map);
    for a in &awards {
        let name = resolve_text(presentation, &a.id, &a.name).to_string();
        push_block(map, &a.id, "entity", "awards", &name);
        write_credential_line(out, &a.id, &name, a.issuer.as_deref(), a.date.as_deref());
    }
    Ok(())
}

fn write_education(out: &mut String, e: &Education, inst_text: &str) {
    let institution = escape_typst(inst_text);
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
    let grad = e.graduation.as_deref().map(escape_typst).unwrap_or_default();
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
        format!(
            "#block-link(\"{}\", [*{}*])",
            escape_typst_string(&e.id),
            institution
        )
    } else {
        format!(
            "#block-link(\"{}\", [*{}*]) · {}",
            escape_typst_string(&e.id),
            institution,
            loc
        )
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
        escape_typst_string(title),
        escape_typst_string(&e.organization),
        escape_typst_string(&loc),
        escape_typst_string(&dates),
        escape_typst_string(&e.id),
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
        escape_typst_string(name),
        escape_typst_string(&stack),
        escape_typst_string(&dates),
        links,
        escape_typst_string(&p.id),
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
            notes: None,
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
        let out = render_selection(&db, "selection/test", &tmp).unwrap();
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

    #[test]
    fn renders_presets_custom_titles_and_escaped_quotes() {
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::neutral_default();
        settings.render.paper_size = PaperSize::A4;
        settings.render.density = Density::Compact;
        settings.render.font_preset = FontPreset::Serif;
        settings.render.accent_color = "#1A73E8".into();
        settings
            .presentation
            .section_titles
            .insert("experience".into(), r#"Core "Field" Experience"#.into());
        db.upsert_settings(&settings).unwrap();

        db.upsert_job(Job {
            id: "job/test".into(),
            title: Some("Role".into()),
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
            full_name: "Alex Morgan".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!({"website": "https://example.com"}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/field".into(),
            title: r#"Lead "Ops" Specialist"#.into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/field:0".into(),
            entity_id: "experience/field".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Managed $100K budgets & #1 client accounts".into(),
            exclude: false,
        })
        .unwrap();
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/custom".into(),
            job_id: "job/test".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["experience".into()],
                entities: vec!["experience/field".into()],
                bullets: vec!["experience/field:0".into()],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let tmp = std::env::temp_dir().join("ablebase_render_custom_test");
        let out = render_selection(&db, "selection/custom", &tmp).unwrap();
        assert_eq!(out.page_count, 1);
        assert!(out.pdf_bytes > 500);
        assert!(out
            .document_map
            .iter()
            .any(|b| b.id == "section/experience" && b.text == r#"Core "Field" Experience"#));
    }

    #[test]
    fn renders_safe_utf8_links_escaped_comments_and_education_overrides() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_job(Job {
            id: "job/edge".into(),
            title: Some("Role".into()),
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
            full_name: "Ada // Lovelace".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!({"": "https://skip.example", "résumé": "https://example.com/cv", "🔗": "https://example.com/emoji"}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_education(Education {
            id: "education/visible".into(),
            institution: "State University".into(),
            location: None,
            degree: Some("B.S.".into()),
            minor: None,
            gpa: None,
            graduation: None,
            status: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_education(Education {
            id: "education/hidden".into(),
            institution: "Hidden College".into(),
            location: None,
            degree: None,
            minor: None,
            gpa: None,
            graduation: None,
            status: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/edge".into(),
            title: "Engineer".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/edge:0".into(),
            entity_id: "experience/edge".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Built C++ // Rust /* parser */ with `backticks` and a_b*c=d~e".into(),
            exclude: false,
        })
        .unwrap();
        let mut pres = PresentationOverrides::default();
        pres.hidden.push("education/hidden".into());
        pres.text.insert("education/visible".into(), "State U (Edited)".into());
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/edge".into(),
            job_id: "job/edge".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["education".into(), "experience".into()],
                entities: vec!["education/visible".into(), "education/hidden".into(), "experience/edge".into()],
                bullets: vec!["experience/edge:0".into()],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: pres,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let tmp = std::env::temp_dir().join("ablebase_render_edge_test");
        let out = render_selection(&db, "selection/edge", &tmp).unwrap();
        assert_eq!(out.page_count, 1);
        assert!(out.document_map.iter().any(|b| b.id == "education/visible" && b.text.starts_with("State U (Edited)")));
        assert!(!out.document_map.iter().any(|b| b.id == "education/hidden"));
    }
}
