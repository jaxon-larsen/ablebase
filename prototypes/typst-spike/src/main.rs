//! Design question: Can we compile Typst in-process and read PDF page_count?
//! Observation that settles it: successful compile + `pages().len()` (+ written PDF).
//! Also: one-page vs dense resume for initial block-cost calibration notes.

use std::fs;
use std::path::PathBuf;

use typst_as_lib::typst_kit_options::TypstKitFontOptions;
use typst_as_lib::TypstEngine;
use typst_layout::PagedDocument;

static RESUME: &str = include_str!("../resume.typ");
static RESUME_DENSE: &str = include_str!("../resume_dense.typ");

fn compile(label: &str, source: &str, pdf_name: &str) -> usize {
    let engine = TypstEngine::builder()
        .main_file(source)
        .search_fonts_with(
            TypstKitFontOptions::default()
                .include_system_fonts(false)
                .include_embedded_fonts(true),
        )
        .build();

    let warned = engine.compile();
    for w in &warned.warnings {
        eprintln!("[{label}] typst warning: {}", w.message);
    }
    let doc: PagedDocument = warned
        .output
        .unwrap_or_else(|errs| panic!("[{label}] typst compile failed: {errs:?}"));

    let page_count = doc.pages().len();
    let pdf = typst_pdf::pdf(&doc, &Default::default()).expect("pdf export failed");

    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("out");
    fs::create_dir_all(&out_dir).expect("mkdir out");
    let pdf_path = out_dir.join(pdf_name);
    fs::write(&pdf_path, &pdf).expect("write pdf");

    println!("{label}: page_count={} pdf_bytes={} path={}", page_count, pdf.len(), pdf_path.display());
    page_count
}

fn main() {
    println!("typst-spike OK (in-process Typst 0.15 via typst-as-lib)");
    let one = compile("demo", RESUME, "demo.pdf");
    let dense = compile("dense", RESUME_DENSE, "demo_dense.pdf");
    println!(
        "calibration_hint: demo_blocks≈header+edu+2jobs+6bullets+2projects+3pbullets+skills+award → pages={one}; dense extras → pages={dense}"
    );
}
