//! Structure, metadata and conformance of exported files, read back from disk.
#[path = "support/exports.rs"]
#[allow(dead_code)]
mod exports;
#[path = "support/library.rs"]
#[allow(dead_code)]
mod library;

use library::Library;
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;

const LONG_LINK: &str =
    "A long link label that wraps because it describes the whole collection of survey materials, notes and methods";

struct Exported {
    _dir: tempfile::TempDir,
    pdf: PathBuf,
    docx: PathBuf,
    result: Value,
    preview: Value,
}

/// CI sets ABLEBASE_PDF_SAMPLES and runs veraPDF over the copied files.
fn export(name: &str, style: Value, edits: Value) -> Exported {
    let lib = Library::new();
    let created = lib.call(
        "resume.create",
        json!({"label":"Private label","page_target":0}),
        0,
    );
    let id = created["resume_id"].clone();
    let mut all = vec![];
    if !style.is_null() {
        let mut full = lib.document(&created)["style"].clone();
        for (key, value) in style.as_object().unwrap() {
            full[key] = value.clone();
        }
        all.push(json!({"op":"set_style","style":full}));
    }
    all.extend(edits.as_array().unwrap().iter().cloned());
    lib.call(
        "resume.edit",
        json!({"resume_id":id,"expected_revision":1,"edits":all}),
        0,
    );
    let dir = tempfile::tempdir().unwrap();
    let pdf = dir.path().join("private-file.pdf");
    let docx = dir.path().join("private-file.docx");
    let save = |format: &str, path: &PathBuf| {
        lib.call(
            "resume.export",
            json!({"resume_id":id,"format":format,"path":path}),
            0,
        )
    };
    let result = save("pdf", &pdf);
    assert_eq!(save("pdf", &pdf)["sha256"], result["sha256"]);
    save("docx", &docx);
    let preview = lib.call("resume.preview", json!({"resume_id":id}), 0);
    assert_eq!(preview["page_count"], result["page_count"]);
    assert_eq!(preview["document_map"], result["document_map"]);
    if let Some(samples) = std::env::var_os("ABLEBASE_PDF_SAMPLES") {
        if result["pdf_standards"] != json!([]) {
            std::fs::create_dir_all(&samples).unwrap();
            std::fs::copy(&pdf, PathBuf::from(samples).join(format!("{name}.pdf"))).unwrap();
        }
    }
    Exported {
        _dir: dir,
        pdf,
        docx,
        result,
        preview,
    }
}

fn section(placements: Value) -> Value {
    let mut edits = vec![json!({"op":"add_section","id":"work","title":"Experience"})];
    for placement in placements.as_array().unwrap() {
        edits.push(json!({"op":"add_placement","section_id":"work","placement":placement}));
    }
    json!(edits)
}

fn with_profile(edits: Value) -> Value {
    let mut all = vec![
        json!({"op":"set_profile","fields":{"full_name":"Zoë \"Ada\" Vale","email":"zoe@example.org"}}),
    ];
    all.extend(edits.as_array().unwrap().iter().cloned());
    json!(all)
}

fn conforms(out: &Exported) {
    assert_eq!(
        out.result["pdf_standards"],
        json!(["PDF/A-2a", "PDF/UA-1"]),
        "{}",
        out.result["pdf_standards_issue"]
    );
}

/// Each printed link has one tag and each tag points at its annotation.
fn check_structure(out: &Exported, links: usize, headings: usize) {
    let path = out.pdf.to_str().unwrap();
    let Some(tree) = exports::poppler("pdfinfo", &["-struct", path]) else {
        return;
    };
    let depth = |line: &str| line.len() - line.trim_start().len();
    let lines: Vec<_> = tree.lines().collect();
    let mut found = 0;
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("Link") {
            found += 1;
            assert!(
                lines[i + 1..]
                    .iter()
                    .take_while(|next| depth(next) > depth(line))
                    .any(|next| next.trim_start().starts_with("Object")),
                "link without annotation:\n{tree}"
            );
        }
    }
    assert_eq!(found, links, "{tree}");
    let count = |tag: &str| {
        lines
            .iter()
            .filter(|l| l.trim_start().starts_with(tag))
            .count()
    };
    assert_eq!(count("H1"), headings, "{tree}");
}

fn part(out: &Exported, name: &str) -> String {
    let file = std::fs::File::open(&out.docx).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    let mut text = String::new();
    zip.by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

#[test]
fn linked_export_has_matching_tags_title_and_dates() {
    let out = export(
        "linked",
        json!({"show_gpa":false}),
        with_profile(section(json!([
            {"id":"a","kind":"entry","fields":{"title":"Analyst","gpa":"3.7","dates":"Aug 2026 – Present"},
             "links":{"Report":"https://example.org/report", LONG_LINK:"https://example.org/a/b?c=d&e=f"}},
            {"id":"b","kind":"entry","fields":{"title":"Assistant","dates":"A custom note about dates that is much longer than any ordinary range and must wrap"}}
        ]))),
    );
    conforms(&out);
    check_structure(&out, 2, 1);
    let bytes = std::fs::read(&out.pdf).unwrap();
    for hidden in ["block:", "Private label", "private-file"] {
        assert!(!String::from_utf8_lossy(&bytes).contains(hidden));
    }
    assert!(out.preview["svg"].as_str().unwrap().contains("block:a"));
    let path = out.pdf.to_str().unwrap();
    if let Some(info) = exports::poppler("pdfinfo", &["-enc", "UTF-8", path]) {
        assert!(info.contains("Zoë \"Ada\" Vale – Résumé"), "{info}");
        assert!(!info.contains("Private label"));
    }
    if let Some(text) = exports::poppler("pdftotext", &["-enc", "UTF-8", path, "-"]) {
        assert!(text.contains("Aug 2026 – Present"), "{text}");
        assert!(!text.contains("3.7"));
        assert!(text.contains("must wrap"));
    }
    let core = part(&out, "docProps/core.xml");
    assert!(core.contains("<dc:title>Zoë &quot;Ada&quot; Vale – Résumé</dc:title>"));
    assert!(core.contains("<dc:creator>Zoë &quot;Ada&quot; Vale</dc:creator>"));
    assert!(part(&out, "_rels/.rels").contains("docProps/core.xml"));
    assert!(part(&out, "[Content_Types].xml").contains("/docProps/core.xml"));
    let word = part(&out, "word/document.xml");
    assert!(word.contains("Aug\u{a0}2026\u{a0}–\u{a0}Present"));
    assert!(word.contains("A custom note about dates"));
    assert!(part(&out, "word/settings.xml").contains(r#"w:name="compatibilityMode""#));
    assert!(part(&out, "word/_rels/document.xml.rels").contains(r#"Target="settings.xml""#));
    // Readers disagree on adjoining after/before gaps, so only one side is used.
    for after in part(&out, "word/styles.xml").split("w:after=\"").skip(1) {
        assert!(after.starts_with("0\""));
    }
    assert!(!word.contains("3.7"));
}

#[test]
fn export_without_links_or_name_has_no_link_tags() {
    let out = export(
        "plain",
        Value::Null,
        section(
            json!([{"id":"a","kind":"entry","fields":{"title":"Analyst","dates":"2024"},
            "children":[{"id":"a1","kind":"bullet","fields":{"text":"First line\nsecond *literal* line"}}]}]),
        ),
    );
    conforms(&out);
    check_structure(&out, 0, 1);
    let core = part(&out, "docProps/core.xml");
    assert!(core.contains("<dc:title>Résumé</dc:title>"));
    assert!(!core.contains("creator"));
}

#[test]
fn multilingual_pages_keep_order_and_structure() {
    let placements: Vec<_> = (0..30)
        .map(|i| {
            json!({"id":format!("p{i}"),"kind":"entry",
                "fields":{"title":format!("Ćwiczenia Ελληνικά Русский {i}"),"dates":"Jan 2020 – Feb 2021"},
                "links":if i == 20 { json!({LONG_LINK:"https://example.org/long"}) } else { json!({}) },
                "children":[{"id":format!("b{i}"),"kind":"bullet","fields":{"text":"Did useful work. ".repeat(12)}}]})
        })
        .collect();
    let out = export(
        "pages",
        json!({"paper_size":"a4","marker":"▪","rule":true,"serif":false}),
        with_profile(section(json!(placements))),
    );
    conforms(&out);
    assert!(out.result["page_count"].as_u64().unwrap() > 1);
    check_structure(&out, 1, 1);
    let path = out.pdf.to_str().unwrap();
    if let Some(text) = exports::poppler("pdftotext", &["-enc", "UTF-8", path, "-"]) {
        let mut rest = text.as_str();
        for i in 0..30 {
            rest = rest
                .split_once(&format!("Русский {i}"))
                .unwrap_or_else(|| panic!("missing or misplaced entry {i}"))
                .1;
        }
    }
}

#[test]
fn punctuation_after_a_break_or_tab_is_plain_text() {
    let out = export(
        "punctuation",
        Value::Null,
        section(json!([
            {"id":"a","kind":"entry","fields":{"title":"Analyst",
                "dates":"(a custom note about these dates that is longer than any ordinary range)"}},
            {"id":"b","kind":"entry","fields":{"title":"Lead","dates":"(2024)"},"children":[
                {"id":"b1","kind":"bullet","fields":{"text":"First\n(second)\n.third\n[fourth]\n;fifth"}}]}
        ])),
    );
    conforms(&out);
    let path = out.pdf.to_str().unwrap();
    if let Some(text) = exports::poppler("pdftotext", &["-enc", "UTF-8", path, "-"]) {
        for printed in [
            "(a custom note",
            "(2024)",
            "(second)",
            ".third",
            "[fourth]",
            ";fifth",
        ] {
            assert!(text.contains(printed), "missing {printed}: {text}");
        }
    }
}

#[test]
fn markup_characters_print_literally_in_every_position() {
    let awkward = [
        "(x)", ".x", "[x]", ";x", "- x", "+ x", "= x", "1. y", "#x", "*x*", "_x_", "$x$", "@x",
        "//x",
    ];
    let mut edits = vec![];
    for (i, text) in awkward.iter().enumerate() {
        edits.push(json!({"op":"add_section","id":format!("s{i}"),"title":text}));
        edits.push(
            json!({"op":"add_placement","section_id":format!("s{i}"),"placement":{
            "id":format!("e{i}"),"kind":"entry","fields":{"title":text,"dates":text},
            "children":[{"id":format!("b{i}"),"kind":"bullet",
                "fields":{"text":format!("{text}\n{text}")}}]}}),
        );
    }
    let out = export("markup", Value::Null, json!(edits));
    conforms(&out);
    check_structure(&out, 0, awkward.len());
    let path = out.pdf.to_str().unwrap();
    if let Some(text) = exports::poppler("pdftotext", &["-enc", "UTF-8", path, "-"]) {
        // Headings may be capitals, and Poppler drops spaces beside math signs.
        let squash = |s: &str| s.to_lowercase().replace(char::is_whitespace, "");
        let printed = squash(&text);
        for expected in awkward {
            // Heading, title, dates and both bullet lines.
            let count = printed.matches(&squash(expected)).count();
            assert_eq!(count, 5, "{expected}: {text}");
        }
    }
}

#[test]
fn unsupported_characters_still_export_and_say_why() {
    let out = export(
        "unsupported",
        Value::Null,
        section(json!([{"id":"a","kind":"entry","fields":{"title":"Rare \u{e123}"}}])),
    );
    assert_eq!(out.result["pdf_standards"], json!([]));
    assert!(out.result["pdf_standards_issue"]
        .as_str()
        .unwrap()
        .contains("codepoint"));
    assert!(std::fs::read(&out.pdf).unwrap().starts_with(b"%PDF"));
    check_structure(&out, 0, 1);
}
