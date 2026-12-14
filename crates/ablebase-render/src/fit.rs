//! Typst PDF page measurement oracle and render-time overflow bullet trimmer.

use std::collections::HashSet;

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

pub(crate) fn binary_search_fit_bullets(
    ctx: &FitContext<'_>,
    base_included: &Included,
    pinned_bullets: &[String],
    max_compiles: usize,
) -> (Included, Vec<String>) {
    let pinned_set: HashSet<&str> = pinned_bullets.iter().map(String::as_str).collect();
    let mut kept_pinned = Vec::new();
    let mut trimmable = Vec::new();
    for b in &base_included.bullets {
        if pinned_set.contains(b.as_str()) {
            kept_pinned.push(b.clone());
        } else {
            trimmable.push(b.clone());
        }
    }
    if trimmable.is_empty() {
        return (base_included.clone(), Vec::new());
    }

    let make_candidate = |keep_count: usize| -> Included {
        let keep_set: HashSet<&str> = trimmable
            .iter()
            .take(keep_count)
            .map(String::as_str)
            .chain(kept_pinned.iter().map(String::as_str))
            .collect();
        let mut inc = base_included.clone();
        inc.bullets.retain(|b| keep_set.contains(b.as_str()));
        inc.prune_orphaned_parents();
        inc
    };

    let mut lo = 0usize;
    let mut hi = trimmable.len();
    let mut best = 0usize;
    let mut compiles = 0usize;

    while lo <= hi && compiles < max_compiles {
        let mid = lo + (hi - lo) / 2;
        if mid == trimmable.len() {
            if hi == 0 {
                break;
            }
            hi = mid.saturating_sub(1);
            continue;
        }
        let candidate = make_candidate(mid);
        compiles += 1;
        let fits = compile_included_metrics(ctx, &candidate, false)
            .is_ok_and(|(doc, _)| doc.page_count <= ctx.target_pages);
        if fits {
            best = mid;
            lo = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            hi = mid - 1;
        }
    }

    let trimmed = trimmable[best..].to_vec();
    (make_candidate(best), trimmed)
}

pub(crate) fn map_validation_render(err: Error) -> Error {
    match err {
        Error::Conflict(msg) => Error::Render(msg),
        other => other,
    }
}
