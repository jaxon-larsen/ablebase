//! Typst emission and in-process compilation.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use ablebase_core::error::{Error, Result};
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

use crate::document::{Paragraph, ParagraphKind, TextRun};
use ablebase_core::builder::Style;
use std::fmt::Write;

pub(crate) struct CompiledDoc {
    pub page_count: usize,
    pub fill_ratio: Option<f32>,
    pub pdf: Vec<u8>,
    pub svg: Option<String>,
    pub edit_regions: Vec<Vec<EditRegion>>,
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

/// Page-relative coordinates stay aligned at any preview zoom. Only the
/// resolver's internal links are actionable, never URLs from the library.
#[derive(serde::Serialize)]
pub struct EditRegion {
    id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn page_regions(page: &Frame) -> Vec<EditRegion> {
    fn visit(frame: &Frame, page: &Frame, left: f64, top: f64, out: &mut Vec<EditRegion>) {
        for (pos, item) in frame.items() {
            let x = left + pos.x.to_pt();
            let y = top + pos.y.to_pt();
            match item {
                FrameItem::Group(group) => visit(&group.frame, page, x, y, out),
                FrameItem::Link(Destination::Url(url), size) => {
                    if let Some(id) = url.strip_prefix("block:") {
                        out.push(EditRegion {
                            id: id.to_owned(),
                            x: x / page.width().to_pt(),
                            y: y / page.height().to_pt(),
                            width: size.x.to_pt() / page.width().to_pt(),
                            height: size.y.to_pt() / page.height().to_pt(),
                        });
                    }
                }
                _ => {}
            }
        }
    }
    let mut regions = vec![];
    visit(page, page, 0., 0., &mut regions);
    regions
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

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Output {
    Measure,
    Pdf,
    Preview,
    Thumbnail,
}

pub(crate) fn compile_doc(
    source: &str,
    target_pages: usize,
    margin_y_pt: f64,
    output: Output,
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
    let pdf = if output == Output::Pdf {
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
        typst_pdf::pdf(&printable, &Default::default())
            .map_err(|e| Error::Render(format!("pdf export failed: {e:?}")))?
    } else {
        Vec::new()
    };
    let svg = match output {
        Output::Thumbnail => doc
            .pages()
            .first()
            .map(|p| typst_svg::svg(p, &Default::default())),
        Output::Preview if page_count > 0 => Some(
            doc.pages()
                .iter()
                .map(|p| typst_svg::svg(p, &Default::default()))
                .collect::<Vec<_>>()
                .join("\n<!-- PAGE_BREAK -->\n"),
        ),
        _ => None,
    };
    Ok(CompiledDoc {
        page_count,
        fill_ratio,
        edit_regions: if output == Output::Preview {
            doc.pages().iter().map(|p| page_regions(&p.frame)).collect()
        } else {
            vec![]
        },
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

fn run_content(run: &TextRun) -> String {
    if let Some(url) = &run.href {
        return typst_link(url, &run.text);
    }
    let text = escape_typst(&run.text)
        .replace("\r\n", "\n")
        .replace(['\r', '\n'], "#linebreak()")
        .replace('\t', "#h(1fr)");
    match &run.block_id {
        Some(id) => format!(r#"#block-link("{}", [{text}])"#, escape_typst_string(id)),
        None => text,
    }
}

pub(crate) fn emit_paragraphs(paragraphs: &[Paragraph], s: &Style) -> String {
    let font = if s.serif {
        "Libertinus Serif"
    } else {
        "Liberation Sans"
    };
    use ablebase_core::builder::PaperSize;
    let paper = match s.paper_size {
        PaperSize::UsLetter => "us-letter",
        PaperSize::A4 => "a4",
    };
    let par_spacing = (s.leading * 1.35).max(4.);
    let bullet_spacing = (s.leading * 1.15).max(3.);
    let mut out = format!(
        r##"#set page(paper: "{paper}",margin: {}pt)
#set text(font: "{font}",size: {}pt,fill: rgb("#1F2326"),lang: "en")
#set par(leading: {}pt, spacing: {par_spacing}pt)
#set list(marker: [{}], indent: {}pt,body-indent: 0.45em,tight: false,spacing: {bullet_spacing}pt)
#let accent = rgb("{}")
#let block-link(id, body) = link("block:" + id, body)
#show link: it => {{
    if type(it.dest) == str and it.dest.starts-with("block:") {{ it }}
    else {{ set text(fill: accent); underline(it) }}
}}
"##,
        s.margin,
        s.size,
        s.leading,
        escape_typst(&s.marker),
        s.indent,
        s.color
    );
    let name_size = format!("{}pt", s.name_size);
    let name_weight = if s.serif && !s.centered && s.name_size >= 24. {
        "regular"
    } else {
        "bold"
    };
    let align = if s.centered { "center" } else { "left" };
    let gap = s.gap;
    let entry_above = (s.gap * 0.65).round().clamp(5., 10.);
    let heading_size = if s.uppercase { "0.98em" } else { "1.18em" };
    let heading_track = if !s.uppercase {
        "0em"
    } else if s.size <= 9.5 {
        "0.09em"
    } else {
        "0.055em"
    };
    let rule = if s.rule {
        "#v(2.5pt) #line(length: 100%,stroke: 0.6pt + accent)"
    } else {
        ""
    };
    let mut rows = paragraphs.iter().peekable();
    while let Some(p) = rows.next() {
        let content: String = p.runs.iter().map(run_content).collect();
        let line = match p.kind {
            ParagraphKind::Title => format!(
                r#"#align({align})[#text(size: {name_size}, weight: "{name_weight}", fill: accent)[{content}]]
#v(6pt, weak: false)"#
            ),
            ParagraphKind::Contact => format!(
                r##"#align({align})[#block(above: 0pt, below: 3pt)[#text(size: 0.88em, fill: rgb("#383A3C"))[{content}]]]"##
            ),
            ParagraphKind::Heading => format!(
                r#"#v({gap}pt,weak: true) #block(width: 100%,sticky: true,above: 0pt,below: 5pt)[#text(fill: accent, weight: "bold",size: {heading_size},tracking: {heading_track})[{content}]{rule}]"#
            ),
            ParagraphKind::Entry => format!(
                "#block(width: 100%,sticky: true,above: {entry_above}pt,below: 3.5pt)[#strong[{content}]]"
            ),
            ParagraphKind::Bullet => {
                let mut items = format!("[{content}]");
                while let Some(next) = rows.next_if(|p| matches!(p.kind, ParagraphKind::Bullet)) {
                    let text: String = next.runs.iter().map(run_content).collect();
                    let _ = write!(items, ", [{text}]");
                }
                format!("#block(above: 1.5pt, below: 1.5pt)[#list({items})]")
            }
            ParagraphKind::Body => content,
        };
        let _ = writeln!(out, "{line}\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_bullets_preserve_line_breaks_and_escape_markup() {
        let run = TextRun::new("First\r\nSecond\n#literal", Some("experience/demo:0"));
        assert!(run_content(&run).contains(r"First#linebreak()Second#linebreak()\#literal"));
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
