//! Manual authoring operates on a saved document, independent of evidence and jobs.
mod fit;
mod outline;
use crate::review::Sources;
use ablebase_core::{
    builder,
    document::{Document, Placement, Resume},
    store::new_id,
    Db, Error, Result, ResumeFileKind,
};
use ablebase_render::ResolvedDocument;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};

type Fields = BTreeMap<String, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Create {
    label: String,
    #[serde(default)]
    strict_fit: bool,
    template_id: Option<String>,
    sections: Option<Vec<builder::Section>>,
    page_target: Option<f64>,
}

pub(crate) fn outline(
    db: &Db,
    template_id: Option<String>,
    sections: Option<Vec<builder::Section>>,
    page_target: Option<f64>,
) -> Result<(builder::Outline, u32)> {
    let template = match template_id {
        Some(id) => id,
        None => db.default_template_id()?,
    };
    let mut definition = db.template(&template)?.definition;
    if let Some(pages) = page_target {
        definition.page_target = ablebase_core::template::pages(pages)?;
    }
    if let Some(sections) = sections {
        definition.sections = sections;
    }
    definition.into_outline()
}

pub(crate) fn empty_document(outline: builder::Outline, pages: u32) -> Result<Document> {
    let sections = outline
        .sections
        .into_iter()
        .map(|s| s.with_placements(vec![]))
        .collect();
    let document = Document {
        contact_baseline: None,
        hidden_contact: vec![],
        version: 1,
        presentation: ablebase_core::document::PRESENTATION,
        page_target: pages,
        strict_fit: false,
        style: outline.style,
        profile: Fields::new(),
        profile_links: Fields::new(),
        posting: None,
        confirmed_skills: None,
        required_skills: vec![],
        sections,
        acknowledgments: vec![],
    };
    document.validate()?;
    Ok(document)
}

impl Create {
    pub fn create(self, path: &Path) -> Result<Value> {
        let db = Db::open_documents(path)?;
        let (outline, pages) = outline(&db, self.template_id, self.sections, self.page_target)?;
        let mut document = empty_document(outline, pages)?;
        document.strict_fit = self.strict_fit;
        document.validate()?;
        Ok(serde_json::to_value(
            db.create_resume(self.label, document)?,
        )?)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LocalItem {
    #[serde(default = "new_id")]
    id: String,
    kind: String,
    fields: Fields,
    #[serde(default)]
    links: Fields,
    #[serde(default)]
    children: Vec<LocalItem>,
    #[serde(default)]
    hidden: bool,
}

impl From<LocalItem> for Placement {
    fn from(item: LocalItem) -> Self {
        Self {
            id: item.id,
            kind: item.kind,
            fields: item.fields,
            links: item.links,
            hidden: item.hidden,
            source_id: None,
            variant_id: None,
            manual: true,
            children: item.children.into_iter().map(Placement::from).collect(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    FitToTarget {},
    SetPageTarget {
        strict_fit: Option<bool>,
        #[serde(deserialize_with = "ablebase_core::template::deserialize_pages")]
        page_target: u32,
    },
    SetProfile {
        hidden_contact: Option<Vec<String>>,
        #[serde(default)]
        fields: Fields,
        links: Option<Fields>,
    },
    SetStyle {
        style: builder::Style,
    },
    Rename {
        label: String,
    },
    UpdateSection(outline::Patch),
    MoveSection {
        section_id: String,
        index: usize,
    },
    RemoveSection {
        section_id: String,
        #[serde(default)]
        remove_placements: bool,
    },
    DuplicatePlacement {
        placement_id: String,
    },
    RemovePlacement {
        placement_id: String,
    },
    MovePlacement {
        placement_id: String,
        index: usize,
        section_id: Option<String>,
        parent_id: Option<String>,
    },
    UseLibrary {
        placement_id: String,
        field: String,
        #[serde(default)]
        expected_issue_id: Option<String>,
    },
    SelectVariant {
        placement_id: String,
        variant_id: Option<String>,
    },
    SetSelection {
        section_id: String,
        source_ids: Vec<String>,
    },
    AddEvidence {
        placement_id: Option<String>,
        section_id: String,
        source_id: String,
        parent_id: Option<String>,
    },
    AddSection(builder::Section),
    AddPlacement {
        section_id: String,
        placement: LocalItem,
    },
    AddChild {
        parent_id: String,
        placement: LocalItem,
    },
    UpdatePlacement {
        placement_id: String,
        #[serde(default)]
        fields: Fields,
        links: Option<Fields>,
        hidden: Option<bool>,
    },
}

/// Exactly one local change may accompany a shared write. Restrict it to
/// the named occurrence (or one explicitly selected new child).
#[derive(Deserialize)]
pub(crate) struct Pending(Edit);
impl Pending {
    pub fn apply(self, db: &Db, resume: &mut Resume, id: &str, children: &[String]) -> Result<()> {
        let related = match &self.0 {
            Edit::SetProfile { .. } => id == "profile",
            Edit::UpdatePlacement {
                placement_id,
                hidden: None,
                ..
            } => placement_id == id || children.contains(placement_id),
            Edit::AddPlacement { placement, .. } => placement.id == id,
            Edit::AddChild {
                placement,
                parent_id,
            } => placement.id == id || (parent_id == id && children.contains(&placement.id)),
            _ => false,
        };
        if !related {
            return Err(Error::InvalidParams(
                "pending edit must target the shared placement".into(),
            ));
        }
        Batch::edit(&mut Sources::new(db), resume, vec![self.0], false)
    }
}

/// Only replayable selection and presentation edits are allowed before creation.
#[derive(Default, Deserialize)]
pub(crate) struct AssemblyEdits(Vec<Edit>);
impl AssemblyEdits {
    pub fn apply(self, sources: &mut Sources, resume: &mut Resume, checked: bool) -> Result<()> {
        if !checked && !self.0.is_empty() {
            return Err(Error::InvalidParams(
                "Provide basis_id from the initial assembly before making changes".into(),
            ));
        }
        for edit in &self.0 {
            match edit {
                Edit::SetStyle { .. }
                | Edit::SetPageTarget {
                    strict_fit: None, ..
                }
                | Edit::MoveSection { .. }
                | Edit::UpdateSection(_)
                | Edit::RemoveSection { .. }
                | Edit::MovePlacement { .. }
                | Edit::RemovePlacement { .. }
                | Edit::AddEvidence {
                    placement_id: Some(_),
                    ..
                }
                | Edit::AddSection(_) => (),
                _ => return Err(Error::InvalidParams(
                    "Expected a section, style, page target or selection edit with explicit IDs"
                        .into(),
                )),
            }
        }
        Batch::edit(sources, resume, self.0, false)
    }
}

pub(crate) fn check_parent(item: &Placement, parent: &Placement) -> Result<()> {
    // Source IDs retain their parent even if the library record was deleted.
    if let Some(id) = item.source_id.as_deref().filter(|_| item.kind == "bullet") {
        if !ablebase_core::BulletRef::entity_id_of(id)
            .is_some_and(|owner| parent.source_id.as_deref() == Some(owner))
        {
            return Err(Error::InvalidParams("wrong bullet parent".into()));
        }
    }
    Ok(())
}

pub(crate) fn placement_mut<'a>(doc: &'a mut Document, id: &str) -> Result<&'a mut Placement> {
    for item in doc.sections.iter_mut().flat_map(|s| &mut s.placements) {
        if item.id == id {
            return Ok(item);
        }
        if let Some(child) = item.children.iter_mut().find(|c| c.id == id) {
            return Ok(child);
        }
    }
    Err(Error::InvalidParams(format!("unknown placement_id: {id}")))
}

// Bind confirmation to the submitted edits, before serde supplies fresh IDs
// for sections, local placements and nested children on each request.
#[derive(Deserialize)]
#[serde(try_from = "Value")]
struct RequestedEdits {
    input: Value,
    operations: Vec<Edit>,
}
impl TryFrom<Value> for RequestedEdits {
    type Error = serde_json::Error;

    fn try_from(input: Value) -> std::result::Result<Self, Self::Error> {
        let operations = Vec::<Edit>::deserialize(&input)?;
        Ok(Self { input, operations })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Batch {
    resume_id: String,
    expected_revision: u64,
    edits: RequestedEdits,
    #[serde(default)]
    dry_run: bool,
    preview_id: Option<String>,
}

pub(crate) fn library_digest(db: &Db) -> Result<String> {
    let mut records: Vec<_> = db.records()?;
    records.sort_by(|a, b| a.id.cmp(&b.id));
    let mut variants = db.variant_rows(None)?;
    variants.sort();
    let mut links = db.list_entity_links(None)?;
    links.sort_by(|a, b| (&a.from_id, &a.to_id, &a.rel).cmp(&(&b.from_id, &b.to_id, &b.rel)));
    Ok(ablebase_render::sha256_hex(
        json!([records, variants, links]).to_string().as_bytes(),
    ))
}

impl Batch {
    pub fn apply(self, path: &Path) -> Result<Value> {
        let RequestedEdits {
            input,
            mut operations,
        } = self.edits;
        if operations.is_empty() {
            return Err(Error::InvalidParams("edits cannot be empty".into()));
        }
        let db = if self.dry_run {
            Db::read_current(path)?
        } else {
            Db::open_documents(path)?
        };
        let token = || -> Result<String> {
            Ok(ablebase_render::sha256_hex(&serde_json::to_vec(&json!([
                self.resume_id,
                self.expected_revision,
                input,
                library_digest(&db)?
            ]))?))
        };
        let mut sources = Sources::new(&db);
        if self.dry_run {
            let mut resume = db.resume(&self.resume_id)?;
            if resume.revision != self.expected_revision {
                return Err(Error::Conflict("stale resume revision".into()));
            }
            let fit = matches!(operations.last(), Some(Edit::FitToTarget {}));
            if fit {
                operations.pop();
            }
            let token = token()?;
            Self::edit(&mut sources, &mut resume, operations, true)?;
            resume.document.validate()?;
            let summary = if fit {
                Some(fit::suggest(&mut resume.document)?)
            } else {
                None
            };
            let mut preview = preview_resume(&mut sources, &resume, false)?;
            preview["preview_id"] = json!(token);
            if let Some(summary) = summary {
                preview["fit"] = summary;
            }
            return Ok(preview);
        }
        let saved = db.change_resume(&self.resume_id, self.expected_revision, |r| {
            if let Some(expected) = &self.preview_id {
                if &token()? != expected {
                    return Err(Error::Conflict(
                        "Library content changed since preview. Preview again before applying."
                            .into(),
                    ));
                }
            }
            Self::edit(&mut sources, r, operations, false)
        })?;
        Ok(serde_json::to_value(saved)?)
    }
    fn edit(
        sources: &mut Sources,
        resume: &mut Resume,
        edits: Vec<Edit>,
        preview: bool,
    ) -> Result<()> {
        for edit in edits {
            if let Edit::UseLibrary {
                placement_id,
                field,
                expected_issue_id: Some(issue_id),
            } = &edit
            {
                crate::review::verify_use_library(sources, resume, placement_id, field, issue_id)?;
            }
            let doc = &mut resume.document;
            match edit {
                Edit::FitToTarget {} => return Err(Error::InvalidParams(
                    "fit_to_target must end a dry run. Apply the proposed style with set_style."
                        .into(),
                )),
                Edit::SetPageTarget {
                    page_target,
                    strict_fit,
                } => {
                    doc.page_target = page_target;
                    doc.strict_fit = strict_fit.unwrap_or(doc.strict_fit && page_target != 0);
                }
                Edit::SetProfile {
                    fields,
                    links,
                    hidden_contact,
                } => {
                    if let Some(keys) = hidden_contact {
                        doc.hidden_contact = keys;
                    }
                    doc.profile.extend(fields);
                    if let Some(links) = links {
                        doc.profile_links = links;
                    }
                }
                Edit::Rename { label } => {
                    if label.trim().is_empty() {
                        return Err(Error::InvalidParams("blank label".into()));
                    }
                    resume.label = label;
                }
                Edit::SetStyle { style } => doc.style = style,
                Edit::UpdateSection(patch) => patch.apply(doc)?,
                Edit::MoveSection { section_id, index } => {
                    outline::move_section(doc, &section_id, Some(index), false)?
                }
                Edit::RemoveSection {
                    section_id,
                    remove_placements,
                } => outline::move_section(doc, &section_id, None, preview || remove_placements)?,
                Edit::DuplicatePlacement { placement_id } => {
                    let (items, i) = outline::siblings(doc, &placement_id)?;
                    let mut copy = items[i].clone();
                    copy.id = new_id();
                    copy.manual = true;
                    for child in &mut copy.children {
                        child.id = new_id();
                        child.manual = true;
                    }
                    items.insert(i + 1, copy);
                }
                Edit::RemovePlacement { placement_id } => {
                    let (items, i) = outline::siblings(doc, &placement_id)?;
                    items.remove(i);
                }
                Edit::MovePlacement {
                    placement_id,
                    index,
                    section_id,
                    parent_id,
                } => outline::move_item(doc, &placement_id, index, section_id, parent_id)?,
                Edit::UseLibrary {
                    placement_id,
                    field,
                    ..
                } => outline::use_library(sources.get()?, doc, &placement_id, &field)?,
                Edit::SelectVariant {
                    placement_id,
                    variant_id,
                } => {
                    let presentation = doc.presentation;
                    let p = placement_mut(doc, &placement_id)?;
                    let source = p
                        .source_id
                        .as_deref()
                        .filter(|_| p.kind == "bullet")
                        .ok_or_else(|| Error::InvalidParams("expected a sourced bullet".into()))?;
                    let mut current = sources
                        .get()?
                        .source(source, variant_id.as_deref(), presentation)
                        .ok_or_else(|| Error::InvalidParams("unknown bullet or variant".into()))?;
                    let text = current
                        .fields
                        .remove("text")
                        .ok_or_else(|| Error::InvalidParams("missing bullet text".into()))?;
                    p.fields.insert("text".into(), text);
                    p.variant_id = variant_id;
                    p.manual = true;
                }
                Edit::SetSelection {
                    section_id,
                    source_ids,
                } => crate::adjust::select(
                    sources.get()?,
                    doc.presentation,
                    outline::section_mut(doc, &section_id)?,
                    source_ids,
                    None,
                    true,
                    None,
                )?,
                Edit::AddEvidence {
                    placement_id,
                    section_id,
                    source_id,
                    parent_id,
                } => crate::adjust::select(
                    sources.get()?,
                    doc.presentation,
                    outline::section_mut(doc, &section_id)?,
                    vec![source_id],
                    parent_id,
                    false,
                    placement_id,
                )?,
                Edit::AddSection(section) => {
                    if !section.placements.is_empty() {
                        return Err(Error::InvalidParams("add placements separately".into()));
                    }
                    doc.sections.push(section.with_placements(vec![]))
                }
                Edit::AddPlacement {
                    section_id,
                    placement,
                } => {
                    let section = doc
                        .sections
                        .iter_mut()
                        .find(|s| s.id == section_id)
                        .ok_or_else(|| {
                            Error::InvalidParams(format!("unknown section_id: {section_id}"))
                        })?;
                    section.placements.push(placement.into());
                }
                Edit::AddChild {
                    parent_id,
                    placement,
                } => {
                    placement_mut(doc, &parent_id)?
                        .children
                        .push(placement.into());
                }
                Edit::UpdatePlacement {
                    placement_id,
                    fields,
                    links,
                    hidden,
                } => {
                    let item = placement_mut(doc, &placement_id)?;
                    item.manual = true;
                    item.fields.extend(fields);
                    if let Some(links) = links {
                        item.links = links;
                    }
                    if let Some(hidden) = hidden {
                        item.hidden = hidden;
                    }
                }
            }
        }
        resume.document.validate()
    }
}

pub(crate) fn preview(path: &Path, id: &str, check_links: bool) -> Result<Value> {
    let db = Db::read_current(path)?;
    let mut view = preview_resume(&mut Sources::new(&db), &db.resume(id)?, check_links)?;
    let (undo, redo) = db.history_available(id)?;
    view["can_undo"] = json!(undo);
    view["can_redo"] = json!(redo);
    Ok(view)
}

pub(crate) fn preview_resume(
    sources: &mut Sources,
    resume: &Resume,
    check_links: bool,
) -> Result<Value> {
    let view = ResolvedDocument::resolve(&resume.document)?;
    let preview = view.preview()?;
    let mut result = serde_json::to_value(&view)?;
    result["printed"] = view.printed();
    result["omitted_required_skills"] =
        json!(view.omitted_skills(&resume.document.required_skills));
    result["resume_id"] = json!(resume.resume_id);
    result["revision"] = json!(resume.revision);
    crate::review::attach(
        sources,
        resume,
        &view,
        preview.page_count,
        check_links,
        &mut result,
    )?;
    result["label"] = json!(resume.label);
    result["document"] = json!(resume.document);
    result["svg"] = json!(preview.svg);
    result["edit_regions"] = json!(preview.edit_regions);
    result["page_count"] = json!(preview.page_count);
    result["overflow_pages"] = json!(preview.overflow_pages);
    Ok(result)
}

pub(crate) fn export(
    path: &Path,
    id: &str,
    kind: ResumeFileKind,
    dest: &Path,
    check_links: bool,
    expected_revision: Option<u64>,
) -> Result<Value> {
    let format = match kind {
        ResumeFileKind::Pdf => "pdf",
        ResumeFileKind::Docx => "docx",
    };
    if !dest
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(format))
    {
        return Err(Error::InvalidParams(format!(
            "expected a .{format} destination"
        )));
    }
    let db = Db::open_documents(path)?;
    db.check_export_path(dest)?;
    let resume = db.resume(id)?;
    if let Some(expected) = expected_revision {
        if resume.revision != expected {
            return Err(Error::Conflict(
                "Résumé changed since it was loaded. Reload before downloading.".into(),
            ));
        }
    }
    let view = ResolvedDocument::resolve(&resume.document)?;
    let mut result = serde_json::to_value(&view)?;
    result["printed"] = view.printed();
    result["omitted_required_skills"] =
        json!(view.omitted_skills(&resume.document.required_skills));
    let bytes = match kind {
        ResumeFileKind::Pdf => {
            let pdf = view.pdf(&resume.updated_at)?;
            if resume.document.strict_fit && pdf.overflow_pages > 0 {
                return Err(Error::Overflow {
                    pages: pdf.page_count,
                    target: resume.document.page_target as usize,
                    protected: vec!["saved document".into()],
                });
            }
            result["page_count"] = json!(pdf.page_count);
            result["overflow_pages"] = json!(pdf.overflow_pages);
            result["pdf_standards"] = match &pdf.standards_issue {
                None => json!(["PDF/A-2a", "PDF/UA-1"]),
                Some(reason) => {
                    result["pdf_standards_issue"] = json!(reason);
                    json!([])
                }
            };
            pdf.bytes
        }
        ResumeFileKind::Docx => view.docx()?,
    };
    let pages = match result["page_count"].as_u64() {
        Some(n) => n as usize,
        None => view.measure()?.0,
    };
    crate::review::attach(
        &mut Sources::new(&db),
        &resume,
        &view,
        pages,
        check_links,
        &mut result,
    )?;
    if result["warnings"]
        .as_array()
        .is_some_and(|warnings| warnings.iter().any(|w| w["code"] == "hidden_fields"))
    {
        return Err(Error::Conflict(
            "This résumé still includes private Library fields. Review the draft before exporting."
                .into(),
        ));
    }
    let hash = ablebase_render::sha256_hex(&bytes);
    let receipt = db.with_immediate_tx(|| {
        let receipt = db.record_receipt(&resume, format, dest, &hash)?;
        ablebase_core::files::write_atomic(dest, &bytes)
            .map_err(|e| Error::Render(e.to_string()))?;
        Ok(receipt)
    })?;
    result["receipt_id"] = json!(receipt);
    result["resume_id"] = json!(resume.resume_id);
    result["revision"] = json!(resume.revision);
    result["format"] = json!(format);
    result["sha256"] = json!(hash);
    result["path"] = json!(dest);
    Ok(result)
}
