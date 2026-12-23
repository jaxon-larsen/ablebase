//! Resolve only the saved copy. Both writers consume the same paragraphs, including links.
use crate::document::{Paragraph, ParagraphKind, TextRun};
use crate::{docx, typst};
use ablebase_core::{
    builder::Style,
    document::{Document, Placement},
    Result,
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
struct Block {
    id: String,
    kind: String,
    section: String,
    parent_id: Option<String>,
    source_id: Option<String>,
    text: String,
    links: BTreeMap<String, String>,
}

#[derive(Serialize)]
pub struct ResolvedDocument {
    document_map: Vec<Block>,
    #[serde(skip)]
    style: Style,
    #[serde(skip)]
    page_target: u32,
}

fn visible(item: &Placement) -> bool {
    !item.hidden && (item.kind != "skill_group" || item.children.iter().any(|child| !child.hidden))
}

fn placement_block(item: &Placement, section: &str, parent: Option<&str>, style: &Style) -> Block {
    let primary = match item.kind.as_str() {
        "skill" => "name",
        "bullet" | "paragraph" => "text",
        _ => "title",
    };
    let mut parts = vec![item.fields[primary].clone()];
    for key in ["organization", "location"] {
        if let Some(value) = item.fields.get(key).filter(|v| !v.trim().is_empty()) {
            parts.push(value.clone());
        }
    }
    for (key, value) in &item.fields {
        if !matches!(key.as_str(), "organization" | "location" | "dates")
            && key != primary
            && !value.trim().is_empty()
        {
            match key.as_str() {
                "gpa" if !style.show_gpa => continue,
                "project_type" if !style.show_project_type => continue,
                "gpa" => parts.push(format!("GPA: {value}")),
                "project_type" => parts.push(value.clone()),
                _ => parts.push(format!("{key}: {value}")),
            }
        }
    }
    let mut text = parts.join(" · ");
    if let Some(date) = item.fields.get("dates").filter(|v| !v.trim().is_empty()) {
        text.push('\t');
        text.push_str(date);
    }
    Block {
        id: item.id.clone(),
        kind: item.kind.clone(),
        section: section.into(),
        parent_id: parent.map(str::to_owned),
        source_id: item.source_id.clone(),
        text,
        links: item.links.clone(),
    }
}

impl Block {
    fn runs(&self) -> Vec<TextRun> {
        let mut runs = Vec::new();
        if !self.text.is_empty() {
            runs.push(TextRun::new(&self.text, Some(&self.id)));
        }
        for (label, url) in &self.links {
            if !runs.is_empty() {
                runs.push(TextRun::new(" · ", None));
            }
            runs.push(TextRun::link(label, url));
        }
        runs
    }
}

impl ResolvedDocument {
    pub fn resolve(document: &Document) -> Result<Self> {
        document.validate()?;
        let mut blocks = Vec::new();
        if let Some(name) = document
            .profile
            .get("full_name")
            .filter(|s| !s.trim().is_empty())
        {
            blocks.push(Block {
                id: "profile".into(),
                kind: "header".into(),
                section: "".into(),
                parent_id: None,
                source_id: None,
                text: name.clone(),
                links: BTreeMap::new(),
            });
        }
        let contact = document
            .profile
            .iter()
            .filter(|(k, v)| k.as_str() != "full_name" && !v.trim().is_empty())
            .map(|(_, v)| v.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        if !contact.is_empty() || !document.profile_links.is_empty() {
            blocks.push(Block {
                id: "profile/contact".into(),
                kind: "contact".into(),
                section: "".into(),
                parent_id: None,
                source_id: None,
                text: contact,
                links: document.profile_links.clone(),
            });
        }
        for section in document.sections.iter().filter(|s| !s.hidden) {
            let mut items = section.placements.iter().filter(|p| visible(p)).peekable();
            if items.peek().is_none() {
                continue;
            }
            blocks.push(Block {
                id: section.id.clone(),
                kind: "section".into(),
                section: section.id.clone(),
                parent_id: None,
                source_id: None,
                text: if document.style.uppercase {
                    section.title.to_uppercase()
                } else {
                    section.title.clone()
                },
                links: BTreeMap::new(),
            });
            for item in items {
                blocks.push(placement_block(item, &section.id, None, &document.style));
                for child in item.children.iter().filter(|c| visible(c)) {
                    blocks.push(placement_block(
                        child,
                        &section.id,
                        Some(&item.id),
                        &document.style,
                    ));
                }
            }
        }
        Ok(Self {
            document_map: blocks,
            style: document.style.clone(),
            page_target: document.page_target,
        })
    }

    pub fn omitted_skills<'a>(&self, required: &'a [String]) -> Vec<&'a str> {
        let printed: std::collections::HashSet<_> = self
            .document_map
            .iter()
            .filter(|b| b.kind == "skill")
            .filter_map(|b| b.source_id.as_deref())
            .collect();
        required
            .iter()
            .map(String::as_str)
            .filter(|id| !printed.contains(id))
            .collect()
    }

    pub fn external_links(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.document_map.iter().flat_map(|b| {
            b.links
                .iter()
                .map(|(k, v)| (b.id.as_str(), k.as_str(), v.as_str()))
        })
    }

    pub fn printed(&self) -> serde_json::Value {
        let mut placement_ids = Vec::new();
        let mut source_ids = Vec::new();
        for block in &self.document_map {
            if !matches!(block.kind.as_str(), "header" | "contact" | "section") {
                placement_ids.push(&block.id);
            }
            if let Some(source) = &block.source_id {
                if !source_ids.contains(&source) {
                    source_ids.push(source);
                }
            }
        }
        serde_json::json!({"placement_ids":placement_ids,"source_ids":source_ids})
    }

    fn paragraphs(&self) -> Vec<Paragraph> {
        let mut paragraphs = Vec::new();
        let mut blocks = self.document_map.iter().peekable();
        while let Some(block) = blocks.next() {
            let mut runs = block.runs();
            let kind = match block.kind.as_str() {
                "header" => ParagraphKind::Title,
                "contact" => ParagraphKind::Contact,
                "section" => ParagraphKind::Heading,
                "role" | "entry" => ParagraphKind::Entry,
                "bullet" => ParagraphKind::Bullet,
                "skill_group" => {
                    let mut separator = ": ";
                    while let Some(skill) =
                        blocks.next_if(|b| b.parent_id.as_ref() == Some(&block.id))
                    {
                        runs.push(TextRun::new(separator, None));
                        runs.extend(skill.runs());
                        separator = ", ";
                    }
                    ParagraphKind::Body
                }
                _ => ParagraphKind::Body,
            };
            paragraphs.push(Paragraph { kind, runs });
        }
        paragraphs
    }

    pub fn docx(&self) -> Result<Vec<u8>> {
        docx::docx_bytes(&self.paragraphs(), &self.style)
    }

    pub fn measure(&self) -> Result<(usize, Option<f32>)> {
        let doc = self.compile(typst::Output::Measure)?;
        Ok((doc.page_count, doc.fill_ratio))
    }

    fn compile(&self, emit: typst::Output) -> Result<typst::CompiledDoc> {
        let source = typst::emit_paragraphs(&self.paragraphs(), &self.style);
        typst::compile_doc(
            &source,
            self.page_target as usize,
            self.style.margin.into(),
            emit,
        )
    }

    pub fn thumbnail(&self) -> Result<Option<String>> {
        Ok(self.compile(typst::Output::Thumbnail)?.svg)
    }
    pub fn preview(&self) -> Result<Preview> {
        let compiled = self.compile(typst::Output::Preview)?;
        Ok(Preview {
            svg: compiled.svg,
            edit_regions: compiled.edit_regions,
            page_count: compiled.page_count,
            overflow_pages: self.overflow(compiled.page_count),
        })
    }
    pub fn pdf(&self) -> Result<Pdf> {
        let compiled = self.compile(typst::Output::Pdf)?;
        Ok(Pdf {
            bytes: compiled.pdf,
            page_count: compiled.page_count,
            overflow_pages: self.overflow(compiled.page_count),
        })
    }
    fn overflow(&self, pages: usize) -> usize {
        if self.page_target == 0 {
            0
        } else {
            pages.saturating_sub(self.page_target as usize)
        }
    }
}

pub struct Pdf {
    pub bytes: Vec<u8>,
    pub page_count: usize,
    pub overflow_pages: usize,
}
pub struct Preview {
    pub svg: Option<String>,
    pub edit_regions: Vec<Vec<typst::EditRegion>>,
    pub page_count: usize,
    pub overflow_pages: usize,
}
