//! Generic entry storage. Preset-specific Rust models are projections of the same records.
use crate::{Db, EntityKind, Error, Included, PresentationOverrides, Result};
use rusqlite::{params, OptionalExtension};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
pub(crate) fn decode<T: DeserializeOwned>(s: &str) -> Result<T> {
    serde_json::from_str(s).map_err(|e| Error::InvalidParams(format!("invalid stored data: {e}")))
}
impl Db {
    pub(crate) fn migrate_entries(&self) -> Result<()> {
        let c = self.conn();
        c.execute_batch(include_str!("../migrations/009_entries.sql"))?;
        for kind in EntityKind::ALL {
            if kind == EntityKind::Bullet {
                continue;
            }
            let table = kind.table().unwrap();
            // Column names come only from the built-in v8 schema.
            let mut stmt = c.prepare(&format!("SELECT * FROM {table}"))?;
            let cols: Vec<String> = stmt.column_names().iter().map(|n| n.to_string()).collect();
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let mut data = json!({});
                for (i, col) in cols.iter().enumerate() {
                    let key = col.strip_suffix("_json").unwrap_or(col);
                    let v = match row.get_ref(i)? {
                        rusqlite::types::ValueRef::Null => Value::Null,
                        rusqlite::types::ValueRef::Integer(n)
                            if matches!(
                                key,
                                "exclude" | "exclude_from_portfolio" | "case_sensitive"
                            ) =>
                        {
                            json!(n != 0)
                        }
                        rusqlite::types::ValueRef::Integer(n) => json!(n),
                        rusqlite::types::ValueRef::Real(n) => json!(n),
                        rusqlite::types::ValueRef::Text(_) if key != col => {
                            decode(&row.get::<_, String>(i)?)?
                        }
                        _ => json!(row.get::<_, String>(i)?),
                    };
                    data[key] = v;
                }
                let id = data["id"]
                    .as_str()
                    .ok_or_else(|| Error::Internal("missing entry id".into()))?;
                let public = (!data["exclude_from_portfolio"].as_bool().unwrap_or(false))
                    .then(|| data["notes"].as_str())
                    .flatten();
                c.execute(
                    "INSERT INTO entry(id,preset,data,portfolio_description) VALUES (?1,?2,?3,?4)",
                    params![id, kind.as_str(), data.to_string(), public],
                )?;
                self.get_entity(kind, id)?;
            }
            drop(rows);
            drop(stmt);
            c.execute_batch(&format!("DROP TABLE {table}"))?;
        }
        let mut ids = std::collections::HashMap::new();
        for b in self.list_bullets(None)? {
            let id = format!("{}:{}", b.entity_id, new_id());
            c.execute("UPDATE bullet SET id=?1 WHERE id=?2", params![id, b.id])?;
            c.execute(
                "INSERT INTO identity_registry(id,kind,legacy) VALUES (?1,'bullet',?2)",
                params![id, b.id],
            )?;
            ids.insert(b.id, id.clone());
            ids.insert(format!("{}:{}", b.entity_id, b.position), id);
        }
        let mut stmt=c.prepare("SELECT id,included_json,presentation_json,score_snapshot,confirmed_skills_json FROM selection")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let mut included: Value = decode(&row.get::<_, String>(1)?)?;
            let mut presentation: Value = decode(&row.get::<_, String>(2)?)?;
            let mut scores: Option<Value> = row
                .get::<_, Option<String>>(3)?
                .map(|s| decode(&s))
                .transpose()?;
            if let Some(s) = row.get::<_, Option<String>>(4)? {
                decode::<Vec<String>>(&s)?;
            }
            crate::revision::rewrite_ids(&mut included, &ids);
            crate::revision::rewrite_ids(&mut presentation, &ids);
            if let Some(s) = scores.as_mut() {
                crate::revision::rewrite_ids(s, &ids);
            }
            let mut picks: Included = decode(&included.to_string())?;
            let mut prefs: PresentationOverrides = decode(&presentation.to_string())?;
            let exists_in_registry = |key: &str| -> Result<bool> {
                Ok(c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM identity_registry WHERE id=?1)",
                    [key],
                    |r| r.get::<_, bool>(0),
                )?)
            };
            let keep_valid = |list: &mut Vec<String>| -> Result<()> {
                let mut retained = Vec::with_capacity(list.len());
                for key in list.drain(..) {
                    if exists_in_registry(&key)? {
                        retained.push(key);
                    }
                }
                *list = retained;
                Ok(())
            };
            keep_valid(&mut picks.entities)?;
            keep_valid(&mut picks.skills)?;
            keep_valid(&mut picks.bullets)?;
            keep_valid(&mut prefs.pinned_bullets)?;
            keep_valid(&mut prefs.pinned_entities)?;
            keep_valid(&mut prefs.hidden)?;
            keep_valid(&mut prefs.bullet_order)?;
            keep_valid(&mut prefs.entity_order)?;
            c.execute(
                "UPDATE selection SET included_json=?1,presentation_json=?2,score_snapshot=?3 WHERE id=?4",
                params![
                    serde_json::to_string(&picks)?,
                    serde_json::to_string(&prefs)?,
                    scores.map(|v| v.to_string()),
                    id
                ],
            )?;
        }
        if c.query_row("SELECT EXISTS(SELECT 1 FROM entity_link l LEFT JOIN entry a ON l.from_id=a.id LEFT JOIN entry b ON l.to_id=b.id WHERE a.id IS NULL OR b.id IS NULL)",[],|r|r.get::<_,bool>(0))?{
            return Err(Error::Conflict("unresolved link during entry migration".into()))
        }
        // Keep historical revision JSON intact. Restore translates its identifiers via the registry.
        if let Some(s) = c
            .query_row(
                "SELECT value FROM meta WHERE key='library_settings'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        {
            decode::<Value>(&s)?;
        }
        Ok(())
    }
    pub fn state(&self, collection: &str, key: &str) -> Result<Option<Value>> {
        self.conn()
            .query_row(
                "SELECT value FROM builder_state WHERE collection=?1 AND key=?2",
                params![collection, key],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .map(|s| decode(&s))
            .transpose()
    }
    pub fn set_state(&self, collection: &str, key: &str, value: &Value) -> Result<()> {
        self.conn().execute("INSERT INTO builder_state VALUES(?1,?2,?3) ON CONFLICT(collection,key) DO UPDATE SET value=excluded.value",params![collection,key,value.to_string()])?;
        Ok(())
    }
    pub fn states(&self, collection: &str) -> Result<Vec<Value>> {
        let mut stmt = self
            .conn()
            .prepare("SELECT value FROM builder_state WHERE collection=?1 ORDER BY key")?;
        let rows = stmt.query_map([collection], |r| r.get::<_, String>(0))?;
        rows.map(|r| decode(&r?)).collect()
    }
    pub fn remove_state(&self, collection: &str, key: &str) -> Result<()> {
        self.conn().execute(
            "DELETE FROM builder_state WHERE collection=?1 AND key=?2",
            params![collection, key],
        )?;
        Ok(())
    }
    pub(crate) fn write_entry(
        &self,
        preset: &str,
        id: &str,
        data: &impl Serialize,
    ) -> Result<String> {
        let mut v = json!(data);
        if preset != "profile" && v["exclude_from_portfolio"].is_null() {
            let old = self
                .conn()
                .query_row(
                    "SELECT json_extract(data,'$.exclude_from_portfolio') FROM entry WHERE id=?1",
                    [id],
                    |r| r.get::<_, bool>(0),
                )
                .optional()?;
            v["exclude_from_portfolio"] =
                json!(old.unwrap_or_else(|| v["exclude"].as_bool().unwrap_or(false)));
        }
        let count=self.conn().execute("INSERT INTO entry(id,preset,data) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET data=json_set(excluded.data,'$.created_at',json_extract(entry.data,'$.created_at')) WHERE entry.preset=excluded.preset AND entry.preset!='profile'",params![id,preset,v.to_string()])?;
        if count == 0 {
            if preset != "profile" {
                return Err(Error::Conflict(format!("conflicting preset for {id}")));
            }
            self.conn().execute(
                "UPDATE entry SET data=?1 WHERE id='profile'",
                [v.to_string()],
            )?;
        }
        Ok(id.into())
    }
    pub(crate) fn read_entry<T: DeserializeOwned>(&self, preset: &str, id: &str) -> Result<T> {
        let data: String = self
            .conn()
            .query_row(
                "SELECT data FROM entry WHERE id=?1 AND preset=?2",
                params![id, preset],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(id.into()))?;
        decode(&data)
    }
    pub(crate) fn read_entries<T: DeserializeOwned>(&self, preset: &str) -> Result<Vec<T>> {
        let mut stmt = self.conn().prepare(
            "SELECT data FROM entry WHERE preset=?1 ORDER BY json_extract(data,'$.sort_hint'),id",
        )?;
        let rows = stmt.query_map([preset], |r| r.get::<_, String>(0))?;
        rows.map(|r| decode(&r?)).collect()
    }
    pub fn portfolio_description(&self, id: &str) -> Result<Option<String>> {
        Ok(self.conn().query_row(
            "SELECT portfolio_description FROM entry WHERE id=?1",
            [id],
            |r| r.get(0),
        )?)
    }
    pub fn is_retired(&self, id: &str) -> Result<bool> {
        Ok(self
            .conn()
            .query_row(
                "SELECT retired FROM identity_registry WHERE id=?1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(false))
    }
    pub fn create_bullet(
        &self,
        parent: &str,
        text: &str,
        exclude: bool,
        private: bool,
    ) -> Result<String> {
        let preset: String = self
            .conn()
            .query_row("SELECT preset FROM entry WHERE id=?1", [parent], |r| {
                r.get(0)
            })
            .optional()?
            .ok_or_else(|| Error::NotFound(parent.into()))?;
        if text.trim().is_empty() || matches!(preset.as_str(), "profile" | "skill") {
            return Err(Error::InvalidParams(
                "expected bullet text and a supporting entry".into(),
            ));
        }
        let id = format!("{parent}:{}", new_id());
        self.conn().execute("INSERT INTO bullet(id,entity_id,entity_kind,position,text,exclude,exclude_from_portfolio) SELECT ?1,?2,?3,COALESCE(MAX(position),-1)+1,?4,?5,?6 FROM bullet WHERE entity_id=?2",params![id,parent,preset,text.trim(),exclude,private])?;
        Ok(id)
    }
}
