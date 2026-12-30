use super::*;
use crate::interchange::{self, ImportMode, LibraryBundle, FORMAT_VERSION};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Restore {
    path: PathBuf,
    mode: ImportMode,
    preview_id: Option<String>,
    #[serde(default)]
    confirm: bool,
}

fn rows<'a>(raw: &'a Value, key: &str) -> &'a [Value] {
    raw[key].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn read(path: &Path) -> Result<(LibraryBundle, Value, Value)> {
    let mut raw: Value = serde_json::from_slice(&interchange::read_zip(path)?)?;
    let version = raw["format_version"]
        .as_i64()
        .ok_or_else(|| invalid("missing archive version"))?;
    let arrays = [
        "experience",
        "education",
        "projects",
        "skills",
        "awards",
        "certifications",
        "classes",
        "publications",
        "bullets",
        "links",
    ];
    if !(1..=FORMAT_VERSION).contains(&version) || !arrays.iter().any(|k| raw[k].is_array()) {
        return Err(invalid("unsupported or incomplete evidence archive"));
    }
    if version == FORMAT_VERSION
        && (!raw["extensions"]["documents"].is_object()
            || arrays.iter().any(|k| !raw[k].is_array()))
    {
        return Err(invalid("expected a full v3 backup"));
    }
    let archive_hash = fingerprint(&raw);
    let mut fractional = vec![];
    let mut presets = 0;
    if version < FORMAT_VERSION {
        if let Some(ext) = raw.get_mut("extensions").and_then(Value::as_object_mut) {
            ext.remove("documents");
        }
        fractions(&raw["settings"], &mut fractional);
        fractions(&raw["selections"], &mut fractional);
        for row in rows(&raw["extensions"], "state") {
            if row[0] == "preset" {
                presets += 1;
                if let Some(v) = row[2].as_str().and_then(|s| serde_json::from_str(s).ok()) {
                    fractions(&v, &mut fractional)
                }
            }
        }
    }
    let mut bundle: LibraryBundle = serde_json::from_value(raw.clone())?;
    let aliases = settings_report(
        if version < FORMAT_VERSION {
            &raw["settings"]
        } else {
            &Value::Null
        },
        &mut bundle.skills,
    );
    let test = Db::open_in_memory()?;
    test.import_library_bundle(&bundle, ImportMode::Replace)?;
    verify(&test)?;
    let expected = usize::from(bundle.profile.is_some())
        + arrays[..8]
            .iter()
            .map(|k| rows(&raw, k).len())
            .sum::<usize>()
        + rows(&raw["extensions"], "entries")
            .iter()
            .filter(|v| v[1] == "custom")
            .count();
    let entries = test.records()?;
    let bullets = test.list_bullets(None)?;
    if entries.len() != expected || bullets.len() != bundle.bullets.len() {
        return Err(invalid("duplicate evidence in backup"));
    }
    if version >= 2 {
        let metadata = rows(&raw["extensions"], "entries");
        let identities = rows(&raw["extensions"], "identities");
        let keys: BTreeSet<_> = metadata
            .iter()
            .map(|v| (v[0].as_str(), v[1].as_str()))
            .collect();
        if metadata.len() != entries.len()
            || entries.iter().any(|r| {
                let stored = if r.id.starts_with("custom/") {
                    "custom"
                } else {
                    &r.preset
                };
                !keys.contains(&(Some(&r.id), Some(stored)))
            })
            || identities.len() as i64 != count(test.conn(), "identity_registry")?
            || identities.iter().any(|r| {
                r[2] == true
                    && (entries.iter().any(|e| r[0] == e.id)
                        || bullets.iter().any(|b| r[0] == b.id))
            })
        {
            return Err(invalid("identity or entry metadata mismatch"));
        }
    }
    let report = json!({"format_version":version,"aliases":aliases,"settings":raw["settings"],"fractional_page_targets":fractional,
 "entries":entries.len(),"bullets":bullets.len(),"links":bundle.links.len(),
 "skipped":{"drafts":rows(&raw,"selections").len(),"postings":rows(&raw,"jobs").len(),"presets":presets},
 "resumes":rows(&raw["extensions"]["documents"],"resumes").len()});
    Ok((bundle, report, json!(archive_hash)))
}

pub(crate) fn recovery_backup(destination: &Path, current: &LibraryBundle) -> Result<PathBuf> {
    let dir = private_dir(
        destination
            .parent()
            .ok_or_else(|| invalid("missing parent"))?,
    )?;
    let backup = dir.path().join("before.zip");
    interchange::write_zip(current, &backup)?;
    read(&backup)?;
    let _ = dir.keep();
    Ok(backup)
}

impl Restore {
    pub fn run(self, destination: &Path) -> Result<Value> {
        let destination = absolute(destination)?;
        let path = absolute(&self.path)?;
        let (bundle, mut report, hash) = read(&path)?;
        let db = if self.confirm {
            Db::open_documents(&destination)?
        } else {
            Db::read_current(&destination)?.preview_copy()?
        };
        db.with_immediate_tx(|| {
            let current = db.export_library_bundle(true)?;
            let token = fingerprint(&json!([path, destination, self.mode, hash, current]));
            accepted(self.confirm, self.preview_id.as_deref(), &token)?;
            report["mode"] = json!(self.mode);
            report["preview_id"] = json!(token);
            report["destination"] = json!(destination);
            report["replaces_documents"] =
                json!(self.mode == ImportMode::Replace && bundle.format_version == FORMAT_VERSION);
            if self.confirm && self.mode == ImportMode::Replace {
                report["backup"] = json!(recovery_backup(&destination, &current)?);
            }
            let n = db.import_library_bundle_inner(&bundle, self.mode, true)?;
            verify(&db)?;
            report["records"] = json!(n);
            report["status"] = json!(if self.confirm { "restored" } else { "preview" });
            Ok(report)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn zip(path: &Path, raw: &Value) {
        let mut archive = zip::ZipWriter::new(fs::File::create(path).unwrap());
        archive
            .start_file(
                "ablebase-library.json",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        archive
            .write_all(&serde_json::to_vec(raw).unwrap())
            .unwrap();
        archive.finish().unwrap();
    }
    #[test]
    fn old_archives_import_only_evidence() {
        for version in [1, 2] {
            let dir = tempfile::tempdir().unwrap();
            let db_path = dir.path().join("new.db");
            let dest = Db::create(&db_path).unwrap();
            let source = Db::open_in_memory().unwrap();
            source
                .upsert_skill(
                    serde_json::from_value(json!({"id":"skills/demo","name":"Demo"})).unwrap(),
                )
                .unwrap();
            let mut raw = json!(source.export_library_bundle(true).unwrap());
            raw["format_version"] = json!(version);
            raw["settings"] = json!({"scoring":{"aliases":{"alias":"Demo","none":"unknown"}}});
            raw["selections"] = json!([{"included":"corrupt","page_target":1.5}]);
            raw["jobs"] = json!([null]);
            raw["extensions"]["state"] = json!([["preset", "bad", "not json"]]);
            if version == 1 {
                raw.as_object_mut().unwrap().remove("extensions");
            }
            let path = dir.path().join("old.zip");
            zip(&path, &raw);
            let run = |id: Option<String>| {
                Restore {
                    path: path.clone(),
                    mode: ImportMode::Merge,
                    confirm: id.is_some(),
                    preview_id: id,
                }
                .run(&db_path)
            };
            let plan = run(None).unwrap();
            assert_eq!(plan["skipped"]["drafts"], 1);
            assert_eq!(plan["aliases"]["transferred"][0]["alias"], "alias");
            assert_eq!(plan["fractional_page_targets"][0], 1.5);
            assert!(dest.list_skills().unwrap().is_empty());
            run(Some(plan["preview_id"].as_str().unwrap().into())).unwrap();
            assert_eq!(dest.get_skill("skills/demo").unwrap().aliases, ["alias"]);
            assert_eq!(count(dest.conn(), "resume").unwrap(), 0);
            assert!(run(Some(plan["preview_id"].as_str().unwrap().into())).is_err());
            raw["links"] =
                json!([{"from_id":"skills/demo","to_id":"experience/missing","rel":"related"}]);
            zip(&path, &raw);
            assert!(run(None).is_err());
        }
    }
}
