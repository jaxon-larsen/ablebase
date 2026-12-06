use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::*;
use crate::timeutil::now_iso;

fn json_list(v: &[String]) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "[]".into())
}

fn parse_list(s: &str) -> Vec<String> {
    serde_json::from_str(s).unwrap_or_default()
}

fn parse_value(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(json!({}))
}

fn row_to_experience(r: &rusqlite::Row<'_>) -> rusqlite::Result<Experience> {
    Ok(Experience {
        id: r.get(0)?,
        title: r.get(1)?,
        organization: r.get(2)?,
        location: r.get(3)?,
        start_date: r.get(4)?,
        end_date: r.get(5)?,
        employment_type: r.get(6)?,
        notes: r.get(7)?,
        keywords: parse_list(&r.get::<_, String>(8)?),
        tags: parse_list(&r.get::<_, String>(9)?),
        exclude: r.get::<_, i64>(10)? != 0,
        exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
        sort_hint: r.get(11)?,
        created_at: r.get(12)?,
        updated_at: r.get(13)?,
    })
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

const SKILL_COLUMNS: &str = "id, name, category, skill_kind, years, started, notes,
     keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio,
     aliases_json, case_sensitive, needs_context_json";

fn row_to_skill(r: &rusqlite::Row<'_>) -> rusqlite::Result<Skill> {
    Ok(Skill {
        id: r.get(0)?,
        name: r.get(1)?,
        category: r.get(2)?,
        skill_kind: r.get(3)?,
        years: r.get(4)?,
        started: r.get(5)?,
        notes: r.get(6)?,
        keywords: parse_list(&r.get::<_, String>(7)?),
        tags: parse_list(&r.get::<_, String>(8)?),
        aliases: parse_list(&r.get::<_, String>("aliases_json")?),
        case_sensitive: r.get::<_, i64>("case_sensitive")? != 0,
        needs_context: parse_list(&r.get::<_, String>("needs_context_json")?),
        exclude: r.get::<_, i64>(9)? != 0,
        exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
        sort_hint: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

fn row_to_class(r: &rusqlite::Row<'_>) -> rusqlite::Result<Class> {
    Ok(Class {
        id: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        semester: r.get(3)?,
        institution: r.get(4)?,
        notes: r.get(5)?,
        keywords: parse_list(&r.get::<_, String>(6)?),
        tags: parse_list(&r.get::<_, String>(7)?),
        exclude: r.get::<_, i64>(8)? != 0,
        exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
        sort_hint: r.get(9)?,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
    })
}

fn row_to_publication(r: &rusqlite::Row<'_>) -> rusqlite::Result<Publication> {
    Ok(Publication {
        id: r.get(0)?,
        title: r.get(1)?,
        pub_type: r.get(2)?,
        venue: r.get(3)?,
        date: r.get(4)?,
        url: r.get(5)?,
        coauthors: parse_list(&r.get::<_, String>(6)?),
        notes: r.get(7)?,
        keywords: parse_list(&r.get::<_, String>(8)?),
        tags: parse_list(&r.get::<_, String>(9)?),
        exclude: r.get::<_, i64>(10)? != 0,
        exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
        sort_hint: r.get(11)?,
        created_at: r.get(12)?,
        updated_at: r.get(13)?,
    })
}

impl Db {
    pub fn upsert_profile(&self, mut p: Profile) -> Result<String> {
        p.id = "profile".into();
        p.updated_at = now_iso();
        let links = serde_json::to_string(&p.links).unwrap_or_else(|_| "{}".into());
        self.conn().execute(
            "INSERT INTO profile (id, full_name, headline, email, phone, location, links_json, summary, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
               full_name=excluded.full_name, headline=excluded.headline, email=excluded.email,
               phone=excluded.phone, location=excluded.location, links_json=excluded.links_json,
               summary=excluded.summary, updated_at=excluded.updated_at",
            params![
                p.id,
                p.full_name,
                p.headline,
                p.email,
                p.phone,
                p.location,
                links,
                p.summary,
                p.updated_at
            ],
        )?;
        Ok(p.id)
    }

    pub fn get_profile(&self) -> Result<Profile> {
        self.conn()
            .query_row(
                "SELECT id, full_name, headline, email, phone, location, links_json, summary, updated_at FROM profile WHERE id='profile'",
                [],
                |r| {
                    Ok(Profile {
                        id: r.get(0)?,
                        full_name: r.get(1)?,
                        headline: r.get(2)?,
                        email: r.get(3)?,
                        phone: r.get(4)?,
                        location: r.get(5)?,
                        links: parse_value(&r.get::<_, String>(6)?),
                        summary: r.get(7)?,
                        updated_at: r.get(8)?,
                    })
                },
            )
            .map_err(|_| Error::NotFound("profile".into()))
    }

    pub fn upsert_experience(&self, mut e: Experience) -> Result<String> {
        let now = now_iso();
        if e.created_at.is_empty() {
            e.created_at = now.clone();
        }
        e.updated_at = now;
        self.conn().execute(
            "INSERT INTO experience (id, title, organization, location, start_date, end_date, employment_type,
             notes, keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14, COALESCE(?15, ?11))
             ON CONFLICT(id) DO UPDATE SET
               title=excluded.title, organization=excluded.organization, location=excluded.location,
               start_date=excluded.start_date, end_date=excluded.end_date, employment_type=excluded.employment_type,
               notes=excluded.notes, keywords_json=excluded.keywords_json, tags_json=excluded.tags_json,
               exclude=excluded.exclude,
               exclude_from_portfolio=COALESCE(?15, experience.exclude_from_portfolio), sort_hint=excluded.sort_hint, updated_at=excluded.updated_at",
            params![
                e.id,
                e.title,
                e.organization,
                e.location,
                e.start_date,
                e.end_date,
                e.employment_type,
                e.notes,
                json_list(&e.keywords),
                json_list(&e.tags),
                e.exclude as i64,
                e.sort_hint,
                e.created_at,
                e.updated_at,
                e.exclude_from_portfolio
            ],
        )?;
        Ok(e.id)
    }

    pub fn get_experience(&self, id: &str) -> Result<Experience> {
        self.conn()
            .query_row(
                "SELECT id, title, organization, location, start_date, end_date, employment_type,
                 notes, keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
                 FROM experience WHERE id=?1",
                params![id],
                row_to_experience,
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("experience:{id}")))
    }

    pub fn list_experience(&self) -> Result<Vec<Experience>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, title, organization, location, start_date, end_date, employment_type,
             notes, keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
             FROM experience ORDER BY sort_hint, id",
        )?;
        let rows = stmt.query_map([], row_to_experience)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn upsert_education(&self, mut e: Education) -> Result<String> {
        let now = now_iso();
        if e.created_at.is_empty() {
            e.created_at = now.clone();
        }
        e.updated_at = now;
        self.conn().execute(
            "INSERT INTO education (id, institution, location, degree, minor, gpa, graduation, status,
             notes, keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15, COALESCE(?16, ?12))
             ON CONFLICT(id) DO UPDATE SET
               institution=excluded.institution, location=excluded.location, degree=excluded.degree,
               minor=excluded.minor, gpa=excluded.gpa, graduation=excluded.graduation, status=excluded.status,
               notes=excluded.notes, keywords_json=excluded.keywords_json, tags_json=excluded.tags_json,
               exclude=excluded.exclude,
               exclude_from_portfolio=COALESCE(?16, education.exclude_from_portfolio), sort_hint=excluded.sort_hint, updated_at=excluded.updated_at",
            params![
                e.id,
                e.institution,
                e.location,
                e.degree,
                e.minor,
                e.gpa,
                e.graduation,
                e.status,
                e.notes,
                json_list(&e.keywords),
                json_list(&e.tags),
                e.exclude as i64,
                e.sort_hint,
                e.created_at,
                e.updated_at,
                e.exclude_from_portfolio
            ],
        )?;
        Ok(e.id)
    }

    pub fn get_education(&self, id: &str) -> Result<Education> {
        self.conn()
            .query_row(
                "SELECT id, institution, location, degree, minor, gpa, graduation, status,
                 notes, keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
                 FROM education WHERE id=?1",
                params![id],
                |r| {
                    Ok(Education {
                        id: r.get(0)?,
                        institution: r.get(1)?,
                        location: r.get(2)?,
                        degree: r.get(3)?,
                        minor: r.get(4)?,
                        gpa: r.get(5)?,
                        graduation: r.get(6)?,
                        status: r.get(7)?,
                        notes: r.get(8)?,
                        keywords: parse_list(&r.get::<_, String>(9)?),
                        tags: parse_list(&r.get::<_, String>(10)?),
                        exclude: r.get::<_, i64>(11)? != 0,
                        exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
                        sort_hint: r.get(12)?,
                        created_at: r.get(13)?,
                        updated_at: r.get(14)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("education:{id}")))
    }

    pub fn list_education(&self) -> Result<Vec<Education>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, institution, location, degree, minor, gpa, graduation, status,
             notes, keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
             FROM education ORDER BY sort_hint, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Education {
                id: r.get(0)?,
                institution: r.get(1)?,
                location: r.get(2)?,
                degree: r.get(3)?,
                minor: r.get(4)?,
                gpa: r.get(5)?,
                graduation: r.get(6)?,
                status: r.get(7)?,
                notes: r.get(8)?,
                keywords: parse_list(&r.get::<_, String>(9)?),
                tags: parse_list(&r.get::<_, String>(10)?),
                exclude: r.get::<_, i64>(11)? != 0,
                exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
                sort_hint: r.get(12)?,
                created_at: r.get(13)?,
                updated_at: r.get(14)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn upsert_project(&self, mut p: Project) -> Result<String> {
        let now = now_iso();
        if p.created_at.is_empty() {
            p.created_at = now.clone();
        }
        p.updated_at = now;
        self.conn().execute(
            "INSERT INTO project (id, name, project_type, status, date, url, github,
             notes, keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14, COALESCE(?15, ?11))
             ON CONFLICT(id) DO UPDATE SET
               name=excluded.name, project_type=excluded.project_type, status=excluded.status,
               date=excluded.date, url=excluded.url, github=excluded.github, notes=excluded.notes,
               keywords_json=excluded.keywords_json, tags_json=excluded.tags_json,
               exclude=excluded.exclude,
               exclude_from_portfolio=COALESCE(?15, project.exclude_from_portfolio), sort_hint=excluded.sort_hint, updated_at=excluded.updated_at",
            params![
                p.id,
                p.name,
                p.project_type,
                p.status,
                p.date,
                p.url,
                p.github,
                p.notes,
                json_list(&p.keywords),
                json_list(&p.tags),
                p.exclude as i64,
                p.sort_hint,
                p.created_at,
                p.updated_at,
                p.exclude_from_portfolio
            ],
        )?;
        Ok(p.id)
    }

    pub fn get_project(&self, id: &str) -> Result<Project> {
        self.conn()
            .query_row(
                "SELECT id, name, project_type, status, date, url, github,
                 notes, keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
                 FROM project WHERE id=?1",
                params![id],
                |r| {
                    Ok(Project {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        project_type: r.get(2)?,
                        status: r.get(3)?,
                        date: r.get(4)?,
                        url: r.get(5)?,
                        github: r.get(6)?,
                        notes: r.get(7)?,
                        keywords: parse_list(&r.get::<_, String>(8)?),
                        tags: parse_list(&r.get::<_, String>(9)?),
                        exclude: r.get::<_, i64>(10)? != 0,
                        exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
                        sort_hint: r.get(11)?,
                        created_at: r.get(12)?,
                        updated_at: r.get(13)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("project:{id}")))
    }

    pub fn list_projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, name, project_type, status, date, url, github,
             notes, keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
             FROM project ORDER BY sort_hint, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Project {
                id: r.get(0)?,
                name: r.get(1)?,
                project_type: r.get(2)?,
                status: r.get(3)?,
                date: r.get(4)?,
                url: r.get(5)?,
                github: r.get(6)?,
                notes: r.get(7)?,
                keywords: parse_list(&r.get::<_, String>(8)?),
                tags: parse_list(&r.get::<_, String>(9)?),
                exclude: r.get::<_, i64>(10)? != 0,
                exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
                sort_hint: r.get(11)?,
                created_at: r.get(12)?,
                updated_at: r.get(13)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn upsert_skill(&self, mut s: Skill) -> Result<String> {
        let now = now_iso();
        if s.created_at.is_empty() {
            s.created_at = now.clone();
        }
        s.updated_at = now;
        if s.skill_kind.is_empty() {
            s.skill_kind = "skill".into();
        }
        self.conn().execute(
            "INSERT INTO skill (id, name, category, skill_kind, years, started, notes,
             keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio,
             aliases_json, case_sensitive, needs_context_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13, COALESCE(?14, ?10), ?15, ?16, ?17)
             ON CONFLICT(id) DO UPDATE SET
               name=excluded.name, category=excluded.category, skill_kind=excluded.skill_kind,
               years=excluded.years, started=excluded.started, notes=excluded.notes,
               keywords_json=excluded.keywords_json, tags_json=excluded.tags_json,
               exclude=excluded.exclude,
               exclude_from_portfolio=COALESCE(?14, skill.exclude_from_portfolio), sort_hint=excluded.sort_hint, updated_at=excluded.updated_at,
               aliases_json=excluded.aliases_json, case_sensitive=excluded.case_sensitive,
               needs_context_json=excluded.needs_context_json",
            params![
                s.id,
                s.name,
                s.category,
                s.skill_kind,
                s.years,
                s.started,
                s.notes,
                json_list(&s.keywords),
                json_list(&s.tags),
                s.exclude as i64,
                s.sort_hint,
                s.created_at,
                s.updated_at,
                s.exclude_from_portfolio,
                json_list(&s.aliases),
                s.case_sensitive as i64,
                json_list(&s.needs_context),
            ],
        )?;
        Ok(s.id)
    }

    pub fn get_skill(&self, id: &str) -> Result<Skill> {
        self.conn()
            .query_row(
                &format!("SELECT {SKILL_COLUMNS} FROM skill WHERE id=?1"),
                params![id],
                row_to_skill,
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("skill:{id}")))
    }

    pub fn list_skills(&self) -> Result<Vec<Skill>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {SKILL_COLUMNS} FROM skill ORDER BY sort_hint, id"
        ))?;
        let rows = stmt.query_map([], row_to_skill)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn upsert_award(&self, mut a: Award) -> Result<String> {
        let now = now_iso();
        if a.created_at.is_empty() {
            a.created_at = now.clone();
        }
        a.updated_at = now;
        self.conn().execute(
            "INSERT INTO award (id, name, issuer, date, notes, keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11, COALESCE(?12, ?8))
             ON CONFLICT(id) DO UPDATE SET
               name=excluded.name, issuer=excluded.issuer, date=excluded.date, notes=excluded.notes,
               keywords_json=excluded.keywords_json, tags_json=excluded.tags_json,
               exclude=excluded.exclude,
               exclude_from_portfolio=COALESCE(?12, award.exclude_from_portfolio), sort_hint=excluded.sort_hint,
               updated_at=excluded.updated_at",
            params![
                a.id,
                a.name,
                a.issuer,
                a.date,
                a.notes,
                json_list(&a.keywords),
                json_list(&a.tags),
                a.exclude as i64,
                a.sort_hint,
                a.created_at,
                a.updated_at,
                a.exclude_from_portfolio
            ],
        )?;
        Ok(a.id)
    }

    pub fn get_award(&self, id: &str) -> Result<Award> {
        self.conn()
            .query_row(
                "SELECT id, name, issuer, date, notes, keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
                 FROM award WHERE id=?1",
                params![id],
                |r| {
                    Ok(Award {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        issuer: r.get(2)?,
                        date: r.get(3)?,
                        notes: r.get(4)?,
                        keywords: parse_list(&r.get::<_, String>(5)?),
                        tags: parse_list(&r.get::<_, String>(6)?),
                        exclude: r.get::<_, i64>(7)? != 0,
                        exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
                        sort_hint: r.get(8)?,
                        created_at: r.get(9)?,
                        updated_at: r.get(10)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("award:{id}")))
    }

    pub fn list_awards(&self) -> Result<Vec<Award>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, name, issuer, date, notes, keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
             FROM award ORDER BY sort_hint, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Award {
                id: r.get(0)?,
                name: r.get(1)?,
                issuer: r.get(2)?,
                date: r.get(3)?,
                notes: r.get(4)?,
                keywords: parse_list(&r.get::<_, String>(5)?),
                tags: parse_list(&r.get::<_, String>(6)?),
                exclude: r.get::<_, i64>(7)? != 0,
                exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
                sort_hint: r.get(8)?,
                created_at: r.get(9)?,
                updated_at: r.get(10)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn upsert_certification(&self, mut c: Certification) -> Result<String> {
        let now = now_iso();
        if c.created_at.is_empty() {
            c.created_at = now.clone();
        }
        c.updated_at = now;
        self.conn().execute(
            "INSERT INTO certification (
               id, name, issuer, date, expires, credential_id, url, notes,
               keywords_json, tags_json, exclude, sort_hint, created_at, updated_at
             , exclude_from_portfolio) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14, COALESCE(?15, ?11))
             ON CONFLICT(id) DO UPDATE SET
               name=excluded.name, issuer=excluded.issuer, date=excluded.date,
               expires=excluded.expires, credential_id=excluded.credential_id, url=excluded.url,
               notes=excluded.notes, keywords_json=excluded.keywords_json, tags_json=excluded.tags_json,
               exclude=excluded.exclude,
               exclude_from_portfolio=COALESCE(?15, certification.exclude_from_portfolio), sort_hint=excluded.sort_hint, updated_at=excluded.updated_at",
            params![
                c.id,
                c.name,
                c.issuer,
                c.date,
                c.expires,
                c.credential_id,
                c.url,
                c.notes,
                json_list(&c.keywords),
                json_list(&c.tags),
                c.exclude as i64,
                c.sort_hint,
                c.created_at,
                c.updated_at,
                c.exclude_from_portfolio
            ],
        )?;
        Ok(c.id)
    }

    pub fn get_certification(&self, id: &str) -> Result<Certification> {
        self.conn()
            .query_row(
                "SELECT id, name, issuer, date, expires, credential_id, url, notes,
                        keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
                 FROM certification WHERE id=?1",
                params![id],
                |r| {
                    Ok(Certification {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        issuer: r.get(2)?,
                        date: r.get(3)?,
                        expires: r.get(4)?,
                        credential_id: r.get(5)?,
                        url: r.get(6)?,
                        notes: r.get(7)?,
                        keywords: parse_list(&r.get::<_, String>(8)?),
                        tags: parse_list(&r.get::<_, String>(9)?),
                        exclude: r.get::<_, i64>(10)? != 0,
                        exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
                        sort_hint: r.get(11)?,
                        created_at: r.get(12)?,
                        updated_at: r.get(13)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("certification:{id}")))
    }

    pub fn list_certifications(&self) -> Result<Vec<Certification>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, name, issuer, date, expires, credential_id, url, notes,
                    keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
             FROM certification ORDER BY sort_hint, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Certification {
                id: r.get(0)?,
                name: r.get(1)?,
                issuer: r.get(2)?,
                date: r.get(3)?,
                expires: r.get(4)?,
                credential_id: r.get(5)?,
                url: r.get(6)?,
                notes: r.get(7)?,
                keywords: parse_list(&r.get::<_, String>(8)?),
                tags: parse_list(&r.get::<_, String>(9)?),
                exclude: r.get::<_, i64>(10)? != 0,
                exclude_from_portfolio: Some(r.get("exclude_from_portfolio")?),
                sort_hint: r.get(11)?,
                created_at: r.get(12)?,
                updated_at: r.get(13)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn upsert_class(&self, mut c: Class) -> Result<String> {
        let now = now_iso();
        if c.created_at.is_empty() {
            c.created_at = now.clone();
        }
        c.updated_at = now;
        self.conn().execute(
            "INSERT INTO class (
               id, code, name, semester, institution, notes,
               keywords_json, tags_json, exclude, sort_hint, created_at, updated_at
             , exclude_from_portfolio) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12, COALESCE(?13, ?9))
             ON CONFLICT(id) DO UPDATE SET
               code=excluded.code, name=excluded.name, semester=excluded.semester,
               institution=excluded.institution, notes=excluded.notes,
               keywords_json=excluded.keywords_json, tags_json=excluded.tags_json,
               exclude=excluded.exclude,
               exclude_from_portfolio=COALESCE(?13, class.exclude_from_portfolio), sort_hint=excluded.sort_hint, updated_at=excluded.updated_at",
            params![
                c.id,
                c.code,
                c.name,
                c.semester,
                c.institution,
                c.notes,
                json_list(&c.keywords),
                json_list(&c.tags),
                c.exclude as i64,
                c.sort_hint,
                c.created_at,
                c.updated_at,
                c.exclude_from_portfolio
            ],
        )?;
        Ok(c.id)
    }

    pub fn get_class(&self, id: &str) -> Result<Class> {
        self.conn()
            .query_row(
                "SELECT id, code, name, semester, institution, notes,
                        keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
                 FROM class WHERE id=?1",
                params![id],
                row_to_class,
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("class:{id}")))
    }

    pub fn list_classes(&self) -> Result<Vec<Class>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, code, name, semester, institution, notes,
                    keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
             FROM class ORDER BY sort_hint, id",
        )?;
        let rows = stmt.query_map([], row_to_class)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn upsert_publication(&self, mut p: Publication) -> Result<String> {
        let now = now_iso();
        if p.created_at.is_empty() {
            p.created_at = now.clone();
        }
        p.updated_at = now;
        self.conn().execute(
            "INSERT INTO publication (
               id, title, pub_type, venue, date, url, coauthors_json, notes,
               keywords_json, tags_json, exclude, sort_hint, created_at, updated_at
             , exclude_from_portfolio) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14, COALESCE(?15, ?11))
             ON CONFLICT(id) DO UPDATE SET
               title=excluded.title, pub_type=excluded.pub_type, venue=excluded.venue,
               date=excluded.date, url=excluded.url, coauthors_json=excluded.coauthors_json,
               notes=excluded.notes, keywords_json=excluded.keywords_json, tags_json=excluded.tags_json,
               exclude=excluded.exclude,
               exclude_from_portfolio=COALESCE(?15, publication.exclude_from_portfolio), sort_hint=excluded.sort_hint, updated_at=excluded.updated_at",
            params![
                p.id,
                p.title,
                p.pub_type,
                p.venue,
                p.date,
                p.url,
                json_list(&p.coauthors),
                p.notes,
                json_list(&p.keywords),
                json_list(&p.tags),
                p.exclude as i64,
                p.sort_hint,
                p.created_at,
                p.updated_at,
                p.exclude_from_portfolio
            ],
        )?;
        Ok(p.id)
    }

    pub fn get_publication(&self, id: &str) -> Result<Publication> {
        self.conn()
            .query_row(
                "SELECT id, title, pub_type, venue, date, url, coauthors_json, notes,
                        keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
                 FROM publication WHERE id=?1",
                params![id],
                row_to_publication,
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("publication:{id}")))
    }

    pub fn list_publications(&self) -> Result<Vec<Publication>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, title, pub_type, venue, date, url, coauthors_json, notes,
                    keywords_json, tags_json, exclude, sort_hint, created_at, updated_at, exclude_from_portfolio
             FROM publication ORDER BY sort_hint, id",
        )?;
        let rows = stmt.query_map([], row_to_publication)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    pub fn upsert_entity_link(&self, link: EntityLink) -> Result<()> {
        let from_id = link.from_id.trim();
        let to_id = link.to_id.trim();
        if from_id.is_empty() || to_id.is_empty() {
            return Err(Error::InvalidParams(
                "link from_id and to_id must not be empty".into(),
            ));
        }
        if from_id.chars().any(char::is_whitespace) || to_id.chars().any(char::is_whitespace) {
            return Err(Error::InvalidParams(
                "link ids must not contain whitespace".into(),
            ));
        }
        if from_id == to_id {
            return Err(Error::InvalidParams(
                "cannot link an entity to itself".into(),
            ));
        }
        if from_id.contains("//") || to_id.contains("//") {
            return Err(Error::InvalidParams(
                "link ids must not contain '//'".into(),
            ));
        }
        if EntityKind::Skill.id_matches(from_id) && EntityKind::Skill.id_matches(to_id) {
            return Err(Error::InvalidParams(format!(
                "skill-to-skill links are not supported ({from_id} ↔ {to_id}); link skills to evidence entities"
            )));
        }
        for target in [from_id, to_id] {
            let Some(kind) = EntityKind::from_id(target) else {
                return Err(Error::InvalidParams(format!(
                    "invalid link target id: {target}"
                )));
            };
            if self.get_entity_opt(kind, target)?.is_none() {
                return Err(Error::NotFound(format!("link target:{target}")));
            }
        }
        let rel = if link.rel.trim().is_empty() {
            "related".to_string()
        } else {
            link.rel.trim().to_string()
        };
        self.conn().execute(
            "INSERT OR IGNORE INTO entity_link (from_id, to_id, rel) VALUES (?1, ?2, ?3)",
            params![from_id, to_id, rel],
        )?;
        Ok(())
    }

    pub fn delete_entity_link(
        &self,
        from_id: &str,
        to_id: &str,
        rel: Option<&str>,
    ) -> Result<usize> {
        let n = if let Some(r) = rel {
            self.conn().execute(
                "DELETE FROM entity_link WHERE from_id=?1 AND to_id=?2 AND rel=?3",
                params![from_id, to_id, r],
            )?
        } else {
            self.conn().execute(
                "DELETE FROM entity_link WHERE from_id=?1 AND to_id=?2",
                params![from_id, to_id],
            )?
        };
        Ok(n)
    }

    pub fn list_entity_links(&self, entity_id: Option<&str>) -> Result<Vec<EntityLink>> {
        let row_to_link = |r: &rusqlite::Row<'_>| {
            Ok(EntityLink {
                from_id: r.get(0)?,
                to_id: r.get(1)?,
                rel: r.get(2)?,
            })
        };
        if let Some(id) = entity_id {
            let mut stmt = self.conn().prepare(
                "SELECT from_id, to_id, rel FROM entity_link WHERE from_id=?1 OR to_id=?1 ORDER BY from_id, rel, to_id",
            )?;
            let rows = stmt.query_map(params![id], row_to_link)?;
            return rows
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(Error::from);
        }
        let mut stmt = self
            .conn()
            .prepare("SELECT from_id, to_id, rel FROM entity_link ORDER BY from_id, rel, to_id")?;
        let rows = stmt.query_map([], row_to_link)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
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

    pub fn get_bullet(&self, id: &str) -> Result<Bullet> {
        self.conn()
            .query_row(
                "SELECT id, entity_id, entity_kind, position, text, exclude, exclude_from_portfolio FROM bullet WHERE id=?1",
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
        let table = kind
            .table()
            .ok_or_else(|| Error::InvalidParams(format!("no table for kind {}", kind.as_str())))?;
        let n = self
            .conn()
            .execute(&format!("DELETE FROM {table} WHERE id=?1"), params![id])?;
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

    pub fn get_selection(&self, id: &str) -> Result<Selection> {
        self.conn()
            .query_row(
                &format!("SELECT {SELECTION_COLUMNS} FROM selection WHERE id=?1"),
                params![id],
                row_to_selection,
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("selection:{id}")))
    }

    pub fn list_selections(&self) -> Result<Vec<Selection>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {SELECTION_COLUMNS} FROM selection ORDER BY id"
        ))?;
        let rows = stmt.query_map([], row_to_selection)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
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
            None => changes.push(
                "removed empty presentation.category_map.devops".to_string(),
            ),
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
                        format!("set a heading on these skills if needed: {}", devops_skill_ids.join(", "))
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
}
