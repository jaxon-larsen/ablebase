use ablebase_core::{document::Document, Db};
use ablebase_render::ResolvedDocument;
use serde_json::json;
#[test]
fn manual_and_generated_sections_keep_print_order_and_attribution() {
    let db = Db::open_in_memory().unwrap();
    let template = db.template("blank").unwrap();
    let doc:Document=serde_json::from_value(json!({
 "version":1,"profile":{"full_name":"Sample"},"page_target":0,"style":template.definition.style,"required_skills":[],"acknowledgments":[],
 "sections":[{"id":"c","title":"Selected Studies","sources":["class"],"placements":[{"id":"course","links":{},"children":[],"manual":true,"hidden":false,"kind":"entry","fields":{"title":"Unnumbered course"}}]},
 {"id":"e","title":"Education","placements":[{"id":"school","links":{},"manual":true,"hidden":false,"kind":"entry","fields":{"title":"University"},"children":[{"id":"detail","links":{},"children":[],"manual":true,"hidden":false,"kind":"bullet","fields":{"text":"Built C++ // Rust parser"}}]}]},
 {"id":"p","title":"Papers","placements":[{"id":"pub","children":[],"manual":true,"hidden":false,"kind":"entry","fields":{"title":"Published article"},"links":{"url":"https://example.org"}}]}
 ]})).unwrap();
    let saved = db.create_resume("Example".into(), doc).unwrap();
    let loaded = db.resume(&saved.resume_id).unwrap();
    let view = ResolvedDocument::resolve(&loaded.document).unwrap();
    let data = serde_json::to_value(&view).unwrap();
    let map = data["document_map"].as_array().unwrap();
    let ids: Vec<_> = map.iter().filter_map(|b| b["id"].as_str()).collect();
    assert!(
        ids.ends_with(&["c", "course", "e", "school", "detail", "p", "pub"]),
        "{ids:?}"
    );
    assert_eq!(
        map.iter().find(|b| b["id"] == "detail").unwrap()["parent_id"],
        "school"
    );
    assert!(view
        .pdf("2027-01-01T00:00:00Z")
        .unwrap()
        .bytes
        .starts_with(b"%PDF"));
    assert!(view.docx().unwrap().starts_with(b"PK"));
}
