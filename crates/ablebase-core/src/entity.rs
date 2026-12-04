//! Canonical entity-kind identity: id prefixes, sections, bullet refs, and
//! primary/scoring text. Callers should use these helpers instead of re-encoding
//! `starts_with("…/")` ladders.

use serde_json::Value;

use crate::db::Db;
use crate::error::{Error, Result};
use crate::models::{
    Award, Bullet, Certification, Class, Education, EntityKind, Experience, Profile, Project,
    Publication, Skill,
};

impl EntityKind {
    /// Resolve a library entity id (or profile target) to its kind.
    /// Bullet refs (`entity_id:position`) are not handled here — use [`BulletRef`].
    pub fn from_id(id: &str) -> Option<Self> {
        if id.contains(':') {
            return None;
        }
        if id == "profile" || id.starts_with("profile.") {
            return Some(Self::Profile);
        }
        Self::ALL.into_iter().find(|&kind| kind.id_matches(id))
    }

    /// Prefixes accepted for this kind (canonical first).
    pub fn id_prefixes(self) -> &'static [&'static str] {
        match self {
            Self::Profile => &["profile"],
            Self::Experience => &["experience/"],
            Self::Education => &["education/"],
            Self::Project => &["projects/", "project/"],
            Self::Skill => &["skills/", "tools/"],
            Self::Award => &["awards/", "award/"],
            Self::Certification => &["certifications/", "certification/"],
            Self::Class => &["classes/", "class/"],
            Self::Publication => &["publications/", "publication/"],
            Self::Bullet => &[],
        }
    }

    pub fn id_matches(self, id: &str) -> bool {
        match self {
            Self::Profile => id == "profile" || id.starts_with("profile."),
            Self::Bullet => id.contains(':'),
            _ => self.id_prefixes().iter().any(|p| id.starts_with(p)),
        }
    }

    /// Resume section key used by pack/render (`experience`, `projects`, …).
    pub fn section(self) -> Option<&'static str> {
        match self {
            Self::Experience => Some("experience"),
            Self::Education => Some("education"),
            Self::Project => Some("projects"),
            Self::Skill => Some("skills"),
            Self::Award => Some("awards"),
            Self::Certification => Some("certifications"),
            Self::Class => Some("classes"),
            Self::Publication => Some("publications"),
            Self::Profile | Self::Bullet => None,
        }
    }

    pub fn table(self) -> Option<&'static str> {
        match self {
            Self::Profile => Some("profile"),
            Self::Experience => Some("experience"),
            Self::Education => Some("education"),
            Self::Project => Some("project"),
            Self::Skill => Some("skill"),
            Self::Award => Some("award"),
            Self::Certification => Some("certification"),
            Self::Class => Some("class"),
            Self::Publication => Some("publication"),
            Self::Bullet => Some("bullet"),
        }
    }

    /// Whether this entity kind owns child bullets.
    pub fn has_bullets(self) -> bool {
        matches!(
            self,
            Self::Experience
                | Self::Education
                | Self::Project
                | Self::Award
                | Self::Certification
                | Self::Class
                | Self::Publication
        )
    }

    /// Experience/project blocks are dropped from a selection when no bullets remain.
    pub fn requires_included_bullets(self) -> bool {
        matches!(self, Self::Experience | Self::Project)
    }

    /// Soft trailing entities the PDF fitter may drop first under overflow.
    pub fn is_fit_trailing(self) -> bool {
        matches!(
            self,
            Self::Award | Self::Certification | Self::Class | Self::Publication
        )
    }

    /// Kinds that appear as scored library entities (excludes profile/bullet).
    pub const ALL: [Self; 10] = [
        Self::Profile,
        Self::Experience,
        Self::Education,
        Self::Project,
        Self::Skill,
        Self::Award,
        Self::Certification,
        Self::Class,
        Self::Publication,
        Self::Bullet,
    ];
}

/// Parsed `entity_id:position` bullet identity.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BulletRef {
    pub entity_id: String,
    pub position: i64,
}

impl BulletRef {
    pub fn parse(raw: &str) -> Option<Self> {
        let (entity_id, pos) = raw.split_once(':')?;
        if entity_id.is_empty() {
            return None;
        }
        let position = pos.parse().ok()?;
        Some(Self {
            entity_id: entity_id.to_string(),
            position,
        })
    }

    /// Best-effort parent id when the suffix may be non-numeric (legacy callers).
    pub fn entity_id_of(raw: &str) -> Option<&str> {
        raw.split_once(':')
            .map(|(eid, _)| eid)
            .filter(|e| !e.is_empty())
    }
}

impl std::fmt::Display for BulletRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.entity_id, self.position)
    }
}

/// Loaded library entity (typed).
#[derive(Debug, Clone)]
pub enum Entity {
    Profile(Profile),
    Experience(Experience),
    Education(Education),
    Project(Project),
    Skill(Skill),
    Award(Award),
    Certification(Certification),
    Class(Class),
    Publication(Publication),
    Bullet(Bullet),
}

impl Entity {
    pub fn kind(&self) -> EntityKind {
        match self {
            Self::Profile(_) => EntityKind::Profile,
            Self::Experience(_) => EntityKind::Experience,
            Self::Education(_) => EntityKind::Education,
            Self::Project(_) => EntityKind::Project,
            Self::Skill(_) => EntityKind::Skill,
            Self::Award(_) => EntityKind::Award,
            Self::Certification(_) => EntityKind::Certification,
            Self::Class(_) => EntityKind::Class,
            Self::Publication(_) => EntityKind::Publication,
            Self::Bullet(_) => EntityKind::Bullet,
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::Profile(p) => &p.id,
            Self::Experience(e) => &e.id,
            Self::Education(e) => &e.id,
            Self::Project(p) => &p.id,
            Self::Skill(s) => &s.id,
            Self::Award(a) => &a.id,
            Self::Certification(c) => &c.id,
            Self::Class(c) => &c.id,
            Self::Publication(p) => &p.id,
            Self::Bullet(b) => &b.id,
        }
    }

    pub fn set_primary_text(&mut self, text: String) -> Result<()> {
        match self {
            Self::Profile(p) => p.full_name = text,
            Self::Experience(e) => e.title = text,
            Self::Education(e) => e.institution = text,
            Self::Project(p) => p.name = text,
            Self::Skill(s) => s.name = text,
            Self::Award(a) => a.name = text,
            Self::Certification(c) => c.name = text,
            Self::Class(c) => c.name = text,
            Self::Publication(p) => p.title = text,
            Self::Bullet(b) => b.text = text,
        }
        Ok(())
    }

    /// Text blob used for hybrid/lexical scoring embeddings.
    pub fn scoring_text(&self) -> String {
        match self {
            Self::Profile(p) => join_entity_text(
                &[
                    &p.full_name,
                    p.headline.as_deref().unwrap_or(""),
                    p.summary.as_deref().unwrap_or(""),
                ],
                &[],
            ),
            Self::Experience(e) => join_entity_text(
                &[&e.title, &e.organization, e.notes.as_deref().unwrap_or("")],
                &e.keywords,
            ),
            Self::Education(e) => join_entity_text(
                &[
                    &e.institution,
                    e.degree.as_deref().unwrap_or(""),
                    e.minor.as_deref().unwrap_or(""),
                    e.notes.as_deref().unwrap_or(""),
                ],
                &e.keywords,
            ),
            Self::Project(p) => {
                join_entity_text(&[&p.name, p.notes.as_deref().unwrap_or("")], &p.keywords)
            }
            Self::Skill(s) => {
                join_entity_text(&[&s.name, s.notes.as_deref().unwrap_or("")], &s.keywords)
            }
            Self::Award(a) => join_entity_text(
                &[
                    &a.name,
                    a.issuer.as_deref().unwrap_or(""),
                    a.notes.as_deref().unwrap_or(""),
                ],
                &a.keywords,
            ),
            Self::Certification(c) => join_entity_text(
                &[
                    &c.name,
                    c.issuer.as_deref().unwrap_or(""),
                    c.notes.as_deref().unwrap_or(""),
                ],
                &c.keywords,
            ),
            Self::Class(cls) => join_entity_text(
                &[
                    &cls.code,
                    &cls.name,
                    cls.semester.as_deref().unwrap_or(""),
                    cls.institution.as_deref().unwrap_or(""),
                    cls.notes.as_deref().unwrap_or(""),
                ],
                &cls.keywords,
            ),
            Self::Publication(p) => {
                let coauthors = p.coauthors.join(" ");
                join_entity_text(
                    &[
                        &p.title,
                        p.venue.as_deref().unwrap_or(""),
                        &coauthors,
                        p.notes.as_deref().unwrap_or(""),
                    ],
                    &p.keywords,
                )
            }
            Self::Bullet(b) => b.text.clone(),
        }
    }

    pub fn to_value(&self) -> Result<Value> {
        let v = match self {
            Self::Profile(p) => serde_json::to_value(p),
            Self::Experience(e) => serde_json::to_value(e),
            Self::Education(e) => serde_json::to_value(e),
            Self::Project(p) => serde_json::to_value(p),
            Self::Skill(s) => serde_json::to_value(s),
            Self::Award(a) => serde_json::to_value(a),
            Self::Certification(c) => serde_json::to_value(c),
            Self::Class(c) => serde_json::to_value(c),
            Self::Publication(p) => serde_json::to_value(p),
            Self::Bullet(b) => serde_json::to_value(b),
        };
        v.map_err(|e| Error::Internal(e.to_string()))
    }
}

pub(crate) fn join_entity_text(parts: &[&str], keywords: &[String]) -> String {
    let mut out = parts
        .iter()
        .copied()
        .filter(|p| !p.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if !keywords.is_empty() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&keywords.join(" "));
    }
    out
}

/// Resolve a `resume.edit` library target to `(kind, lookup_id)`.
pub fn infer_library_target(target: &str) -> Result<(EntityKind, &str)> {
    if BulletRef::entity_id_of(target).is_some() {
        return Ok((EntityKind::Bullet, target));
    }
    let kind = EntityKind::from_id(target)
        .ok_or_else(|| Error::InvalidParams(format!("cannot library-edit target: {target}")))?;
    let id = if kind == EntityKind::Profile {
        "profile"
    } else {
        target
    };
    Ok((kind, id))
}

impl Db {
    pub fn get_entity(&self, kind: EntityKind, id: &str) -> Result<Entity> {
        match kind {
            EntityKind::Profile => Ok(Entity::Profile(self.get_profile()?)),
            EntityKind::Experience => Ok(Entity::Experience(self.get_experience(id)?)),
            EntityKind::Education => Ok(Entity::Education(self.get_education(id)?)),
            EntityKind::Project => Ok(Entity::Project(self.get_project(id)?)),
            EntityKind::Skill => Ok(Entity::Skill(self.get_skill(id)?)),
            EntityKind::Award => Ok(Entity::Award(self.get_award(id)?)),
            EntityKind::Certification => Ok(Entity::Certification(self.get_certification(id)?)),
            EntityKind::Class => Ok(Entity::Class(self.get_class(id)?)),
            EntityKind::Publication => Ok(Entity::Publication(self.get_publication(id)?)),
            EntityKind::Bullet => Ok(Entity::Bullet(self.get_bullet(id)?)),
        }
    }

    pub fn get_entity_opt(&self, kind: EntityKind, id: &str) -> Result<Option<Entity>> {
        match self.get_entity(kind, id) {
            Ok(e) => Ok(Some(e)),
            Err(Error::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn upsert_entity(&self, entity: Entity) -> Result<String> {
        match entity {
            Entity::Profile(p) => self.upsert_profile(p),
            Entity::Experience(e) => self.upsert_experience(e),
            Entity::Education(e) => self.upsert_education(e),
            Entity::Project(p) => self.upsert_project(p),
            Entity::Skill(s) => self.upsert_skill(s),
            Entity::Award(a) => self.upsert_award(a),
            Entity::Certification(c) => self.upsert_certification(c),
            Entity::Class(c) => self.upsert_class(c),
            Entity::Publication(p) => self.upsert_publication(p),
            Entity::Bullet(b) => self.upsert_bullet(b),
        }
    }

    /// Apply a library-scope primary-text edit for `target`.
    pub fn apply_entity_primary_edit(
        &self,
        target: &str,
        field: &str,
        new_text: &str,
    ) -> Result<()> {
        let (kind, id) = infer_library_target(target)?;
        if kind == EntityKind::Profile {
            let is_name = target == "profile" || target == "profile.full_name";
            if !is_name && target != "profile.summary" {
                return Err(Error::InvalidParams(format!(
                    "unsupported profile target: {target}"
                )));
            }
            // Never invent a name: a missing profile can only be created by naming it.
            let mut p = match self.get_profile() {
                Ok(p) => p,
                Err(Error::NotFound(_)) if is_name => Profile {
                    id: "profile".into(),
                    full_name: String::new(),
                    headline: None,
                    email: None,
                    phone: None,
                    location: None,
                    links: serde_json::json!({}),
                    summary: None,
                    updated_at: String::new(),
                },
                Err(Error::NotFound(_)) => {
                    return Err(Error::InvalidParams(
                        "no profile yet: set the profile name before editing its summary".into(),
                    ));
                }
                Err(e) => return Err(e),
            };
            if is_name {
                p.full_name = new_text.to_string();
            } else {
                p.summary = Some(new_text.to_string());
            }
            let mut entity = Entity::Profile(p);
            self.validate_entity(&mut entity)?;
            let Entity::Profile(p) = entity else {
                unreachable!("validate_entity keeps the entity kind");
            };
            self.upsert_profile(p)?;
            return Ok(());
        }
        if kind == EntityKind::Skill {
            match field {
                "name" | "text" => {}
                other => {
                    return Err(Error::InvalidParams(format!(
                        "library skill edit field must be name, got {other}"
                    )));
                }
            }
        }
        let mut entity = self.get_entity(kind, id)?;
        entity.set_primary_text(new_text.to_string())?;
        // Same blank / newline / length rules as `entity.upsert`.
        self.validate_entity(&mut entity)?;
        self.upsert_entity(entity)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_id_accepts_singular_and_plural_prefixes() {
        assert_eq!(
            EntityKind::from_id("projects/demo"),
            Some(EntityKind::Project)
        );
        assert_eq!(
            EntityKind::from_id("project/demo"),
            Some(EntityKind::Project)
        );
        assert_eq!(EntityKind::from_id("skills/rust"), Some(EntityKind::Skill));
        assert_eq!(EntityKind::from_id("tools/git"), Some(EntityKind::Skill));
        assert_eq!(EntityKind::from_id("profile"), Some(EntityKind::Profile));
        assert_eq!(
            EntityKind::from_id("profile.summary"),
            Some(EntityKind::Profile)
        );
        assert_eq!(EntityKind::from_id("experience/x:0"), None);
    }

    #[test]
    fn bullet_ref_roundtrip() {
        let r = BulletRef::parse("experience/acme:3").unwrap();
        assert_eq!(r.entity_id, "experience/acme");
        assert_eq!(r.position, 3);
        assert_eq!(r.to_string(), "experience/acme:3");
        assert_eq!(
            BulletRef::entity_id_of("experience/acme:3"),
            Some("experience/acme")
        );
    }

    #[test]
    fn section_keys_match_packer() {
        assert_eq!(EntityKind::Project.section(), Some("projects"));
        assert_eq!(EntityKind::Experience.section(), Some("experience"));
        assert_eq!(EntityKind::Publication.section(), Some("publications"));
    }
}
