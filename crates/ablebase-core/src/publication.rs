//! Labeled fields share the existing ordered JSON array. Never put private
//! content under "value": earlier clients print every legacy value.
//! Résumé snapshots skip legacy `hidden: true` rows; scoring still reads them.
use crate::{
    builder::{required, Record},
    Error, Result,
};
use serde_json::Value;
use std::collections::HashSet;

pub fn destination(f: &Value, target: &str) -> bool {
    f["content"].is_string() && (f["destination"] == target || f["destination"] == "both")
}

pub fn web_address(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && !s.chars().any(|c| c.is_control() || c.is_whitespace())
        && s.split('#').next().is_some_and(|v| {
            v.parse::<ureq::http::Uri>()
                .is_ok_and(|u| u.host().is_some_and(|h| !h.is_empty()))
        })
}

impl Record {
    pub fn published<'a>(&'a self, target: &'a str) -> impl Iterator<Item = &'a Value> {
        self.fields
            .as_array()
            .into_iter()
            .flatten()
            .filter(move |f| destination(f, target))
    }

    pub(crate) fn validate_publication(&self) -> Result<()> {
        let mut ids = HashSet::new();
        let mut resume = HashSet::new();
        let mut site = HashSet::new();
        if self.preset == "profile" {
            if let Some(map) = self.data["links"].as_object() {
                for key in map.keys() {
                    resume.insert(key.to_lowercase());
                    site.insert(key.to_lowercase());
                }
            }
        } else {
            for key in ["url", "github"] {
                if self.data[key].as_str().is_some_and(|v| !v.is_empty()) {
                    resume.insert(key.into());
                    site.insert(if key == "url" { "website" } else { key }.into());
                }
            }
        }
        for f in self.fields.as_array().into_iter().flatten() {
            if f.get("content").is_none() && f.get("destination").is_none() {
                if !f["value"].is_string() {
                    return Err(Error::InvalidParams("invalid field value".into()));
                }
                continue;
            }
            let raw_label = required(f, "label")?;
            let label = raw_label.trim();
            if raw_label != label {
                return Err(Error::InvalidParams(format!(
                    "remove leading or trailing spaces from label '{label}'"
                )));
            }
            let value = required(f, "content")?;
            let kind = required(f, "kind")?;
            if !ids.insert(required(f, "id")?)
                || f.get("value").is_some()
                || !f["role"].is_null()
                || !matches!(kind, "link" | "text")
                || !matches!(
                    f.get("destination").map(Value::as_str),
                    None | Some(Some("library" | "resume" | "portfolio" | "both"))
                )
            {
                return Err(Error::InvalidParams(format!(
                    "invalid field or duplicate identity for {label}"
                )));
            }
            if kind == "link" && !web_address(value) {
                return Err(Error::InvalidParams(format!(
                    "invalid web address for {label}"
                )));
            }
            if (destination(f, "resume")
                && (self.preset == "skill" || (self.preset == "profile" && kind == "text")))
                || (destination(f, "portfolio") && self.id.starts_with("custom/"))
            {
                return Err(Error::InvalidParams(format!(
                    "unsupported destination for {label}"
                )));
            }
            if kind == "link"
                && ((destination(f, "resume") && !resume.insert(label.to_lowercase()))
                    || (destination(f, "portfolio") && !site.insert(label.to_lowercase())))
            {
                return Err(Error::InvalidParams(format!(
                    "choose a distinct link label for {label}"
                )));
            }
        }
        Ok(())
    }
}
