use std::fmt::Write as _;
use std::io::{Cursor, Write};

use ablebase_core::{builder::Style, Error, Result};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

use crate::document::{Paragraph, ParagraphKind};

const WORD_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const OFFICE_RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

impl ParagraphKind {
    fn style(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Contact => "Contact",
            Self::Heading => "Heading1",
            Self::Entry => "ResumeEntry",

            Self::Bullet | Self::Body => "Normal",
        }
    }
}

pub(crate) fn docx_bytes(paragraphs: &[Paragraph], s: &Style) -> Result<Vec<u8>> {
    let (document, relationships) = document_xml(paragraphs, s);
    let styles = styles_xml(s);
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
    let numbering = numbering
        .replace("•", &escape_xml(&s.marker))
        .replace("300", &((s.indent + 5.) * 20.).round().to_string());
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
    Ok(zip.finish().map_err(docx_error)?.into_inner())
}

fn docx_error(error: impl std::fmt::Display) -> Error {
    Error::Render(format!("DOCX export failed: {error}"))
}

fn document_xml(paragraphs: &[Paragraph], s: &Style) -> (String, String) {
    let mut document =
        format!(r#"<w:document xmlns:w="{WORD_NS}" xmlns:r="{OFFICE_RELS}"><w:body>"#);
    let mut relationships = format!(
        r#"<Relationships xmlns="{PACKAGE_RELS}">
  <Relationship Id="rId1" Type="{OFFICE_RELS}/styles" Target="styles.xml"/>
  <Relationship Id="rId2" Type="{OFFICE_RELS}/numbering" Target="numbering.xml"/>"#
    );
    use ablebase_core::builder::PaperSize;
    let (width, height) = match s.paper_size {
        PaperSize::UsLetter => (12240, 15840),
        PaperSize::A4 => (11906, 16838),
    };
    let mut next_id = 3;
    for paragraph in paragraphs {
        let style = paragraph.kind.style();
        let _ = write!(document, r#"<w:p><w:pPr><w:pStyle w:val="{style}"/>"#);
        if matches!(paragraph.kind, ParagraphKind::Bullet) {
            document.push_str(r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>"#);
        }
        {
            if matches!(paragraph.kind, ParagraphKind::Entry) {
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
                    r#"<w:pBdr><w:bottom w:val="single" w:sz="5" w:space="2" w:color="{}"/></w:pBdr>"#,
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
    let margin = (s.margin * 20.).round() as i32;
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

fn styles_xml(s: &Style) -> String {
    let font = if s.serif { "Georgia" } else { "Arial" };
    let (size, spacing, section_space, name_size, heading_color) = (
        (s.size * 2.).round() as i32,
        ((s.leading * 0.7).max(1.5) * 20.).round() as i32,
        (s.gap * 20.).round() as i32,
        (s.name_size * 2.).round() as i32,
        s.color.trim_start_matches('#'),
    );
    let accent = heading_color;
    let title_bold = if s.serif && !s.centered && s.name_size >= 24. {
        ""
    } else {
        "<w:b/>"
    };
    let contact_size = (s.size * 0.9 * 2.).round() as i32;
    let heading_size = if s.uppercase { 20 } else { 24 };
    let heading_track = if !s.uppercase {
        ""
    } else if s.size <= 9.5 {
        r#"<w:spacing w:val="18"/>"#
    } else {
        r#"<w:spacing w:val="11"/>"#
    };
    let entry_before = ((s.gap * 0.6).round().clamp(5., 9.) * 20.).round() as i32;
    format!(
        r#"<w:styles xmlns:w="{WORD_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}"/><w:color w:val="1F2326"/><w:sz w:val="{size}"/><w:szCs w:val="{size}"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="{spacing}" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
  <w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:after="100"/></w:pPr><w:rPr>{title_bold}<w:color w:val="{accent}"/><w:sz w:val="{name_size}"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Contact"><w:name w:val="Contact"/><w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:after="60"/></w:pPr><w:rPr><w:color w:val="383A3C"/><w:sz w:val="{contact_size}"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/>
    <w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before="{section_space}" w:after="80"/><w:outlineLvl w:val="0"/></w:pPr>
    <w:rPr><w:b/><w:color w:val="{heading_color}"/><w:sz w:val="{heading_size}"/>{heading_track}</w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="ResumeEntry"><w:name w:val="Resume Entry"/><w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:before="{entry_before}" w:after="40"/></w:pPr><w:rPr><w:b/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="ResumeDetail"><w:name w:val="Resume Detail"/><w:basedOn w:val="Normal"/>
    <w:rPr><w:i/><w:color w:val="383A3C"/></w:rPr>
  </w:style>
  <w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/>
    <w:rPr><w:color w:val="{accent}"/><w:u w:val="single"/></w:rPr>
  </w:style>
</w:styles>"#
    )
}
