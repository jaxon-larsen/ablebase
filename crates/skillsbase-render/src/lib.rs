//! In-process Typst PDF rendering.

use std::fs;
use std::path::{Path, PathBuf};

use skillsbase_core::error::{Error, Result};
use skillsbase_core::models::{Education, Experience, Included, Profile, Project};
use skillsbase_core::timeutil::now_iso;
use skillsbase_core::Db;
use typst_as_lib::typst_kit_options::TypstKitFontOptions;
use typst_as_lib::TypstEngine;
use typst_layout::PagedDocument;

#[derive(Debug, Clone)]
pub struct RenderOutput {
    pub render_id: String,
    pub pdf_path: PathBuf,
    pub page_count: usize,
    pub pdf_bytes: usize,
}

/// Build Typst source from library + selection, compile PDF.
pub fn render_selection(
    db: &Db,
    selection_id: &str,
    out_dir: &Path,
    template_id: &str,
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

    let source = build_typst(&db, &profile, &sel.included)?;
    let (page_count, pdf) = compile_pdf(&source)?;

    fs::create_dir_all(out_dir).map_err(|e| Error::Render(e.to_string()))?;
    let pdf_path = out_dir.join(format!("{selection_id}.pdf").replace('/', "_"));
    fs::write(&pdf_path, &pdf).map_err(|e| Error::Render(e.to_string()))?;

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
    })
}

fn compile_pdf(source: &str) -> Result<(usize, Vec<u8>)> {
    let engine = TypstEngine::builder()
        .main_file(source.to_string())
        .search_fonts_with(
            TypstKitFontOptions::default()
                .include_system_fonts(false)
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
    Ok((page_count, pdf))
}

fn escape_typst(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('#', "\\#")
        .replace('@', "\\@")
        .replace('<', "\\<")
        .replace('>', "\\>")
        .replace('$', "\\$")
}

fn build_typst(db: &Db, profile: &Profile, included: &Included) -> Result<String> {
    let mut out = String::new();
    out.push_str(
        r##"#set page(paper: "us-letter", margin: (x: 0.6in, y: 0.5in))
#set text(font: "Libertinus Serif", size: 10pt)
#set par(leading: 0.45em)

#let section(title) = {
  v(0.55em)
  text(weight: "bold", size: 10.5pt, upper(title))
  v(-0.25em)
  line(length: 100%, stroke: 0.6pt + rgb("#333"))
  v(0.25em)
}

#let job(role, org, loc, dates) = {
  text(weight: "bold", role)
  h(1fr)
  text(size: 9pt, dates)
  linebreak()
  text(style: "italic", size: 9.5pt, org + " - " + loc)
  v(0.15em)
}

#let bullet(body) = {
  pad(left: 0.9em, {
    box(width: 0.7em, [•])
    box(width: 100% - 0.7em, body)
  })
  v(0.12em)
}

"##,
    );

    let contact = [
        profile.location.clone(),
        profile.email.clone(),
        profile.phone.clone(),
    ]
    .into_iter()
    .flatten()
    .map(|s| escape_typst(&s))
    .collect::<Vec<_>>()
    .join(" · ");

    out.push_str(&format!(
        "#align(center)[\n  #text(size: 16pt, weight: \"bold\")[{}]\n  #v(0.2em)\n  #text(size: 9pt)[{}]\n]\n\n",
        escape_typst(&profile.full_name),
        contact
    ));

    // Education
    let edu_ids: Vec<_> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("education/"))
        .cloned()
        .collect();
    if !edu_ids.is_empty() {
        out.push_str("#section(\"Education\")\n");
        for id in edu_ids {
            if let Ok(e) = db.get_education(&id) {
                write_education(&mut out, &e);
            }
        }
    }

    // Experience
    let exp_ids: Vec<_> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("experience/"))
        .cloned()
        .collect();
    // Also entities implied by bullets
    let mut exp_from_bullets: Vec<String> = included
        .bullets
        .iter()
        .filter_map(|b| b.split(':').next().map(|s| s.to_string()))
        .filter(|id| id.starts_with("experience/"))
        .collect();
    exp_from_bullets.sort();
    exp_from_bullets.dedup();
    let mut all_exp = exp_ids;
    for id in exp_from_bullets {
        if !all_exp.contains(&id) {
            all_exp.push(id);
        }
    }
    if !all_exp.is_empty() {
        out.push_str("#section(\"Experience\")\n");
        for id in &all_exp {
            if let Ok(e) = db.get_experience(id) {
                write_experience(&mut out, db, &e, included);
            }
        }
    }

    // Projects
    let mut proj_ids: Vec<String> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("projects/") || id.starts_with("project/"))
        .cloned()
        .collect();
    for b in &included.bullets {
        if let Some(eid) = b.split(':').next() {
            if (eid.starts_with("projects/") || eid.starts_with("project/")) && !proj_ids.iter().any(|x| x == eid)
            {
                proj_ids.push(eid.to_string());
            }
        }
    }
    if !proj_ids.is_empty() {
        out.push_str("#section(\"Projects\")\n");
        for id in &proj_ids {
            if let Ok(p) = db.get_project(id) {
                write_project(&mut out, db, &p, included);
            }
        }
    }

    // Skills
    if !included.skills.is_empty() {
        out.push_str("#section(\"Skills\")\n");
        let names: Vec<String> = included
            .skills
            .iter()
            .filter_map(|id| db.get_skill(id).ok().map(|s| s.name))
            .map(|n| escape_typst(&n))
            .collect();
        out.push_str(&format!(
            "#text(size: 9.5pt)[{}]\n",
            names.join(" · ")
        ));
    }

    // Awards
    let award_ids: Vec<_> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("awards/") || id.starts_with("award/"))
        .cloned()
        .collect();
    if !award_ids.is_empty() {
        out.push_str("#section(\"Awards\")\n");
        for id in award_ids {
            if let Ok(a) = db.get_award(&id) {
                out.push_str(&format!(
                    "#text(size: 9.5pt)[{}{}]\n",
                    escape_typst(&a.name),
                    a.date
                        .as_ref()
                        .map(|d| format!(" ({})", escape_typst(d)))
                        .unwrap_or_default()
                ));
            }
        }
    }

    Ok(out)
}

fn write_education(out: &mut String, e: &Education) {
    let degree = e.degree.clone().unwrap_or_else(|| "Degree".into());
    let loc = e.location.clone().unwrap_or_default();
    let dates = e.graduation.clone().unwrap_or_default();
    out.push_str(&format!(
        "#job(\"{}\", \"{}\", \"{}\", \"{}\")\n",
        escape_typst(&degree),
        escape_typst(&e.institution),
        escape_typst(&loc),
        escape_typst(&dates)
    ));
    if let Some(minor) = &e.minor {
        out.push_str(&format!(
            "#text(size: 9.5pt)[Minor in {}]\n",
            escape_typst(minor)
        ));
    }
}

fn write_experience(out: &mut String, db: &Db, e: &Experience, included: &Included) {
    let loc = e.location.clone().unwrap_or_default();
    let dates = format!(
        "{} - {}",
        e.start_date.clone().unwrap_or_default(),
        e.end_date.clone().unwrap_or_default()
    );
    out.push_str(&format!(
        "#job(\"{}\", \"{}\", \"{}\", \"{}\")\n",
        escape_typst(&e.title),
        escape_typst(&e.organization),
        escape_typst(&loc),
        escape_typst(&dates)
    ));
    let mut bullets = included
        .bullets
        .iter()
        .filter(|b| b.starts_with(&format!("{}:", e.id)))
        .cloned()
        .collect::<Vec<_>>();
    bullets.sort();
    for bref in bullets {
        let pos: i64 = bref.split(':').nth(1).and_then(|p| p.parse().ok()).unwrap_or(0);
        if let Ok(list) = db.list_bullets(Some(&e.id)) {
            if let Some(b) = list.into_iter().find(|b| b.position == pos) {
                out.push_str(&format!("#bullet[{}]\n", escape_typst(&b.text)));
            }
        }
    }
}

fn write_project(out: &mut String, db: &Db, p: &Project, included: &Included) {
    let org = p.project_type.clone().unwrap_or_else(|| "Project".into());
    let loc = p.github.clone().or(p.url.clone()).unwrap_or_default();
    let dates = p.date.clone().unwrap_or_default();
    out.push_str(&format!(
        "#job(\"{}\", \"{}\", \"{}\", \"{}\")\n",
        escape_typst(&p.name),
        escape_typst(&org),
        escape_typst(&loc),
        escape_typst(&dates)
    ));
    let mut bullets = included
        .bullets
        .iter()
        .filter(|b| b.starts_with(&format!("{}:", p.id)))
        .cloned()
        .collect::<Vec<_>>();
    bullets.sort();
    for bref in bullets {
        let pos: i64 = bref.split(':').nth(1).and_then(|p| p.parse().ok()).unwrap_or(0);
        if let Ok(list) = db.list_bullets(Some(&p.id)) {
            if let Some(b) = list.into_iter().find(|b| b.position == pos) {
                out.push_str(&format!("#bullet[{}]\n", escape_typst(&b.text)));
            }
        }
    }
}
