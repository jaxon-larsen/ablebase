pub fn seed(path: &std::path::Path) {
    let mut parent = serde_json::Value::Null;
    for line in include_str!("../../../../fixtures/demo/seed.jsonl").lines() {
        let mut request: serde_json::Value = serde_json::from_str(line).unwrap();
        let bullet = request["params"]["parent_id"] == "$parent";
        if bullet {
            request["params"]["parent_id"] = parent.clone();
        }
        let (body, code) =
            ablebase_build::dispatch_json(request.to_string().as_bytes(), Some(path));
        assert_eq!(code, 0, "{line}: {:?}", body.error);
        if !bullet {
            parent = body.result.unwrap()["entry_id"].clone();
        }
    }
}
