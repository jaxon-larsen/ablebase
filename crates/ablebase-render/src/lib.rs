//! Resume rendering to PDF and editable Word documents.

mod docx;

pub use docx::{DocxPreview, Paragraph, ParagraphKind, TextRun};

use docx::{ParagraphKind as WordKind, WordBody};

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use ablebase_core::error::{Error, Result};
use ablebase_core::models::{
    is_valid_hex_color, Award, Certification, Class, Density, DocumentBlock, Education, Experience,
    FontPreset, Included, LibrarySettings, PaperSize, PresentationOverrides, PresentationSettings,
    Profile, Project, RenderSettings, ScoreResult, SkillLinkMode,
};
use ablebase_core::presentation::{
    is_hidden, resolve_section_order, resolve_section_title, resolve_show_project_type,
    resolve_skill_heading, resolve_text, SKILL_HEADINGS,
};
use ablebase_core::timeutil::now_iso;
use ablebase_core::Db;
use serde::Serialize;
use sha2::{Digest, Sha256};
use typst_as_lib::conversions::IntoFileId;
use typst_as_lib::file_resolver::FileResolver;
use typst_as_lib::typst_kit_options::TypstKitFontOptions;
use typst_as_lib::TypstEngine;
use typst_layout::PagedDocument;
use typst_library::diag::{FileError, FileResult};
use typst_library::foundations::Bytes;
use typst_library::layout::{Frame, FrameItem};
use typst_syntax::{FileId, Source};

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

#[derive(Debug, Clone, Serialize)]
pub struct FitReport {
    pub page_count: usize,
    pub overflow_pages: usize,
    pub fill_ratio: Option<f32>,
    pub trimmed: Vec<String>,
    pub added: Vec<String>,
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

/// Build Typst source from library + selection + DB settings, compile PDF + document map.
pub fn render_selection(db: &Db, selection_id: &str, out_dir: &Path) -> Result<RenderOutput> {
    render_selection_with_options(db, selection_id, out_dir, false)
}

pub fn render_selection_with_options(
    db: &Db,
    selection_id: &str,
    out_dir: &Path,
    no_trim: bool,
) -> Result<RenderOutput> {
    let compiled = compile_selection_with_options(db, selection_id, no_trim)?;

    fs::create_dir_all(out_dir).map_err(|e| Error::Render(e.to_string()))?;
    let pdf_path = out_dir.join(format!("{selection_id}.pdf").replace('/', "_"));
    fs::write(&pdf_path, &compiled.pdf).map_err(|e| Error::Render(e.to_string()))?;
    let pdf_sha256 = sha256_hex(&compiled.pdf);

    let document_map_path = out_dir.join(format!("{selection_id}.map.json").replace('/', "_"));
    let map_json = serde_json::to_string_pretty(&compiled.document_map)
        .map_err(|e| Error::Render(e.to_string()))?;
    fs::write(&document_map_path, map_json).map_err(|e| Error::Render(e.to_string()))?;

    let render_id = format!("render/{selection_id}");
    let created = now_iso();
    db.conn()
        .execute(
            "INSERT INTO render (id, selection_id, template_id, pdf_path, page_count, typst_hash, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(id) DO UPDATE SET
               pdf_path=excluded.pdf_path, page_count=excluded.page_count, typst_hash=excluded.typst_hash,
               created_at=excluded.created_at",
            rusqlite::params![
                render_id,
                selection_id,
                compiled.template_id,
                pdf_path.to_string_lossy().to_string(),
                compiled.page_count as i64,
                pdf_sha256,
                created
            ],
        )
        .map_err(Error::from)?;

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

pub fn render_docx_selection(
    db: &Db,
    selection_id: &str,
    out_dir: &Path,
) -> Result<DocxRenderOutput> {
    fs::create_dir_all(out_dir).map_err(|e| Error::Render(e.to_string()))?;
    let filename = format!("{}.docx", selection_id.replace(['/', '\\', ':'], "_"));
    let docx_path = out_dir.join(filename);
    let (docx_bytes, document_map) = render_to_docx_file(db, selection_id, &docx_path)?;
    let raw = fs::read(&docx_path).map_err(|e| Error::Render(e.to_string()))?;
    let docx_sha256 = sha256_hex(&raw);

    let render_id = format!("render/{selection_id}:docx");
    let created = now_iso();
    db.conn()
        .execute(
            "INSERT INTO render (id, selection_id, template_id, pdf_path, page_count, typst_hash, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(id) DO UPDATE SET
               pdf_path=excluded.pdf_path, page_count=excluded.page_count, typst_hash=excluded.typst_hash,
               created_at=excluded.created_at",
            rusqlite::params![
                render_id,
                selection_id,
                "docx",
                docx_path.to_string_lossy().to_string(),
                Option::<i64>::None,
                docx_sha256,
                created
            ],
        )
        .map_err(Error::from)?;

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
    let bytes = docx::write_docx(path, &preview.paragraphs, &settings)?;
    Ok((bytes, preview.document_map))
}

fn load_docx(db: &Db, selection_id: &str) -> Result<(DocxPreview, RenderSettings)> {
    let mut settings = db.get_settings()?;
    let selection = db.get_selection(selection_id)?;
    if settings.rules.enforce_rules {
        let val =
            ablebase_core::validate::validate_selection_record(db, &selection, &settings, false)?;
        if !val.ok {
            let msgs: Vec<&str> = val.errors.iter().map(|e| e.message.as_str()).collect();
            return Err(Error::Render(format!(
                "resume validation failed: {}",
                msgs.join("; ")
            )));
        }
    }
    if let Some(density) = selection.presentation.density {
        settings.render.density = density;
    }
    let mut blocks = Vec::new();
    let mut word = WordBody(Some(Vec::new()));
    build_typst(
        db,
        &load_profile(db),
        &selection.included,
        &selection.presentation,
        &settings,
        &mut blocks,
        &mut word,
    )?;
    let paragraphs = word.0.unwrap_or_default();
    let by_id: BTreeMap<_, _> = blocks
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
    let preview = DocxPreview {
        paragraphs,
        document_map,
        page_target: selection.page_target,
        density: settings.render.density,
        font_preset: settings.render.font_preset,
        accent_color: settings.render.accent_color.clone(),
    };
    Ok((preview, settings.render))
}

struct CompiledSelection {
    template_id: String,
    page_count: usize,
    overflow_pages: usize,
    fill_ratio: Option<f32>,
    trimmed: Vec<String>,
    pdf: Vec<u8>,
    svg: Option<String>,
    document_map: Vec<DocumentBlock>,
}

fn load_profile(db: &Db) -> Profile {
    db.get_profile().unwrap_or(Profile {
        id: "profile".into(),
        full_name: "Candidate".into(),
        headline: None,
        email: None,
        phone: None,
        location: None,
        links: serde_json::json!({}),
        summary: None,
        updated_at: now_iso(),
    })
}

fn effective_margin_y_pt(density: Density) -> f64 {
    match density {
        Density::Compact => 0.42 * 72.0,
        Density::Standard => 0.50 * 72.0,
        Density::Spacious => 0.65 * 72.0,
    }
}

fn prune_orphaned_entities(included: &mut Included) {
    let active_parents: HashSet<&str> = included
        .bullets
        .iter()
        .filter_map(|b| b.split(':').next())
        .collect();
    included.entities.retain(|id| {
        let needs_bullets = id.starts_with("experience/")
            || id.starts_with("projects/")
            || id.starts_with("project/");
        !needs_bullets || active_parents.contains(id.as_str())
    });
}

struct FitContext<'a> {
    db: &'a Db,
    profile: &'a Profile,
    presentation: &'a PresentationOverrides,
    settings: &'a LibrarySettings,
    target_pages: usize,
    margin_y_pt: f64,
}

fn compile_included_metrics(
    ctx: &FitContext<'_>,
    included: &Included,
    emit_outputs: bool,
) -> Result<(CompiledDoc, Vec<DocumentBlock>)> {
    let mut map = Vec::new();
    let source = build_typst(
        ctx.db,
        ctx.profile,
        included,
        ctx.presentation,
        ctx.settings,
        &mut map,
        &mut WordBody::default(),
    )?;
    let doc = compile_doc(&source, ctx.target_pages, ctx.margin_y_pt, emit_outputs)?;
    Ok((doc, map))
}

fn binary_search_fit_bullets(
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
        prune_orphaned_entities(&mut inc);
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

fn collect_active_selection_entities(
    included: &Included,
    presentation: &PresentationOverrides,
) -> HashSet<String> {
    let hidden: HashSet<&str> = presentation.hidden.iter().map(String::as_str).collect();
    let mut active: HashSet<String> = included
        .entities
        .iter()
        .filter(|id| !hidden.contains(id.as_str()))
        .cloned()
        .collect();
    for bref in &included.bullets {
        if hidden.contains(bref.as_str()) {
            continue;
        }
        if let Some(eid) = bref.split(':').next() {
            if !hidden.contains(eid) {
                active.insert(eid.to_string());
            }
        }
    }
    active
}

fn prune_orphaned_selection_skills(
    db: &Db,
    included: &mut Included,
    presentation: &PresentationOverrides,
    settings: &LibrarySettings,
) -> Vec<String> {
    if settings.rules.skill_link_mode != SkillLinkMode::Selection || included.skills.is_empty() {
        return Vec::new();
    }
    let active_entities = collect_active_selection_entities(included, presentation);
    let links = db.list_entity_links(None).unwrap_or_default();
    let pinned_entities: HashSet<&str> = presentation
        .pinned_entities
        .iter()
        .map(String::as_str)
        .collect();
    let mut dropped = Vec::new();
    included.skills.retain(|sid| {
        if pinned_entities.contains(sid.as_str()) {
            return true;
        }
        let linked = links.iter().any(|l| {
            (l.from_id == *sid && active_entities.contains(&l.to_id))
                || (l.to_id == *sid && active_entities.contains(&l.from_id))
        });
        if !linked {
            dropped.push(sid.clone());
        }
        linked
    });
    dropped
}

fn compile_selection_with_options(
    db: &Db,
    selection_id: &str,
    no_trim: bool,
) -> Result<CompiledSelection> {
    let settings = db.get_settings()?;
    let template_id = settings.render.template.clone();
    let sel = db.get_selection(selection_id)?;
    let profile = load_profile(db);
    let target_pages = sel.page_target.ceil().max(1.0) as usize;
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

    let (mut compiled, mut document_map) = compile_included_metrics(&ctx, &sel.included, true)?;

    let mut final_included = sel.included.clone();
    let mut trimmed = Vec::new();
    if compiled.page_count > target_pages {
        if no_trim {
            return Err(Error::Render(format!(
                "selection '{selection_id}' rendered {} pages, exceeding {target_pages}-page target with no_trim enabled",
                compiled.page_count
            )));
        }
        if !sel.included.bullets.is_empty() {
            let (mut fitted, mut dropped) = binary_search_fit_bullets(
                &ctx,
                &sel.included,
                &sel.presentation.pinned_bullets,
                10,
            );
            let orphaned_skills =
                prune_orphaned_selection_skills(db, &mut fitted, &sel.presentation, &settings);
            dropped.extend(orphaned_skills);
            if !dropped.is_empty() {
                trimmed = dropped;
                final_included = fitted;
                let (next_doc, next_map) = compile_included_metrics(&ctx, &final_included, true)?;
                compiled = next_doc;
                document_map = next_map;
            }
        }
    }

    if settings.rules.enforce_rules {
        let mut validated_sel = sel.clone();
        validated_sel.included = final_included;
        let val = ablebase_core::validate::validate_selection_record(
            db,
            &validated_sel,
            &settings,
            false,
        )?;
        if !val.ok {
            let msgs: Vec<&str> = val.errors.iter().map(|e| e.message.as_str()).collect();
            return Err(Error::Render(format!(
                "resume validation failed: {}",
                msgs.join("; ")
            )));
        }
    }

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

/// Bounded closed-loop PDF fitting step used by `build_resume` and CLI/JSON `pack`.
/// Trims overflow via O(log N) Typst passes (pruning orphaned entities) or fills headroom
/// from ranked remaining eligible candidates while respecting `LibrarySettings.rules`.
pub fn fit_selection_pdf(db: &Db, selection_id: &str, scores: &ScoreResult) -> Result<FitReport> {
    let settings = db.get_settings()?;
    let mut sel = db.get_selection(selection_id)?;
    let profile = load_profile(db);
    let target_pages = sel.page_target.ceil().max(1.0) as usize;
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

    let (mut doc, _) = compile_included_metrics(&ctx, &sel.included, false)?;

    let mut trimmed = Vec::new();
    let mut added = Vec::new();
    let mut changed = false;

    if doc.page_count > target_pages {
        // Order bullets by score descending so binary search keeps the highest-scoring prefix.
        let mut scored_bullets = sel.included.bullets.clone();
        scored_bullets.sort_by(|a, b| {
            let sa = scores.bullet_scores.get(a).copied().unwrap_or(0.0);
            let sb = scores.bullet_scores.get(b).copied().unwrap_or(0.0);
            sb.partial_cmp(&sa)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.cmp(b))
        });
        let mut ordered = sel.included.clone();
        ordered.bullets = scored_bullets;

        let (mut fitted, dropped) =
            binary_search_fit_bullets(&ctx, &ordered, &sel.presentation.pinned_bullets, 10);
        trimmed.extend(dropped);
        let (next_doc, _) = compile_included_metrics(&ctx, &fitted, false)?;
        doc = next_doc;

        // If still overflowing, trim trailing non-pinned entities (awards/certs/classes/pubs).
        if doc.page_count > target_pages {
            let pinned_ent: HashSet<&str> = sel
                .presentation
                .pinned_entities
                .iter()
                .map(String::as_str)
                .collect();
            let mut trailing: Vec<(String, f32)> = fitted
                .entities
                .iter()
                .filter(|id| {
                    !pinned_ent.contains(id.as_str())
                        && (id.starts_with("awards/")
                            || id.starts_with("award/")
                            || id.starts_with("certifications/")
                            || id.starts_with("certification/")
                            || id.starts_with("classes/")
                            || id.starts_with("class/")
                            || id.starts_with("publications/")
                            || id.starts_with("publication/"))
                })
                .map(|id| {
                    (
                        id.clone(),
                        scores.entity_scores.get(id).copied().unwrap_or(0.0),
                    )
                })
                .collect();
            trailing.sort_by(|a, b| {
                a.1.partial_cmp(&b.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.0.cmp(&a.0))
            });
            for (eid, _) in trailing.into_iter().take(6) {
                if doc.page_count <= target_pages {
                    break;
                }
                fitted.entities.retain(|x| x != &eid);
                trimmed.push(eid);
                if let Ok((next_doc, _)) = compile_included_metrics(&ctx, &fitted, false) {
                    doc = next_doc;
                }
            }
        }
        let orphaned_skills =
            prune_orphaned_selection_skills(db, &mut fitted, &sel.presentation, &settings);
        if !orphaned_skills.is_empty() {
            trimmed.extend(orphaned_skills);
            if let Ok((next_doc, _)) = compile_included_metrics(&ctx, &fitted, false) {
                doc = next_doc;
            }
        }
        sel.included = fitted;
        changed = !trimmed.is_empty();
    } else if doc.page_count <= target_pages && doc.fill_ratio.is_some_and(|r| r < 0.84) {
        // Headroom fill: add ranked remaining eligible bullets, then eligible rule-compliant skills.
        let existing_bullets: HashSet<String> = sel.included.bullets.iter().cloned().collect();
        let existing_skills: HashSet<String> = sel.included.skills.iter().cloned().collect();
        let hidden: HashSet<&str> = sel.presentation.hidden.iter().map(String::as_str).collect();

        let mut extra_bullets: Vec<(String, f32)> = scores
            .bullet_scores
            .iter()
            .filter(|(id, s)| {
                let parent_hidden = id.split(':').next().is_some_and(|eid| hidden.contains(eid));
                **s > 0.0
                    && !existing_bullets.contains(*id)
                    && !hidden.contains(id.as_str())
                    && !parent_hidden
            })
            .map(|(id, s)| (id.clone(), *s))
            .collect();
        extra_bullets.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        let candidate_bullets: Vec<String> = extra_bullets
            .into_iter()
            .take(12)
            .map(|(id, _)| id)
            .collect();

        let push_bullet = |base: &Included, bref: &str| -> Included {
            let mut next = base.clone();
            if let Some(eid) = bref.split(':').next() {
                if !next.entities.iter().any(|e| e == eid) {
                    next.entities.push(eid.to_string());
                }
            }
            next.bullets.push(bref.to_string());
            next
        };

        if !candidate_bullets.is_empty() {
            let mut lo = 0usize;
            let mut hi = candidate_bullets.len();
            let mut best = 0usize;
            let mut best_doc: Option<CompiledDoc> = None;
            let mut compiles = 0usize;
            while lo <= hi && compiles < 4 {
                let mid = lo + (hi - lo) / 2;
                if mid == 0 {
                    lo = 1;
                    continue;
                }
                let mut cand = sel.included.clone();
                for bref in candidate_bullets.iter().take(mid) {
                    cand = push_bullet(&cand, bref);
                }
                compiles += 1;
                if let Ok((d, _)) = compile_included_metrics(&ctx, &cand, false) {
                    if d.page_count <= target_pages {
                        best = mid;
                        best_doc = Some(d);
                        lo = mid + 1;
                        continue;
                    }
                }
                hi = mid - 1;
            }
            if let Some(next_doc) = best_doc {
                for bref in candidate_bullets.iter().take(best) {
                    sel.included = push_bullet(&sel.included, bref);
                    added.push(bref.clone());
                }
                doc = next_doc;
                changed = true;
            }
            let skip_to = if lo > hi && best < candidate_bullets.len() {
                best + 1
            } else {
                best
            };
            for bref in candidate_bullets.iter().skip(skip_to) {
                if compiles >= 8 {
                    break;
                }
                let cand = push_bullet(&sel.included, bref);
                compiles += 1;
                if let Ok((next_doc, _)) = compile_included_metrics(&ctx, &cand, false) {
                    if next_doc.page_count <= target_pages {
                        doc = next_doc;
                        sel.included = cand;
                        added.push(bref.clone());
                        changed = true;
                    }
                }
            }
        }

        // Fill remaining space with skill chips independently of bullet overflows, obeying all rules.
        let mut skill_heading_counts: HashMap<String, usize> = HashMap::new();
        let mut existing_skill_objs = Vec::new();
        for sid in &sel.included.skills {
            if let Ok(sk) = db.get_skill(sid) {
                let h = resolve_skill_heading(&sk, &sel.presentation, &settings.presentation);
                *skill_heading_counts.entry(h).or_insert(0) += 1;
                existing_skill_objs.push(sk);
            }
        }
        let allowed_targets: Option<HashSet<String>> = match settings.rules.skill_link_mode {
            SkillLinkMode::Off => None,
            SkillLinkMode::Library => Some(ablebase_core::validate::non_excluded_evidence_ids(db)?),
            SkillLinkMode::Selection => Some(collect_active_selection_entities(
                &sel.included,
                &sel.presentation,
            )),
        };
        let links = if allowed_targets.is_some() {
            db.list_entity_links(None).unwrap_or_default()
        } else {
            Vec::new()
        };

        let mut extra_skills: Vec<(String, f32)> = scores
            .skill_scores
            .iter()
            .filter(|(id, s)| {
                **s > 0.0 && !existing_skills.contains(*id) && !hidden.contains(id.as_str())
            })
            .map(|(id, s)| (id.clone(), *s))
            .collect();
        extra_skills.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });

        let mut eligible_skills = Vec::new();
        for (sid, _) in extra_skills {
            let Ok(sk) = db.get_skill(&sid) else {
                continue;
            };
            if sk.exclude {
                continue;
            }
            if let Some(ref targets) = allowed_targets {
                let linked = links.iter().any(|l| {
                    (l.from_id == sid && targets.contains(&l.to_id))
                        || (l.to_id == sid && targets.contains(&l.from_id))
                });
                if !linked {
                    continue;
                }
            }
            if settings.rules.detect_duplicate_skills
                && existing_skill_objs.iter().any(|existing| {
                    ablebase_core::validate::skills_conflict(
                        &sk,
                        existing,
                        &settings.scoring.aliases,
                    )
                })
            {
                continue;
            }
            let h = resolve_skill_heading(&sk, &sel.presentation, &settings.presentation);
            if let Some(max) = settings.rules.max_skills_per_heading {
                if skill_heading_counts.get(&h).copied().unwrap_or(0) >= max {
                    continue;
                }
            }
            *skill_heading_counts.entry(h).or_insert(0) += 1;
            existing_skill_objs.push(sk);
            eligible_skills.push(sid);
        }

        if !eligible_skills.is_empty() && doc.page_count <= target_pages {
            let mut lo = 0usize;
            let mut hi = eligible_skills.len();
            let mut best = 0usize;
            let mut best_doc: Option<CompiledDoc> = None;
            let mut compiles = 0usize;
            while lo <= hi && compiles < 6 {
                let mid = lo + (hi - lo) / 2;
                if mid == 0 {
                    lo = 1;
                    continue;
                }
                let mut cand = sel.included.clone();
                cand.skills
                    .extend(eligible_skills.iter().take(mid).cloned());
                compiles += 1;
                if let Ok((d, _)) = compile_included_metrics(&ctx, &cand, false) {
                    if d.page_count <= target_pages {
                        best = mid;
                        best_doc = Some(d);
                        lo = mid + 1;
                        continue;
                    }
                }
                hi = mid - 1;
            }
            if let Some(next_doc) = best_doc {
                for sid in eligible_skills.into_iter().take(best) {
                    sel.included.skills.push(sid.clone());
                    added.push(sid);
                }
                doc = next_doc;
                changed = true;
            }
        }
    }

    if settings.rules.enforce_rules {
        let val = ablebase_core::validate::validate_selection_record(db, &sel, &settings, false)?;
        if !val.ok {
            let msgs: Vec<&str> = val.errors.iter().map(|e| e.message.as_str()).collect();
            return Err(Error::Render(format!(
                "resume validation failed: {}",
                msgs.join("; ")
            )));
        }
    }

    if changed {
        db.upsert_selection(sel)?;
    }

    let overflow_pages = doc.page_count.saturating_sub(target_pages);
    Ok(FitReport {
        page_count: doc.page_count,
        overflow_pages,
        fill_ratio: doc.fill_ratio,
        trimmed,
        added,
    })
}

struct CompiledDoc {
    page_count: usize,
    fill_ratio: Option<f32>,
    pdf: Vec<u8>,
    svg: Option<String>,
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

struct CachedTypst {
    lock: Mutex<()>,
    main_id: FileId,
    slot: Arc<RwLock<Source>>,
    engine: TypstEngine,
}

fn cached_typst() -> &'static CachedTypst {
    static ENGINE: OnceLock<CachedTypst> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let main_id = "main.typ".into_file_id();
        let slot = Arc::new(RwLock::new(Source::new(main_id, String::new())));
        let engine = TypstEngine::builder()
            .add_file_resolver(DynamicMainResolver {
                main_id,
                slot: Arc::clone(&slot),
            })
            .search_fonts_with(
                TypstKitFontOptions::default()
                    .include_system_fonts(true)
                    .include_embedded_fonts(true),
            )
            .build();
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

fn compile_doc(
    source: &str,
    target_pages: usize,
    margin_y_pt: f64,
    emit_outputs: bool,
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
    let (pdf, svg) = if emit_outputs {
        let pdf = typst_pdf::pdf(&doc, &Default::default())
            .map_err(|e| Error::Render(format!("pdf export failed: {e:?}")))?;
        let svg = if !doc.pages().is_empty() {
            let pages_svg: Vec<String> = doc
                .pages()
                .iter()
                .map(|p| typst_svg::svg(p, &Default::default()))
                .collect();
            Some(pages_svg.join("\n<!-- PAGE_BREAK -->\n"))
        } else {
            None
        };
        (pdf, svg)
    } else {
        (Vec::new(), None)
    };
    Ok(CompiledDoc {
        page_count,
        fill_ratio,
        pdf,
        svg,
    })
}

fn escape_typst(s: &str) -> String {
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

fn escape_typst_string(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn typst_link(url: &str, label: &str) -> String {
    format!(
        "#link(\"{}\")[{}]",
        escape_typst_string(url),
        escape_typst(label)
    )
}

fn format_month_year(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    let low = t.to_lowercase();
    if low == "present" || low == "current" {
        return "Present".into();
    }
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    if let Some((y, m)) = t.split_once('-') {
        if let Ok(mi) = m.parse::<usize>() {
            if (1..=12).contains(&mi) {
                return format!("{} {}", months[mi - 1], y);
            }
        }
    }
    t.to_string()
}

fn format_range(start: &Option<String>, end: &Option<String>) -> String {
    let s = start.as_deref().map(format_month_year).unwrap_or_default();
    let e = end.as_deref().map(format_month_year).unwrap_or_default();
    match (s.is_empty(), e.is_empty()) {
        (true, true) => String::new(),
        (false, true) => s,
        (true, false) => e,
        (false, false) => format!("{s} – {e}"),
    }
}

fn contact_line(profile: &Profile) -> String {
    let mut parts = Vec::new();
    if let Some(e) = &profile.email {
        parts.push(escape_typst(e));
    }
    if let Some(p) = &profile.phone {
        parts.push(escape_typst(p));
    }
    if let Some(l) = &profile.location {
        parts.push(escape_typst(l));
    }
    parts.join(" $dot$ ")
}

fn profile_links(profile: &Profile) -> Vec<(String, &str)> {
    let mut parts = Vec::new();
    if let Some(obj) = profile.links.as_object() {
        let order = [
            ("website", "Portfolio"),
            ("portfolio", "Portfolio"),
            ("github", "GitHub"),
            ("linkedin", "LinkedIn"),
        ];
        let mut seen = std::collections::HashSet::new();
        for (key, label) in order {
            if let Some(url) = obj.get(key).and_then(|v| v.as_str()) {
                if !url.is_empty() && seen.insert(label) {
                    parts.push((label.to_owned(), url));
                }
            }
        }
        for (k, v) in obj {
            if ["website", "portfolio", "github", "linkedin"].contains(&k.as_str()) {
                continue;
            }
            if let Some(url) = v.as_str() {
                if !url.is_empty() {
                    let mut chars = k.chars();
                    let Some(first) = chars.next() else {
                        continue;
                    };
                    let label = format!("{}{}", first.to_uppercase(), chars.as_str());
                    parts.push((label, url));
                }
            }
        }
    }
    parts
}

fn bullets_for(
    included: &Included,
    entity_id: &str,
    db: &Db,
    presentation: &PresentationOverrides,
    map: &mut Vec<DocumentBlock>,
    section: &str,
) -> Vec<DocumentBlock> {
    let mut refs: Vec<_> = included
        .bullets
        .iter()
        .filter(|b| b.starts_with(&format!("{entity_id}:")))
        .cloned()
        .collect();
    refs.sort_by_key(|b| {
        b.split(':')
            .nth(1)
            .and_then(|p| p.parse::<i64>().ok())
            .unwrap_or(0)
    });
    let Ok(all) = db.list_bullets(Some(entity_id)) else {
        return vec![];
    };
    refs.into_iter()
        .filter_map(|bref| {
            if is_hidden(presentation, &bref) {
                return None;
            }
            let pos: i64 = bref.split(':').nth(1).and_then(|p| p.parse().ok())?;
            let b = all.iter().find(|b| b.position == pos)?;
            let text = resolve_text(presentation, &bref, &b.text).to_string();
            let block = DocumentBlock {
                id: bref,
                kind: "bullet".into(),
                section: section.into(),
                text,
            };
            map.push(block.clone());
            Some(block)
        })
        .collect()
}

fn sort_key_present_last(end: &Option<String>) -> (u8, String) {
    match end.as_deref().map(|s| s.to_lowercase()) {
        Some(s) if s == "present" || s == "current" => (0, String::new()),
        Some(s) => (1, s),
        None => (2, String::new()),
    }
}

fn push_block(map: &mut Vec<DocumentBlock>, id: &str, kind: &str, section: &str, text: &str) {
    map.push(DocumentBlock {
        id: id.into(),
        kind: kind.into(),
        section: section.into(),
        text: text.into(),
    });
}

fn build_typst(
    db: &Db,
    profile: &Profile,
    included: &Included,
    presentation: &PresentationOverrides,
    settings: &LibrarySettings,
    map: &mut Vec<DocumentBlock>,
    word: &mut WordBody,
) -> Result<String> {
    let prefs = &settings.presentation;
    let render = &settings.render;

    let paper = match render.paper_size {
        PaperSize::UsLetter => "us-letter",
        PaperSize::A4 => "a4",
    };
    let (body_size, name_size, margin_x, margin_y) =
        match presentation.density.unwrap_or(render.density) {
            Density::Compact => ("9.5pt", "18.5pt", "0.45in", "0.42in"),
            Density::Standard => ("10.5pt", "20pt", "0.6in", "0.5in"),
            Density::Spacious => ("11pt", "21pt", "0.75in", "0.65in"),
        };
    let font_stack = match render.font_preset {
        FontPreset::Sans => r#"("Liberation Sans", "Arial")"#,
        FontPreset::Serif => r#"("Libertinus Serif", "Georgia", "Times New Roman")"#,
    };
    let accent = if is_valid_hex_color(render.accent_color.trim()) {
        render.accent_color.trim()
    } else {
        "#0B57D0"
    };

    let mut out = format!(
        r##"// Default resume layout
#let body-size = {body_size}
#let name-size = {name_size}

#set page(paper: "{paper}", margin: (x: {margin_x}, top: {margin_y}, bottom: {margin_y}))
#set text(font: {font_stack}, size: body-size, fill: rgb("#111111"), lang: "en")
#set par(leading: 0.42em, spacing: 0.48em, justify: false)
#set list(indent: 0.9em, body-indent: 0.45em, tight: false, spacing: 0.72em)

#let link-blue = rgb("{accent}")
"##
    );
    out.push_str(
        r##"#show link: it => {
  if type(it.dest) == str and it.dest.starts-with("block:") {
    set text(fill: rgb("#111111"))
    it
  } else {
    set text(fill: link-blue)
    underline(it)
  }
}

#let block-link(id, body) = link("block:" + id, body)

#let resume-header(name, contact, links) = {
  grid(columns: (1fr, auto), column-gutter: 18pt, align: (left, right),
    [
      #text(size: name-size, weight: "bold")[#name]
      #v(3pt)
      #text(size: 10pt)[#contact]
    ],
    [#text(size: 10pt)[#links]])
  v(6pt)
}

#let section-heading(title) = {
  v(6pt, weak: false)
  block(above: 7pt, below: 4pt, sticky: true)[
    #text(size: 12pt, weight: "bold")[#upper(title)]
    #v(1.5pt)
    #line(length: 100%, stroke: 0.5pt + rgb("#666666"))
  ]
  v(2pt, weak: false)
}

#let role-item(title, org, location, dates, bullets, id: "") = {
  block(width: 100%, breakable: true, above: 3pt, below: 4pt)[
    #block(sticky: true, above: 0pt, below: 0pt)[
      #grid(columns: (1fr, auto), column-gutter: 10pt,
        [*#if id != "" { block-link(id, title) } else { title }*], [#dates])
      #v(1.5pt)
      #emph[#org]#if location != "" [ · #location ]
      #v(6pt)
    ]
    #if bullets != () [
      #list(..bullets)
    ]
  ]
  v(4pt, weak: false)
}

#let project-item(name, stack, dates, bullets, links, id: "") = {
  block(width: 100%, breakable: true, above: 3pt, below: 4pt)[
    #block(sticky: true, above: 0pt, below: 0pt)[
      #grid(columns: (1fr, auto), column-gutter: 10pt,
        [*#if id != "" { block-link(id, name) } else { name }*], [#dates])
      #if links != [] [ #links ]
      #if stack != "" [
        #v(1.5pt)
        #emph[#stack]
      ]
      #v(6pt)
    ]
    #if bullets != () [
      #list(..bullets)
    ]
  ]
  v(4pt, weak: false)
}

#let skills-row(category, skills) = {
  grid(columns: (9.5em, 1fr), column-gutter: 8pt,
    [*#category:*], [#skills])
  v(2.5pt)
}

"##,
    );

    let display_name = resolve_text(presentation, "profile", &profile.full_name).to_string();
    let name = escape_typst(&display_name.to_uppercase());
    let contact = contact_line(profile);
    let profile_links = profile_links(profile);
    let links = profile_links
        .iter()
        .map(|(label, url)| typst_link(url, label))
        .collect::<Vec<_>>()
        .join(" $dot$ ");
    out.push_str(&format!(
        "#resume-header([{name}], [{contact}], [{links}])\n\n"
    ));
    push_block(map, "profile", "header", "header", &display_name);
    if word.0.is_some() {
        word.text(WordKind::Title, &display_name, Some("profile"));
        word.text(
            WordKind::Contact,
            &join_parts(&[
                profile.email.as_deref(),
                profile.phone.as_deref(),
                profile.location.as_deref(),
            ]),
            None,
        );
        word.line(
            WordKind::Contact,
            separated_runs(
                profile_links
                    .iter()
                    .map(|(label, url)| TextRun::link(label, url)),
                " · ",
            ),
        );
    }

    let order = resolve_section_order(presentation, prefs);

    for section in &order {
        match section.as_str() {
            "education" => {
                write_education_section(db, included, presentation, prefs, &mut out, map, word)?
            }
            "skills" => {
                write_skills_section(db, included, presentation, prefs, &mut out, map, word)?
            }
            "experience" => {
                write_experience_section(db, included, presentation, prefs, &mut out, map, word)?
            }
            "projects" => {
                write_projects_section(db, included, presentation, prefs, &mut out, map, word)?
            }
            "publications" => {
                write_publications_section(db, included, presentation, prefs, &mut out, map, word)?
            }
            "certifications" => {
                write_certs_section(db, included, presentation, prefs, &mut out, map, word)?
            }
            "awards" => {
                write_awards_section(db, included, presentation, prefs, &mut out, map, word)?
            }
            "classes" => {
                write_classes_section(db, included, presentation, prefs, &mut out, map, word)?
            }
            _ => {}
        }
    }

    Ok(out)
}

fn emit_section_heading(
    section: &str,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
    word: &mut WordBody,
) {
    let title = resolve_section_title(section, prefs);
    out.push_str(&format!(
        "#section-heading(\"{}\")\n\n",
        escape_typst_string(&title)
    ));
    let id = format!("section/{section}");
    push_block(map, &id, "section", section, &title);
    word.text(WordKind::Heading, &title, Some(&id));
}

fn join_parts(parts: &[Option<&str>]) -> String {
    parts
        .iter()
        .flatten()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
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

fn word_bullets(word: &mut WordBody, bullets: &[DocumentBlock]) {
    for block in bullets {
        word.text(WordKind::Bullet, &block.text, Some(&block.id));
    }
}

fn typst_bullets(bullets: &[DocumentBlock]) -> String {
    bullets
        .iter()
        .map(|block| {
            format!(
                "[#block-link(\"{}\", [{}])]",
                escape_typst_string(&block.id),
                escape_typst(&block.text)
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn write_education_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
    word: &mut WordBody,
) -> Result<()> {
    let edu: Vec<Education> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("education/"))
        .filter(|id| !is_hidden(presentation, id))
        .filter_map(|id| db.get_education(id).ok())
        .collect();
    if edu.is_empty() {
        return Ok(());
    }
    emit_section_heading("education", prefs, out, map, word);
    for e in &edu {
        let inst = resolve_text(presentation, &e.id, &e.institution);
        push_block(map, &e.id, "entity", "education", inst);
        write_education(out, e, inst, prefs.show_gpa);
        if word.0.is_some() {
            let dates = join_parts(&[e.location.as_deref(), e.graduation.as_deref()]);
            let mut title = vec![TextRun::new(inst, Some(&e.id))];
            if !dates.is_empty() {
                title.push(TextRun::new(&format!(" · {dates}"), None));
            }
            let degree = e.degree.as_deref().filter(|value| !value.trim().is_empty());
            let minor = e.minor.as_ref().map(|minor| format!("Minor in {minor}"));
            let gpa = prefs
                .show_gpa
                .then(|| e.gpa.as_ref().map(|gpa| format!("GPA: {gpa}")))
                .flatten();
            let details = join_parts(&[degree, minor.as_deref(), gpa.as_deref()]);
            word.line(
                if details.is_empty() {
                    WordKind::Body
                } else {
                    WordKind::Entry
                },
                title,
            );
            word.text(WordKind::Detail, &details, None);
        }
    }
    Ok(())
}

fn emit_skills_row(
    out: &mut String,
    heading: &str,
    names: &[(String, String)],
    word: &mut WordBody,
) {
    let joined = names
        .iter()
        .map(|(sid, n)| {
            format!(
                "#block-link(\"{}\", [{}])",
                escape_typst_string(sid),
                escape_typst(n)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    out.push_str(&format!(
        "#skills-row(\"{}\", [{joined}])\n",
        escape_typst_string(heading)
    ));
    if word.0.is_some() {
        let mut runs = vec![TextRun::new(&format!("{heading}: "), None)];
        runs.extend(separated_runs(
            names.iter().map(|(id, name)| TextRun::new(name, Some(id))),
            ", ",
        ));
        word.line(WordKind::Body, runs);
    }
}

fn collect_section_ids(
    included: &Included,
    prefixes: &[&str],
    presentation: &PresentationOverrides,
) -> Vec<String> {
    let mut ids: Vec<String> = included
        .bullets
        .iter()
        .filter_map(|b| b.split(':').next().map(str::to_string))
        .chain(included.entities.iter().cloned())
        .filter(|id| prefixes.iter().any(|p| id.starts_with(p)))
        .collect();
    ids.sort();
    ids.dedup();
    ids.into_iter()
        .filter(|id| !is_hidden(presentation, id))
        .collect()
}

fn write_credential_line(
    out: &mut String,
    id: &str,
    name: &str,
    issuer: Option<&str>,
    date: Option<&str>,
    word: &mut WordBody,
) {
    let issuer_suffix = issuer
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| format!(" — {v}"));
    let date_suffix = date
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| format!(" ({})", format_month_year(v)));

    let mut line = format!(
        "#block-link(\"{}\", [{}])",
        escape_typst_string(id),
        escape_typst(name)
    );
    if let Some(iss) = &issuer_suffix {
        line.push_str(&escape_typst(iss));
    }
    if let Some(d) = &date_suffix {
        line.push_str(&escape_typst(d));
    }
    out.push_str(&format!("#text(size: 10pt)[{line}]\\\n"));
    if word.0.is_some() {
        let mut runs = vec![TextRun::new(name, Some(id))];
        if let Some(iss) = issuer_suffix {
            runs.push(TextRun::new(&iss, None));
        }
        if let Some(d) = date_suffix {
            runs.push(TextRun::new(&d, None));
        }
        word.line(WordKind::Body, runs);
    }
}

fn write_skills_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
    word: &mut WordBody,
) -> Result<()> {
    if included.skills.is_empty() {
        return Ok(());
    }
    emit_section_heading("skills", prefs, out, map, word);

    let allowed: Vec<String> = if prefs.skill_headings.is_empty() {
        SKILL_HEADINGS.iter().map(|s| (*s).to_string()).collect()
    } else {
        prefs.skill_headings.clone()
    };

    let mut by_cat: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for sid in &included.skills {
        if is_hidden(presentation, sid) {
            continue;
        }
        if let Ok(s) = db.get_skill(sid) {
            let heading = resolve_skill_heading(&s, presentation, prefs);
            let display = resolve_text(presentation, sid, &s.name).to_string();
            map.push(DocumentBlock {
                id: sid.clone(),
                kind: "skill".into(),
                section: "skills".into(),
                text: display.clone(),
            });
            by_cat
                .entry(heading)
                .or_default()
                .push((sid.clone(), display));
        }
    }

    // Emit in canonical heading order, then any extras.
    for cat in &allowed {
        if let Some(names) = by_cat.remove(cat) {
            emit_skills_row(out, cat, &names, word);
        }
    }
    for (cat, names) in &by_cat {
        emit_skills_row(out, cat, names, word);
    }
    out.push('\n');
    Ok(())
}

fn write_experience_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
    word: &mut WordBody,
) -> Result<()> {
    let exp_ids = collect_section_ids(included, &["experience/"], presentation);
    let mut experiences: Vec<_> = exp_ids
        .into_iter()
        .filter_map(|id| {
            let e = db.get_experience(&id).ok()?;
            let bullets = bullets_for(included, &id, db, presentation, map, "experience");
            if bullets.is_empty() {
                return None;
            }
            Some((e, bullets))
        })
        .collect();
    experiences.sort_by(|a, b| {
        sort_key_present_last(&a.0.end_date)
            .cmp(&sort_key_present_last(&b.0.end_date))
            .then_with(|| b.0.start_date.cmp(&a.0.start_date))
    });

    if experiences.is_empty() {
        return Ok(());
    }
    emit_section_heading("experience", prefs, out, map, word);
    for (e, bullets) in &experiences {
        let title = resolve_text(presentation, &e.id, &e.title).to_string();
        push_block(map, &e.id, "entity", "experience", &title);
        write_experience(out, e, &title, bullets, word);
    }
    Ok(())
}

fn write_projects_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
    word: &mut WordBody,
) -> Result<()> {
    let show_project_type = resolve_show_project_type(presentation, prefs);
    let proj_ids = collect_section_ids(included, &["projects/", "project/"], presentation);
    let mut projects: Vec<_> = proj_ids
        .into_iter()
        .filter_map(|id| {
            let p = db.get_project(&id).ok()?;
            let bullets = bullets_for(included, &id, db, presentation, map, "projects");
            if bullets.is_empty() {
                return None;
            }
            Some((p, bullets))
        })
        .collect();
    projects.sort_by(|a, b| b.0.date.cmp(&a.0.date));

    if projects.is_empty() {
        return Ok(());
    }
    emit_section_heading("projects", prefs, out, map, word);
    for (p, bullets) in &projects {
        let name = resolve_text(presentation, &p.id, &p.name).to_string();
        push_block(map, &p.id, "entity", "projects", &name);
        write_project(out, p, &name, bullets, show_project_type, word);
    }
    Ok(())
}

fn write_certs_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
    word: &mut WordBody,
) -> Result<()> {
    let certs: Vec<Certification> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("certifications/") || id.starts_with("certification/"))
        .filter(|id| !is_hidden(presentation, id))
        .filter_map(|id| db.get_certification(id).ok())
        .collect();
    if certs.is_empty() {
        return Ok(());
    }
    emit_section_heading("certifications", prefs, out, map, word);
    for c in &certs {
        let name = resolve_text(presentation, &c.id, &c.name).to_string();
        push_block(map, &c.id, "entity", "certifications", &name);
        write_credential_line(
            out,
            &c.id,
            &name,
            c.issuer.as_deref(),
            c.date.as_deref(),
            word,
        );
    }
    out.push('\n');
    Ok(())
}

fn write_publications_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
    word: &mut WordBody,
) -> Result<()> {
    let pub_ids = collect_section_ids(included, &["publications/", "publication/"], presentation);
    let mut pubs: Vec<_> = pub_ids
        .into_iter()
        .filter_map(|id| {
            let p = db.get_publication(&id).ok()?;
            let bullets = bullets_for(included, &id, db, presentation, map, "publications");
            Some((p, bullets))
        })
        .collect();
    pubs.sort_by(|a, b| b.0.date.cmp(&a.0.date));

    if pubs.is_empty() {
        return Ok(());
    }
    emit_section_heading("publications", prefs, out, map, word);
    for (p, bullets) in &pubs {
        let title = resolve_text(presentation, &p.id, &p.title).to_string();
        push_block(map, &p.id, "entity", "publications", &title);
        let venue = p.venue.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let dates = p
            .date
            .as_deref()
            .map(format_month_year)
            .filter(|s| !s.is_empty());
        let authors = (!p.coauthors.is_empty()).then(|| format!("With {}", p.coauthors.join(", ")));
        let url = p.url.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if word.0.is_some() {
            let details = join_parts(&[venue, dates.as_deref(), authors.as_deref()]);
            let mut runs = vec![TextRun::new(&title, Some(&p.id))];
            if !details.is_empty() {
                runs.push(TextRun::new(&format!(" · {details}"), None));
            }
            if let Some(u) = url {
                runs.push(TextRun::new(" · ", None));
                runs.push(TextRun::link("Paper", u));
            }
            word.line(
                if bullets.is_empty() {
                    WordKind::Body
                } else {
                    WordKind::Entry
                },
                runs,
            );
            word_bullets(word, bullets);
        }
        if !bullets.is_empty() {
            let stack = join_parts(&[venue, authors.as_deref()]);
            let links = url.map(|u| typst_link(u, "Paper")).unwrap_or_default();
            let bullet_args = typst_bullets(bullets);
            out.push_str(&format!(
                "#project-item(\n  \"{}\",\n  \"{}\",\n  \"{}\",\n  ({bullet_args},),\n  [{}],\n  id: \"{}\",\n)\n\n",
                escape_typst_string(&title),
                escape_typst_string(&stack),
                escape_typst_string(dates.as_deref().unwrap_or("")),
                links,
                escape_typst_string(&p.id),
            ));
        } else {
            let mut line = format!(
                "#block-link(\"{}\", [{}])",
                escape_typst_string(&p.id),
                escape_typst(&title)
            );
            if let Some(v) = venue {
                line.push_str(" — ");
                line.push_str(&escape_typst(v));
            }
            if let Some(d) = &dates {
                line.push_str(&format!(" ({})", escape_typst(d)));
            }
            if let Some(u) = url {
                line.push_str(" · ");
                line.push_str(&typst_link(u, "Paper"));
            }
            out.push_str(&format!("#text(size: 10pt)[{line}]\\\n"));
        }
    }
    out.push('\n');
    Ok(())
}

fn write_classes_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
    word: &mut WordBody,
) -> Result<()> {
    let mut classes: Vec<Class> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("classes/") || id.starts_with("class/"))
        .filter(|id| !is_hidden(presentation, id))
        .filter_map(|id| db.get_class(id).ok())
        .collect();
    classes.sort_by(|a, b| a.code.cmp(&b.code));
    if classes.is_empty() {
        return Ok(());
    }
    emit_section_heading("classes", prefs, out, map, word);
    let mut items = Vec::with_capacity(classes.len());
    let mut word_runs = Vec::new();
    for cls in &classes {
        let name = resolve_text(presentation, &cls.id, &cls.name);
        let prefix = if cls.code.trim().is_empty() {
            String::new()
        } else {
            format!("{}: ", cls.code)
        };
        push_block(map, &cls.id, "entity", "classes", name);
        if word.0.is_some() {
            if !word_runs.is_empty() {
                word_runs.push(TextRun::new(", ", None));
            }
            if !prefix.is_empty() {
                word_runs.push(TextRun::new(&prefix, None));
            }
            word_runs.push(TextRun::new(name, Some(&cls.id)));
        }
        items.push(format!(
            "#block-link(\"{}\", [{}])",
            escape_typst_string(&cls.id),
            escape_typst(&format!("{prefix}{name}"))
        ));
    }
    word.line(WordKind::Body, word_runs);
    out.push_str(&format!("#text(size: 10pt)[{}]\n\n", items.join(", ")));
    Ok(())
}

fn write_awards_section(
    db: &Db,
    included: &Included,
    presentation: &PresentationOverrides,
    prefs: &PresentationSettings,
    out: &mut String,
    map: &mut Vec<DocumentBlock>,
    word: &mut WordBody,
) -> Result<()> {
    let awards: Vec<Award> = included
        .entities
        .iter()
        .filter(|id| id.starts_with("awards/") || id.starts_with("award/"))
        .filter(|id| !is_hidden(presentation, id))
        .filter_map(|id| db.get_award(id).ok())
        .collect();
    if awards.is_empty() {
        return Ok(());
    }
    emit_section_heading("awards", prefs, out, map, word);
    for a in &awards {
        let name = resolve_text(presentation, &a.id, &a.name).to_string();
        push_block(map, &a.id, "entity", "awards", &name);
        write_credential_line(
            out,
            &a.id,
            &name,
            a.issuer.as_deref(),
            a.date.as_deref(),
            word,
        );
    }
    Ok(())
}

fn write_education(out: &mut String, e: &Education, inst_text: &str, show_gpa: bool) {
    let institution = escape_typst(inst_text);
    let loc = e.location.as_deref().map(escape_typst).unwrap_or_default();
    let degree = e.degree.clone().unwrap_or_else(|| "Degree".into());
    let mut degree_line = escape_typst(&degree);
    if let Some(minor) = &e.minor {
        degree_line.push_str(", Minor in ");
        degree_line.push_str(&escape_typst(minor));
    }
    let grad = e
        .graduation
        .as_deref()
        .map(escape_typst)
        .unwrap_or_default();
    let gpa = if show_gpa {
        e.gpa
            .as_ref()
            .map(|g| format!("*GPA: {}*", escape_typst(g)))
            .unwrap_or_default()
    } else {
        String::new()
    };

    let right = if gpa.is_empty() {
        grad
    } else if grad.is_empty() {
        gpa
    } else {
        format!("{grad} \\\n    {gpa}")
    };

    let left_org = if loc.is_empty() {
        format!(
            "#block-link(\"{}\", [*{}*])",
            escape_typst_string(&e.id),
            institution
        )
    } else {
        format!(
            "#block-link(\"{}\", [*{}*]) · {}",
            escape_typst_string(&e.id),
            institution,
            loc
        )
    };

    out.push_str(&format!(
        "#block(breakable: false)[\n#grid(\n  columns: (1fr, auto),\n  align: (left, right),\n  [ {left_org} \\\n    #emph[{degree_line}] ],\n  [ {right} ]\n)\n]\n\n"
    ));
}

fn write_experience(
    out: &mut String,
    e: &Experience,
    title: &str,
    bullets: &[DocumentBlock],
    word: &mut WordBody,
) {
    let dates = format_range(&e.start_date, &e.end_date);
    let loc = e.location.clone().unwrap_or_default();
    let bullet_args = typst_bullets(bullets);
    out.push_str(&format!(
        "#role-item(\n  \"{}\",\n  \"{}\",\n  \"{}\",\n  \"{}\",\n  ({bullet_args},),\n  id: \"{}\",\n)\n\n",
        escape_typst_string(title),
        escape_typst_string(&e.organization),
        escape_typst_string(&loc),
        escape_typst_string(&dates),
        escape_typst_string(&e.id),
    ));
    if word.0.is_some() {
        word.text(WordKind::Entry, title, Some(&e.id));
        word.text(
            WordKind::Detail,
            &join_parts(&[Some(&e.organization), Some(&loc), Some(&dates)]),
            None,
        );
        word_bullets(word, bullets);
    }
}

fn write_project(
    out: &mut String,
    p: &Project,
    name: &str,
    bullets: &[DocumentBlock],
    show_project_type: bool,
    word: &mut WordBody,
) {
    let dates = p.date.as_deref().map(format_month_year).unwrap_or_default();
    let stack = if show_project_type {
        p.project_type.clone().unwrap_or_default()
    } else {
        String::new()
    };
    let link_parts = [
        ("GitHub", p.github.as_deref()),
        ("Website", p.url.as_deref()),
    ]
    .into_iter()
    .filter_map(|(label, url)| url.filter(|url| !url.is_empty()).map(|url| (label, url)));
    let links = link_parts
        .clone()
        .map(|(label, url)| typst_link(url, label))
        .collect::<Vec<_>>()
        .join(" · ");
    let bullet_args = typst_bullets(bullets);
    out.push_str(&format!(
        "#project-item(\n  \"{}\",\n  \"{}\",\n  \"{}\",\n  ({bullet_args},),\n  [{}],\n  id: \"{}\",\n)\n\n",
        escape_typst_string(name),
        escape_typst_string(&stack),
        escape_typst_string(&dates),
        links,
        escape_typst_string(&p.id),
    ));
    if word.0.is_some() {
        word.text(WordKind::Entry, name, Some(&p.id));
        let metadata = join_parts(&[Some(&stack), Some(&dates)]);
        let details = (!metadata.is_empty()).then(|| TextRun::new(&metadata, None));
        let links = link_parts.map(|(label, url)| TextRun::link(label, url));
        word.line(
            WordKind::Detail,
            separated_runs(details.into_iter().chain(links), " · "),
        );
        word_bullets(word, bullets);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ablebase_core::models::{Bullet, Job};

    #[test]
    fn renders_svg_with_block_links() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_job(Job {
            id: "job/test".into(),
            title: Some("Test Job".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Jane Doe".into(),
            headline: None,
            email: Some("jane@example.com".into()),
            phone: None,
            location: None,
            links: serde_json::json!({}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/demo".into(),
            title: "Software Engineer".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/demo:0".into(),
            entity_id: "experience/demo".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Delivered scalable distributed services".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/test".into(),
            job_id: "job/test".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["experience".into()],
                entities: vec!["experience/demo".into()],
                bullets: vec!["experience/demo:0".into()],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let tmp = std::env::temp_dir().join("ablebase_render_test");
        let out = render_selection(&db, "selection/test", &tmp).unwrap();
        assert_eq!(out.page_count, 1);
        assert!(out.svg.is_some());
        let svg = out.svg.unwrap();
        assert!(
            svg.contains("block:experience/demo:0"),
            "SVG must contain interactive block link for bullet"
        );
        assert!(
            svg.contains("block:experience/demo"),
            "SVG must contain interactive block link for role"
        );
    }

    #[test]
    fn renders_presets_custom_titles_and_escaped_quotes() {
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::neutral_default();
        settings.render.paper_size = PaperSize::A4;
        settings.render.density = Density::Compact;
        settings.render.font_preset = FontPreset::Serif;
        settings.render.accent_color = "#1A73E8".into();
        settings
            .presentation
            .section_titles
            .insert("experience".into(), r#"Core "Field" Experience"#.into());
        db.upsert_settings(&settings).unwrap();

        db.upsert_job(Job {
            id: "job/test".into(),
            title: Some("Role".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Alex Morgan".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!({"website": "https://example.com"}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/field".into(),
            title: r#"Lead "Ops" Specialist"#.into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/field:0".into(),
            entity_id: "experience/field".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Managed $100K budgets & #1 client accounts".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/custom".into(),
            job_id: "job/test".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["experience".into()],
                entities: vec!["experience/field".into()],
                bullets: vec!["experience/field:0".into()],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let tmp = std::env::temp_dir().join("ablebase_render_custom_test");
        let out = render_selection(&db, "selection/custom", &tmp).unwrap();
        assert_eq!(out.page_count, 1);
        assert!(out.pdf_bytes > 500);
        assert!(out
            .document_map
            .iter()
            .any(|b| b.id == "section/experience" && b.text == r#"Core "Field" Experience"#));
    }

    #[test]
    fn renders_safe_utf8_links_escaped_comments_and_education_overrides() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_job(Job {
            id: "job/edge".into(),
            title: Some("Role".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Ada // Lovelace".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!({"": "https://skip.example", "résumé": "https://example.com/cv", "🔗": "https://example.com/emoji"}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_education(Education {
            id: "education/visible".into(),
            institution: "State University".into(),
            location: None,
            degree: Some("B.S.".into()),
            minor: None,
            gpa: None,
            graduation: None,
            status: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_education(Education {
            id: "education/hidden".into(),
            institution: "Hidden College".into(),
            location: None,
            degree: None,
            minor: None,
            gpa: None,
            graduation: None,
            status: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/edge".into(),
            title: "Engineer".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_bullet(Bullet {
            id: "experience/edge:0".into(),
            entity_id: "experience/edge".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Built C++ // Rust /* parser */ with `backticks` and a_b*c=d~e".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        let mut pres = PresentationOverrides::default();
        pres.hidden.push("education/hidden".into());
        pres.text
            .insert("education/visible".into(), "State U (Edited)".into());
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/edge".into(),
            job_id: "job/edge".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["education".into(), "experience".into()],
                entities: vec![
                    "education/visible".into(),
                    "education/hidden".into(),
                    "experience/edge".into(),
                ],
                bullets: vec!["experience/edge:0".into()],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: pres,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let tmp = std::env::temp_dir().join("ablebase_render_edge_test");
        let out = render_selection(&db, "selection/edge", &tmp).unwrap();
        assert_eq!(out.page_count, 1);
        assert!(out
            .document_map
            .iter()
            .any(|b| b.id == "education/visible" && b.text == "State U (Edited)"));
        assert!(!out.document_map.iter().any(|b| b.id == "education/hidden"));
    }

    #[test]
    fn show_gpa_false_omits_gpa_from_pdf_and_docx() {
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::neutral_default();
        settings.presentation.show_gpa = false;
        db.upsert_settings(&settings).unwrap();

        db.upsert_job(Job {
            id: "job/gpa".into(),
            title: Some("Role".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_education(Education {
            id: "education/state".into(),
            institution: "State University".into(),
            location: None,
            degree: Some("B.S. CS".into()),
            minor: None,
            gpa: Some("3.95".into()),
            graduation: Some("2026".into()),
            status: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/gpa".into(),
            job_id: "job/gpa".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["education".into()],
                entities: vec!["education/state".into()],
                bullets: vec![],
                skills: vec![],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let tmp = std::env::temp_dir().join("ablebase_render_gpa_test");
        let sel = db.get_selection("selection/gpa").unwrap();
        let typst_src = build_typst(
            &db,
            &load_profile(&db),
            &sel.included,
            &sel.presentation,
            &settings,
            &mut Vec::new(),
            &mut WordBody::default(),
        )
        .unwrap();
        assert!(!typst_src.contains("3.95"));
        let pdf_out = render_selection(&db, "selection/gpa", &tmp).unwrap();
        assert_eq!(pdf_out.page_count, 1);

        let docx = preview_docx(&db, "selection/gpa").unwrap();
        let all_text: String = docx
            .paragraphs
            .into_iter()
            .flat_map(|p| p.runs)
            .map(|r| r.text)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(!all_text.contains("3.95"));
    }

    #[test]
    fn binary_search_fit_and_no_trim_flag_work() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Fit Tester".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!({}),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/big".into(),
            title: "Engineer".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        let mut bullet_ids = Vec::new();
        for i in 0..25 {
            let bid = format!("experience/big:{i}");
            db.upsert_bullet(ablebase_core::models::Bullet {
                id: bid.clone(),
                entity_id: "experience/big".into(),
                entity_kind: "experience".into(),
                position: i,
                text: "Built distributed data pipelines and improved throughput across services. "
                    .repeat(2),
                exclude: false,
                exclude_from_portfolio: None,
            })
            .unwrap();
            bullet_ids.push(bid);
        }
        db.upsert_job(Job {
            id: "job/fit".into(),
            title: Some("Role".into()),
            company: None,
            source_url: None,
            jd_text: String::new(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/fit".into(),
            job_id: "job/fit".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["experience".into()],
                entities: vec!["experience/big".into()],
                bullets: bullet_ids,
                skills: vec![],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let err = render_selection_with_options(
            &db,
            "selection/fit",
            &std::env::temp_dir().join("ablebase_no_trim"),
            true,
        )
        .unwrap_err();
        assert!(err.to_string().contains("no_trim"));

        let out = render_selection(
            &db,
            "selection/fit",
            &std::env::temp_dir().join("ablebase_fit_ok"),
        )
        .unwrap();
        assert_eq!(out.page_count, 1);
        assert!(!out.trimmed.is_empty());
        assert!(out.fill_ratio.is_some());
    }

    #[test]
    fn fit_headroom_separates_skills_from_oversized_bullet_and_enforces_rules() {
        let db = Db::open_in_memory().unwrap();
        let mut settings = LibrarySettings::preset("tech-starter").unwrap();
        settings.rules = ablebase_core::models::RulesSettings {
            skill_link_mode: SkillLinkMode::Library,
            max_skills_per_heading: Some(10),
            detect_duplicate_skills: true,
            min_course_number: Some(3000),
            enforce_rules: true,
        };
        db.upsert_settings(&settings).unwrap();
        db.upsert_profile(Profile {
            id: "profile".into(),
            full_name: "Test User".into(),
            headline: None,
            email: None,
            phone: None,
            location: None,
            links: serde_json::json!([]),
            summary: None,
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_experience(Experience {
            id: "experience/eng".into(),
            title: "Engineer".into(),
            organization: "Acme".into(),
            location: None,
            start_date: None,
            end_date: None,
            employment_type: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        // Bullet 0 is included; Bullet 1 is huge (~25 lines so it would overflow page 1); Bullet 2 is short.
        db.upsert_bullet(ablebase_core::models::Bullet {
            id: "experience/eng:0".into(),
            entity_id: "experience/eng".into(),
            entity_kind: "experience".into(),
            position: 0,
            text: "Built Rust backend services and REST APIs.".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_bullet(ablebase_core::models::Bullet {
            id: "experience/eng:1".into(),
            entity_id: "experience/eng".into(),
            entity_kind: "experience".into(),
            position: 1,
            text: "Very long architectural achievement spanning multiple subsystems and operational initiatives. ".repeat(95),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        db.upsert_bullet(ablebase_core::models::Bullet {
            id: "experience/eng:2".into(),
            entity_id: "experience/eng".into(),
            entity_kind: "experience".into(),
            position: 2,
            text: "Automated CI deployment checks.".into(),
            exclude: false,
            exclude_from_portfolio: None,
        })
        .unwrap();
        for (id, name) in [
            ("skills/languages/rust", "Rust"),
            ("skills/devops/linux-admin", "Linux Administration"),
            ("tools/platforms/linux", "Linux"),
            ("skills/languages/unlinked", "Haskell"),
        ] {
            db.upsert_skill(ablebase_core::models::Skill {
                id: id.into(),
                name: name.into(),
                category: Some("languages".into()),
                skill_kind: "skill".into(),
                years: None,
                started: None,
                notes: None,
                keywords: vec![],
                tags: vec![],
                exclude: false,
                exclude_from_portfolio: None,
                sort_hint: 0,
                created_at: String::new(),
                updated_at: String::new(),
            })
            .unwrap();
        }
        for sid in [
            "skills/languages/rust",
            "skills/devops/linux-admin",
            "tools/platforms/linux",
        ] {
            db.upsert_entity_link(ablebase_core::models::EntityLink {
                from_id: sid.into(),
                to_id: "experience/eng".into(),
                rel: "related".into(),
            })
            .unwrap();
        }
        db.upsert_job(Job {
            id: "job/h".into(),
            title: Some("Backend".into()),
            company: None,
            source_url: None,
            jd_text: "rust linux".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_selection(ablebase_core::Selection {
            id: "selection/h".into(),
            job_id: "job/h".into(),
            label: None,
            page_target: 1.0,
            included: Included {
                section_order: vec!["experience".into(), "skills".into()],
                entities: vec!["experience/eng".into()],
                bullets: vec!["experience/eng:0".into()],
                skills: vec!["skills/languages/rust".into()],
            },
            score_snapshot: None,
            presentation: Default::default(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();

        let mut bullet_scores = BTreeMap::new();
        bullet_scores.insert("experience/eng:0".into(), 0.9);
        bullet_scores.insert("experience/eng:1".into(), 0.8);
        bullet_scores.insert("experience/eng:2".into(), 0.7);
        let mut skill_scores = BTreeMap::new();
        skill_scores.insert("skills/languages/rust".into(), 0.9);
        skill_scores.insert("skills/devops/linux-admin".into(), 0.8);
        skill_scores.insert("tools/platforms/linux".into(), 0.7);
        skill_scores.insert("skills/languages/unlinked".into(), 0.6);

        let scores = ScoreResult {
            engine: "test".into(),
            schema_version: 1,
            bullet_scores,
            entity_scores: BTreeMap::new(),
            skill_scores,
            matched_terms: vec![],
            missing_critical_terms: vec![],
            fit_summary: String::new(),
        };

        let report = fit_selection_pdf(&db, "selection/h", &scores).unwrap();
        assert_eq!(report.page_count, 1);
        let sel = db.get_selection("selection/h").unwrap();
        // Giant bullet 1 did NOT fit, yet shorter bullet 2 and linked non-duplicate skill were rescued.
        assert!(!sel
            .included
            .bullets
            .contains(&"experience/eng:1".to_string()));
        assert!(sel
            .included
            .bullets
            .contains(&"experience/eng:2".to_string()));
        assert!(sel
            .included
            .skills
            .contains(&"skills/devops/linux-admin".to_string()));
        // Duplicate and unlinked skills were filtered out, not crashing validation.
        assert!(!sel
            .included
            .skills
            .contains(&"tools/platforms/linux".to_string()));
        assert!(!sel
            .included
            .skills
            .contains(&"skills/languages/unlinked".to_string()));
        assert!(report.added.contains(&"experience/eng:2".to_string()));
        assert!(report
            .added
            .contains(&"skills/devops/linux-admin".to_string()));
    }
}
