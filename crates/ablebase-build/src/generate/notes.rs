//! Explain an automatic selection against the document a person will actually save.
use ablebase_core::{
    document::{Document, Section},
    validate::RuleContext,
};
use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct Notes {
    /// Scoring and eligibility notes that later edits cannot change.
    pub warnings: Vec<String>,
    /// Why automatic selection left out every skill, recorded before edits.
    missing_skills: Option<&'static str>,
    /// Unused suggested sections disappear, so a missing section is not a choice.
    pub inferred: bool,
    automatic: bool,
}

fn takes_skills(section: &Section) -> bool {
    section.sources.iter().any(|s| s == "skill")
}

fn fills_skills(section: &Section) -> bool {
    takes_skills(section)
        && !section.hidden
        && !section.manual_only
        && section.max_entries != Some(0)
        && section.max_skills_per_heading != Some(0)
}

pub(super) fn has_skills(document: &Document) -> bool {
    document.visible().any(|p| p.kind == "skill")
}

impl Notes {
    pub fn new(warnings: Vec<String>) -> Self {
        Self {
            warnings,
            automatic: true,
            ..Default::default()
        }
    }

    /// Call with the selection before page fitting.
    pub fn selected(&mut self, document: &Document, rules: &RuleContext) {
        if has_skills(document) || !document.sections.iter().any(fills_skills) {
            return;
        }
        self.missing_skills = if document
            .confirmed_skills
            .as_ref()
            .is_some_and(Vec::is_empty)
        {
            Some("No skills were confirmed. Review matches or add skills to include them.")
        } else if rules.skill_details.is_empty() {
            None
        } else {
            Some("No skills met the section rules. Check exclusions, tags, links and limits, or add skills by hand.")
        };
    }

    /// Call when page fitting changed a selection that included skills.
    pub fn fitted(&mut self, before: bool, document: &Document) {
        if before && !has_skills(document) {
            self.missing_skills = Some("Page fitting removed every selected skill. Raise the page target or set a skill target to keep some.");
        }
    }

    /// `pages` is absent for Word, which has no measured page count.
    pub fn finish(
        self,
        document: &Document,
        rules: &RuleContext,
        pages: Option<usize>,
    ) -> Vec<String> {
        let mut warnings = self.warnings;
        let target = document.page_target as usize;
        if target > 0 && pages.is_some_and(|n| n > target) {
            warnings.push(format!("PDF exceeds the {target} page target"));
        }
        let wanted = document.sections.iter().any(fills_skills)
            || (self.inferred && !document.sections.iter().any(takes_skills));
        let missing = self
            .missing_skills
            .filter(|_| wanted && !has_skills(document));
        if let Some(reason) = missing {
            warnings.push(reason.into());
        } else if self.automatic {
            for section in document.sections.iter().filter(|s| fills_skills(s)) {
                let Some(target) = section.skill_target else {
                    continue;
                };
                let count = section
                    .placements
                    .iter()
                    .filter(|p| !p.hidden)
                    .flat_map(|p| std::iter::once(p).chain(&p.children))
                    .filter(|p| p.kind == "skill" && !p.hidden)
                    .count();
                if count < target {
                    warnings.push(format!("{}: selected {count} of {target} requested skills after confirmation, eligibility and fitting", section.title));
                }
            }
        }
        let printed: HashSet<_> = document
            .visible()
            .filter(|p| p.kind == "skill")
            .filter_map(|p| p.source_id.as_deref())
            .collect();
        for (id, others) in rules.possible_duplicates() {
            if printed.contains(id) {
                for other in others
                    .into_iter()
                    .filter(|other| id < *other && printed.contains(other))
                {
                    warnings.push(format!(
                        "Check possible duplicate skills {} and {}",
                        rules.skill_details[id].name, rules.skill_details[other].name
                    ));
                }
            }
        }
        warnings
    }
}
