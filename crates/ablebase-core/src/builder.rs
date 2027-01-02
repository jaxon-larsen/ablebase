//! Document composition is stored by value. Only evidence references are live.
use crate::store::{decode, new_id};
use crate::{Db, EntityKind, Error, Included, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PaperSize {
    UsLetter,
    A4,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Style {
    pub paper_size: PaperSize,
    pub show_gpa: bool,
    pub show_project_type: bool,
    pub name: String,
    pub serif: bool,
    pub centered: bool,
    pub uppercase: bool,
    pub rule: bool,
    pub color: String,
    pub size: f32,
    pub name_size: f32,
    pub margin: f32,
    pub gap: f32,
    pub leading: f32,
    pub indent: f32,
    pub marker: String,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            paper_size: PaperSize::UsLetter,
            show_gpa: true,
            show_project_type: false,
            name: "Modern".into(),
            serif: false,
            centered: false,
            uppercase: true,
            rule: true,
            color: "#245569".into(),
            size: 10.,
            name_size: 23.,
            margin: 42.,
            gap: 13.,
            leading: 4.5,
            indent: 10.,
            marker: "•".into(),
        }
    }
}
pub fn styles() -> Vec<Style> {
    vec![
        Style {
            name: "Classic".into(),
            serif: true,
            centered: true,
            uppercase: true,
            rule: true,
            color: "#222222".into(),
            size: 10.5,
            margin: 45.,
            ..Style::default()
        },
        Style::default(),
        Style {
            name: "Compact".into(),
            size: 9.2,
            name_size: 19.,
            margin: 34.,
            gap: 10.,
            rule: true,
            uppercase: true,
            leading: 3.5,
            indent: 9.,
            color: "#29364A".into(),
            ..Style::default()
        },
        Style {
            name: "Editorial".into(),
            serif: true,
            uppercase: false,
            size: 10.2,
            name_size: 28.,
            margin: 45.,
            gap: 14.,
            rule: true,
            color: "#783222".into(),
            ..Style::default()
        },
        Style {
            name: "Minimal".into(),
            color: "#222222".into(),
            name_size: 22.,
            margin: 45.,
            gap: 14.,
            uppercase: false,
            rule: false,
            ..Style::default()
        },
    ]
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Placement {
    pub id: String,
    pub source: String,
    pub arrangement: String,
    pub bullets: Vec<String>,
    pub manual: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Section<P = Placement> {
    #[serde(default = "new_id")]
    pub id: String,
    pub title: String,
    pub sources: Vec<String>,
    pub tags: Vec<String>,
    pub exclude_tags: Vec<String>,
    pub hidden: bool,
    pub priority: i32,
    pub manual_only: bool,
    pub hide_source: bool,
    pub max_entries: Option<usize>,
    pub max_bullets: Option<usize>,
    #[serde(alias = "max_bullets_per_entry")]
    pub per_entry: Option<usize>,
    pub max_skills_per_heading: Option<usize>,
    pub linked_only: bool,
    pub skill_target: Option<usize>,
    pub min_course_number: Option<u32>,
    pub order: String,
    pub arrangement: String,
    pub placements: Vec<P>,
}
impl<P> Section<P> {
    pub fn with_placements<T>(self, placements: Vec<T>) -> Section<T> {
        Section {
            id: self.id,
            title: self.title,
            sources: self.sources,
            hidden: self.hidden,
            tags: self.tags,
            exclude_tags: self.exclude_tags,
            priority: self.priority,
            manual_only: self.manual_only,
            hide_source: self.hide_source,
            max_entries: self.max_entries,
            max_bullets: self.max_bullets,
            per_entry: self.per_entry,
            max_skills_per_heading: self.max_skills_per_heading,
            linked_only: self.linked_only,
            skill_target: self.skill_target,
            min_course_number: self.min_course_number,
            order: self.order,
            arrangement: self.arrangement,
            placements,
        }
    }
    pub fn validate_limits(&self) -> Result<()> {
        if self
            .skill_target
            .zip(self.max_entries)
            .is_some_and(|(t, m)| t > m)
            || ((self.linked_only
                || self.skill_target.is_some()
                || self.max_skills_per_heading.is_some())
                && !self.sources.iter().any(|k| k == "skill"))
            || (self.min_course_number.is_some() && !self.sources.iter().any(|k| k == "class"))
        {
            return Err(Error::InvalidParams(format!(
                "{}: invalid section limits",
                self.id
            )));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Outline {
    /// During additive fit the oracle and final composition retain every placement.
    #[serde(skip)]
    pub refilling: bool,
    pub style: Style,
    pub sections: Vec<Section>,
}
pub const STARTERS: &[(&str, &str, &str, u32)] = &[
    (
        "professional",
        "Professional",
        "summary experience skill education",
        1,
    ),
    (
        "student",
        "Student",
        "education project experience activity skill",
        1,
    ),
    (
        "technical",
        "Technical",
        "skill experience project education",
        1,
    ),
    (
        "career",
        "Career change",
        "summary achievement experience education",
        2,
    ),
    (
        "executive",
        "Executive",
        "summary achievement experience education",
        2,
    ),
    (
        "academic",
        "Academic CV",
        "education research experience publication presentation grant teaching award service",
        0,
    ),
    (
        "comprehensive",
        "Comprehensive",
        "summary education skill experience project publication class certification award other",
        0,
    ),
    (
        "functional",
        "Functional",
        "summary bullet skill experience education",
        2,
    ),
    ("blank", "Blank", "", 0),
];
pub fn title(key: &str) -> String {
    match key {
        "bullet" => "Selected achievements",
        "skill" => "Skills",
        "project" => "Projects",
        "class" => "Coursework",
        "award" => "Awards",
        "publication" => "Publications",
        "certification" => "Certifications",
        "activity" => "Activities",
        "achievement" => "Achievements",
        "grant" => "Grants",
        "presentation" => "Presentations",
        _ => {
            return key
                .chars()
                .take(1)
                .flat_map(char::to_uppercase)
                .chain(key.chars().skip(1))
                .collect()
        }
    }
    .into()
}
fn section_choice(key: &str) -> Section {
    Section {
        id: new_id(),
        title: if key == "custom" {
            "Custom section".into()
        } else {
            title(key)
        },
        sources: if key == "custom" {
            vec![]
        } else {
            vec![key.into()]
        },
        ..Default::default()
    }
}

pub fn section_choices() -> Vec<Section> {
    let mut seen = HashSet::new();
    STARTERS
        .iter()
        .flat_map(|t| t.2.split_whitespace())
        .chain(["custom"])
        .filter(|k| seen.insert(*k))
        .map(section_choice)
        .collect()
}

pub fn starter(name: &str) -> Result<(Outline, u32)> {
    let (_, _, keys, pages) = STARTERS
        .iter()
        .find(|s| s.0 == name)
        .ok_or_else(|| Error::NotFound(name.into()))?;
    let idx = match name {
        "technical" => 2,
        "academic" | "student" => 0,
        "executive" => 3,
        "career" => 4,
        _ => 1,
    };
    let mut sections: Vec<_> = keys.split_whitespace().map(section_choice).collect();
    if name == "functional" {
        for s in &mut sections {
            if s.sources.iter().any(|k| k == "bullet") {
                s.order = "rank".into();
            }
        }
    }
    Ok((
        Outline {
            style: styles()[idx].clone(),
            sections,
            ..Default::default()
        },
        *pages,
    ))
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub preset: String,
    pub data: Value,
    pub fields: Value,
    pub description: Option<String>,
    pub bullets: Vec<crate::Bullet>,
}
impl Record {
    pub fn primary(&self) -> String {
        ["title", "name", "institution", "full_name", "text"]
            .iter()
            .find_map(|k| self.data[*k].as_str())
            .unwrap_or("")
            .to_string()
    }
    pub fn display_links(&self) -> impl Iterator<Item = (&str, &str)> {
        ["url", "github"]
            .into_iter()
            .filter_map(|key| {
                let url = self.data[key].as_str()?.trim();
                let lower = url.to_ascii_lowercase();
                (lower.starts_with("https://") || lower.starts_with("http://"))
                    .then_some((key, url))
            })
            .chain(
                self.published("resume")
                    .filter(|f| f["kind"] == "link")
                    .filter_map(|f| Some((f["label"].as_str()?, f["content"].as_str()?))),
            )
    }

    pub fn excluded(&self) -> bool {
        self.data["exclude"] == true
    }
    pub fn date(&self) -> &str {
        self.fields
            .as_array()
            .into_iter()
            .flatten()
            .find(|f| f["role"] == "date")
            .and_then(|f| f["value"].as_str())
            .or_else(|| {
                ["end_date", "date", "graduation", "start_date"]
                    .iter()
                    .find_map(|k| self.data[*k].as_str())
            })
            .unwrap_or("")
    }
    pub fn field_text(&self, skills: &HashMap<String, String>) -> String {
        self.joined_field_text(skills, false)
    }
    /// Résumé snapshots omit legacy `hidden: true` values. Scoring keeps `field_text`.
    pub fn resume_field_text(&self, skills: &HashMap<String, String>) -> String {
        self.joined_field_text(skills, true)
    }
    pub fn hidden_resume_tokens(&self, skills: &HashMap<String, String>) -> Vec<String> {
        self.fields
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| legacy_hidden(f))
            .filter_map(|f| field_piece(f, skills))
            .filter(|s| !s.trim().is_empty())
            .collect()
    }
    fn joined_field_text(&self, skills: &HashMap<String, String>, skip_hidden: bool) -> String {
        self.fields
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| !(skip_hidden && legacy_hidden(f)))
            .filter_map(|f| field_piece(f, skills))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn legacy_hidden(f: &serde_json::Value) -> bool {
    f.get("content").is_none() && f["hidden"] == true
}

fn field_piece(f: &serde_json::Value, skills: &HashMap<String, String>) -> Option<String> {
    if crate::publication::destination(f, "resume") && f["kind"] == "text" {
        return Some(format!(
            "{}: {}",
            f["label"].as_str()?,
            f["content"].as_str()?
        ));
    }
    let v = f["value"].as_str()?;
    Some(if f["role"] == "skills" {
        v.split(',')
            .filter_map(|k| skills.get(k.trim()).cloned())
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        v.to_owned()
    })
}
impl Db {
    /// Keep entries, their bullets and both ends of links on the same SQLite snapshot.
    pub fn library_snapshot(&self) -> Result<(Vec<Record>, Vec<crate::EntityLink>)> {
        let tx = self.conn().unchecked_transaction()?;
        let entries = self.records()?;
        let links = self.list_entity_links(None)?;
        tx.commit()?;
        Ok((entries, links))
    }

    pub fn records(&self) -> Result<Vec<Record>> {
        self.load_records(None)
    }
    pub fn record(&self, id: &str) -> Result<Record> {
        self.load_records(Some(id))?
            .pop()
            .ok_or_else(|| Error::NotFound(id.into()))
    }
    fn load_records(&self, entry: Option<&str>) -> Result<Vec<Record>> {
        let mut bullets: HashMap<String, Vec<_>> = HashMap::new();
        for b in self.list_bullets(entry)? {
            bullets.entry(b.entity_id.clone()).or_default().push(b)
        }
        let sql = if entry.is_some() {
            "SELECT id,preset,data,fields,portfolio_description FROM entry WHERE id=?1"
        } else {
            "SELECT id,preset,data,fields,portfolio_description FROM entry ORDER BY json_extract(data,'$.sort_hint'),id"
        };
        let mut stmt = self.conn().prepare(sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(entry))?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let id: String = r.get(0)?;
            let data: Value = decode(&r.get::<_, String>(2)?)?;
            let mut preset: String = r.get(1)?;
            if preset == "custom" {
                preset = data["preset"].as_str().unwrap_or("custom").into();
            }
            out.push(Record {
                bullets: bullets.remove(&id).unwrap_or_default(),
                id,
                preset,
                data,
                fields: decode(&r.get::<_, String>(3)?)?,
                description: r.get(4)?,
            });
        }
        Ok(out)
    }
    pub fn entry_write(&self, p: &Value, create: bool) -> Result<String> {
        self.entry_write_inner(p, create, true)
    }
    pub(crate) fn entry_write_inner(
        &self,
        p: &Value,
        create: bool,
        record_rev: bool,
    ) -> Result<String> {
        let preset = required(p, "preset")?;
        let mut data = p["data"].clone();
        if !data.is_object() {
            return Err(Error::InvalidParams("expected data object".into()));
        }
        let kind = EntityKind::parse(preset).filter(|k| *k != EntityKind::Bullet);
        let id = if create {
            if kind == Some(EntityKind::Profile) {
                "profile".into()
            } else {
                format!(
                    "{}/{}",
                    kind.map(|k| k.mint_prefix()).unwrap_or("custom"),
                    new_id()
                )
            }
        } else {
            required(p, "id")?.into()
        };
        let exists = self.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM entry WHERE id=?1)",
            [&id],
            |r| r.get::<_, bool>(0),
        )?;
        if create == exists || self.is_retired(&id)? {
            return Err(Error::Conflict(format!("entry identity conflict {id}")));
        }
        let old = if create {
            None
        } else {
            let existing = self.record(&id)?;
            if existing.preset != preset {
                return Err(Error::Conflict("entry type cannot change".into()));
            }
            if kind.is_none() && record_rev {
                let mut merged = existing.data.clone();
                for (key, val) in data.as_object().unwrap() {
                    merged[key] = val.clone();
                }
                data = merged;
            }
            Some(existing)
        };
        data["id"] = json!(id);
        if let Some(k) = kind {
            if record_rev {
                self.upsert_entity_from_value(k, &data)?;
            } else {
                // A history snapshot is complete. Merging a profile patch here
                // would keep links that were first added by the reverted edit.
                crate::revision::resolve_entity_id(k, data.as_object().unwrap(), false)?;
                let mut entity = crate::revision::deserialize_entity(k, data.clone())?;
                self.validate_entity(&mut entity)?;
                self.upsert_entity(entity)?;
            }
            if data.get("sort_hint").is_none()
                && (!record_rev
                    || old
                        .as_ref()
                        .is_some_and(|e| e.data.get("sort_hint").is_none()))
            {
                self.conn().execute("UPDATE entry SET data=json_remove(data,'$.sort_hint') WHERE id=?1 AND json_type(data,'$.sort_hint') IS NOT NULL",[&id])?;
            }
        } else {
            if data["title"].as_str().unwrap_or("").trim().is_empty() {
                return Err(Error::InvalidParams("title required".into()));
            }
            data["preset"] = json!(preset);
            self.write_entry("custom", &id, &data)?;
        }
        if let Some(fields) = p.get("fields") {
            let mut roles = HashSet::new();
            for f in fields
                .as_array()
                .ok_or_else(|| Error::InvalidParams("expected fields".into()))?
            {
                required(f, "label")?;
                if let Some(role) = f["role"].as_str().filter(|s| !s.is_empty()) {
                    if !matches!(
                        role,
                        "date" | "skills" | "authors" | "venue" | "year" | "url" | "keywords"
                    ) {
                        return Err(Error::InvalidParams(format!("unknown field role {role}")));
                    }
                    if !roles.insert(role) {
                        return Err(Error::Conflict(format!("duplicate role {role}")));
                    }
                    if role == "skills" {
                        for skill in required(f, "value")?.split(',') {
                            self.get_skill(skill.trim())?;
                        }
                    }
                }
            }
            self.conn().execute(
                "UPDATE entry SET fields=?2 WHERE id=?1",
                params![id, fields.to_string()],
            )?;
        }
        if let Some(desc) = p.get("description") {
            self.conn().execute(
                "UPDATE entry SET portfolio_description=?2 WHERE id=?1",
                params![id, desc.as_str()],
            )?;
        }
        let updated = self.record(&id)?;
        updated.validate_publication()?;
        if record_rev {
            if let Some(old) = old {
                self.record_revision(crate::revision::NewRevision {
                    action: "entry_update",
                    target_kind: "entry",
                    target_id: &id,
                    field: None,
                    old_value: Some(&json!(old).to_string()),
                    new_value: Some(&json!(updated).to_string()),
                    source: "builder",
                })?;
            }
        }
        Ok(id)
    }
}
pub fn required<'a>(p: &'a Value, key: &str) -> Result<&'a str> {
    p[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| Error::InvalidParams(format!("{key} is required")))
}
impl<P> Section<P> {
    pub fn allowed(&self, record: &Record, rules: &crate::validate::RuleContext) -> bool {
        self.course_allowed(&record.id, rules)
            && (!self.linked_only
                || record.preset != "skill"
                || rules.linked_skills.contains(&record.id))
    }

    pub fn course_allowed(&self, id: &str, rules: &crate::validate::RuleContext) -> bool {
        self.min_course_number
            .zip(rules.course_numbers.get(id))
            .is_none_or(|(min, n)| *n >= min)
    }

    pub fn accepts(&self, e: &Record) -> bool {
        let tagged = |t: &String| {
            e.data["tags"]
                .as_array()
                .is_some_and(|tags| tags.iter().any(|x| x == t))
        };
        !self.hidden
            && !e.excluded()
            && (self.sources.contains(&e.preset)
                || (self.sources.iter().any(|k| k == "bullet") && !e.bullets.is_empty())
                || (self.sources.iter().any(|k| k == "other") && e.id.starts_with("custom/"))
                || (e.id == "profile"
                    && self.sources.iter().any(|k| k == "summary")
                    && e.data["summary"].as_str().is_some_and(|v| !v.is_empty())))
            && self.tags.iter().all(tagged)
            && !self.exclude_tags.iter().any(tagged)
    }
}
/// Evidence that can print, including the parent visibility of each bullet.
pub fn visible_ids(records: &[Record]) -> HashSet<&str> {
    records
        .iter()
        .filter(|r| !r.excluded())
        .flat_map(|r| {
            std::iter::once(r.id.as_str()).chain(
                r.bullets
                    .iter()
                    .filter(|b| !b.exclude)
                    .map(|b| b.id.as_str()),
            )
        })
        .collect()
}

/// Keep hidden placements for undo, but only charge the section for visible items.
#[derive(Default)]
struct SectionUsage {
    entries: usize,
    bullets: usize,
    by_parent: HashMap<String, usize>,
}
impl SectionUsage {
    fn visible(section: &Section, valid: &HashSet<&str>) -> Self {
        let mut used = Self::default();
        for x in &section.placements {
            if !valid.contains(x.source.as_str()) {
                continue;
            }
            used.entries += 1;
            if let Some(parent) = crate::BulletRef::entity_id_of(&x.source) {
                used.add_bullets(parent, 1);
            } else {
                used.add_bullets(
                    &x.source,
                    x.bullets
                        .iter()
                        .filter(|b| valid.contains(b.as_str()))
                        .count(),
                );
            }
        }
        used
    }
    fn add_bullets(&mut self, parent: &str, n: usize) {
        self.bullets += n;
        *self.by_parent.entry(parent.to_owned()).or_default() += n;
    }
    fn full(&self, max: Option<usize>) -> bool {
        max.is_some_and(|n| self.entries >= n)
    }
    fn room(&self, parent: &str, per_entry: Option<usize>, total: Option<usize>) -> usize {
        let current = self.by_parent.get(parent).copied().unwrap_or_default();
        per_entry
            .unwrap_or(usize::MAX)
            .saturating_sub(current)
            .min(total.unwrap_or(usize::MAX).saturating_sub(self.bullets))
    }
}

impl Style {
    pub fn validate(&self) -> Result<()> {
        let s = self;
        if !crate::is_valid_hex_color(&s.color)
            || !(7.0..=18.).contains(&s.size)
            || !(10.0..=48.).contains(&s.name_size)
            || !(12.0..=108.).contains(&s.margin)
            || !(0.0..=40.).contains(&s.gap)
            || !(0.0..=16.).contains(&s.leading)
            || !(0.0..=50.).contains(&s.indent)
            || !matches!(s.marker.as_str(), "•" | "–" | "▪" | "·")
        {
            return Err(Error::InvalidParams(
                "invalid typography, margins or color".into(),
            ));
        }
        Ok(())
    }
}

impl Outline {
    pub fn validate(&mut self) -> Result<()> {
        self.style.validate()?;
        let mut seen = HashSet::new();
        for section in &mut self.sections {
            let valid_layout = |s: &str| {
                matches!(
                    s,
                    "" | "dated"
                        | "compact"
                        | "paragraph"
                        | "bullet"
                        | "grouped"
                        | "labeled"
                        | "citation"
                )
            };
            if !valid_layout(&section.arrangement)
                || section
                    .placements
                    .iter()
                    .any(|x| !valid_layout(&x.arrangement))
                || !matches!(section.order.as_str(), "" | "name" | "rank" | "date")
            {
                return Err(Error::InvalidParams(
                    "invalid arrangement or sort order".into(),
                ));
            }
            if section.id.is_empty() {
                section.id = new_id();
            }
            if section.title.trim().is_empty() || !seen.insert(section.id.clone()) {
                return Err(Error::InvalidParams("blank section or duplicate ID".into()));
            }
            for place in &mut section.placements {
                if place.id.is_empty() {
                    place.id = new_id();
                }
                if place.source.is_empty() || !seen.insert(place.id.clone()) {
                    return Err(Error::InvalidParams(
                        "missing source or duplicate placement".into(),
                    ));
                }
            }
        }
        Ok(())
    }
    /// Place automatic candidates once. Manual placements reserve their sources first.
    pub fn fill_records(
        &mut self,
        records: &[Record],
        picks: &Included,

        rules: &crate::validate::RuleContext,
        retained: Option<&crate::document::Document>,
    ) -> Result<()> {
        let valid = visible_ids(records);
        let previous: HashMap<_, _> = self
            .sections
            .iter()
            .flat_map(|s| &s.placements)
            .filter(|x| !x.manual)
            .map(|x| (x.source.clone(), x.clone()))
            .collect();
        let mut taken = HashSet::new();
        if let Some(doc) = retained {
            taken.extend(doc.placements().filter_map(|p| p.source_id.clone()));
        }
        for s in &mut self.sections {
            if !self.refilling {
                s.placements.retain(|x| x.manual);
            }
            for x in &s.placements {
                taken.insert(x.source.clone());
                taken.extend(x.bullets.iter().cloned());
            }
        }
        for s in &mut self.sections {
            if s.hidden || s.manual_only {
                continue;
            }
            let mut used = SectionUsage::visible(s, &valid);
            let mut heading_counts: HashMap<String, usize> = HashMap::new();
            if let Some(saved) = retained.and_then(|doc| doc.sections.iter().find(|v| v.id == s.id))
            {
                for item in saved.placements.iter().filter(|p| !p.hidden) {
                    let count = item.children.iter().filter(|c| !c.hidden).count();
                    let source = item.source_id.as_deref().unwrap_or(&item.id);
                    match item.kind.as_str() {
                        "skill_group" => {
                            used.entries += count;
                            *heading_counts
                                .entry(item.fields["title"].clone())
                                .or_default() += count;
                        }
                        "bullet" => {
                            used.entries += 1;
                            used.add_bullets(
                                crate::BulletRef::entity_id_of(source).unwrap_or(source),
                                1,
                            );
                        }
                        _ => {
                            used.entries += 1;
                            used.add_bullets(source, count);
                            if matches!(item.kind.as_str(), "entry" | "role")
                                && item.source_id.is_some()
                            {
                                s.placements.push(Placement {
                                    id: item.id.clone(),
                                    source: source.into(),
                                    ..Default::default()
                                });
                            }
                        }
                    }
                }
            }
            let mut candidates: Vec<_> = records
                .iter()
                .filter(|e| {
                    s.accepts(e)
                        && s.allowed(e, rules)
                        && (e.id == "profile"
                            || picks.entities.contains(&e.id)
                            || picks.skills.contains(&e.id)
                            || e.bullets.iter().any(|b| picks.bullets.contains(&b.id)))
                })
                .collect();
            if s.order == "name" {
                candidates.sort_by_key(|e| e.primary())
            } else if s.order == "rank" {
                candidates.sort_by_key(|e| {
                    picks
                        .entities
                        .iter()
                        .chain(&picks.skills)
                        .position(|id| id == &e.id)
                        .unwrap_or(usize::MAX)
                })
            } else {
                candidates.sort_by(|a, b| {
                    b.date().cmp(a.date()).then_with(|| {
                        b.data["start_date"]
                            .as_str()
                            .cmp(&a.data["start_date"].as_str())
                    })
                })
            }
            // Apply caps in ranking order, independently of the display sort.
            let display_order: HashMap<_, _> = candidates
                .iter()
                .enumerate()
                .map(|(i, e)| (&e.id, i))
                .collect();
            {
                let ranks: HashMap<_, _> = picks
                    .entities
                    .iter()
                    .chain(&picks.skills)
                    .enumerate()
                    .map(|(i, id)| (id, i))
                    .collect();
                candidates.sort_by_key(|e| ranks.get(&e.id).copied().unwrap_or(usize::MAX));
            }
            let accepts_bullets = s.sources.iter().any(|k| k == "bullet");
            let push_bullet = |placements: &mut Vec<Placement>,
                               used: &mut SectionUsage,
                               taken: &mut HashSet<String>,
                               parent: &str,
                               bullet_id: &str| {
                if taken.insert(bullet_id.to_string()) {
                    used.entries += 1;
                    used.add_bullets(parent, 1);
                    placements.push(previous.get(bullet_id).cloned().unwrap_or_else(|| {
                        Placement {
                            id: new_id(),
                            source: bullet_id.to_string(),
                            ..Default::default()
                        }
                    }));
                }
            };
            let select_entry_bullets =
                |e: &Record, limit: usize, taken: &HashSet<String>| -> Vec<String> {
                    let chosen: HashSet<_> = picks
                        .bullets
                        .iter()
                        .filter(|id| {
                            !taken.contains(*id)
                                && e.bullets.iter().any(|b| !b.exclude && b.id == **id)
                        })
                        .take(limit)
                        .collect();
                    e.bullets
                        .iter()
                        .filter(|b| chosen.contains(&b.id))
                        .map(|b| b.id.clone())
                        .collect()
                };

            if self.refilling {
                for place in &mut s.placements {
                    let Some(entry) = candidates.iter().find(|e| e.id == place.source) else {
                        continue;
                    };
                    let limit = used.room(&entry.id, s.per_entry, s.max_bullets);
                    let extra = select_entry_bullets(entry, limit, &taken);
                    used.add_bullets(&entry.id, extra.len());
                    taken.extend(extra.iter().cloned());
                    place.bullets.extend(extra);
                }
            }
            if accepts_bullets && s.order == "rank" {
                for bullet_id in &picks.bullets {
                    if s.max_bullets.is_some_and(|n| used.bullets >= n) || used.full(s.max_entries)
                    {
                        break;
                    }
                    if taken.contains(bullet_id) {
                        continue;
                    }
                    let Some(entry) = candidates.iter().find(|e| {
                        !s.sources.contains(&e.preset)
                            && e.bullets.iter().any(|b| !b.exclude && b.id == *bullet_id)
                    }) else {
                        continue;
                    };
                    if used.room(&entry.id, s.per_entry, s.max_bullets) > 0 {
                        push_bullet(
                            &mut s.placements,
                            &mut used,
                            &mut taken,
                            &entry.id,
                            bullet_id,
                        );
                    }
                }
            }
            if retained.is_some() {
                s.placements.retain(|p| {
                    !p.bullets.is_empty() || crate::BulletRef::entity_id_of(&p.source).is_some()
                });
            }
            for e in candidates {
                if used.full(s.max_entries) {
                    break;
                }
                if accepts_bullets && !s.sources.contains(&e.preset) {
                    if s.order == "rank" {
                        continue;
                    }
                    let limit = used.room(&e.id, s.per_entry, s.max_bullets);
                    for bullet_id in select_entry_bullets(e, limit, &taken) {
                        if used.full(s.max_entries) {
                            break;
                        }
                        push_bullet(&mut s.placements, &mut used, &mut taken, &e.id, &bullet_id);
                    }
                    continue;
                }
                if taken.contains(&e.id) {
                    continue;
                }
                if let Some(heading) = rules.skill_headings.get(&e.id) {
                    let count = heading_counts.entry(heading.clone()).or_insert(0usize);
                    if s.max_skills_per_heading.is_some_and(|n| *count >= n) {
                        continue;
                    }
                    *count += 1;
                }
                taken.insert(e.id.clone());
                let limit = used.room(&e.id, s.per_entry, s.max_bullets);
                // Select in ranking order, then display in the author's order.
                let bullets = select_entry_bullets(e, limit, &taken);
                used.entries += 1;
                used.add_bullets(&e.id, bullets.len());
                taken.extend(bullets.iter().cloned());
                let mut place = previous.get(&e.id).cloned().unwrap_or_else(|| Placement {
                    id: new_id(),
                    source: e.id.clone(),
                    ..Default::default()
                });
                place.bullets = bullets;
                s.placements.push(place);
            }
            if !accepts_bullets {
                s.placements
                    .sort_by_key(|p| display_order.get(&p.source).copied().unwrap_or(usize::MAX));
            }
        }
        Ok(())
    }
}
