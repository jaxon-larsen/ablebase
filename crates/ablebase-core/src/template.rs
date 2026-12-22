//! Reusable design and section rules. Never store a draft's wording in a template.
use crate::{
    builder::{self, Outline, Section, Style},
    store::{decode, new_id},
    Db, Error, Result,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub style: Style,
    pub sections: Vec<Section>,
    #[serde(deserialize_with = "deserialize_pages")]
    pub page_target: u32,
}

pub fn pages(value: f64) -> Result<u32> {
    if value.fract() != 0. || !(0. ..=u32::MAX as f64).contains(&value) {
        return Err(Error::InvalidParams(
            "page_target must be a whole number or zero".into(),
        ));
    }
    Ok(value as u32)
}

pub fn deserialize_pages<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<u32, D::Error> {
    pages(f64::deserialize(d)?).map_err(serde::de::Error::custom)
}

#[derive(Serialize)]
pub struct Template {
    pub template_id: String,
    pub name: String,
    pub revision: u64,
    pub built_in: bool,
    #[serde(flatten)]
    pub definition: Definition,
}

impl Definition {
    pub fn into_outline(self) -> Result<(Outline, u32)> {
        let mut outline = Outline {
            sections: self.sections,
            style: self.style,
            ..Default::default()
        };
        for section in &outline.sections {
            if section.id.is_empty() || !section.placements.is_empty() {
                return Err(Error::InvalidParams(
                    "expected section definitions with nonempty IDs and no placements".into(),
                ));
            }
            section.validate_limits()?;
        }
        outline.validate()?;
        Ok((outline, self.page_target))
    }
}

impl Db {
    pub fn template(&self, id: &str) -> Result<Template> {
        if let Some((_, name, _, _)) = builder::STARTERS.iter().find(|t| t.0 == id) {
            let (outline, page_target) = builder::starter(id)?;
            return Ok(Template {
                template_id: id.into(),
                name: (*name).into(),
                revision: 1,
                built_in: true,
                definition: Definition {
                    sections: outline.sections,
                    style: outline.style,
                    page_target,
                },
            });
        }
        let (name, revision, raw): (String, u64, String) = self
            .conn()
            .query_row(
                "SELECT name,revision,definition FROM template WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(id.into()))?;
        Ok(Template {
            template_id: id.into(),
            name,
            revision,
            built_in: false,
            definition: decode(&raw)?,
        })
    }

    pub fn templates(&self) -> Result<Vec<Template>> {
        let mut items = builder::STARTERS
            .iter()
            .map(|s| self.template(s.0))
            .collect::<Result<Vec<_>>>()?;
        let mut stmt = self
            .conn()
            .prepare("SELECT id FROM template ORDER BY name,id")?;
        for id in stmt.query_map([], |r| r.get::<_, String>(0))? {
            items.push(self.template(&id?)?);
        }
        Ok(items)
    }

    pub fn save_template(&self, resume_id: &str, name: &str) -> Result<Template> {
        if name.trim().is_empty() {
            return Err(Error::InvalidParams("missing template name".into()));
        }
        let doc = self.resume(resume_id)?.document;
        let sections = doc
            .sections
            .into_iter()
            .map(|section| section.with_placements(vec![]))
            .collect();
        let definition = Definition {
            style: doc.style,
            sections,
            page_target: doc.page_target,
        };
        let raw = serde_json::to_string(&definition)?;
        definition.into_outline()?;
        let id = new_id();
        self.conn().execute(
            "INSERT INTO template(id,name,revision,definition) VALUES(?1,?2,1,?3)",
            params![id, name, raw],
        )?;
        self.template(&id)
    }

    pub fn set_default_template(&self, id: &str) -> Result<()> {
        self.template(id)?.definition.into_outline()?;
        self.conn().execute(
            "UPDATE meta SET value=?1 WHERE key='default_template_id'",
            [id],
        )?;
        Ok(())
    }

    pub fn delete_template(&self, id: &str, expected_revision: u64) -> Result<()> {
        let template = self.template(id)?;
        if template.built_in {
            return Err(Error::InvalidParams(
                "built-in templates cannot be deleted".into(),
            ));
        }
        if template.revision != expected_revision {
            return Err(Error::Conflict("stale template revision".into()));
        }
        if self.default_template_id()? == id {
            self.set_default_template("professional")?;
        }
        self.conn()
            .execute("DELETE FROM template WHERE id=?1", [id])?;
        Ok(())
    }
}
