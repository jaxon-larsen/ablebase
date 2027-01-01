//! The only public command parser. No writable open precedes decoding.
use ablebase_core::{
    config::MlTier, embed, models::ResumeFileKind, Error, Request, Response, SCHEMA_VERSION,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[derive(serde::Deserialize)]
#[serde(tag = "command", deny_unknown_fields)]
enum ApiCommand {
    #[serde(rename = "library.info")]
    Info {},
    #[serde(rename = "library.upgrade")]
    Upgrade(ablebase_core::upgrade::Upgrade),
    #[serde(rename = "library.restore")]
    Restore(ablebase_core::upgrade::Restore),
    #[serde(rename = "library.create")]
    Create {},
    #[serde(rename = "library.backup")]
    Backup { path: PathBuf },
    #[serde(rename = "entry.create")]
    EntryCreate(crate::evidence::Write),
    #[serde(rename = "entry.update")]
    EntryUpdate(crate::evidence::Write),
    #[serde(rename = "entry.get")]
    EntryGet { entry_id: String },
    #[serde(rename = "entry.list")]
    EntryList { kind: Option<String> },
    #[serde(rename = "entry.delete")]
    EntryDelete { entry_id: String },
    #[serde(rename = "entry.link")]
    Link(ablebase_core::EntityLink),
    #[serde(rename = "entry.unlink")]
    Unlink(ablebase_core::EntityLink),
    #[serde(rename = "resume.save_evidence")]
    SaveEvidence(crate::evidence::Save),
    #[serde(rename = "resume.match")]
    Match(crate::generate::Match),
    #[serde(rename = "resume.score")]
    Score(crate::generate::Score),
    #[serde(rename = "resume.assemble")]
    Assemble(crate::generate::assembly::Assembly),
    #[serde(rename = "resume.build")]
    Build(crate::generate::Build),
    #[serde(rename = "library.settings")]
    Settings { default_template_id: Option<String> },
    #[serde(rename = "template.list")]
    Templates {},
    #[serde(rename = "template.get")]
    Template { template_id: String },
    #[serde(rename = "template.preview")]
    TemplatePreview { template_id: String },
    #[serde(rename = "template.save")]
    SaveTemplate { resume_id: String, name: String },
    #[serde(rename = "template.delete")]
    DeleteTemplate {
        template_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "template.sections")]
    Sections {},
    #[serde(rename = "resume.create")]
    CreateResume(crate::manual::Create),
    #[serde(rename = "resume.refill")]
    Refill(crate::adjust::Adjust),
    #[serde(rename = "resume.refit")]
    Refit(crate::adjust::Adjust),
    #[serde(rename = "resume.evidence")]
    Evidence {
        resume_id: String,
        section_id: Option<String>,
    },
    #[serde(rename = "resume.edit")]
    Edit(crate::manual::Batch),
    #[serde(rename = "resume.review")]
    Review {
        resume_id: String,
        #[serde(default)]
        check_links: bool,
    },
    #[serde(rename = "resume.acknowledge")]
    Acknowledge {
        resume_id: String,
        expected_revision: u64,
        issue_ids: Vec<String>,
    },
    #[serde(rename = "resume.preview")]
    Preview {
        resume_id: String,
        #[serde(default)]
        check_links: bool,
    },
    #[serde(rename = "resume.export")]
    Export {
        #[serde(default)]
        check_links: bool,
        resume_id: String,
        format: ResumeFileKind,
        path: PathBuf,
        expected_revision: Option<u64>,
    },
    #[serde(rename = "resume.undo")]
    Undo {
        resume_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "resume.redo")]
    Redo {
        resume_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "resume.list")]
    List {},
    #[serde(rename = "resume.exports")]
    Exports { resume_id: String },
    #[serde(rename = "resume.delete")]
    Delete {
        resume_id: String,
        expected_revision: u64,
    },
    #[serde(rename = "resume.duplicate")]
    Duplicate { resume_id: String, label: String },
    #[serde(rename = "resume.get")]
    Get { resume_id: String },
    #[serde(rename = "library.open")]
    Open {
        #[serde(default)]
        include_entries: bool,
    },
    #[serde(rename = "library.revisions")]
    Revisions {
        target_id: Option<String>,
        limit: Option<usize>,
    },
    #[serde(rename = "library.revert")]
    Revert {
        id: i64,
        #[serde(default)]
        confirm: bool,
        preview_id: Option<String>,
        #[serde(default)]
        overwrite_conflicts: bool,
    },
    #[serde(rename = "portfolio.export")]
    Portfolio {
        path: Option<PathBuf>,
        #[serde(default)]
        preview: bool,
        preview_id: Option<String>,
    },
    #[serde(rename = "embed.status")]
    Status {},
    #[serde(rename = "embed.enable")]
    Enable { tier: Option<String> },
    #[serde(rename = "embed.disable")]
    Disable {},
    #[serde(rename = "embed.delete")]
    DeleteModel {},
    #[serde(rename = "embed.preflight")]
    Prepare { tier: Option<String> },
    #[serde(other)]
    Unknown,
}

fn library_entries(db: &ablebase_core::Db, kind: Option<&str>) -> ablebase_core::Result<Value> {
    let (mut entries, links) = db.library_snapshot()?;
    if let Some(kind) = kind {
        entries.retain(|r| r.preset == kind);
    }
    Ok(json!({
        "kinds": ablebase_core::form_schema::library_kind_descriptors(),
        "links": links,
        "entries": entries,
    }))
}

/// Decode the entire public request before discovery, SQLite initialization or repairs.
pub fn dispatch_json(input: &[u8], db_path: Option<&Path>) -> (Response, i32) {
    let mut id = None;
    let result = (|| {
        let invalid = |e: serde_json::Error| Error::InvalidParams(e.to_string());
        let value: Value = serde_json::from_slice(input).map_err(invalid)?;
        id = value.get("id").and_then(Value::as_str).map(str::to_owned);
        let request: Request = serde_json::from_slice(input).map_err(invalid)?;
        if request.schema_version != SCHEMA_VERSION {
            return Err(Error::UnsupportedSchema(request.schema_version));
        }
        // Tag only the top-level command. Nested enum failures are parameter errors.
        let mut params = match request.params {
            Value::Object(fields) => fields,
            Value::Null if value.get("params").is_none() => serde_json::Map::new(),
            _ => return Err(Error::InvalidParams("params must be an object".into())),
        };
        if params
            .insert("command".into(), Value::String(request.command.clone()))
            .is_some()
        {
            return Err(Error::InvalidParams("unexpected params.command".into()));
        }
        let command: ApiCommand = serde_json::from_value(Value::Object(params)).map_err(invalid)?;
        let path = match db_path {
            Some(p) => p.to_owned(),
            None if matches!(
                command,
                ApiCommand::Unknown
                    | ApiCommand::Status {}
                    | ApiCommand::Prepare { .. }
                    | ApiCommand::Enable { .. }
                    | ApiCommand::Disable {}
                    | ApiCommand::DeleteModel {}
            ) =>
            {
                PathBuf::new()
            }
            None => ablebase_core::Config::discover()?.db_path,
        };
        use ablebase_core::Db;
        match command {
            ApiCommand::Unknown => Err(Error::UnknownCommand(request.command)),
            ApiCommand::Open { include_entries } => {
                let db = Db::read_current(&path)?;
                db.default_template_id()?;
                db.resume_list()?;
                let mut info = json!({"db_path":path,"schema_version":db.schema_version()?});
                if include_entries {
                    info["library"] = library_entries(&db, None)?;
                } else {
                    db.records()?;
                }
                Ok(info)
            }
            ApiCommand::Revisions { target_id, limit } => {
                let revisions = Db::read_current(&path)?
                    .list_revisions(target_id.as_deref(), limit.unwrap_or(50))?;
                let items: Vec<_> = revisions
                    .iter()
                    .map(|r| {
                        let mut item = json!(r);
                        item["can_revert"] = json!(r.can_revert());
                        item
                    })
                    .collect();
                Ok(json!({"items":items}))
            }
            ApiCommand::Revert {
                id,
                confirm,
                preview_id,
                overwrite_conflicts,
            } => {
                if confirm != preview_id.is_some() {
                    return Err(Error::InvalidParams(
                        "Use confirm with preview_id only when applying a revert".into(),
                    ));
                }
                if confirm {
                    Db::open_documents(&path)?.revert_revision_checked(
                        id,
                        preview_id.as_deref().unwrap(),
                        overwrite_conflicts,
                    )
                } else {
                    Db::read_current(&path)?.preview_revert(id)
                }
            }
            ApiCommand::Portfolio {
                path: destination,
                preview,
                preview_id,
            } => {
                if preview && (destination.is_some() || preview_id.is_some()) {
                    return Err(Error::InvalidParams(
                        "Omit path and preview_id when previewing a portfolio".into(),
                    ));
                }
                let db = Db::read_current(&path)?;
                if preview {
                    ablebase_core::site_export::preview_site_export(&db)
                } else {
                    let destination = destination.ok_or_else(|| {
                        Error::InvalidParams("expected a .json destination".into())
                    })?;
                    if !destination
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                    {
                        return Err(Error::InvalidParams("expected a .json destination".into()));
                    }
                    let export = ablebase_core::site_export::write_reviewed_site_export(
                        &db,
                        &destination,
                        false,
                        preview_id.as_deref(),
                    )?;
                    Ok(
                        json!({"path":destination,"entity_count":export.entities.len(),"has_profile":export.profile.is_some()}),
                    )
                }
            }
            ApiCommand::Status {} => Ok(json!(embed::status())),
            ApiCommand::Prepare { tier } => {
                embed::Preflight::new(tier.as_deref().map(MlTier::parse).transpose()?)?.run()
            }
            ApiCommand::Enable { tier } => {
                embed::set_tier(MlTier::parse(tier.as_deref().unwrap_or("lightweight"))?)?;
                Ok(json!(embed::status()))
            }
            ApiCommand::Disable {} => {
                embed::set_tier(MlTier::Off)?;
                Ok(json!(embed::status()))
            }
            ApiCommand::DeleteModel {} => {
                embed::delete_cached_models().map_err(Error::InvalidParams)?;
                Ok(json!(embed::status()))
            }
            ApiCommand::Restore(request) => request.run(&path),
            ApiCommand::Upgrade(request) => request.run(&path, db_path.is_some()),
            ApiCommand::Info {} => {
                let version = Db::inspect(&path)?;
                Ok(
                    json!({"db_path":path,"schema_version":version,"converted_to":ablebase_core::HostState::converted_to(&path),"requires_upgrade":version != ablebase_core::db::CURRENT_SCHEMA}),
                )
            }
            ApiCommand::Create {} => {
                let db = Db::create(&path)?;
                Ok(json!({"db_path":path,"schema_version":db.schema_version()?}))
            }
            ApiCommand::Backup { path: destination } => {
                if destination
                    .extension()
                    .is_none_or(|e| !e.eq_ignore_ascii_case("zip"))
                {
                    return Err(Error::InvalidParams("expected a .zip destination".into()));
                }
                let db = Db::read_current(&path)?;
                ablebase_core::interchange::export_zip(&db, &destination, true)?;
                Ok(json!({"path":destination}))
            }
            ApiCommand::EntryCreate(req) => req.run(&path, true),
            ApiCommand::EntryUpdate(req) => req.run(&path, false),
            ApiCommand::EntryGet { entry_id } => {
                crate::evidence::get(&Db::read_current(&path)?, &entry_id)
            }
            ApiCommand::EntryList { kind } => {
                let db = Db::read_current(&path)?;
                if kind.as_deref() == Some("bullet") {
                    Ok(json!({"entries":db.list_bullets(None)?}))
                } else {
                    library_entries(&db, kind.as_deref())
                }
            }
            ApiCommand::EntryDelete { entry_id } => crate::evidence::delete(&path, &entry_id),
            ApiCommand::Link(link) => crate::evidence::link(&path, link, false),
            ApiCommand::Unlink(link) => crate::evidence::link(&path, link, true),
            ApiCommand::SaveEvidence(req) => req.run(&path),
            ApiCommand::Match(spec) => spec.run(&path),
            ApiCommand::Score(spec) => spec.run(&path),
            ApiCommand::Assemble(spec) => spec.run(&path),
            ApiCommand::Build(spec) => spec.run(&path),
            ApiCommand::Settings {
                default_template_id,
            } => {
                let db = if default_template_id.is_some() {
                    Db::open_documents(&path)?
                } else {
                    Db::read_current(&path)?
                };
                if let Some(id) = default_template_id {
                    db.with_immediate_tx(|| db.set_default_template(&id))?;
                }
                Ok(json!({"default_template_id":db.default_template_id()?}))
            }
            ApiCommand::Templates {} => {
                Ok(json!({"templates":Db::read_current(&path)?.templates()?}))
            }
            ApiCommand::TemplatePreview { template_id } => {
                crate::generate::template_preview(&Db::read_current(&path)?, &template_id)
            }
            ApiCommand::Template { template_id } => Ok(serde_json::to_value(
                Db::read_current(&path)?.template(&template_id)?,
            )?),
            ApiCommand::SaveTemplate { resume_id, name } => {
                let db = Db::open_documents(&path)?;
                Ok(serde_json::to_value(db.with_immediate_tx(|| {
                    db.save_template(&resume_id, &name)
                })?)?)
            }
            ApiCommand::DeleteTemplate {
                template_id,
                expected_revision,
            } => {
                let db = Db::open_documents(&path)?;
                db.with_immediate_tx(|| db.delete_template(&template_id, expected_revision))?;
                Ok(json!({"deleted":template_id}))
            }
            ApiCommand::Sections {} => {
                Ok(json!({"sections":ablebase_core::builder::section_choices()}))
            }
            ApiCommand::CreateResume(spec) => spec.create(&path),
            ApiCommand::Refill(req) => req.run(&path, true),
            ApiCommand::Refit(req) => req.run(&path, false),
            ApiCommand::Evidence {
                resume_id,
                section_id,
            } => crate::adjust::evidence(&path, &resume_id, section_id.as_deref()),
            ApiCommand::Edit(batch) => batch.apply(&path),
            ApiCommand::Review {
                resume_id,
                check_links,
            } => crate::review::review(&path, &resume_id, check_links),
            ApiCommand::Acknowledge {
                resume_id,
                expected_revision,
                issue_ids,
            } => crate::review::acknowledge(&path, &resume_id, expected_revision, issue_ids),
            ApiCommand::Preview {
                resume_id,
                check_links,
            } => crate::manual::preview(&path, &resume_id, check_links),
            ApiCommand::Export {
                check_links,
                resume_id,
                format,
                path: destination,
                expected_revision,
            } => crate::manual::export(
                &path,
                &resume_id,
                format,
                &destination,
                check_links,
                expected_revision,
            ),
            ApiCommand::Undo {
                resume_id,
                expected_revision,
            } => Ok(serde_json::to_value(
                Db::open_documents(&path)?.navigate_history(
                    &resume_id,
                    expected_revision,
                    false,
                )?,
            )?),
            ApiCommand::Redo {
                resume_id,
                expected_revision,
            } => Ok(serde_json::to_value(
                Db::open_documents(&path)?.navigate_history(&resume_id, expected_revision, true)?,
            )?),
            ApiCommand::List {} => Ok(json!({"resumes":Db::read_current(&path)?.resume_list()?})),
            ApiCommand::Exports { resume_id } => {
                Ok(json!({"exports":Db::read_current(&path)?.resume_exports(&resume_id)?}))
            }
            ApiCommand::Delete {
                resume_id,
                expected_revision,
            } => {
                Db::open_documents(&path)?.delete_resume(&resume_id, expected_revision)?;
                Ok(json!({"deleted":resume_id}))
            }
            ApiCommand::Duplicate { resume_id, label } => {
                let db = Db::open_documents(&path)?;
                let mut doc = db.resume(&resume_id)?.document;
                doc.acknowledgments.clear();
                Ok(serde_json::to_value(db.create_resume(label, doc)?)?)
            }
            ApiCommand::Get { resume_id } => {
                if resume_id.trim().is_empty() {
                    return Err(Error::InvalidParams("missing resume_id".into()));
                }
                Ok(serde_json::to_value(
                    Db::read_current(&path)?.resume(&resume_id)?,
                )?)
            }
        }
    })();
    Response::from_result(id, result)
}
