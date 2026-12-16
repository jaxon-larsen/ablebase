use std::fmt::Write as _;
use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;

use ablebase_core::models::DocumentBlock;
use ablebase_core::{Density, Error, FontPreset, PaperSize, RenderSettings, Result};
use serde::Serialize;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

use crate::document::{
    join_parts, CredentialEntry, EducationEntry, ExperienceEntry, ProjectEntry, PublicationEntry,
    ResumeDocument, ResumeSection, SkillRow,
};

const WORD_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const OFFICE_RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParagraphKind {
    Title,
    Contact,
    Heading,
    Entry,
    Detail,
    Bullet,
    Body,
}

impl ParagraphKind {
    fn style(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Contact => "Contact",
            Self::Heading => "Heading1",
            Self::Entry => "ResumeEntry",
            Self::Detail => "ResumeDetail",
            Self::Bullet | Self::Body => "Normal",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TextRun {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
}

impl TextRun {
    pub(crate) fn new(text: &str, block_id: Option<&str>) -> Self {
        Self {
            text: text.into(),
            block_id: block_id.map(str::to_owned),
            href: None,
        }
    }

    pub(crate) fn link(label: &str, url: &str) -> Self {
        let url = url.trim();
        let href = url.split_once(':').and_then(|(scheme, _)| {
            matches!(
                scheme.to_ascii_lowercase().as_str(),
                "http" | "https" | "mailto"
            )
            .then(|| url.to_owned())
        });
        Self {
            text: label.into(),
            block_id: None,
            href,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Paragraph {
    pub kind: ParagraphKind,
    pub runs: Vec<TextRun>,
}

#[derive(Debug, Serialize)]
pub struct DocxPreview {
    pub style: Option<ablebase_core::builder::Style>,
    pub paragraphs: Vec<Paragraph>,
    pub document_map: Vec<DocumentBlock>,
    pub page_target: f32,
    pub density: Density,
    pub font_preset: FontPreset,
    pub accent_color: String,
}

fn push_text(paragraphs: &mut Vec<Paragraph>, kind: ParagraphKind, text: &str, id: Option<&str>) {
    if !text.trim().is_empty() {
        paragraphs.push(Paragraph {
            kind,
            runs: vec![TextRun::new(text, id)],
        });
    }
}

fn push_line(paragraphs: &mut Vec<Paragraph>, kind: ParagraphKind, runs: Vec<TextRun>) {
    if !runs.is_empty() {
        paragraphs.push(Paragraph { kind, runs });
    }
}

fn separated_runs(runs: impl IntoIterator<Item = TextRun>, separator: &str) -> Vec<TextRun> {
    let mut separated = Vec::new();
    for run in runs {
        if !separated.is_empty() {
            separated.push(TextRun::new(separator, None));
        }
        separated.push(run);
    }
    separated
}

fn word_bullets(paragraphs: &mut Vec<Paragraph>, bullets: &[DocumentBlock]) {
    for block in bullets {
        push_text(
            paragraphs,
            ParagraphKind::Bullet,
            &block.text,
            Some(&block.id),
        );
    }
}

fn emit_skills_row(paragraphs: &mut Vec<Paragraph>, row: &SkillRow) {
    let mut runs = vec![TextRun::new(&format!("{}: ", row.heading), None)];
    runs.extend(separated_runs(
        row.skills
            .iter()
            .map(|(id, name)| TextRun::new(name, Some(id))),
        ", ",
    ));
    push_line(paragraphs, ParagraphKind::Body, runs);
}

fn emit_credential_line(paragraphs: &mut Vec<Paragraph>, entry: &CredentialEntry) {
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
    let mut runs = vec![TextRun::new(&entry.name, Some(&entry.id))];
    if let Some(iss) = issuer_suffix {
        runs.push(TextRun::new(&iss, None));
    }
    if let Some(d) = date_suffix {
        runs.push(TextRun::new(&d, None));
    }
    push_line(paragraphs, ParagraphKind::Body, runs);
    word_bullets(paragraphs, &entry.bullets);
}

fn emit_education(paragraphs: &mut Vec<Paragraph>, e: &EducationEntry, show_gpa: bool) {
    let grad_raw =
        crate::document::format_education_graduation(e.graduation.as_deref(), e.status.as_deref());
    let grad = (!grad_raw.is_empty()).then_some(grad_raw);
    let dates = join_parts(&[e.location.as_deref(), grad.as_deref()]);
    let mut title = vec![TextRun::new(&e.institution, Some(&e.id))];
    if !dates.is_empty() {
        title.push(TextRun::new(&format!(" · {dates}"), None));
    }
    let degree = e.degree.as_deref().filter(|value| !value.trim().is_empty());
    let minor = e.minor.as_ref().map(|minor| format!("Minor in {minor}"));
    let gpa_raw = show_gpa
        .then(|| crate::document::format_education_gpa(e.gpa.as_deref()))
        .filter(|g| !g.is_empty())
        .map(|g| format!("GPA: {g}"));
    let details = join_parts(&[degree, minor.as_deref(), gpa_raw.as_deref()]);
    push_line(
        paragraphs,
        if details.is_empty() {
            ParagraphKind::Body
        } else {
            ParagraphKind::Entry
        },
        title,
    );
    push_text(paragraphs, ParagraphKind::Detail, &details, None);
}

fn emit_experience(paragraphs: &mut Vec<Paragraph>, e: &ExperienceEntry) {
    push_text(paragraphs, ParagraphKind::Entry, &e.title, Some(&e.id));
    push_text(
        paragraphs,
        ParagraphKind::Detail,
        &join_parts(&[
            Some(e.organization.as_str()),
            Some(e.location.as_str()),
            Some(e.dates.as_str()),
        ]),
        None,
    );
    word_bullets(paragraphs, &e.bullets);
}

fn emit_project(paragraphs: &mut Vec<Paragraph>, p: &ProjectEntry) {
    let mut title_runs = vec![TextRun::new(&p.name, Some(&p.id))];
    for (label, url) in &p.links {
        title_runs.push(TextRun::new(" · ", None));
        title_runs.push(TextRun::link(label, url));
    }
    push_line(paragraphs, ParagraphKind::Entry, title_runs);
    let metadata = join_parts(&[Some(p.stack.as_str()), Some(p.dates.as_str())]);
    push_text(paragraphs, ParagraphKind::Detail, &metadata, None);
    word_bullets(paragraphs, &p.bullets);
}

fn emit_publication(paragraphs: &mut Vec<Paragraph>, p: &PublicationEntry) {
    let details = join_parts(&[p.venue.as_deref(), p.dates.as_deref(), p.authors.as_deref()]);
    let mut runs = vec![TextRun::new(&p.title, Some(&p.id))];
    if !details.is_empty() {
        runs.push(TextRun::new(&format!(" · {details}"), None));
    }
    if let Some(u) = &p.url {
        runs.push(TextRun::new(" · ", None));
        runs.push(TextRun::link("Paper", u));
    }
    push_line(
        paragraphs,
        if p.bullets.is_empty() {
            ParagraphKind::Body
        } else {
            ParagraphKind::Entry
        },
        runs,
    );
    word_bullets(paragraphs, &p.bullets);
}

/// Emit Word paragraphs from a format-neutral resume document.
pub fn emit_docx(doc: &ResumeDocument) -> Vec<Paragraph> {
    let mut paragraphs = Vec::new();
    push_text(
        &mut paragraphs,
        ParagraphKind::Title,
        &doc.header.display_name,
        Some("profile"),
    );
    push_text(
        &mut paragraphs,
        ParagraphKind::Contact,
        &join_parts(&[
            doc.header.email.as_deref(),
            doc.header.phone.as_deref(),
            doc.header.location.as_deref(),
        ]),
        None,
    );
    push_line(
        &mut paragraphs,
        ParagraphKind::Contact,
        separated_runs(
            doc.header
                .links
                .iter()
                .map(|(label, url)| TextRun::link(label, url)),
            " · ",
        ),
    );

    if doc.style.is_some() {
        for b in &doc.document_map {
            let kind = match b.kind.as_str() {
                "header" => continue,
                "section" => ParagraphKind::Heading,
                "entity" => ParagraphKind::Entry,
                "bullet" => ParagraphKind::Bullet,
                "detail" => ParagraphKind::Detail,
                "link" => {
                    push_line(
                        &mut paragraphs,
                        ParagraphKind::Body,
                        vec![TextRun::link(&b.text, &b.text)],
                    );
                    continue;
                }
                _ => ParagraphKind::Body,
            };
            push_text(&mut paragraphs, kind, &b.text, Some(&b.id));
        }
        return paragraphs;
    }
    for section in &doc.sections {
        match section {
            ResumeSection::Education { title, entries } => {
                let id = "section/education";
                push_text(&mut paragraphs, ParagraphKind::Heading, title, Some(id));
                for e in entries {
                    emit_education(&mut paragraphs, e, doc.layout.show_gpa);
                }
            }
            ResumeSection::Skills { title, rows } => {
                let id = "section/skills";
                push_text(&mut paragraphs, ParagraphKind::Heading, title, Some(id));
                for row in rows {
                    emit_skills_row(&mut paragraphs, row);
                }
            }
            ResumeSection::Experience { title, entries } => {
                let id = "section/experience";
                push_text(&mut paragraphs, ParagraphKind::Heading, title, Some(id));
                for e in entries {
                    emit_experience(&mut paragraphs, e);
                }
            }
            ResumeSection::Projects { title, entries } => {
                let id = "section/projects";
                push_text(&mut paragraphs, ParagraphKind::Heading, title, Some(id));
                for p in entries {
                    emit_project(&mut paragraphs, p);
                }
            }
            ResumeSection::Publications { title, entries } => {
                let id = "section/publications";
                push_text(&mut paragraphs, ParagraphKind::Heading, title, Some(id));
                for p in entries {
                    emit_publication(&mut paragraphs, p);
                }
            }
            ResumeSection::Certifications { title, entries } => {
                let id = "section/certifications";
                push_text(&mut paragraphs, ParagraphKind::Heading, title, Some(id));
                for c in entries {
                    emit_credential_line(&mut paragraphs, c);
                }
            }
            ResumeSection::Classes { title, entries } => {
                let id = "section/classes";
                push_text(&mut paragraphs, ParagraphKind::Heading, title, Some(id));
                let mut word_runs = Vec::new();
                for cls in entries {
                    let prefix = if cls.code.trim().is_empty() {
                        String::new()
                    } else {
                        format!("{}: ", cls.code)
                    };
                    if !word_runs.is_empty() {
                        word_runs.push(TextRun::new(", ", None));
                    }
                    if !prefix.is_empty() {
                        word_runs.push(TextRun::new(&prefix, None));
                    }
                    word_runs.push(TextRun::new(&cls.name, Some(&cls.id)));
                }
                push_line(&mut paragraphs, ParagraphKind::Body, word_runs);
            }
            ResumeSection::Awards { title, entries } => {
                let id = "section/awards";
                push_text(&mut paragraphs, ParagraphKind::Heading, title, Some(id));
                for a in entries {
                    emit_credential_line(&mut paragraphs, a);
                }
            }
        }
    }
    paragraphs
}

pub(crate) fn write_docx(
    path: &Path,
    paragraphs: &[Paragraph],
    settings: &RenderSettings,
    design: Option<&ablebase_core::builder::Style>,
) -> Result<usize> {
    let (document, relationships) = document_xml(paragraphs, settings, design);
    let styles = styles_xml(settings, design);
    let types = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>
</Types>"#;
    let root_relationships = format!(
        r#"<Relationships xmlns="{PACKAGE_RELS}"><Relationship Id="rId1" Type="{OFFICE_RELS}/officeDocument" Target="word/document.xml"/></Relationships>"#
    );
    let numbering = format!(
        r#"<w:numbering xmlns:w="{WORD_NS}">
  <w:abstractNum w:abstractNumId="0">
    <w:multiLevelType w:val="singleLevel"/>
    <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/>
      <w:lvlJc w:val="left"/><w:pPr><w:tabs><w:tab w:val="num" w:pos="300"/></w:tabs><w:ind w:left="300" w:hanging="180"/></w:pPr>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
</w:numbering>"#
    );
    let numbering = if let Some(s) = design {
        numbering
            .replace("•", &s.marker)
            .replace("300", &((s.indent + 5.) * 20.).round().to_string())
    } else {
        numbering
    };
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, part) in [
        ("[Content_Types].xml", types),
        ("_rels/.rels", &root_relationships),
        ("word/document.xml", &document),
        ("word/_rels/document.xml.rels", &relationships),
        ("word/styles.xml", &styles),
        ("word/numbering.xml", &numbering),
    ] {
        zip.start_file(name, options).map_err(docx_error)?;
        zip.write_all(b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n")
            .map_err(docx_error)?;
        zip.write_all(part.as_bytes()).map_err(docx_error)?;
    }
    let bytes = zip.finish().map_err(docx_error)?.into_inner();
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(docx_error)?;
    }
    fs::write(path, &bytes).map_err(docx_error)?;
    Ok(bytes.len())
}

fn docx_error(error: impl std::fmt::Display) -> Error {
    Error::Render(format!("DOCX export failed: {error}"))
}

fn document_xml(
    paragraphs: &[Paragraph],
    settings: &RenderSettings,
    design: Option<&ablebase_core::builder::Style>,
) -> (String, String) {
    let mut document =
        format!(r#"<w:document xmlns:w="{WORD_NS}" xmlns:r="{OFFICE_RELS}"><w:body>"#);
    let mut relationships = format!(
        r#"<Relationships xmlns="{PACKAGE_RELS}">
  <Relationship Id="rId1" Type="{OFFICE_RELS}/styles" Target="styles.xml"/>
  <Relationship Id="rId2" Type="{OFFICE_RELS}/numbering" Target="numbering.xml"/>"#
    );
    let mut next_id = 3;
    for paragraph in paragraphs {
        let style = paragraph.kind.style();
        let _ = write!(document, r#"<w:p><w:pPr><w:pStyle w:val="{style}"/>"#);
        if matches!(paragraph.kind, ParagraphKind::Bullet) {
            document.push_str(r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>"#);
        }
        if let Some(s) = design {
            if matches!(paragraph.kind, ParagraphKind::Entry) {
                let width = match settings.paper_size {
                    PaperSize::UsLetter => 12240,
                    PaperSize::A4 => 11906,
                };
                let stop = width - (s.margin * 40.).round() as i32;
                let _ = write!(
                    document,
                    r#"<w:tabs><w:tab w:val="right" w:pos="{stop}"/></w:tabs>"#
                );
            }
            if s.centered
                && matches!(
                    paragraph.kind,
                    ParagraphKind::Title | ParagraphKind::Contact
                )
            {
                document.push_str(r#"<w:jc w:val="center"/>"#);
            }
            if s.rule && matches!(paragraph.kind, ParagraphKind::Heading) {
                let _ = write!(
                    document,
                    r#"<w:pBdr><w:bottom w:val="single" w:sz="4" w:color="{}"/></w:pBdr>"#,
                    s.color.trim_start_matches('#')
                );
            }
        }
        document.push_str("</w:pPr>");
        for run in &paragraph.runs {
            if let Some(url) = &run.href {
                let url = escape_xml(url);
                let _ = write!(
                    relationships,
                    r#"<Relationship Id="rId{next_id}" Type="{OFFICE_RELS}/hyperlink" Target="{url}" TargetMode="External"/>"#
                );
                let _ = write!(document, r#"<w:hyperlink r:id="rId{next_id}">"#);
                write_run(&mut document, &run.text, true);
                document.push_str("</w:hyperlink>");
                next_id += 1;
            } else {
                write_run(&mut document, &run.text, false);
            }
        }
        document.push_str("</w:p>");
    }
    let (width, height) = match settings.paper_size {
        PaperSize::UsLetter => (12_240, 15_840),
        PaperSize::A4 => (11_906, 16_838),
    };
    let margin = if let Some(s) = design {
        (s.margin * 20.).round() as i32
    } else {
        match settings.density {
            Density::Compact => 760,
            Density::Standard => 920,
            Density::Spacious => 1080,
        }
    };
    let _ = write!(
        document,
        r#"<w:sectPr><w:pgSz w:w="{width}" w:h="{height}"/>
      <w:pgMar w:top="{margin}" w:right="{margin}" w:bottom="{margin}" w:left="{margin}" w:header="0" w:footer="0" w:gutter="0"/>
    </w:sectPr></w:body></w:document>"#
    );
    relationships.push_str("</Relationships>");
    (document, relationships)
}

fn write_run(document: &mut String, text: &str, link: bool) {
    document.push_str("<w:r>");
    if link {
        document.push_str(r#"<w:rPr><w:rStyle w:val="Hyperlink"/></w:rPr>"#);
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    for (index, line) in text.split('\n').enumerate() {
        if index != 0 {
            document.push_str("<w:br/>");
        }
        for (index, part) in line.split('\t').enumerate() {
            if index != 0 {
                document.push_str("<w:tab/>");
            }
            let value = escape_xml(part);
            let _ = write!(document, r#"<w:t xml:space="preserve">{value}</w:t>"#);
        }
    }
    document.push_str("</w:r>");
}

fn escape_xml(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\t'
            | '\n'
            | '\r'
            | '\u{20}'..='\u{D7FF}'
            | '\u{E000}'..='\u{FFFD}'
            | '\u{10000}'..='\u{10FFFF}' => escaped.push(ch),
            _ => {}
        }
    }
    escaped
}

fn styles_xml(settings: &RenderSettings, design: Option<&ablebase_core::builder::Style>) -> String {
    let font = match settings.font_preset {
        FontPreset::Sans => "Arial",
        FontPreset::Serif => "Georgia",
    };
    let (size, spacing, section_space) = match settings.density {
        Density::Compact => (19, 30, 105),
        Density::Standard => (21, 42, 135),
        Density::Spacious => (22, 60, 170),
    };
    let (size, spacing, section_space, name_size, heading_color) = if let Some(s) = design {
        (
            (s.size * 2.).round() as i32,
            (s.leading * 20.).round() as i32,
            (s.gap * 20.).round() as i32,
            (s.name_size * 2.).round() as i32,
            s.color.trim_start_matches('#'),
        )
    } else {
        (size, spacing, section_space, 40, "000000")
    };
    let accent = settings.accent_color.trim_start_matches('#');
    let accent = if accent.len() == 6 && accent.bytes().all(|ch| ch.is_ascii_hexdigit()) {
        accent
    } else {
        "0B57D0"
    };
    format!(
        r#"<w:styles xmlns:w="{WORD_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}"/><w:sz w:val="{size}"/><w:szCs w:val="{size}"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="{spacing}" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
  <w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:after="45"/></w:pPr><w:rPr><w:b/><w:color w:val="000000"/><w:sz w:val="{name_size}"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Contact"><w:name w:val="Contact"/><w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/></w:pPr><w:rPr><w:color w:val="303030"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/>
    <w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before="{section_space}" w:after="40"/><w:outlineLvl w:val="0"/></w:pPr>
    <w:rPr><w:b/><w:color w:val="{heading_color}"/><w:sz w:val="23"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="ResumeEntry"><w:name w:val="Resume Entry"/><w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:before="65" w:after="20"/></w:pPr><w:rPr><w:b/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="ResumeDetail"><w:name w:val="Resume Detail"/><w:basedOn w:val="Normal"/>
    <w:rPr><w:i/><w:color w:val="303030"/></w:rPr>
  </w:style>
  <w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/>
    <w:rPr><w:color w:val="{accent}"/><w:u w:val="single"/></w:rPr>
  </w:style>
</w:styles>"#
    )
}
