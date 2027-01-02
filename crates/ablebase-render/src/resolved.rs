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

fn humanize(raw: &str) -> String {
    let text = raw.replace(['_', '-'], " ");
    let mut chars = text.trim().chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn format_field(key: &str, value: &str, style: &Style) -> Option<String> {
    match key {
        "gpa" => style.show_gpa.then(|| format!("GPA: {value}")),
        "project_type" => style.show_project_type.then(|| value.to_owned()),
        "details" | "organization" | "location" | "degree" | "graduation" | "issuer" | "code"
        | "semester" | "venue" => Some(value.to_owned()),
        "minor" => {
            if value.to_ascii_lowercase().starts_with("minor") {
                Some(value.to_owned())
            } else {
                Some(format!("Minor in {value}"))
            }
        }
        "status" => Some(humanize(value)),
        _ => Some(format!("{}: {value}", humanize(key))),
    }
}

fn placement_block(item: &Placement, section: &str, parent: Option<&str>, style: &Style) -> Block {
    const ORDERED: &[&str] = &[
        "organization",
        "location",
        "degree",
        "minor",
        "gpa",
        "graduation",
        "issuer",
        "code",
        "semester",
        "venue",
        "project_type",
        "status",
    ];
    let primary = match item.kind.as_str() {
        "skill" => "name",
        "bullet" | "paragraph" => "text",
        _ => "title",
    };
    let mut parts = vec![item.fields[primary].clone()];
    for key in ORDERED {
        if *key != primary {
            if let Some(value) = item.fields.get(*key).filter(|v| !v.trim().is_empty()) {
                if let Some(formatted) = format_field(key, value, style) {
                    parts.push(formatted);
                }
            }
        }
    }
    for (key, value) in &item.fields {
        if key != primary
            && key != "dates"
            && !ORDERED.contains(&key.as_str())
            && !value.trim().is_empty()
        {
            if let Some(formatted) = format_field(key, value, style) {
                parts.push(formatted);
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
            .filter(|_| !document.hidden_contact.iter().any(|k| k == "full_name"))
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
        const CONTACT_ORDER: &[&str] = &["email", "phone", "location", "headline"];
        let mut contact_parts = Vec::new();
        for key in CONTACT_ORDER {
            if let Some(value) = document
                .profile
                .get(*key)
                .filter(|_| !document.hidden_contact.iter().any(|k| k == key))
                .filter(|v| !v.trim().is_empty())
            {
                contact_parts.push(value.as_str());
            }
        }
        for (key, value) in &document.profile {
            if key != "full_name"
                && !CONTACT_ORDER.contains(&key.as_str())
                && !document.hidden_contact.contains(key)
                && !value.trim().is_empty()
            {
                contact_parts.push(value.as_str());
            }
        }
        let contact = contact_parts.join(" · ");
        let mut links = document.profile_links.clone();
        links.retain(|k, _| !document.hidden_contact.contains(&format!("links.{k}")));
        if !contact.is_empty() || !links.is_empty() {
            blocks.push(Block {
                id: "profile/contact".into(),
                kind: "contact".into(),
                section: "".into(),
                parent_id: None,
                source_id: None,
                text: contact,
                links,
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
        let mut section_title = "";
        let mut blocks = self.document_map.iter().peekable();
        while let Some(block) = blocks.next() {
            let mut runs = block.runs();
            let kind = match block.kind.as_str() {
                "header" => ParagraphKind::Title,
                "contact" => ParagraphKind::Contact,
                "section" => {
                    section_title = block.text.as_str();
                    ParagraphKind::Heading
                }
                "role" | "entry" => ParagraphKind::Entry,
                "bullet" => ParagraphKind::Bullet,
                "skill_group" => {
                    // A matching title can still carry links of its own.
                    let redundant = block.links.is_empty()
                        && block.text.trim().eq_ignore_ascii_case(section_title.trim());
                    let mut separator = if redundant {
                        runs.clear();
                        ""
                    } else {
                        ": "
                    };
                    let item_sep = if redundant { " · " } else { ", " };
                    while let Some(skill) =
                        blocks.next_if(|b| b.parent_id.as_ref() == Some(&block.id))
                    {
                        if !separator.is_empty() {
                            runs.push(TextRun::new(separator, None));
                        }
                        runs.extend(skill.runs());
                        separator = item_sep;
                    }
                    ParagraphKind::Body
                }
                _ => ParagraphKind::Body,
            };
            paragraphs.push(Paragraph { kind, runs });
        }
        paragraphs
    }

    fn name(&self) -> Option<String> {
        let header = self.document_map.iter().find(|b| b.kind == "header")?;
        Some(header.text.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    pub fn docx(&self) -> Result<Vec<u8>> {
        docx::docx_bytes(&self.paragraphs(), &self.style, self.name().as_deref())
    }

    pub fn measure(&self) -> Result<(usize, Option<f32>)> {
        let doc = self.compile(typst::Output::Measure)?;
        Ok((doc.page_count, doc.fill_ratio))
    }

    fn compile(&self, emit: typst::Output) -> Result<typst::CompiledDoc> {
        let source = typst::emit_paragraphs(
            &self.paragraphs(),
            &self.style,
            self.name().as_deref(),
            matches!(emit, typst::Output::Preview),
        );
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
    /// `saved_at` is the draft's RFC 3339 save time.
    pub fn pdf(&self, saved_at: &str) -> Result<Pdf> {
        let compiled = self.compile(typst::Output::Pdf(typst::parse_saved(saved_at)))?;
        Ok(Pdf {
            bytes: compiled.pdf,
            standards_issue: compiled.standards_issue,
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
    /// Why the file is an ordinary tagged PDF instead of PDF/A-2a and PDF/UA-1.
    pub standards_issue: Option<String>,
    pub page_count: usize,
    pub overflow_pages: usize,
}
pub struct Preview {
    pub svg: Option<String>,
    pub edit_regions: Vec<Vec<typst::EditRegion>>,
    pub page_count: usize,
    pub overflow_pages: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use ablebase_core::document::Section;

    #[test]
    fn formats_education_and_contact_and_suppresses_redundant_skill_group_label() {
        let mut doc = Document {
            contact_baseline: None,
            version: 1,
            presentation: 0,
            page_target: 1,
            strict_fit: false,
            style: Style::default(),
            profile: BTreeMap::new(),
            profile_links: BTreeMap::new(),
            hidden_contact: Vec::new(),
            posting: None,
            confirmed_skills: None,
            required_skills: Vec::new(),
            sections: Vec::new(),
            acknowledgments: Vec::new(),
        };
        doc.profile.insert("full_name".into(), "Alex Rivera".into());
        doc.profile
            .insert("headline".into(), "Data Engineer".into());
        doc.profile.insert("location".into(), "Portland, OR".into());
        doc.profile.insert("phone".into(), "555-0100".into());
        doc.profile
            .insert("email".into(), "alex@example.org".into());
        doc.sections = vec![
            Section {
                id: "edu".into(),
                title: "Education".into(),
                placements: vec![Placement {
                    id: "ed1".into(),
                    kind: "entry".into(),
                    fields: [
                        ("title".into(), "Cascade State University".into()),
                        ("location".into(), "Eugene, OR".into()),
                        ("degree".into(), "B.S. Computer Science".into()),
                        ("minor".into(), "Data Analytics".into()),
                        ("gpa".into(), "3.7".into()),
                        ("graduation".into(), "Expected May 2027".into()),
                        ("status".into(), "in-progress".into()),
                    ]
                    .into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            Section {
                id: "skills".into(),
                title: "Skills".into(),
                placements: vec![
                    Placement {
                        id: "g1".into(),
                        kind: "skill_group".into(),
                        fields: [("title".into(), "Skills".into())].into(),
                        children: vec![
                            Placement {
                                id: "s1".into(),
                                kind: "skill".into(),
                                fields: [("name".into(), "Python".into())].into(),
                                ..Default::default()
                            },
                            Placement {
                                id: "s2".into(),
                                kind: "skill".into(),
                                fields: [("name".into(), "SQL".into())].into(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    },
                    Placement {
                        id: "g2".into(),
                        kind: "skill_group".into(),
                        fields: [("title".into(), "Languages".into())].into(),
                        children: vec![Placement {
                            id: "s3".into(),
                            kind: "skill".into(),
                            fields: [("name".into(), "Rust".into())].into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ];

        let resolved = ResolvedDocument::resolve(&doc).unwrap();
        let contact = resolved
            .document_map
            .iter()
            .find(|b| b.kind == "contact")
            .unwrap();
        assert_eq!(
            contact.text,
            "alex@example.org · 555-0100 · Portland, OR · Data Engineer"
        );
        let edu = resolved
            .document_map
            .iter()
            .find(|b| b.id == "ed1")
            .unwrap();
        assert_eq!(
            edu.text,
            "Cascade State University · Eugene, OR · B.S. Computer Science · Minor in Data Analytics · GPA: 3.7 · Expected May 2027 · In progress"
        );
        let paragraphs = resolved.paragraphs();
        let text_of = |p: &Paragraph| p.runs.iter().map(|r| r.text.as_str()).collect::<String>();
        assert!(paragraphs.iter().any(|p| text_of(p) == "Python · SQL"));
        assert!(paragraphs.iter().any(|p| text_of(p) == "Languages: Rust"));
    }
}
