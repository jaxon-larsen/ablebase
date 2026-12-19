use rusqlite::{params, OptionalExtension};
use serde_json::Value;

use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::*;
use crate::timeutil::now_iso;

fn json_list(v: &[String]) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "[]".into())
}

fn row_to_job(r: &rusqlite::Row<'_>) -> rusqlite::Result<Job> {
    Ok(Job {
        id: r.get(0)?,
        title: r.get(1)?,
        company: r.get(2)?,
        source_url: r.get(3)?,
        jd_text: r.get(4)?,
        mode: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

fn row_to_selection(r: &rusqlite::Row<'_>) -> rusqlite::Result<Selection> {
    let included_s: String = r.get(4)?;
    let score_s: Option<String> = r.get(5)?;
    let presentation_s: String = r.get(6)?;
    Ok(Selection {
        id: r.get(0)?,
        job_id: r.get(1)?,
        label: r.get(2)?,
        page_target: r.get(3)?,
        included: serde_json::from_str(&included_s).unwrap_or_default(),
        score_snapshot: score_s.and_then(|s| serde_json::from_str(&s).ok()),
        presentation: serde_json::from_str(&presentation_s).unwrap_or_default(),
        confirmed_skills: r
            .get::<_, Option<String>>(9)?
            .and_then(|s| serde_json::from_str(&s).ok()),
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
    })
}

const SELECTION_COLUMNS: &str = "id, job_id, label, page_target, included_json, score_snapshot,
     presentation_json, created_at, updated_at, confirmed_skills_json";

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
        if kind == EntityKind::Profile {
            return Err(Error::InvalidParams(
                "cannot delete profile; upsert instead".into(),
            ));
        }
        let n = if kind == EntityKind::Bullet {
            self.conn()
                .execute("DELETE FROM bullet WHERE id=?1", [id])?
        } else {
            self.conn().execute(
                "DELETE FROM entry WHERE id=?1 AND preset=?2",
                params![id, kind.as_str()],
            )?
        };
        if n == 0 {
            return Err(Error::NotFound(format!("{}:{id}", kind.as_str())));
        }
        if kind.has_bullets() {
            self.conn()
                .execute("DELETE FROM bullet WHERE entity_id=?1", params![id])?;
        }
        if kind != EntityKind::Bullet {
            self.conn().execute(
                "DELETE FROM entity_link WHERE from_id=?1 OR to_id=?1",
                params![id],
            )?;
        }
        Ok(())
    }

    pub fn upsert_job(&self, job: Job) -> Result<String> {
        self.write_job(job, false)
    }

    pub(crate) fn write_job(&self, mut j: Job, preserve_updated_at: bool) -> Result<String> {
        let now = now_iso();
        if j.created_at.is_empty() {
            j.created_at = now.clone();
        }
        if !preserve_updated_at || j.updated_at.is_empty() {
            j.updated_at = now;
        }
        if j.mode.is_empty() {
            j.mode = "job".into();
        }
        self.conn().execute(
            "INSERT INTO job (id, title, company, source_url, jd_text, mode, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET
               title=excluded.title, company=excluded.company, source_url=excluded.source_url,
               jd_text=excluded.jd_text, mode=excluded.mode, updated_at=excluded.updated_at",
            params![
                j.id,
                j.title,
                j.company,
                j.source_url,
                j.jd_text,
                j.mode,
                j.created_at,
                j.updated_at
            ],
        )?;
        Ok(j.id)
    }

    pub fn get_job(&self, id: &str) -> Result<Job> {
        self.conn()
            .query_row(
                "SELECT id, title, company, source_url, jd_text, mode, created_at, updated_at FROM job WHERE id=?1",
                params![id],
                row_to_job,
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("job:{id}")))
    }

    /// Resolve a job id, accepting either `job/<slug>` or a bare listing `<slug>`.
    pub fn resolve_job_id(&self, id: &str) -> Result<String> {
        let trimmed = id.trim();
        match self.get_job(trimmed) {
            Ok(_) => return Ok(trimmed.to_string()),
            Err(Error::NotFound(_)) => {}
            Err(e) => return Err(e),
        }
        if !trimmed.is_empty() && !trimmed.contains('/') {
            let prefixed = format!("job/{trimmed}");
            match self.get_job(&prefixed) {
                Ok(_) => return Ok(prefixed),
                Err(Error::NotFound(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Err(Error::NotFound(format!("job:{trimmed}")))
    }

    pub fn list_jobs(&self) -> Result<Vec<Job>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, title, company, source_url, jd_text, mode, created_at, updated_at FROM job ORDER BY id",
        )?;
        let rows = stmt.query_map([], row_to_job)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn upsert_selection(&self, selection: Selection) -> Result<String> {
        self.write_selection(selection, false)
    }

    pub(crate) fn write_selection(
        &self,
        mut s: Selection,
        preserve_updated_at: bool,
    ) -> Result<String> {
        let now = now_iso();
        if s.created_at.is_empty() {
            s.created_at = now.clone();
        }
        if !preserve_updated_at || s.updated_at.is_empty() {
            s.updated_at = now;
        }
        let included = serde_json::to_string(&s.included).unwrap_or_else(|_| "{}".into());
        let score = s
            .score_snapshot
            .as_ref()
            .map(|v| serde_json::to_string(v).unwrap_or_else(|_| "null".into()));
        let presentation = serde_json::to_string(&s.presentation).unwrap_or_else(|_| "{}".into());
        let confirmed = s.confirmed_skills.as_ref().map(|c| json_list(c));
        self.conn().execute(
            "INSERT INTO selection (id, job_id, label, page_target, included_json, score_snapshot, presentation_json, created_at, updated_at, confirmed_skills_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(id) DO UPDATE SET
               job_id=excluded.job_id, label=excluded.label, page_target=excluded.page_target,
               included_json=excluded.included_json, score_snapshot=excluded.score_snapshot,
               presentation_json=excluded.presentation_json,
               confirmed_skills_json=excluded.confirmed_skills_json,
               updated_at=excluded.updated_at",
            params![
                s.id,
                s.job_id,
                s.label,
                s.page_target,
                included,
                score,
                presentation,
                s.created_at,
                s.updated_at,
                confirmed
            ],
        )?;
        Ok(s.id)
    }

    // 0.2.1 accepted position strings without resolving them. Normalize the
    // draft in memory, including history restored by undo. Reading never writes
    // to the library. A migrated identity wins over a reused position.
    fn resolve_saved_refs(&self, mut sel: Selection) -> Result<Selection> {
        let resolve = |id: &mut String| -> Result<()> {
            let Some(pos) = crate::BulletRef::parse(id) else {
                return Ok(());
            };
            let found: Option<String> = self
                .conn()
                .prepare_cached(
                    "SELECT id FROM bullet WHERE id = COALESCE(
                    (SELECT id FROM identity_registry WHERE legacy=?1),
                    (SELECT id FROM bullet WHERE entity_id=?2 AND position=?3))",
                )?
                .query_row(params![id.as_str(), pos.entity_id, pos.position], |row| {
                    row.get(0)
                })
                .optional()?;
            if let Some(stable) = found {
                *id = stable;
            }
            Ok(())
        };
        let prefs = &mut sel.presentation;
        let normalize = |ids: &mut Vec<String>| -> Result<()> {
            let mut seen = std::collections::HashSet::new();
            for id in ids.iter_mut() {
                resolve(id)?;
            }
            ids.retain(|id| seen.insert(id.clone()));
            Ok(())
        };
        for ids in [
            &mut sel.included.bullets,
            &mut prefs.hidden,
            &mut prefs.pinned_bullets,
            &mut prefs.bullet_order,
        ] {
            normalize(ids)?;
        }
        for ids in prefs.removed_bullets.values_mut() {
            normalize(ids)?;
        }
        if let Some(outline) = &mut prefs.outline {
            for x in outline.sections.iter_mut().flat_map(|s| &mut s.placements) {
                normalize(&mut x.bullets)?;
                resolve(&mut x.source)?;
            }
        }
        for key in prefs.text.keys().cloned().collect::<Vec<_>>() {
            let mut id = key.clone();
            resolve(&mut id)?;
            if key != id {
                if let Some(text) = prefs.text.remove(&key) {
                    prefs.text.entry(id).or_insert(text);
                }
            }
        }
        Ok(sel)
    }

    pub fn get_selection(&self, id: &str) -> Result<Selection> {
        let sel = self
            .conn()
            .query_row(
                &format!("SELECT {SELECTION_COLUMNS} FROM selection WHERE id=?1"),
                params![id],
                row_to_selection,
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("selection:{id}")))?;
        self.resolve_saved_refs(sel)
    }

    /// Older drafts can have saved picks that predate a template visibility change.
    /// Readiness checks follow the outline just like the renderer.
    pub fn effective_selection(&self, id: &str) -> Result<Selection> {
        let mut sel = self.get_selection(id)?;
        crate::builder::refresh_included(self, &mut sel)?;
        Ok(sel)
    }

    pub fn list_selections(&self) -> Result<Vec<Selection>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {SELECTION_COLUMNS} FROM selection ORDER BY id"
        ))?;
        let rows = stmt.query_map([], row_to_selection)?;
        rows.map(|row| self.resolve_saved_refs(row?)).collect()
    }

    /// Persist a PDF/DOCX render receipt in the `render` table.
    pub fn record_render(
        &self,
        id: &str,
        selection_id: &str,
        template_id: &str,
        path: &str,
        page_count: Option<i64>,
        content_hash: &str,
    ) -> Result<()> {
        let created = now_iso();
        self.conn().execute(
            "INSERT INTO render (id, selection_id, template_id, pdf_path, page_count, typst_hash, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(id) DO UPDATE SET
               pdf_path=excluded.pdf_path, page_count=excluded.page_count, typst_hash=excluded.typst_hash,
               created_at=excluded.created_at",
            params![
                id,
                selection_id,
                template_id,
                path,
                page_count,
                content_hash,
                created
            ],
        )?;
        Ok(())
    }

    pub fn has_settings(&self) -> Result<bool> {
        let count: i64 = self.conn().query_row(
            "SELECT COUNT(1) FROM meta WHERE key = 'library_settings'",
            [],
            |r| r.get(0),
        )?;
        Ok(count > 0)
    }

    /// Stored settings, tolerant of legacy values. Read-only: version upgrades are persisted
    /// once by [`Self::migrate_stored_settings`] on open, never on read.
    pub fn get_settings(&self) -> Result<LibrarySettings> {
        Ok(self
            .load_stored_settings()?
            .map(|stored| stored.settings)
            .unwrap_or_else(LibrarySettings::neutral_default))
    }

    /// Runtime settings from `meta.library_settings`, or `None` when unset.
    fn load_stored_settings(&self) -> Result<Option<StoredSettings>> {
        let raw: Option<String> = self
            .conn()
            .query_row(
                "SELECT value FROM meta WHERE key = 'library_settings'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let Some(s) = raw else {
            return Ok(None);
        };
        let value: serde_json::Value = serde_json::from_str(&s)
            .map_err(|e| Error::Internal(format!("parse library_settings: {e}")))?;
        // Materialize pre-v2 tech defaults before neutral defaults can apply.
        let (mut settings, upgraded) = LibrarySettings::from_stored_value(value)?;
        // Tolerant: legacy stored values still load (strict checks run on write).
        let warnings = settings.normalize_for_load()?;
        Ok(Some(StoredSettings {
            settings,
            upgraded,
            warnings,
        }))
    }

    /// Persist a settings-version upgrade (see [`LibrarySettings::migrate_stored_value`]) so
    /// later reads and exports see explicit values, and return warnings for stored values the
    /// runtime cannot use as-is. Only the version bump and materialized defaults are written:
    /// legacy values are never rewritten here (the strict write path is `settings.set` /
    /// `settings.patch`). Runs once per [`Db::open`] and on [`Db::repair`].
    pub(crate) fn migrate_stored_settings(&self) -> Result<Vec<String>> {
        let Some(stored) = self.load_stored_settings()? else {
            return Ok(Vec::new());
        };
        if let Some(upgraded) = &stored.upgraded {
            self.conn().execute(
                "UPDATE meta SET value = ?1 WHERE key = 'library_settings'",
                params![upgraded.to_string()],
            )?;
        }
        Ok(stored.warnings)
    }

    /// Migrate any retired `presentation.category_map.devops` entry into per-skill
    /// `skill_heading_overrides` and drop the retired key. Called only by [`Db::repair`].
    ///
    /// The rewrite goes through [`Db::upsert_settings`], so it gets the same strict validation
    /// as `settings.set` / `settings.patch`. If the stored settings fail that validation,
    /// nothing is written and the reason comes back as a warning. A mapping whose heading is
    /// not one of `skill_headings` is dropped with a warning naming the affected skills (the
    /// runtime already ignored it, so printing does not change).
    pub(crate) fn repair_retired_devops_category_map(&self) -> Result<DevopsRepair> {
        let mut out = DevopsRepair::default();
        let raw: Option<String> = self
            .conn()
            .query_row(
                "SELECT value FROM meta WHERE key = 'library_settings'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let Some(s) = raw else {
            return Ok(out);
        };
        // Unparsable settings are reported by the settings migration that runs next.
        let Ok(value) = serde_json::from_str::<Value>(&s) else {
            return Ok(out);
        };
        let Ok((mut settings, _)) = LibrarySettings::from_stored_value(value) else {
            return Ok(out);
        };

        let devops_keys: Vec<String> = settings
            .presentation
            .category_map
            .keys()
            .filter(|k| k.trim().eq_ignore_ascii_case("devops"))
            .cloned()
            .collect();
        if devops_keys.is_empty() {
            return Ok(out);
        }
        let mapped_heading = devops_keys
            .iter()
            .filter_map(|k| settings.presentation.category_map.get(k))
            .map(|v| v.trim())
            .find(|v| !v.is_empty())
            .map(str::to_string);
        for k in &devops_keys {
            settings.presentation.category_map.remove(k);
        }

        let mut headings: Vec<String> = settings
            .presentation
            .skill_headings
            .iter()
            .map(|h| h.trim().to_string())
            .filter(|h| !h.is_empty())
            .collect();
        if headings.is_empty() {
            headings = crate::presentation::SKILL_HEADINGS
                .iter()
                .map(|h| (*h).to_string())
                .collect();
        }
        let devops_skill_ids: Vec<String> = self
            .list_skills()?
            .into_iter()
            .filter(|sk| {
                sk.category
                    .as_deref()
                    .is_some_and(|c| c.trim().eq_ignore_ascii_case("devops"))
            })
            .map(|sk| sk.id)
            .collect();

        let mut changes = Vec::new();
        match mapped_heading {
            None => changes.push("removed empty presentation.category_map.devops".to_string()),
            Some(wanted) => match headings.iter().find(|h| h.eq_ignore_ascii_case(&wanted)) {
                Some(target) => {
                    let mut moved = Vec::new();
                    for sid in &devops_skill_ids {
                        if !settings
                            .presentation
                            .skill_heading_overrides
                            .contains_key(sid)
                        {
                            settings
                                .presentation
                                .skill_heading_overrides
                                .insert(sid.clone(), target.clone());
                            moved.push(sid.as_str());
                        }
                    }
                    if moved.is_empty() {
                        changes.push(format!(
                            "removed presentation.category_map.devops (\"{target}\"); no devops skill needed an override"
                        ));
                    } else {
                        changes.push(format!(
                            "moved presentation.category_map.devops (\"{target}\") to skill_heading_overrides for {}: {}",
                            moved.len(),
                            moved.join(", ")
                        ));
                    }
                }
                None => {
                    changes.push(format!(
                        "removed presentation.category_map.devops (\"{wanted}\")"
                    ));
                    let affected = if devops_skill_ids.is_empty() {
                        "no skills have category devops".to_string()
                    } else {
                        format!(
                            "set a heading on these skills if needed: {}",
                            devops_skill_ids.join(", ")
                        )
                    };
                    out.warnings.push(format!(
                        "presentation.category_map.devops pointed at \"{wanted}\", which is not one of the skill headings ({}); it was removed without moving any skills ({affected})",
                        headings.join(", ")
                    ));
                }
            },
        }

        match self.with_immediate_tx(|| self.upsert_settings(&settings)) {
            Ok(_) => out.changes = changes,
            Err(e) => {
                out.warnings.clear();
                out.warnings.push(format!(
                    "presentation.category_map.devops was not migrated: the stored settings fail validation ({e}); fix them in Settings, then run repair again"
                ));
            }
        }
        Ok(out)
    }

    pub fn upsert_settings(&self, settings: &LibrarySettings) -> Result<LibrarySettings> {
        let mut normalized = settings.clone();
        normalized.normalize_and_validate()?;
        let json = serde_json::to_string(&normalized)
            .map_err(|e| Error::Internal(format!("serialize library_settings: {e}")))?;
        self.conn().execute(
            "INSERT INTO meta (key, value) VALUES ('library_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(normalized)
    }

    pub fn delete_settings(&self) -> Result<()> {
        self.conn()
            .execute("DELETE FROM meta WHERE key = 'library_settings'", [])?;
        Ok(())
    }
}

/// What [`Db::repair`]'s retired `category_map.devops` migration did.
#[derive(Debug, Default)]
pub(crate) struct DevopsRepair {
    /// Settings changes written (empty when nothing was written).
    pub changes: Vec<String>,
    /// Problems the user may need to act on.
    pub warnings: Vec<String>,
}

struct StoredSettings {
    /// Runtime view after [`LibrarySettings::normalize_for_load`].
    settings: LibrarySettings,
    /// Upgraded stored JSON when a settings-version migration applies.
    upgraded: Option<serde_json::Value>,
    /// Stored values the runtime view had to replace or ignore.
    warnings: Vec<String>,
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
    fn settings_default_preset_and_validation() {
        let db = Db::open_in_memory().unwrap();
        assert!(!db.has_settings().unwrap());
        let neutral = db.get_settings().unwrap();
        assert!(neutral.presentation.category_map.is_empty());

        let mut tech = LibrarySettings::preset("tech-starter").unwrap();
        tech.render.paper_size = PaperSize::A4;
        tech.render.accent_color = "#123ABC".into();
        tech.scoring
            .aliases
            .insert(" Py ".into(), " Python ".into());
        let saved = db.upsert_settings(&tech).unwrap();
        assert!(db.has_settings().unwrap());
        assert_eq!(
            saved.scoring.aliases.get("py").map(String::as_str),
            Some("python")
        );
        assert_eq!(db.get_settings().unwrap(), saved);

        let mut bad = saved.clone();
        bad.render.accent_color = "red".into();
        assert!(db.upsert_settings(&bad).is_err());

        let mut empty_headings = saved;
        empty_headings.presentation.skill_headings.clear();
        assert!(db.upsert_settings(&empty_headings).is_err());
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
