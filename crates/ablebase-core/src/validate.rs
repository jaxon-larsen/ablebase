use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::db::Db;
use crate::error::Result;
use crate::models::Skill;

pub fn parse_course_number(code: &str) -> Option<u32> {
    let mut digits = String::new();
    for ch in code.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            break;
        }
    }
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u32>().ok()
    }
}

/// Common Cyrillic / Greek letters that render like a Latin letter (already lowercased).
fn latin_lookalike(c: char) -> char {
    match c {
        // Cyrillic
        'а' => 'a',
        'е' => 'e',
        'о' => 'o',
        'р' => 'p',
        'с' => 'c',
        'у' => 'y',
        'х' => 'x',
        'і' => 'i',
        'ј' => 'j',
        'ѕ' => 's',
        'һ' => 'h',
        'ԁ' => 'd',
        // Greek
        'α' => 'a',
        'ο' => 'o',
        'ρ' => 'p',
        'ι' => 'i',
        'κ' => 'k',
        'ν' => 'v',
        'τ' => 't',
        'υ' => 'u',
        'χ' => 'x',
        // Latin
        'ı' => 'i',
        other => other,
    }
}

/// Fold a display name for duplicate detection: Unicode compatibility normalization (full-width
/// forms, ligatures, …), case folding, combining-mark removal, and Latin lookalike mapping.
pub fn fold_name(name: &str) -> String {
    use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
    name.trim()
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .map(latin_lookalike)
        .collect()
}

/// Shared rule evaluation context for pack, fit, and validate.
#[derive(Debug, Clone, Default)]
pub struct RuleContext {
    pub linked_skills: HashSet<String>,
    pub skill_headings: BTreeMap<String, String>,
    pub skill_details: HashMap<String, Skill>,
    pub course_numbers: BTreeMap<String, u32>,
}

impl RuleContext {
    /// A shared spelling is a review hint, never permission to merge identities.
    pub fn possible_duplicates(&self) -> BTreeMap<&str, BTreeSet<&str>> {
        let mut terms: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for s in self.skill_details.values().filter(|s| !s.exclude) {
            for term in std::iter::once(&s.name).chain(&s.aliases) {
                let key = fold_name(term);
                if !key.is_empty() {
                    terms.entry(key).or_default().insert(&s.id);
                }
            }
        }
        let mut peers: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for ids in terms.values().filter(|ids| ids.len() > 1) {
            for id in ids {
                peers
                    .entry(id)
                    .or_default()
                    .extend(ids.iter().filter(|other| *other != id));
            }
        }
        peers
    }

    pub fn load(db: &Db) -> Result<Self> {
        let mut skill_headings = BTreeMap::new();
        let mut skill_details = HashMap::new();
        for skill in db.list_skills()? {
            let heading = skill
                .heading
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .unwrap_or("Skills")
                .to_owned();
            skill_headings.insert(skill.id.clone(), heading);
            skill_details.insert(skill.id.clone(), skill);
        }
        let mut course_numbers = BTreeMap::new();
        for cls in db.list_classes()? {
            if let Some(num) = parse_course_number(&cls.code) {
                course_numbers.insert(cls.id, num);
            }
        }
        let mut linked_skills = HashSet::new();
        for link in db.list_entity_links(None)? {
            match (
                skill_details.contains_key(&link.from_id),
                skill_details.contains_key(&link.to_id),
            ) {
                (true, false) => {
                    linked_skills.insert(link.from_id);
                }
                (false, true) => {
                    linked_skills.insert(link.to_id);
                }
                _ => {}
            }
        }
        Ok(Self {
            linked_skills,
            skill_headings,
            skill_details,
            course_numbers,
        })
    }
}
#[test]
fn near_copy_names_conflict_after_normalization() {
    for copy in ["rust", "  Rust  ", "ＲＵＳＴ", "Rυst", "Ruѕt"] {
        assert_eq!(fold_name(copy), "rust");
    }
    assert_eq!(fold_name("Cafe\u{0301}"), "cafe");
    assert_ne!(fold_name("C"), fold_name("C++"));
}
