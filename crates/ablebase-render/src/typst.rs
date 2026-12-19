//! Typst emission and in-process compilation.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use ablebase_core::error::{Error, Result};
use ablebase_core::models::DocumentBlock;
use typst_as_lib::conversions::IntoFileId;
use typst_as_lib::file_resolver::FileResolver;
use typst_as_lib::typst_kit_options::TypstKitFontOptions;
use typst_as_lib::TypstEngine;
use typst_layout::PagedDocument;
use typst_library::diag::{FileError, FileResult};
use typst_library::foundations::Bytes;
use typst_library::layout::{Frame, FrameItem};
use typst_library::model::{Destination, Document};
use typst_syntax::{FileId, Source};

use crate::document::{
    CredentialEntry, EducationEntry, ExperienceEntry, ProjectEntry, PublicationEntry,
    ResumeDocument, ResumeSection, SkillRow,
};

pub(crate) struct CompiledDoc {
    pub page_count: usize,
    pub fill_ratio: Option<f32>,
    pub pdf: Vec<u8>,
    pub svg: Option<String>,
}

struct DynamicMainResolver {
    main_id: FileId,
    slot: Arc<RwLock<Source>>,
}

impl FileResolver for DynamicMainResolver {
    fn resolve_binary(&self, id: FileId) -> FileResult<Cow<'_, Bytes>> {
        Err(FileError::NotFound(PathBuf::from(
            id.vpath().get_without_slash(),
        )))
    }

    fn resolve_source(&self, id: FileId) -> FileResult<Cow<'_, Source>> {
        if id == self.main_id {
            let guard = self
                .slot
                .read()
                .map_err(|_| FileError::Other(Some("source lock poisoned".into())))?;
            return Ok(Cow::Owned(guard.clone()));
        }
        Err(FileError::NotFound(PathBuf::from(
            id.vpath().get_without_slash(),
        )))
    }
}

static BUNDLED_SANS_FONTS: [&[u8]; 4] = [
    include_bytes!("../fonts/LiberationSans-Regular.ttf"),
    include_bytes!("../fonts/LiberationSans-Bold.ttf"),
    include_bytes!("../fonts/LiberationSans-Italic.ttf"),
    include_bytes!("../fonts/LiberationSans-BoldItalic.ttf"),
];

struct CachedTypst {
    lock: Mutex<()>,
    main_id: FileId,
    slot: Arc<RwLock<Source>>,
    engine: TypstEngine,
}

fn build_typst_engine(
    main_id: FileId,
    slot: Arc<RwLock<Source>>,
    include_system_fonts: bool,
) -> TypstEngine {
    TypstEngine::builder()
        .add_file_resolver(DynamicMainResolver { main_id, slot })
        .fonts(BUNDLED_SANS_FONTS)
        .search_fonts_with(
            TypstKitFontOptions::default()
                .include_system_fonts(include_system_fonts)
                .include_embedded_fonts(true),
        )
        .build()
}

fn cached_typst() -> &'static CachedTypst {
    static ENGINE: OnceLock<CachedTypst> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let main_id = "main.typ".into_file_id();
        let slot = Arc::new(RwLock::new(Source::new(main_id, String::new())));
        let engine = build_typst_engine(main_id, Arc::clone(&slot), true);
        CachedTypst {
            lock: Mutex::new(()),
            main_id,
            slot,
            engine,
        }
    })
}

fn frame_max_y(frame: &Frame, offset_y: f64) -> f64 {
    let mut max_y = offset_y;
    for (pos, item) in frame.items() {
        let y = offset_y + pos.y.to_pt();
        match item {
            FrameItem::Group(group) => {
                let child_y = frame_max_y(&group.frame, y);
                if child_y > max_y {
                    max_y = child_y;
                }
            }
            FrameItem::Text(text) => {
                let bottom = y + (text.size.to_pt() * 0.25);
                if bottom > max_y {
                    max_y = bottom;
                }
            }
            FrameItem::Shape(shape, _) => {
                let bottom = y + shape.geometry.bbox(shape.stroke.as_ref()).max.y.to_pt();
                if bottom > max_y {
                    max_y = bottom;
                }
            }
            FrameItem::Image(_, size, _) => {
                let bottom = y + size.y.to_pt();
                if bottom > max_y {
                    max_y = bottom;
                }
            }
            FrameItem::Link(_, _) | FrameItem::Tag(_) => {}
        }
    }
    max_y
}

fn compute_fill_ratio(doc: &PagedDocument, target_pages: usize, margin_y_pt: f64) -> Option<f32> {
    let last = doc.pages().last()?;
    let page_h = last.frame.height().to_pt();
    let usable = (page_h - 2.0 * margin_y_pt).max(1.0);
    let max_y = frame_max_y(&last.frame, 0.0);
    let last_ratio = ((max_y - margin_y_pt) / usable).clamp(0.0, 1.0);
    let pages = doc.pages().len().max(1);
    let total = (((pages - 1) as f64) + last_ratio) / (target_pages.max(1) as f64);
    Some(((total * 1000.0).round() / 1000.0) as f32)
}

// Keep preview click targets out of the submitted PDF while preserving external
// links and the exact page layout used by the SVG and fitting calculations.
fn remove_edit_links(frame: &mut Frame) {
    frame.retain(|item| match item {
        FrameItem::Link(Destination::Url(url), _) => !url.starts_with("block:"),
        FrameItem::Group(group) => {
            remove_edit_links(&mut group.frame);
            true
        }
        _ => true,
    });
}

pub(crate) fn compile_doc(
    source: &str,
    target_pages: usize,
    margin_y_pt: f64,
    emit_outputs: bool,
) -> Result<CompiledDoc> {
    let cached = cached_typst();
    let _guard = cached
        .lock
        .lock()
        .map_err(|_| Error::Render("typst engine lock poisoned".into()))?;
    {
        let mut slot = cached
            .slot
            .write()
            .map_err(|_| Error::Render("typst source lock poisoned".into()))?;
        *slot = Source::new(cached.main_id, source.to_string());
    }

    let warned = cached.engine.compile::<_, PagedDocument>(cached.main_id);
    for w in &warned.warnings {
        eprintln!("typst warning: {}", w.message);
    }
    let doc: PagedDocument = warned
        .output
        .map_err(|errs| Error::Render(format!("typst compile failed: {errs:?}")))?;
    let page_count = doc.pages().len();
    let fill_ratio = compute_fill_ratio(&doc, target_pages, margin_y_pt);
    let (pdf, svg) = if emit_outputs {
        let pages = doc
            .pages()
            .iter()
            .cloned()
            .map(|mut page| {
                remove_edit_links(&mut page.frame);
                page
            })
            .collect();
        let printable = PagedDocument::new(pages, doc.info().clone());
        let pdf = typst_pdf::pdf(&printable, &Default::default())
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
        (pdf, svg)
    } else {
        (Vec::new(), None)
    };
    Ok(CompiledDoc {
        page_count,
        fill_ratio,
        pdf,
        svg,
    })
}

pub(crate) fn escape_typst(s: &str) -> String {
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

pub(crate) fn escape_typst_string(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn typst_link(url: &str, label: &str) -> String {
    format!(
        "#link(\"{}\")[{}]",
        escape_typst_string(url),
        escape_typst(label)
    )
}

fn contact_line(header: &crate::document::DocumentHeader) -> String {
    let parts: Vec<String> = [&header.email, &header.phone, &header.location]
        .into_iter()
        .filter_map(|v| v.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(escape_typst)
        .collect();
    parts.join(" $dot$ ")
}

fn block_text(text: &str) -> String {
    escape_typst(text)
        .replace("\r\n", "\n")
        .replace(['\r', '\n'], "#linebreak()")
}

fn typst_bullets(bullets: &[DocumentBlock]) -> String {
    bullets
        .iter()
        .map(|block| {
            format!(
                "[#block-link(\"{}\", [{}])]",
                escape_typst_string(&block.id),
                block_text(&block.text)
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn emit_section_heading(out: &mut String, title: &str) {
    out.push_str(&format!(
        "#section-heading(\"{}\")\n\n",
        escape_typst_string(title)
    ));
}

fn emit_skills_row(out: &mut String, row: &SkillRow) {
    let joined = row
        .skills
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
        escape_typst_string(&row.heading)
    ));
}

fn emit_credential_line(out: &mut String, entry: &CredentialEntry) {
    let issuer_suffix = entry
        .issuer
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| format!(" — {v}"));
    let date_suffix = entry
        .date
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| format!(" ({})", crate::document::format_month_year(v)));

    let mut line = format!(
        "#block-link(\"{}\", [{}])",
        escape_typst_string(&entry.id),
        escape_typst(&entry.name)
    );
    if let Some(iss) = &issuer_suffix {
        line.push_str(&escape_typst(iss));
    }
    if let Some(d) = &date_suffix {
        line.push_str(&escape_typst(d));
    }
    if !entry.bullets.is_empty() {
        out.push_str(&format!(
            "#text(size: 10pt)[{line}]\n#block(above: 3pt, below: 4pt)[#list({},)]\n\n",
            typst_bullets(&entry.bullets)
        ));
    } else {
        out.push_str(&format!("#text(size: 10pt)[{line}]\\\n"));
    }
}

fn emit_education(out: &mut String, e: &EducationEntry, show_gpa: bool) {
    let institution = escape_typst(&e.institution);
    let loc = e.location.as_deref().map(escape_typst).unwrap_or_default();
    // Never invent a degree: omit the line when the library has none.
    let degree = e.degree.as_deref().map(str::trim).filter(|d| !d.is_empty());
    let minor = e.minor.as_deref().map(str::trim).filter(|m| !m.is_empty());
    let mut degree_line = degree.map(escape_typst).unwrap_or_default();
    if let Some(minor) = minor {
        if !degree_line.is_empty() {
            degree_line.push_str(", ");
        }
        degree_line.push_str("Minor in ");
        degree_line.push_str(&escape_typst(minor));
    }
    let grad_raw =
        crate::document::format_education_graduation(e.graduation.as_deref(), e.status.as_deref());
    let grad = escape_typst(&grad_raw);
    let gpa = if show_gpa {
        let formatted = crate::document::format_education_gpa(e.gpa.as_deref());
        if formatted.is_empty() {
            String::new()
        } else {
            format!("*GPA: {}*", escape_typst(&formatted))
        }
    } else {
        String::new()
    };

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

    let left = if degree_line.is_empty() {
        left_org
    } else {
        format!("{left_org} \\\n    #emph[{degree_line}]")
    };
    out.push_str(&format!(
        "#block(breakable: false)[\n#grid(\n  columns: (1fr, auto),\n  align: (left, right),\n  [ {left} ],\n  [ {right} ]\n)\n]\n\n"
    ));
}

fn emit_experience(out: &mut String, e: &ExperienceEntry) {
    let bullet_args = typst_bullets(&e.bullets);
    out.push_str(&format!(
        "#role-item(\n  \"{}\",\n  \"{}\",\n  \"{}\",\n  \"{}\",\n  ({bullet_args},),\n  id: \"{}\",\n)\n\n",
        escape_typst_string(&e.title),
        escape_typst_string(&e.organization),
        escape_typst_string(&e.location),
        escape_typst_string(&e.dates),
        escape_typst_string(&e.id),
    ));
}

fn emit_project(out: &mut String, p: &ProjectEntry) {
    let links = p
        .links
        .iter()
        .map(|(label, url)| typst_link(url, label))
        .collect::<Vec<_>>()
        .join(" · ");
    let bullet_args = typst_bullets(&p.bullets);
    out.push_str(&format!(
        "#project-item(\n  \"{}\",\n  \"{}\",\n  \"{}\",\n  ({bullet_args},),\n  [{}],\n  id: \"{}\",\n)\n\n",
        escape_typst_string(&p.name),
        escape_typst_string(&p.stack),
        escape_typst_string(&p.dates),
        links,
        escape_typst_string(&p.id),
    ));
}

fn emit_publication(out: &mut String, p: &PublicationEntry) {
    if !p.bullets.is_empty() {
        let stack = crate::document::join_parts(&[p.venue.as_deref(), p.authors.as_deref()]);
        let links = p
            .url
            .as_deref()
            .map(|u| typst_link(u, "Paper"))
            .unwrap_or_default();
        let bullet_args = typst_bullets(&p.bullets);
        out.push_str(&format!(
            "#project-item(\n  \"{}\",\n  \"{}\",\n  \"{}\",\n  ({bullet_args},),\n  [{}],\n  id: \"{}\",\n)\n\n",
            escape_typst_string(&p.title),
            escape_typst_string(&stack),
            escape_typst_string(p.dates.as_deref().unwrap_or("")),
            links,
            escape_typst_string(&p.id),
        ));
    } else {
        let mut line = format!(
            "#block-link(\"{}\", [{}])",
            escape_typst_string(&p.id),
            escape_typst(&p.title)
        );
        if let Some(v) = &p.venue {
            line.push_str(" — ");
            line.push_str(&escape_typst(v));
        }
        if let Some(d) = &p.dates {
            line.push_str(&format!(" ({})", escape_typst(d)));
        }
        if let Some(u) = &p.url {
            line.push_str(" · ");
            line.push_str(&typst_link(u, "Paper"));
        }
        out.push_str(&format!("#text(size: 10pt)[{line}]\\\n"));
    }
}

/// Emit Typst source from a format-neutral resume document.
pub fn emit_typst(doc: &ResumeDocument) -> String {
    let layout = &doc.layout;
    let mut out = format!(
        r##"// Default resume layout
#let body-size = {body_size}
#let name-size = {name_size}

#set page(paper: "{paper}", margin: (x: {margin_x}, top: {margin_y}, bottom: {margin_y}))
#set text(font: {font_stack}, size: body-size, fill: rgb("#111111"), lang: "en")
#set par(leading: 0.42em, spacing: 0.48em, justify: false)
#set list(indent: 0.9em, body-indent: 0.45em, tight: false, spacing: 0.72em)

#let link-blue = rgb("{accent}")
"##,
        body_size = layout.body_size,
        name_size = layout.name_size,
        paper = layout.paper,
        margin_x = layout.margin_x,
        margin_y = layout.margin_y,
        font_stack = layout.font_stack,
        accent = doc
            .style
            .as_ref()
            .map_or(layout.accent.as_str(), |s| s.color.as_str()),
    );
    out.push_str(
        r##"#show link: it => {
  if type(it.dest) == str and it.dest.starts-with("block:") {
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
        [*#if id != "" { block-link(id, name) } else { name }*#if links != [] [ · #links ]], [#dates])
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

    if let Some(s) = &doc.style {
        use std::fmt::Write;
        let font = if s.serif {
            "Libertinus Serif"
        } else {
            "Liberation Sans"
        };
        let _ = writeln!(
            out,
            r#"#set page(margin: {}pt)
#set text(font: "{font}", size: {}pt)
#set par(leading: {}pt, spacing: {}pt)
#set list(marker: [{}], indent: {}pt)
#let accent = rgb("{}")"#,
            s.margin, s.size, s.leading, s.leading, s.marker, s.indent, s.color
        );
        let align = if s.centered { "center" } else { "left" };
        let name = escape_typst(&doc.header.display_name);
        let links = doc
            .header
            .links
            .iter()
            .map(|(label, url)| typst_link(url, label))
            .collect::<Vec<_>>()
            .join(" · ");
        let contact = contact_line(&doc.header);
        let _ = writeln!(
            out,
            r#"#align({align})[#text(size: {}pt,weight: "bold")[#block-link("profile", [{name}])]
#v(4pt, weak: false)
{contact} {links}]"#,
            s.name_size
        );
        for b in &doc.document_map {
            let t = block_text(&b.text);
            let id = escape_typst_string(&b.id);
            let target = format!(r#"#block-link("{id}", [{t}])"#);
            let line = match b.kind.as_str() {
                "header" => continue,
                "section" => format!(
                    r#"#v({}pt,weak: true) #block(width: 100%,sticky: true,above: 0pt,below: 4pt)[#text(fill: accent,weight: "bold",size: {}pt)[{target}]{}]"#,
                    s.gap,
                    s.size + 1.,
                    if s.rule {
                        "#v(2pt) #line(length: 100%,stroke: 0.5pt + accent)"
                    } else {
                        ""
                    }
                ),
                "entity" => {
                    let (label, date) = b.text.rsplit_once('\t').unwrap_or((&b.text, ""));
                    let (name, details) = label.split_once(" · ").unwrap_or((label, ""));
                    let name = escape_typst(name);
                    let detail = if details.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", escape_typst(details))
                    };
                    let title = format!(r#"#block-link("{id}", [#strong[{name}]{detail}])"#);
                    let row = if date.is_empty() {
                        title
                    } else {
                        let date = escape_typst(date);
                        format!(
                            r#"#grid(columns: (1fr,auto),column-gutter: 9pt,[{title}],[#text(fill: accent)[#block-link("{id}", [{date}])]])"#
                        )
                    };
                    format!("#block(width: 100%,above: 6pt,below: 3pt)[{row}]")
                }
                "bullet" => format!("#list([{target}])"),
                "link" => typst_link(&b.text, &b.text),
                "detail" if b.id.matches('/').count() == 1 => format!("#emph[{target}]"),
                "detail" => format!("#emph[{t}]"),
                _ if b.id.starts_with("group/") => t,
                _ => target,
            };
            let _ = writeln!(out, "{line}\n");
        }
        return out;
    }
    let name = escape_typst(&doc.header.display_name.to_uppercase());
    let contact = contact_line(&doc.header);
    let links = doc
        .header
        .links
        .iter()
        .map(|(label, url)| typst_link(url, label))
        .collect::<Vec<_>>()
        .join(" $dot$ ");
    out.push_str(&format!(
        "#resume-header([{name}], [{contact}], [{links}])\n\n"
    ));

    for section in &doc.sections {
        match section {
            ResumeSection::Education { title, entries } => {
                emit_section_heading(&mut out, title);
                for e in entries {
                    emit_education(&mut out, e, doc.layout.show_gpa);
                }
            }
            ResumeSection::Skills { title, rows } => {
                emit_section_heading(&mut out, title);
                for row in rows {
                    emit_skills_row(&mut out, row);
                }
                out.push('\n');
            }
            ResumeSection::Experience { title, entries } => {
                emit_section_heading(&mut out, title);
                for e in entries {
                    emit_experience(&mut out, e);
                }
            }
            ResumeSection::Projects { title, entries } => {
                emit_section_heading(&mut out, title);
                for p in entries {
                    emit_project(&mut out, p);
                }
            }
            ResumeSection::Publications { title, entries } => {
                emit_section_heading(&mut out, title);
                for p in entries {
                    emit_publication(&mut out, p);
                }
                out.push('\n');
            }
            ResumeSection::Certifications { title, entries } => {
                emit_section_heading(&mut out, title);
                for c in entries {
                    emit_credential_line(&mut out, c);
                }
                out.push('\n');
            }
            ResumeSection::Classes { title, entries } => {
                emit_section_heading(&mut out, title);
                let items: Vec<_> = entries
                    .iter()
                    .map(|cls| {
                        let prefix = if cls.code.trim().is_empty() {
                            String::new()
                        } else {
                            format!("{}: ", cls.code)
                        };
                        format!(
                            "#block-link(\"{}\", [{}])",
                            escape_typst_string(&cls.id),
                            escape_typst(&format!("{}{}", prefix, cls.name))
                        )
                    })
                    .collect();
                out.push_str(&format!("#text(size: 10pt)[{}]\n\n", items.join(", ")));
            }
            ResumeSection::Awards { title, entries } => {
                emit_section_heading(&mut out, title);
                for a in entries {
                    emit_credential_line(&mut out, a);
                }
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_bullets_preserve_line_breaks_and_escape_markup() {
        let bullet = DocumentBlock {
            id: "experience/demo:0".into(),
            kind: "bullet".into(),
            section: "experience".into(),
            text: "First\r\nSecond\n#literal".into(),
            group: None,
        };
        assert!(typst_bullets(&[bullet]).contains(r"First#linebreak()Second#linebreak()\#literal"));
    }

    #[test]
    fn printable_frames_keep_external_links_only() {
        use typst_library::layout::{Point, Size};
        use typst_library::model::Url;

        let mut frame = Frame::soft(Size::zero());
        for url in ["block:experience/demo:0", "https://example.com"] {
            frame.push(
                Point::zero(),
                FrameItem::Link(Destination::Url(Url::new(url).unwrap()), Size::zero()),
            );
        }
        remove_edit_links(&mut frame);
        assert_eq!(frame.items().count(), 1);
        assert!(
            matches!(frame.items().next(), Some((_, FrameItem::Link(Destination::Url(url), _))) if url.starts_with("https:"))
        );
    }

    #[test]
    fn sans_and_serif_compile_with_zero_warnings_without_system_fonts() {
        let main_id = "main.typ".into_file_id();
        let slot = Arc::new(RwLock::new(Source::new(main_id, String::new())));
        let engine = build_typst_engine(main_id, Arc::clone(&slot), false);

        for font_stack in [r#""Liberation Sans""#, r#""Libertinus Serif""#] {
            let src = format!(
                "#set text(font: {font_stack}, size: 10pt)\n*Heading* _Subheading_ Regular text.\n"
            );
            *slot.write().unwrap() = Source::new(main_id, src);
            let warned = engine.compile::<_, PagedDocument>(main_id);
            assert!(
                warned.warnings.is_empty(),
                "expected no Typst warnings for {font_stack}, got: {:?}",
                warned.warnings
            );
            let doc = warned.output.expect("compile without system fonts");
            assert_eq!(doc.pages().len(), 1);
        }
    }
}
