//! Public PDF/DOCX render entry points.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ablebase_core::error::{Error, Result};
use ablebase_core::models::DocumentBlock;
use ablebase_core::Db;
use sha2::{Digest, Sha256};

use crate::document::{build_document, load_profile};
use crate::docx::{self, DocxPreview};
use crate::fit::{
    compile_included_metrics, effective_margin_y_pt, map_validation_render, FitContext, FitReport,
};

#[derive(Debug, Clone)]
pub struct RenderOutput {
    pub render_id: String,
    pub pdf_path: PathBuf,
    pub page_count: usize,
    pub overflow_pages: usize,
    pub fill_ratio: Option<f32>,
    pub trimmed: Vec<String>,
    pub pdf_bytes: usize,
    pub pdf_sha256: String,
    pub document_map: Vec<DocumentBlock>,
    pub document_map_path: PathBuf,
    pub svg: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DocxRenderOutput {
    pub render_id: String,
    pub docx_path: PathBuf,
    pub docx_bytes: usize,
    pub docx_sha256: String,
    pub document_map: Vec<DocumentBlock>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Reject an output path whose document extension disagrees with the requested format,
/// e.g. `x.docx` for a PDF render, instead of silently creating a directory named `x.docx`.
/// Paths without a `.pdf`/`.docx` extension (and existing directories) are treated as
/// output directories as before.
pub(crate) fn check_out_extension(out: &Path, format: &str) -> Result<()> {
    if out.is_dir() {
        return Ok(());
    }
    let Some(ext) = out.extension().and_then(|e| e.to_str()) else {
        return Ok(());
    };
    let ext = ext.to_ascii_lowercase();
    if (ext == "pdf" || ext == "docx") && ext != format {
        return Err(Error::InvalidParams(format!(
            "output path '{}' has a .{ext} extension but the format is {format}; \
             use a .{format} path, a directory, or format {ext}",
            out.display()
        )));
    }
    Ok(())
}

pub(crate) struct CompiledSelection {
    template_id: String,
    page_count: usize,
    overflow_pages: usize,
    fill_ratio: Option<f32>,
    trimmed: Vec<String>,
    pdf: Vec<u8>,
    svg: Option<String>,
    document_map: Vec<DocumentBlock>,
}

pub(crate) fn compile_selection_with_options(
    db: &Db,
    selection_id: &str,
    no_trim: bool,
) -> Result<CompiledSelection> {
    let settings = db.get_settings()?;
    let template_id = settings.render.template.clone();
    let sel = db.get_selection(selection_id)?;
    let rule_ctx = ablebase_core::validate::RuleContext::load(db, &settings, &sel.presentation)?;
    let profile = load_profile(db);
    let target_pages = if sel.page_target == 0.0 {
        usize::MAX
    } else {
        sel.page_target.ceil().max(1.0) as usize
    };
    let density = sel.presentation.density.unwrap_or(settings.render.density);
    let margin_y_pt = effective_margin_y_pt(density);
    let ctx = FitContext {
        db,
        profile: &profile,
        presentation: &sel.presentation,
        settings: &settings,
        target_pages,
        margin_y_pt,
    };

    let (compiled, document_map) = compile_included_metrics(&ctx, &sel.included, true)?;
    let trimmed = Vec::new();
    if no_trim && compiled.page_count > target_pages {
        return Err(Error::Overflow {
            pages: compiled.page_count,
            target: target_pages,
            protected: sel.presentation.pinned_bullets.clone(),
        });
    }
    rule_ctx
        .require_ok(db, &sel)
        .map_err(map_validation_render)?;
    let overflow_pages = compiled.page_count.saturating_sub(target_pages);
    Ok(CompiledSelection {
        template_id,
        page_count: compiled.page_count,
        overflow_pages,
        fill_ratio: compiled.fill_ratio,
        trimmed,
        pdf: compiled.pdf,
        svg: compiled.svg,
        document_map,
    })
}

/// Build Typst source from library + selection + DB settings, compile PDF + document map.
pub fn render_selection(db: &Db, selection_id: &str, out_dir: &Path) -> Result<RenderOutput> {
    render_selection_with_options(db, selection_id, out_dir, false)
}

pub fn render_selection_with_options(
    db: &Db,
    selection_id: &str,
    out: &Path,
    no_trim: bool,
) -> Result<RenderOutput> {
    check_out_extension(out, "pdf")?;
    let compiled = compile_selection_with_options(db, selection_id, no_trim)?;

    let is_pdf_file = !out.is_dir()
        && out
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let (pdf_path, document_map_path) = if is_pdf_file {
        if let Some(parent) = out.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| Error::Render(e.to_string()))?;
            }
        }
        (out.to_path_buf(), out.with_extension("map.json"))
    } else {
        fs::create_dir_all(out).map_err(|e| Error::Render(e.to_string()))?;
        (
            out.join(format!("{selection_id}.pdf").replace('/', "_")),
            out.join(format!("{selection_id}.map.json").replace('/', "_")),
        )
    };
    fs::write(&pdf_path, &compiled.pdf).map_err(|e| Error::Render(e.to_string()))?;
    let pdf_sha256 = sha256_hex(&compiled.pdf);

    let map_json = serde_json::to_string_pretty(&compiled.document_map)
        .map_err(|e| Error::Render(e.to_string()))?;
    fs::write(&document_map_path, map_json).map_err(|e| Error::Render(e.to_string()))?;

    let render_id = format!("render/{selection_id}");
    db.record_render(
        &render_id,
        selection_id,
        &compiled.template_id,
        &pdf_path.to_string_lossy(),
        Some(compiled.page_count as i64),
        &pdf_sha256,
    )?;

    Ok(RenderOutput {
        render_id,
        pdf_path,
        page_count: compiled.page_count,
        overflow_pages: compiled.overflow_pages,
        fill_ratio: compiled.fill_ratio,
        trimmed: compiled.trimmed,
        pdf_bytes: compiled.pdf.len(),
        pdf_sha256,
        document_map: compiled.document_map,
        document_map_path,
        svg: compiled.svg,
    })
}

/// Compile a selection to PDF and write directly to `dest_pdf` without polluting the `render` table.
pub fn render_to_pdf_file(db: &Db, selection_id: &str, dest_pdf: &Path) -> Result<usize> {
    render_to_pdf_file_with_options(db, selection_id, dest_pdf, false).map(|r| r.page_count)
}

pub fn render_to_pdf_file_with_options(
    db: &Db,
    selection_id: &str,
    dest_pdf: &Path,
    no_trim: bool,
) -> Result<FitReport> {
    let compiled = compile_selection_with_options(db, selection_id, no_trim)?;
    if let Some(parent) = dest_pdf.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| Error::Render(e.to_string()))?;
        }
    }
    fs::write(dest_pdf, &compiled.pdf).map_err(|e| Error::Render(e.to_string()))?;
    record_export(
        db,
        selection_id,
        dest_pdf,
        &sha256_hex(&compiled.pdf),
        "pdf",
    )?;
    Ok(FitReport {
        page_count: compiled.page_count,
        overflow_pages: compiled.overflow_pages,
        fill_ratio: compiled.fill_ratio,
        trimmed: compiled.trimmed,
        added: Vec::new(),
    })
}

pub fn preview_docx(db: &Db, selection_id: &str) -> Result<DocxPreview> {
    load_docx(db, selection_id).map(|(preview, _)| preview)
}

pub fn render_docx_selection(db: &Db, selection_id: &str, out: &Path) -> Result<DocxRenderOutput> {
    check_out_extension(out, "docx")?;
    let is_docx_file = !out.is_dir()
        && out
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("docx"));
    let docx_path = if is_docx_file {
        if let Some(parent) = out.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| Error::Render(e.to_string()))?;
            }
        }
        out.to_path_buf()
    } else {
        fs::create_dir_all(out).map_err(|e| Error::Render(e.to_string()))?;
        let filename = format!("{}.docx", selection_id.replace(['/', '\\', ':'], "_"));
        out.join(filename)
    };
    let (docx_bytes, document_map) = render_to_docx_file(db, selection_id, &docx_path)?;
    let raw = fs::read(&docx_path).map_err(|e| Error::Render(e.to_string()))?;
    let docx_sha256 = sha256_hex(&raw);

    let render_id = format!("render/{selection_id}:docx");
    db.record_render(
        &render_id,
        selection_id,
        "docx",
        &docx_path.to_string_lossy(),
        None,
        &docx_sha256,
    )?;

    Ok(DocxRenderOutput {
        render_id,
        docx_path,
        docx_bytes,
        docx_sha256,
        document_map,
    })
}

pub fn render_to_docx_file(
    db: &Db,
    selection_id: &str,
    path: &Path,
) -> Result<(usize, Vec<DocumentBlock>)> {
    let (preview, settings) = load_docx(db, selection_id)?;
    let bytes = docx::write_docx(path, &preview.paragraphs, &settings, preview.style.as_ref())?;
    record_export(
        db,
        selection_id,
        path,
        &sha256_hex(&fs::read(path).map_err(|e| Error::Render(e.to_string()))?),
        "docx",
    )?;
    Ok((bytes, preview.document_map))
}

pub(crate) fn load_docx(
    db: &Db,
    selection_id: &str,
) -> Result<(DocxPreview, ablebase_core::models::RenderSettings)> {
    let mut settings = db.get_settings()?;
    let selection = db.get_selection(selection_id)?;
    let rule_ctx =
        ablebase_core::validate::RuleContext::load(db, &settings, &selection.presentation)?;
    rule_ctx
        .require_ok(db, &selection)
        .map_err(map_validation_render)?;
    if let Some(density) = selection.presentation.density {
        settings.render.density = density;
    }
    let doc = build_document(
        db,
        &load_profile(db),
        &selection.included,
        &selection.presentation,
        &settings,
    )?;
    let paragraphs = docx::emit_docx(&doc);
    let by_id: BTreeMap<_, _> = doc
        .document_map
        .into_iter()
        .map(|block| (block.id.clone(), block))
        .collect();
    let document_map = paragraphs
        .iter()
        .flat_map(|paragraph| &paragraph.runs)
        .filter_map(|run| {
            let mut block = by_id.get(run.block_id.as_ref()?)?.clone();
            block.text.clone_from(&run.text);
            Some(block)
        })
        .collect();
    if let Some(s) = &doc.style {
        settings.render.font_preset = if s.serif {
            ablebase_core::FontPreset::Serif
        } else {
            ablebase_core::FontPreset::Sans
        };
        settings.render.accent_color = s.color.clone();
    }
    let preview = DocxPreview {
        style: doc.style,
        paragraphs,
        document_map,
        page_target: selection.page_target,
        density: settings.render.density,
        font_preset: settings.render.font_preset,
        accent_color: settings.render.accent_color.clone(),
    };
    Ok((preview, settings.render))
}

pub fn evidence_digest(db: &Db, sel: &ablebase_core::Selection) -> Result<String> {
    let records = db
        .records()?
        .into_iter()
        .filter(|r| {
            r.id == "profile"
                || sel.included.entities.contains(&r.id)
                || sel.included.skills.contains(&r.id)
                || r.bullets
                    .iter()
                    .any(|b| sel.included.bullets.contains(&b.id))
        })
        .collect::<Vec<_>>();
    Ok(sha256_hex(
        &serde_json::to_vec(&records).map_err(|e| Error::Internal(e.to_string()))?,
    ))
}
pub fn record_export(db: &Db, id: &str, path: &Path, hash: &str, format: &str) -> Result<()> {
    let sel = db.get_selection(id)?;
    let key = ablebase_core::store::new_id();
    db.set_state("export",&key,&serde_json::json!({"id":key,"selection_id":id,"time":ablebase_core::timeutil::now_iso(),"draft_revision":sel.updated_at,"evidence":evidence_digest(db,&sel)?,"path":path,"format":format,"sha256":hash}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_extension_must_match_format() {
        assert!(check_out_extension(Path::new("x.docx"), "pdf").is_err());
        assert!(check_out_extension(Path::new("x.PDF"), "docx").is_err());
        assert!(check_out_extension(Path::new("x.pdf"), "pdf").is_ok());
        assert!(check_out_extension(Path::new("x.DOCX"), "docx").is_ok());
        // Directories and non-document extensions stay output directories.
        assert!(check_out_extension(Path::new("output"), "docx").is_ok());
        assert!(check_out_extension(Path::new("out.v2"), "pdf").is_ok());
        let dir = std::env::temp_dir().join(format!("ab-out-ext-{}.docx", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let res = check_out_extension(&dir, "pdf");
        fs::remove_dir_all(&dir).unwrap();
        assert!(res.is_ok(), "existing directory is accepted");
    }
}
