use std::fmt::Write as _;
use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;

use ablebase_core::{Density, DocumentBlock, Error, FontPreset, PaperSize, RenderSettings, Result};
use serde::Serialize;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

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
    pub paragraphs: Vec<Paragraph>,
    pub document_map: Vec<DocumentBlock>,
    pub page_target: f32,
    pub density: Density,
    pub font_preset: FontPreset,
    pub accent_color: String,
}

/// Collected alongside the Typst body so both formats use the same evidence and ordering.
#[derive(Default)]
pub(crate) struct WordBody(pub(crate) Option<Vec<Paragraph>>);

impl WordBody {
    pub(crate) fn text(&mut self, kind: ParagraphKind, text: &str, id: Option<&str>) {
        if let Some(paragraphs) = &mut self.0 {
            if !text.trim().is_empty() {
                paragraphs.push(Paragraph {
                    kind,
                    runs: vec![TextRun::new(text, id)],
                });
            }
        }
    }

    pub(crate) fn line(&mut self, kind: ParagraphKind, runs: Vec<TextRun>) {
        if let Some(paragraphs) = &mut self.0 {
            if !runs.is_empty() {
                paragraphs.push(Paragraph { kind, runs });
            }
        }
    }
}

pub(crate) fn write_docx(
    path: &Path,
    paragraphs: &[Paragraph],
    settings: &RenderSettings,
) -> Result<usize> {
    let (document, relationships) = document_xml(paragraphs, settings);
    let styles = styles_xml(settings);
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

fn document_xml(paragraphs: &[Paragraph], settings: &RenderSettings) -> (String, String) {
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
    let margin = match settings.density {
        Density::Compact => 760,
        Density::Standard => 920,
        Density::Spacious => 1080,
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

fn styles_xml(settings: &RenderSettings) -> String {
    let font = match settings.font_preset {
        FontPreset::Sans => "Arial",
        FontPreset::Serif => "Georgia",
    };
    let (size, spacing, section_space) = match settings.density {
        Density::Compact => (19, 30, 105),
        Density::Standard => (21, 42, 135),
        Density::Spacious => (22, 60, 170),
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
    <w:pPr><w:keepNext/><w:spacing w:after="45"/></w:pPr><w:rPr><w:b/><w:color w:val="000000"/><w:sz w:val="40"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Contact"><w:name w:val="Contact"/><w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/></w:pPr><w:rPr><w:color w:val="303030"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/>
    <w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before="{section_space}" w:after="40"/><w:outlineLvl w:val="0"/></w:pPr>
    <w:rPr><w:b/><w:color w:val="000000"/><w:sz w:val="23"/></w:rPr>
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
