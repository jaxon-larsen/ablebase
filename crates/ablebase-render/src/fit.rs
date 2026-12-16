//! Typst PDF page measurement oracle and render-time overflow bullet trimmer.

use ablebase_core::error::{Error, Result};
use ablebase_core::models::{
    Density, Included, LibrarySettings, PresentationOverrides, Profile, Selection,
};
use ablebase_core::Db;
use serde::Serialize;

use crate::document::{build_document, load_profile};
use crate::typst::{compile_doc, emit_typst, CompiledDoc};

#[derive(Debug, Clone, Serialize)]
pub struct FitReport {
    pub page_count: usize,
    pub overflow_pages: usize,
    pub fill_ratio: Option<f32>,
    pub trimmed: Vec<String>,
    pub added: Vec<String>,
}

pub(crate) fn effective_margin_y_pt(density: Density) -> f64 {
    match density {
        Density::Compact => 0.42 * 72.0,
        Density::Standard => 0.50 * 72.0,
        Density::Spacious => 0.65 * 72.0,
    }
}

pub(crate) struct FitContext<'a> {
    pub db: &'a Db,
    pub profile: &'a Profile,
    pub presentation: &'a PresentationOverrides,
    pub settings: &'a LibrarySettings,
    pub target_pages: usize,
    pub margin_y_pt: f64,
}

/// Pure Typst page-count / fill-ratio oracle for a selection's layout settings.
pub struct TypstPageOracle<'a> {
    db: &'a Db,
    profile: Profile,
    presentation: PresentationOverrides,
    settings: LibrarySettings,
    target_pages: usize,
    margin_y_pt: f64,
}

impl<'a> TypstPageOracle<'a> {
    pub fn new(db: &'a Db, settings: &LibrarySettings, sel: &Selection) -> Self {
        let density = sel.presentation.density.unwrap_or(settings.render.density);
        Self {
            db,
            profile: load_profile(db),
            presentation: sel.presentation.clone(),
            settings: settings.clone(),
            target_pages: sel.page_target.ceil().max(1.0) as usize,
            margin_y_pt: effective_margin_y_pt(density),
        }
    }

    pub fn measure(&self, included: &Included) -> Result<(usize, Option<f32>)> {
        let ctx = FitContext {
            db: self.db,
            profile: &self.profile,
            presentation: &self.presentation,
            settings: &self.settings,
            target_pages: self.target_pages,
            margin_y_pt: self.margin_y_pt,
        };
        let (doc, _) = compile_included_metrics(&ctx, included, false)?;
        Ok((doc.page_count, doc.fill_ratio))
    }
}

pub(crate) fn compile_included_metrics(
    ctx: &FitContext<'_>,
    included: &Included,
    emit_outputs: bool,
) -> Result<(CompiledDoc, Vec<ablebase_core::models::DocumentBlock>)> {
    let doc_model = build_document(
        ctx.db,
        ctx.profile,
        included,
        ctx.presentation,
        ctx.settings,
    )?;
    let source = emit_typst(&doc_model);
    let compiled = compile_doc(&source, ctx.target_pages, ctx.margin_y_pt, emit_outputs)?;
    Ok((compiled, doc_model.document_map))
}

pub(crate) fn map_validation_render(err: Error) -> Error {
    match err {
        Error::Conflict(msg) => Error::Render(msg),
        other => other,
    }
}
