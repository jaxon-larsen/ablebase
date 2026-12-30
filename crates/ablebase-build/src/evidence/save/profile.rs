use super::*;

impl Save {
    /// Contact sharing is field-by-field. The Library summary has a separate
    /// document occurrence and is never inferred from a contact line.
    pub(super) fn profile(&self, db: &Db, r: &mut Resume) -> Result<Value> {
        if self.action == Action::Alternative
            || !self.skills.is_empty()
            || self.parent_id.is_some()
            || self.skill_id.is_some()
            || !self.child_ids.is_empty()
            || !self.mapped_fields.is_empty()
        {
            return Err(invalid("Select only profile fields or a summary"));
        }
        let before = match get(db, "profile") {
            Ok(entry) => entry,
            Err(Error::NotFound(_)) => Value::Null,
            Err(e) => return Err(e),
        };
        let create = before.is_null();
        if create != (self.action == Action::Create) {
            return Err(Error::Conflict(
                "Profile changed. Review the current profile.".into(),
            ));
        }
        let mut data = Map::new();
        let mut links = Map::new();
        let mut link_destinations = Vec::new();
        let mut fields = before["fields"].as_array().cloned().unwrap_or_default();
        if self.placement_id == "profile" {
            for key in &self.fields {
                if !matches!(
                    key.as_str(),
                    "full_name" | "email" | "location" | "headline" | "phone"
                ) {
                    return Err(invalid("unknown contact field"));
                }
                let value = r
                    .document
                    .profile
                    .get(key)
                    .ok_or_else(|| invalid("missing contact value"))?;
                data.insert(key.clone(), json!(value));
            }
            let mut legacy = Map::new();
            for key in &self.links {
                let url = r
                    .document
                    .profile_links
                    .get(key)
                    .ok_or_else(|| invalid("unknown contact link"))?;
                if !ablebase_core::publication::web_address(url) {
                    return Err(invalid("Select a web address for this profile link"));
                }
                let mut targets = LinkTargets {
                    fields: &mut fields,
                    legacy_links: &mut legacy,
                    data: &mut data,
                    shared_links: &mut links,
                };
                link_destinations.push(upsert_shared_link(
                    "profile",
                    &before,
                    &mut targets,
                    key,
                    url,
                ));
            }
            if !legacy.is_empty() {
                data.insert("links".into(), Value::Object(legacy));
            }
        } else {
            let p = placement_mut(&mut r.document, &self.placement_id)?;
            if p.kind != "paragraph"
                || p.source_id.as_deref().is_some_and(|id| id != "profile")
                || self.fields != ["text"]
                || !self.links.is_empty()
                || create
            {
                return Err(invalid(
                    "Map a paragraph explicitly to an existing profile summary",
                ));
            }
            data.insert("summary".into(), json!(p.fields["text"]));
            p.source_id = Some("profile".into());
        }
        if data.is_empty() && links.is_empty() {
            return Err(invalid("Choose at least one field to share"));
        }
        let token = ablebase_render::sha256_hex(&serde_json::to_vec(&json!([
            self.resume_id,
            self.expected_revision,
            self.placement_id,
            r.document,
            before,
            data,
            links,
            link_destinations
        ]))?);
        if self.confirm && self.preview_id.as_ref() != Some(&token) {
            return Err(Error::Conflict(
                "The profile or pending edit changed. Preview again.".into(),
            ));
        }
        let mut result = json!({"preview_id":token,"before":before,"action":self.action,"kind":"profile","patch":data,"shared_links":links,"link_destinations":link_destinations,"skills":[],"children":[]});
        let scratch;
        let target = if self.confirm {
            db
        } else {
            scratch = db.evidence_preview(None, false)?;
            &scratch
        };
        Write {
            kind: Some("profile".into()),
            entry_id: (!create).then(|| "profile".into()),
            fields: (!links.is_empty()).then(|| json!(fields)),
            data,
            ..Default::default()
        }
        .write(target, create)?;
        if self.placement_id == "profile" {
            let current = crate::generate::snapshot::contact(&target.record("profile")?);
            let baseline = r
                .document
                .contact_baseline
                .get_or_insert_with(|| current.clone());
            for key in &self.fields {
                if let Some(v) = current.fields.get(key) {
                    baseline.fields.insert(key.clone(), v.clone());
                } else {
                    baseline.fields.remove(key);
                }
            }
            for destination in &link_destinations {
                let key = destination["label"]
                    .as_str()
                    .ok_or_else(|| invalid("Missing link label"))?;
                if let Some(v) = current.links.get(key) {
                    baseline.links.insert(key.to_owned(), v.clone());
                }
            }
        }
        if self.confirm {
            result["source_id"] = json!("profile");
        }
        Ok(result)
    }
}
