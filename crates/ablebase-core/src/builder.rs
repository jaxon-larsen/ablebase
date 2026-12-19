//! Document composition is stored by value. Only evidence references are live.
use crate::store::{decode, new_id};
use crate::{
    Db, EntityKind, Error, Included, LibrarySettings, PresentationOverrides, Result, Selection,
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Style {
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
            name: "Modern".into(),
            serif: false,
            centered: false,
            uppercase: false,
            rule: false,
            color: "#165E59".into(),
            size: 10.5,
            name_size: 22.,
            margin: 39.,
            gap: 8.,
            leading: 4.,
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
            color: "#283442".into(),
            ..Style::default()
        },
        Style::default(),
        Style {
            name: "Compact".into(),
            size: 9.5,
            name_size: 18.,
            margin: 30.,
            gap: 8.,
            rule: true,
            uppercase: true,
            leading: 4.,
            color: "#223344".into(),
            ..Style::default()
        },
        Style {
            name: "Editorial".into(),
            serif: true,
            name_size: 28.,
            gap: 11.,
            rule: true,
            color: "#833A30".into(),
            ..Style::default()
        },
        Style {
            name: "Minimal".into(),
            color: "#111111".into(),
            gap: 12.,
            uppercase: true,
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
pub struct Section {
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
    pub per_entry: Option<usize>,
    pub order: String,
    pub arrangement: String,
    pub placements: Vec<Placement>,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Outline {
    #[serde(skip)]
    pub filling: bool,
    /// During additive fit the oracle and final composition retain every placement.
    #[serde(skip)]
    pub refilling: bool,
    pub style: Style,
    pub sections: Vec<Section>,
    pub unlimited: bool,
    pub general_skills: bool,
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
    let sections = keys
        .split_whitespace()
        .map(|key| Section {
            id: new_id(),
            title: title(key),
            sources: vec![key.into()],
            // A short starter leaves space for more than one role. Unlimited
            // CVs and user-created sections have no implicit per-entry cap.
            per_entry: match (name, key) {
                ("professional" | "student" | "career" | "executive", "experience") => Some(4),
                ("student", "project") => Some(3),
                ("functional", "bullet") => Some(3),
                _ => None,
            },
            order: if matches!((name, key), ("functional", "bullet")) {
                "rank".into()
            } else {
                String::new()
            },
            ..Default::default()
        })
        .collect();
    Ok((
        Outline {
            style: styles()[idx].clone(),
            sections,
            unlimited: *pages == 0,
            ..Default::default()
        },
        *pages,
    ))
}
pub fn resolve_starter(db: &Db, name: &str) -> Result<(Outline, u32)> {
    if let Some(saved) = db.state("preset", name)?.filter(|v| v["kind"] == "starter") {
        let mut outline: Outline = decode(&saved["outline"].to_string())?;
        for section in &mut outline.sections {
            section.id = new_id();
            section.placements.clear();
        }
        outline.validate()?;
        return Ok((outline, saved["pages"].as_u64().unwrap_or(1) as u32));
    }
    starter(name)
}
pub fn original(settings: &LibrarySettings, p: &PresentationOverrides) -> Outline {
    let sections = crate::presentation::resolve_section_order(p, &settings.presentation)
        .iter()
        .map(|name| {
            let preset = EntityKind::ALL
                .into_iter()
                .find(|k| k.section() == Some(name))
                .map(|k| k.as_str())
                .unwrap_or(name);
            Section {
                id: format!("original/{name}"),
                title: crate::presentation::resolve_section_title(name, &settings.presentation),
                sources: vec![preset.into()],
                ..Default::default()
            }
        })
        .collect();
    Outline {
        sections,
        style: Style {
            name: "Original".into(),
            color: settings.render.accent_color.clone(),
            serif: settings.render.font_preset == crate::FontPreset::Serif,
            ..Style::default()
        },
        ..Default::default()
    }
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
    pub fn visible(&self, p: &PresentationOverrides) -> bool {
        !self.excluded() && !p.hidden.contains(&self.id)
    }

    /// Grouped entries render as text without a separate link block.
    pub fn grouped(&self, arrangement: &str, place: &Placement) -> bool {
        (self.preset == "skill" && arrangement.is_empty())
            || (arrangement == "grouped" && place.bullets.is_empty())
    }

    pub fn display_links(&self) -> impl Iterator<Item = (&'static str, &str)> {
        ["url", "github"].into_iter().filter_map(|key| {
            let url = self.data[key].as_str()?.trim();
            (url.starts_with("https://") || url.starts_with("http://")).then_some((key, url))
        })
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
        self.fields
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| {
                let v = f["value"].as_str()?;
                Some(if f["role"] == "skills" {
                    v.split(',')
                        .filter_map(|k| skills.get(k.trim()).cloned())
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    v.to_owned()
                })
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}
impl Db {
    pub fn records(&self) -> Result<Vec<Record>> {
        let mut bullets: HashMap<String, Vec<_>> = HashMap::new();
        for b in self.list_bullets(None)? {
            bullets.entry(b.entity_id.clone()).or_default().push(b)
        }
        let mut stmt=self.conn().prepare("SELECT id,preset,data,fields,portfolio_description FROM entry ORDER BY json_extract(data,'$.sort_hint'),id")?;
        let mut rows = stmt.query([])?;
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
            let existing = self
                .records()?
                .into_iter()
                .find(|v| v.id == id)
                .ok_or_else(|| Error::NotFound(id.clone()))?;
            if existing.preset != preset {
                return Err(Error::Conflict("entry type cannot change".into()));
            }
            if kind.is_none() {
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
            self.upsert_entity_from_value(k, &data)?;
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
        if record_rev {
            if let Some(old) = old {
                self.record_revision(crate::revision::NewRevision {
                    action: "entry_update",
                    target_kind: "entry",
                    target_id: &id,
                    field: None,
                    old_value: Some(&json!(old).to_string()),
                    new_value: None,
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
impl Section {
    pub fn arrangement_for<'a>(&'a self, x: &'a Placement) -> &'a str {
        if x.arrangement.is_empty() {
            &self.arrangement
        } else {
            &x.arrangement
        }
    }

    /// The editor and both exporters use the same effective ordering.
    pub fn apply_order(&mut self, p: &PresentationOverrides) {
        use crate::presentation::apply_manual_order;
        apply_manual_order(&mut self.placements, &p.entity_order, |x| &x.source);
        if !p.bullet_order.is_empty() {
            // Standalone placements retain their slots relative to other entries.
            let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
            for (i, place) in self.placements.iter().enumerate() {
                if let Some((parent, _)) = place.source.split_once(':') {
                    groups.entry(parent.into()).or_default().push(i);
                }
            }
            for slots in groups.values() {
                let mut ordered: Vec<_> =
                    slots.iter().map(|&i| self.placements[i].clone()).collect();
                apply_manual_order(&mut ordered, &p.bullet_order, |x| &x.source);
                for (&i, place) in slots.iter().zip(ordered) {
                    self.placements[i] = place;
                }
            }
        }
        for placement in &mut self.placements {
            apply_manual_order(&mut placement.bullets, &p.bullet_order, String::as_str);
        }
    }

    /// An explicitly submitted placement order wins over an earlier CLI sort.
    /// Preserve overrides for other sections and unrelated bullet groups.
    pub fn reconcile_order(&self, p: &mut PresentationOverrides) {
        if p.entity_order.is_empty() && p.bullet_order.is_empty() {
            return;
        }
        let mut sorted = self.clone();
        sorted.apply_order(p);
        let by_id: HashMap<_, _> = sorted.placements.iter().map(|x| (&x.id, x)).collect();
        for (old, new) in sorted.placements.iter().zip(&self.placements) {
            if old.id != new.id {
                p.entity_order
                    .retain(|id| !self.placements.iter().any(|x| x.source == *id));
                if let Some(parent) = crate::BulletRef::entity_id_of(&new.source) {
                    p.bullet_order
                        .retain(|id| crate::BulletRef::entity_id_of(id) != Some(parent));
                }
            }
            if by_id[&new.id].bullets != new.bullets {
                p.bullet_order.retain(|id| !new.bullets.contains(id));
            }
        }
    }
    pub fn accepts(&self, e: &Record, p: &PresentationOverrides) -> bool {
        let tagged = |t: &String| {
            e.data["tags"]
                .as_array()
                .is_some_and(|tags| tags.iter().any(|x| x == t))
        };
        !self.hidden
            && !self.manual_only
            && e.visible(p)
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
pub fn visible_ids<'a>(records: &'a [Record], p: &PresentationOverrides) -> HashSet<&'a str> {
    records
        .iter()
        .filter(|r| r.visible(p))
        .flat_map(|r| {
            std::iter::once(r.id.as_str()).chain(
                r.bullets
                    .iter()
                    .filter(|b| !b.exclude && !p.hidden.contains(&b.id))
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

impl Outline {
    pub fn validate(&mut self) -> Result<()> {
        let s = &self.style;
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
    pub fn fill(&mut self, db: &Db, picks: &Included, p: &PresentationOverrides) -> Result<()> {
        let records = db.records()?;
        let valid = visible_ids(&records, p);
        let previous: HashMap<_, _> = self
            .sections
            .iter()
            .flat_map(|s| &s.placements)
            .filter(|x| !x.manual)
            .map(|x| (x.source.clone(), x.clone()))
            .collect();
        let mut taken = HashSet::new();
        for s in &mut self.sections {
            if !self.refilling {
                s.placements.retain(|x| x.manual);
            }
            for x in &s.placements {
                taken.insert(x.source.clone());
                taken.extend(x.bullets.iter().cloned());
            }
        }
        let mut order: Vec<_> = self.sections.iter_mut().collect();
        order.sort_by_key(|s| std::cmp::Reverse(s.priority));
        for s in order {
            if s.hidden || s.manual_only {
                continue;
            }
            let mut used = SectionUsage::visible(s, &valid);
            let mut candidates: Vec<_> = records
                .iter()
                .filter(|e| {
                    s.accepts(e, p)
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
                            !p.hidden.contains(id)
                                && !taken.contains(*id)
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
                    if p.hidden.contains(bullet_id) || taken.contains(bullet_id) {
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
                if !taken.insert(e.id.clone()) {
                    continue;
                }
                let limit = used.room(&e.id, s.per_entry, s.max_bullets);
                // Select in ranking order, then display in the author's order.
                let bullets = select_entry_bullets(e, limit, &taken);
                used.entries += 1;
                used.add_bullets(&e.id, bullets.len());
                taken.extend(bullets.iter().cloned());
                let mut place = previous.get(&e.id).cloned().unwrap_or_else(|| Placement {
                    id: if s.id.starts_with("original/") {
                        format!("original/entry/{}", e.id)
                    } else {
                        new_id()
                    },
                    source: e.id.clone(),
                    ..Default::default()
                });
                place.bullets = bullets;
                s.placements.push(place);
            }
        }
        Ok(())
    }
}
pub fn save_draft(db: &Db, sel: &mut Selection, prior: Option<&Selection>) -> Result<()> {
    if let Some(o) = &mut sel.presentation.outline {
        o.validate()?;
    }
    if let Some(prev) = prior {
        if sel.presentation.hidden != prev.presentation.hidden {
            refresh_included(db, sel)?;
        }
        // A no-op (including remeasurement) must leave undo and redo intact.
        let mut comparable = sel.clone();
        comparable.updated_at = prev.updated_at.clone();
        if json!(comparable) == json!(prev) {
            *sel = comparable;
            return Ok(());
        }
        let mut history = db.state("undo", &sel.id)?.unwrap_or(json!([]));
        history
            .as_array_mut()
            .ok_or_else(|| Error::Internal("invalid history".into()))?
            .push(json!(prev));
        db.set_state("undo", &sel.id, &history)?;
        db.remove_state("redo", &sel.id)?;
    }
    db.upsert_selection(sel.clone())?;
    Ok(())
}

fn append_unique(v: &mut Vec<String>, id: &str) {
    if !v.iter().any(|x| x == id) {
        v.push(id.into())
    }
}

const SKILL_TARGET: &str = "Skills included: ";

pub fn skill_target_warning(count: usize, target: usize, confirmed_only: bool) -> Option<String> {
    if count >= target {
        return None;
    }
    let action = if confirmed_only {
        "Confirm more skills for this job or lower the minimum in Settings."
    } else {
        "Choose more skills from your library or lower the minimum in Settings."
    };
    Some(format!(
        "{SKILL_TARGET}{count}. Your minimum is {target}. {action}"
    ))
}

/// A build report is a snapshot. Refresh its skill count after fitting or editing,
/// without changing historical reports or unrelated warnings.
pub fn draft_skill_warning(sel: &Selection, outline: &Outline, target: usize) -> Option<String> {
    let confirmed = sel
        .confirmed_skills
        .as_ref()
        .filter(|_| !outline.general_skills);
    if confirmed.is_some_and(Vec::is_empty)
        || !outline.sections.iter().any(|s| {
            !s.hidden
                && !s.manual_only
                && s.max_entries != Some(0)
                && s.sources.iter().any(|source| source == "skill")
        })
        || sel.score_snapshot.as_ref().is_none_or(|scores| {
            !scores["skill_scores"].as_object().is_some_and(|skills| {
                skills.keys().any(|id| {
                    !sel.presentation.hidden.contains(id)
                        && confirmed.is_none_or(|ids| ids.contains(id))
                })
            })
        })
    {
        return None;
    }
    skill_target_warning(sel.included.skills.len(), target, confirmed.is_some())
}

pub fn is_skill_warning(message: &str) -> bool {
    message.starts_with(SKILL_TARGET) || message.starts_with("skills: printed ")
}

/// Recompute membership after a visibility edit without changing explicit pins.
pub fn refresh_included(db: &Db, sel: &mut Selection) -> Result<()> {
    if let Some(o) = sel.presentation.outline.take() {
        let result = sync_inner(db, sel, &o, false);
        sel.presentation.outline = Some(o);
        result?;
    }
    Ok(())
}

pub fn sync(db: &Db, sel: &mut Selection, o: &Outline) -> Result<Vec<String>> {
    sync_inner(db, sel, o, true)
}

fn sync_inner(db: &Db, sel: &mut Selection, o: &Outline, update_pins: bool) -> Result<Vec<String>> {
    let records = db.records()?;
    let valid = visible_ids(&records, &sel.presentation);
    let mut warnings = vec![];
    let mut picks = Included::default();
    let p = &mut sel.presentation;
    if update_pins {
        p.pinned_bullets.clear();
        p.pinned_entities.clear();
    }
    for s in o.sections.iter().filter(|s| !s.hidden) {
        picks.section_order.push(s.id.clone());
        let used = SectionUsage::visible(s, &valid);
        for x in &s.placements {
            if !valid.contains(x.source.as_str()) {
                // Hidden placements stay on the outline for undo. They are not missing evidence.
                if !p.hidden.iter().any(|id| id == &x.source) {
                    warnings.push(format!(
                        "{} contains unavailable evidence: {}",
                        s.title, x.source
                    ));
                }
                continue;
            }
            let mut add_bullet = |id: &str| {
                if valid.contains(id) {
                    append_unique(&mut picks.bullets, id);
                    if update_pins && x.manual {
                        append_unique(&mut p.pinned_bullets, id)
                    }
                } else if !p.hidden.iter().any(|hidden| hidden == id) {
                    warnings.push(format!("Unavailable bullet: {id}"))
                }
            };
            if x.source.contains(':') {
                add_bullet(&x.source);
                continue;
            }
            if x.source != "profile" {
                if EntityKind::Skill.id_matches(&x.source) {
                    append_unique(&mut picks.skills, &x.source)
                } else {
                    append_unique(&mut picks.entities, &x.source)
                }
                if update_pins && x.manual {
                    append_unique(&mut p.pinned_entities, &x.source)
                }
            }
            for id in &x.bullets {
                if crate::BulletRef::entity_id_of(id) != Some(&x.source) {
                    return Err(Error::InvalidParams(
                        "bullet belongs to another entry".into(),
                    ));
                }
                add_bullet(id)
            }
        }
        if s.per_entry
            .is_some_and(|n| used.by_parent.values().any(|&count| count > n))
        {
            warnings.push(format!("{} exceeds the bullets per entry limit", s.title))
        }
        if s.max_entries.is_some_and(|n| used.entries > n)
            || s.max_bullets.is_some_and(|n| used.bullets > n)
        {
            warnings.push(format!("{} exceeds its automatic budget", s.title))
        }
    }
    sel.included = picks;
    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Job, Skill};
    use crate::Db;

    fn skill(id: &str, name: &str) -> Skill {
        Skill {
            id: id.into(),
            name: name.into(),
            category: None,
            skill_kind: "skill".into(),
            years: None,
            started: None,
            notes: None,
            keywords: vec![],
            tags: vec![],
            aliases: vec![],
            case_sensitive: false,
            needs_context: vec![],
            exclude: false,
            exclude_from_portfolio: None,
            sort_hint: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn draft_with_skill(hidden: bool) -> (Db, Selection, Outline) {
        let db = Db::open_in_memory().unwrap();
        db.upsert_skill(skill("skills/python", "Python")).unwrap();
        db.upsert_job(Job {
            id: "job/j".into(),
            title: None,
            company: None,
            source_url: None,
            jd_text: "Python".into(),
            mode: "job".into(),
            created_at: String::new(),
            updated_at: String::new(),
        })
        .unwrap();
        let outline = Outline {
            sections: vec![Section {
                id: "skills".into(),
                title: "Skills".into(),
                sources: vec!["skill".into()],
                placements: vec![Placement {
                    id: "place/python".into(),
                    source: "skills/python".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut presentation = PresentationOverrides {
            outline: Some(outline.clone()),
            ..Default::default()
        };
        if hidden {
            presentation.hidden.push("skills/python".into());
        }
        let sel = Selection {
            id: "selection/s".into(),
            job_id: "job/j".into(),
            label: None,
            page_target: 1.0,
            included: Included::default(),
            score_snapshot: None,
            presentation,
            confirmed_skills: Some(vec!["skills/python".into()]),
            created_at: String::new(),
            updated_at: String::new(),
        };
        (db, sel, outline)
    }

    #[test]
    fn hidden_placements_are_kept_without_unavailable_warnings() {
        let (db, mut sel, outline) = draft_with_skill(true);
        let warnings = sync(&db, &mut sel, &outline).unwrap();
        assert!(
            warnings.iter().all(|w| !w.contains("unavailable")),
            "{warnings:?}"
        );
        assert!(sel.included.skills.is_empty());
        assert_eq!(
            sel.presentation.outline.as_ref().unwrap().sections[0].placements[0].source,
            "skills/python"
        );
    }

    #[test]
    fn missing_placements_still_warn_as_unavailable() {
        let (db, mut sel, mut outline) = draft_with_skill(false);
        outline.sections[0].placements[0].source = "skills/missing".into();
        sel.presentation.outline = Some(outline.clone());
        let warnings = sync(&db, &mut sel, &outline).unwrap();
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("unavailable evidence: skills/missing")),
            "{warnings:?}"
        );
    }
}
