use rusqlite::{params, OptionalExtension};

use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::*;
use crate::timeutil::now_iso;

impl Db {
    pub fn upsert_profile(&self, mut p: Profile) -> Result<String> {
        p.id = "profile".into();
        p.updated_at = now_iso();
        self.write_entry("profile", "profile", &p)
    }
    pub fn get_profile(&self) -> Result<Profile> {
        self.read_entry("profile", "profile")
    }
    pub fn upsert_experience(&self, mut e: Experience) -> Result<String> {
        if e.created_at.is_empty() {
            e.created_at = now_iso();
        }
        e.updated_at = now_iso();
        self.write_entry("experience", &e.id, &e)
    }
    pub fn get_experience(&self, id: &str) -> Result<Experience> {
        self.read_entry("experience", id)
    }
    pub fn list_experience(&self) -> Result<Vec<Experience>> {
        self.read_entries("experience")
    }
    pub fn upsert_education(&self, mut e: Education) -> Result<String> {
        if e.created_at.is_empty() {
            e.created_at = now_iso();
        }
        e.updated_at = now_iso();
        self.write_entry("education", &e.id, &e)
    }
    pub fn get_education(&self, id: &str) -> Result<Education> {
        self.read_entry("education", id)
    }
    pub fn list_education(&self) -> Result<Vec<Education>> {
        self.read_entries("education")
    }
    pub fn upsert_project(&self, mut e: Project) -> Result<String> {
        if e.created_at.is_empty() {
            e.created_at = now_iso();
        }
        e.updated_at = now_iso();
        self.write_entry("project", &e.id, &e)
    }
    pub fn get_project(&self, id: &str) -> Result<Project> {
        self.read_entry("project", id)
    }
    pub fn list_projects(&self) -> Result<Vec<Project>> {
        self.read_entries("project")
    }
    pub fn upsert_skill(&self, mut e: Skill) -> Result<String> {
        if e.created_at.is_empty() {
            e.created_at = now_iso();
        }
        e.updated_at = now_iso();
        if e.skill_kind.is_empty() {
            e.skill_kind = "skill".into();
        }
        self.write_entry("skill", &e.id, &e)
    }
    pub fn get_skill(&self, id: &str) -> Result<Skill> {
        self.read_entry("skill", id)
    }
    pub fn list_skills(&self) -> Result<Vec<Skill>> {
        self.read_entries("skill")
    }
    pub fn upsert_award(&self, mut e: Award) -> Result<String> {
        if e.created_at.is_empty() {
            e.created_at = now_iso();
        }
        e.updated_at = now_iso();
        self.write_entry("award", &e.id, &e)
    }
    pub fn get_award(&self, id: &str) -> Result<Award> {
        self.read_entry("award", id)
    }
    pub fn list_awards(&self) -> Result<Vec<Award>> {
        self.read_entries("award")
    }
    pub fn upsert_certification(&self, mut e: Certification) -> Result<String> {
        if e.created_at.is_empty() {
            e.created_at = now_iso();
        }
        e.updated_at = now_iso();
        self.write_entry("certification", &e.id, &e)
    }
    pub fn get_certification(&self, id: &str) -> Result<Certification> {
        self.read_entry("certification", id)
    }
    pub fn list_certifications(&self) -> Result<Vec<Certification>> {
        self.read_entries("certification")
    }
    pub fn upsert_class(&self, mut e: Class) -> Result<String> {
        if e.created_at.is_empty() {
            e.created_at = now_iso();
        }
        e.updated_at = now_iso();
        self.write_entry("class", &e.id, &e)
    }
    pub fn get_class(&self, id: &str) -> Result<Class> {
        self.read_entry("class", id)
    }
    pub fn list_classes(&self) -> Result<Vec<Class>> {
        self.read_entries("class")
    }
    pub fn upsert_publication(&self, mut e: Publication) -> Result<String> {
        if e.created_at.is_empty() {
            e.created_at = now_iso();
        }
        e.updated_at = now_iso();
        self.write_entry("publication", &e.id, &e)
    }
    pub fn get_publication(&self, id: &str) -> Result<Publication> {
        self.read_entry("publication", id)
    }
    pub fn list_publications(&self) -> Result<Vec<Publication>> {
        self.read_entries("publication")
    }
    /// Canonical unordered endpoint ordering for `entity_link` storage:
    /// if one endpoint is a skill or tool (`skills/` / `tools/`), it is `from_id`;
    /// otherwise the lexicographically smaller ID is `from_id`.
    pub(crate) fn canonical_link_pair(a: &str, b: &str) -> (String, String) {
        let a_skill = EntityKind::Skill.id_matches(a);
        let b_skill = EntityKind::Skill.id_matches(b);
        if a_skill && !b_skill {
            (a.to_string(), b.to_string())
        } else if b_skill && !a_skill {
            (b.to_string(), a.to_string())
        } else if a <= b {
            (a.to_string(), b.to_string())
        } else {
            (b.to_string(), a.to_string())
        }
    }

    pub fn upsert_entity_link(&self, link: EntityLink) -> Result<()> {
        self.insert_canonical_link(link, false)
    }

    pub(crate) fn insert_canonical_link(
        &self,
        link: EntityLink,
        allow_skill_to_skill: bool,
    ) -> Result<()> {
        let from_raw = link.from_id.trim();
        let to_raw = link.to_id.trim();
        if from_raw.is_empty() || to_raw.is_empty() {
            return Err(Error::InvalidParams(
                "link from_id and to_id must not be empty".into(),
            ));
        }
        if from_raw.chars().any(char::is_whitespace) || to_raw.chars().any(char::is_whitespace) {
            return Err(Error::InvalidParams(
                "link ids must not contain whitespace".into(),
            ));
        }
        if from_raw == to_raw {
            return Err(Error::InvalidParams(
                "cannot link an entity to itself".into(),
            ));
        }
        if from_raw.contains("//") || to_raw.contains("//") {
            return Err(Error::InvalidParams(
                "link ids must not contain '//'".into(),
            ));
        }
        if !allow_skill_to_skill
            && EntityKind::Skill.id_matches(from_raw)
            && EntityKind::Skill.id_matches(to_raw)
        {
            return Err(Error::InvalidParams(format!(
                "skill-to-skill links are not supported ({from_raw} ↔ {to_raw}); link skills to evidence entities"
            )));
        }
        for target in [from_raw, to_raw] {
            if target.starts_with("custom/") {
                self.record(target)?;
                continue;
            }
            let Some(kind) = EntityKind::from_id(target) else {
                return Err(Error::InvalidParams(format!(
                    "invalid link target id: {target}"
                )));
            };
            if self.get_entity_opt(kind, target)?.is_none() {
                return Err(Error::NotFound(format!("link target:{target}")));
            }
        }
        let (from_id, to_id) = Self::canonical_link_pair(from_raw, to_raw);
        let rel = if link.rel.trim().is_empty() {
            "related".to_string()
        } else {
            link.rel.trim().to_string()
        };
        Self::insert_link_if_pair_absent(self.conn(), &from_id, &to_id, &rel)?;
        Ok(())
    }

    /// Sort links so rows already stored in canonical direction come before reverse-direction rows.
    pub(crate) fn sort_links_canonical_first(links: &mut [EntityLink]) {
        links.sort_by_key(|l| {
            let (cf, ct) = Self::canonical_link_pair(&l.from_id, &l.to_id);
            let is_canonical = l.from_id == cf && l.to_id == ct;
            (!is_canonical, l.rel.clone(), cf, ct)
        });
    }

    /// Insert an `entity_link` row only if neither direction already exists in SQLite.
    pub(crate) fn insert_link_if_pair_absent(
        conn: &rusqlite::Connection,
        from_id: &str,
        to_id: &str,
        rel: &str,
    ) -> Result<()> {
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM entity_link WHERE (from_id=?1 AND to_id=?2) OR (from_id=?2 AND to_id=?1))",
            params![from_id, to_id],
            |r| r.get(0),
        )?;
        if !exists {
            conn.execute(
                "INSERT OR IGNORE INTO entity_link (from_id, to_id, rel) VALUES (?1, ?2, ?3)",
                params![from_id, to_id, rel],
            )?;
        }
        Ok(())
    }

    pub fn delete_entity_link(
        &self,
        from_id: &str,
        to_id: &str,
        _rel: Option<&str>,
    ) -> Result<usize> {
        let a = from_id.trim();
        let b = to_id.trim();
        let n = self.conn().execute(
            "DELETE FROM entity_link WHERE (from_id=?1 AND to_id=?2) OR (from_id=?2 AND to_id=?1)",
            params![a, b],
        )?;
        Ok(n)
    }

    /// Canonicalize and deduplicate raw `entity_link` rows by unordered `{from_id, to_id}` pair,
    /// preferring rows already stored in canonical direction (and lexicographically smallest `rel`).
    pub(crate) fn dedup_canonical_links(raw_links: Vec<EntityLink>) -> Vec<EntityLink> {
        let mut deduped: std::collections::BTreeMap<(String, String), (bool, EntityLink)> =
            std::collections::BTreeMap::new();
        for raw in raw_links {
            if raw.from_id == raw.to_id {
                continue;
            }
            let key = Self::canonical_link_pair(&raw.from_id, &raw.to_id);
            let is_canonical = raw.from_id == key.0 && raw.to_id == key.1;
            let rel = if raw.rel.trim().is_empty() {
                "related".to_string()
            } else {
                raw.rel.trim().to_string()
            };
            let candidate = EntityLink {
                from_id: key.0.clone(),
                to_id: key.1.clone(),
                rel,
            };
            match deduped.get_mut(&key) {
                Some((prev_canonical, prev)) => {
                    if (!*prev_canonical && is_canonical)
                        || (*prev_canonical == is_canonical && candidate.rel < prev.rel)
                    {
                        *prev_canonical = is_canonical;
                        *prev = candidate;
                    }
                }
                None => {
                    deduped.insert(key, (is_canonical, candidate));
                }
            }
        }
        let mut out: Vec<EntityLink> = deduped.into_values().map(|(_, link)| link).collect();
        out.sort_by(|a, b| {
            a.from_id
                .cmp(&b.from_id)
                .then_with(|| a.rel.cmp(&b.rel))
                .then_with(|| a.to_id.cmp(&b.to_id))
        });
        out
    }

    pub fn list_entity_links(&self, entity_id: Option<&str>) -> Result<Vec<EntityLink>> {
        let row_to_link = |r: &rusqlite::Row<'_>| {
            Ok(EntityLink {
                from_id: r.get(0)?,
                to_id: r.get(1)?,
                rel: r.get(2)?,
            })
        };
        let raw_links = if let Some(id) = entity_id {
            let mut stmt = self.conn().prepare(
                "SELECT from_id, to_id, rel FROM entity_link WHERE from_id=?1 OR to_id=?1 ORDER BY from_id, rel, to_id",
            )?;
            let rows = stmt.query_map(params![id], row_to_link)?;
            rows.collect::<std::result::Result<Vec<_>, _>>()
                .map_err(Error::from)?
        } else {
            let mut stmt = self.conn().prepare(
                "SELECT from_id, to_id, rel FROM entity_link ORDER BY from_id, rel, to_id",
            )?;
            let rows = stmt.query_map([], row_to_link)?;
            rows.collect::<std::result::Result<Vec<_>, _>>()
                .map_err(Error::from)?
        };
        Ok(Self::dedup_canonical_links(raw_links))
    }

    pub fn upsert_bullet(&self, b: Bullet) -> Result<String> {
        self.conn().execute(
            "INSERT INTO bullet (id, entity_id, entity_kind, position, text, exclude, exclude_from_portfolio)
             VALUES (?1,?2,?3,?4,?5,?6, COALESCE(?7, ?6))
             ON CONFLICT(id) DO UPDATE SET
               entity_id=excluded.entity_id, entity_kind=excluded.entity_kind,
               position=excluded.position, text=excluded.text, exclude=excluded.exclude,
               exclude_from_portfolio=COALESCE(?7, bullet.exclude_from_portfolio)",
            params![
                b.id,
                b.entity_id,
                b.entity_kind,
                b.position,
                b.text,
                b.exclude as i64,
                b.exclude_from_portfolio
            ],
        )?;
        Ok(b.id)
    }

    /// Selection inputs may use a current library position. Persist only the
    /// actual row id, even when a migration registered a different legacy alias.
    pub fn resolve_bullet_id(&self, raw: &str) -> Result<String> {
        let id = if let Some(reference) = crate::BulletRef::parse(raw) {
            self.conn()
                .query_row(
                    "SELECT id FROM bullet WHERE entity_id=?1 AND position=?2",
                    params![reference.entity_id, reference.position],
                    |row| row.get(0),
                )
                .optional()?
        } else {
            self.conn()
                .query_row("SELECT id FROM bullet WHERE id=?1", [raw], |row| row.get(0))
                .optional()?
        };
        id.ok_or_else(|| Error::InvalidParams(format!("unknown bullet reference: {raw}")))
    }

    pub fn get_bullet(&self, id: &str) -> Result<Bullet> {
        self.conn()
            .query_row(
                "SELECT id, entity_id, entity_kind, position, text, exclude, exclude_from_portfolio FROM bullet WHERE id=COALESCE((SELECT id FROM identity_registry WHERE legacy=?1),?1)",
                params![id],
                |r| {
                    Ok(Bullet {
                        id: r.get(0)?,
                        entity_id: r.get(1)?,
                        entity_kind: r.get(2)?,
                        position: r.get(3)?,
                        text: r.get(4)?,
                        exclude: r.get::<_, i64>(5)? != 0,
                        exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
                    })
                },
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("bullet:{id}")))
    }

    pub fn list_bullets(&self, entity_id: Option<&str>) -> Result<Vec<Bullet>> {
        if let Some(eid) = entity_id {
            let mut stmt = self.conn().prepare(
                "SELECT id, entity_id, entity_kind, position, text, exclude, exclude_from_portfolio FROM bullet
                 WHERE entity_id=?1 ORDER BY position",
            )?;
            let rows = stmt.query_map(params![eid], |r| {
                Ok(Bullet {
                    id: r.get(0)?,
                    entity_id: r.get(1)?,
                    entity_kind: r.get(2)?,
                    position: r.get(3)?,
                    text: r.get(4)?,
                    exclude: r.get::<_, i64>(5)? != 0,
                    exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
                })
            })?;
            return rows
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(Error::from);
        }
        let mut stmt = self.conn().prepare(
            "SELECT id, entity_id, entity_kind, position, text, exclude, exclude_from_portfolio FROM bullet
             ORDER BY entity_id, position",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Bullet {
                id: r.get(0)?,
                entity_id: r.get(1)?,
                entity_kind: r.get(2)?,
                position: r.get(3)?,
                text: r.get(4)?,
                exclude: r.get::<_, i64>(5)? != 0,
                exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn delete_entity(&self, kind: EntityKind, id: &str) -> Result<()> {
        self.delete_preset(kind.as_str(), id)
    }

    pub(crate) fn delete_preset(&self, preset: &str, id: &str) -> Result<()> {
        if preset == "profile" {
            return Err(Error::InvalidParams(
                "cannot delete profile; upsert instead".into(),
            ));
        }
        let n = if preset == "bullet" {
            self.conn()
                .execute("DELETE FROM bullet WHERE id=?1", [id])?
        } else {
            self.conn().execute(
                "DELETE FROM entry WHERE id=?1 AND preset=?2",
                params![id, preset],
            )?
        };
        if n == 0 {
            return Err(Error::NotFound(format!("{}:{id}", preset)));
        }
        if preset != "bullet" {
            self.conn()
                .execute("DELETE FROM bullet WHERE entity_id=?1", params![id])?;

            self.conn().execute(
                "DELETE FROM entity_link WHERE from_id=?1 OR to_id=?1",
                params![id],
            )?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn certification_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_certification(Certification {
            id: "certifications/demo".into(),
            name: "Demo Cert".into(),
            issuer: Some("Example Org".into()),
            date: Some("2024".into()),
            expires: None,
            credential_id: Some("ABC-123".into()),
            url: Some("https://example.com/verify".into()),
            notes: None,
            keywords: vec!["demo".into()],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        let c = db.get_certification("certifications/demo").unwrap();
        assert_eq!(c.name, "Demo Cert");
        assert_eq!(c.issuer.as_deref(), Some("Example Org"));
        assert_eq!(c.credential_id.as_deref(), Some("ABC-123"));
        assert_eq!(db.list_certifications().unwrap().len(), 1);
        db.delete_entity(EntityKind::Certification, "certifications/demo")
            .unwrap();
        assert!(db.list_certifications().unwrap().is_empty());
    }

    #[test]
    fn award_issuer_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_award(Award {
            id: "awards/demo".into(),
            name: "Demo Award".into(),
            issuer: Some("IEEE / BYU".into()),
            date: Some("2026".into()),
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        let a = db.get_award("awards/demo").unwrap();
        assert_eq!(a.issuer.as_deref(), Some("IEEE / BYU"));
    }

    #[test]
    fn class_publication_and_links_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_class(Class {
            id: "classes/cs3520".into(),
            code: "CS 3520".into(),
            name: "Database Theory".into(),
            semester: Some("Spring 2026".into()),
            institution: Some("Example University".into()),
            notes: Some("BCNF and indexing".into()),
            keywords: vec!["sql".into()],
            tags: vec!["data".into()],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_publication(Publication {
            id: "publications/demo".into(),
            title: "Demo Paper".into(),
            pub_type: Some("conference-paper".into()),
            venue: Some("IEEE".into()),
            date: Some("2026".into()),
            url: Some("https://ieeexplore.ieee.org/document/1".into()),
            coauthors: vec!["Dr. Mentor".into()],
            notes: None,
            keywords: vec![],
            tags: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        db.upsert_entity_link(EntityLink {
            from_id: "publications/demo".into(),
            to_id: "classes/cs3520".into(),
            rel: "classes".into(),
        })
        .unwrap();
        assert_eq!(db.list_classes().unwrap().len(), 1);
        assert_eq!(db.list_publications().unwrap().len(), 1);
        assert_eq!(db.list_entity_links(None).unwrap().len(), 1);

        db.delete_entity(EntityKind::Publication, "publications/demo")
            .unwrap();
        assert!(db.list_entity_links(None).unwrap().is_empty());
    }

    #[test]
    fn undirected_links_canonical_dedup_and_delete() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_entity_from_value(
            EntityKind::Skill,
            &serde_json::json!({ "id": "skills/tools/powershell", "name": "PowerShell" }),
        )
        .unwrap();
        db.upsert_entity_from_value(
            EntityKind::Project,
            &serde_json::json!({ "id": "projects/demo", "name": "Demo" }),
        )
        .unwrap();
        db.upsert_entity_from_value(
            EntityKind::Experience,
            &serde_json::json!({
                "id": "experience/helpdesk",
                "organization": "IT Desk",
                "title": "Support"
            }),
        )
        .unwrap();
        db.upsert_entity_from_value(
            EntityKind::Class,
            &serde_json::json!({
                "id": "classes/cs3520",
                "code": "CS 3520",
                "name": "Database Theory"
            }),
        )
        .unwrap();
        db.upsert_entity_from_value(
            EntityKind::Publication,
            &serde_json::json!({ "id": "publications/demo", "title": "Paper" }),
        )
        .unwrap();

        // Reverse insert still canonicalizes to skill -> evidence, and opposite repeat keeps 1 row.
        db.upsert_entity_link(EntityLink {
            from_id: "projects/demo".into(),
            to_id: "skills/tools/powershell".into(),
            rel: "skills".into(),
        })
        .unwrap();
        db.upsert_entity_link(EntityLink {
            from_id: "skills/tools/powershell".into(),
            to_id: "projects/demo".into(),
            rel: "tools".into(),
        })
        .unwrap();
        // Evidence-to-evidence picks smaller alphabetical ID as from_id.
        db.upsert_entity_link(EntityLink {
            from_id: "publications/demo".into(),
            to_id: "classes/cs3520".into(),
            rel: "classes".into(),
        })
        .unwrap();

        let raw_count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM entity_link", [], |r| r.get(0))
            .unwrap();
        assert_eq!(raw_count, 2);

        let links = db.list_entity_links(None).unwrap();
        assert_eq!(
            links,
            vec![
                EntityLink {
                    from_id: "classes/cs3520".into(),
                    to_id: "publications/demo".into(),
                    rel: "classes".into(),
                },
                EntityLink {
                    from_id: "skills/tools/powershell".into(),
                    to_id: "projects/demo".into(),
                    rel: "skills".into(),
                },
            ]
        );

        // Legacy dual-direction rows with differing rels ("skills" vs "tools") deduplicate on read
        // and both rows are removed on delete from either endpoint.
        db.conn()
            .execute_batch(
                "INSERT INTO entity_link (from_id, to_id, rel) VALUES
                 ('skills/tools/powershell', 'experience/helpdesk', 'skills'),
                 ('experience/helpdesk', 'skills/tools/powershell', 'tools');",
            )
            .unwrap();
        let ps_links = db
            .list_entity_links(Some("skills/tools/powershell"))
            .unwrap();
        assert_eq!(ps_links.len(), 2);
        let helpdesk = ps_links
            .iter()
            .find(|l| l.to_id == "experience/helpdesk")
            .unwrap();
        assert_eq!(helpdesk.from_id, "skills/tools/powershell");
        assert_eq!(helpdesk.rel, "skills");

        let deleted = db
            .delete_entity_link(
                "experience/helpdesk",
                "skills/tools/powershell",
                Some("skills"),
            )
            .unwrap();
        assert_eq!(deleted, 2);
        assert_eq!(
            db.list_entity_links(Some("experience/helpdesk"))
                .unwrap()
                .len(),
            0
        );
    }
}
