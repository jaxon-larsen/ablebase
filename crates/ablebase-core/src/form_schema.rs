//! Per-kind field descriptors for Desktop library forms.

use serde::Serialize;

use crate::models::EntityKind;

#[derive(Debug, Clone, Serialize)]
pub struct FormField {
    pub name: &'static str,
    pub label: &'static str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub detail: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub multiline: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub printable: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shareable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct KindDescriptor {
    pub kind: &'static str,
    pub label: &'static str,
    pub id_prefix: &'static str,
    pub has_bullets: bool,
    pub fields: Vec<FormField>,
}

impl FormField {
    const fn main(name: &'static str, label: &'static str) -> Self {
        Self {
            name,
            label,
            detail: false,
            multiline: false,
            printable: false,
            shareable: false,
        }
    }

    const fn detail(name: &'static str, label: &'static str) -> Self {
        Self {
            name,
            label,
            detail: true,
            multiline: false,
            printable: false,
            shareable: false,
        }
    }

    const fn detail_multi(name: &'static str, label: &'static str) -> Self {
        Self {
            name,
            label,
            detail: true,
            multiline: true,
            printable: false,
            shareable: false,
        }
    }
}

fn is_printable(kind: EntityKind, name: &str) -> bool {
    match kind {
        EntityKind::Profile => matches!(
            name,
            "full_name" | "headline" | "location" | "email" | "phone" | "summary"
        ),
        EntityKind::Skill => matches!(name, "name" | "heading"),
        EntityKind::Bullet => name == "text",
        _ => {
            (kind == EntityKind::Education && name == "institution")
                || matches!(
                    name,
                    "title"
                        | "name"
                        | "organization"
                        | "location"
                        | "degree"
                        | "gpa"
                        | "project_type"
                        | "minor"
                        | "graduation"
                        | "issuer"
                        | "code"
                        | "semester"
                        | "venue"
                        | "status"
                        | "start_date"
                        | "end_date"
                        | "date"
                )
        }
    }
}

fn is_shareable(kind: EntityKind, name: &str) -> bool {
    kind.has_bullets()
        && !(kind == EntityKind::Education && name == "institution")
        && !matches!(
            name,
            "title" | "name" | "notes" | "url" | "github" | "coauthors"
        )
}

impl EntityKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Profile => "Profile",
            Self::Experience => "Experience",
            Self::Education => "Education",
            Self::Project => "Projects",
            Self::Skill => "Skills",
            Self::Award => "Awards",
            Self::Certification => "Certifications",
            Self::Class => "Classes",
            Self::Publication => "Publications",
            Self::Bullet => "Bullets",
        }
    }

    /// Canonical id prefix for minting new library ids (no trailing slash for profile).
    pub fn mint_prefix(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Experience => "experience",
            Self::Education => "education",
            Self::Project => "projects",
            Self::Skill => "skills",
            Self::Award => "awards",
            Self::Certification => "certifications",
            Self::Class => "classes",
            Self::Publication => "publications",
            Self::Bullet => "bullet",
        }
    }

    pub fn form_fields(self) -> Vec<FormField> {
        match self {
            Self::Profile => vec![
                FormField::main("full_name", "Full name"),
                FormField::main("email", "Email"),
                FormField::main("phone", "Phone"),
                FormField::main("location", "Location"),
                FormField::main("github", "GitHub URL"),
                FormField::main("linkedin", "LinkedIn URL"),
                FormField::main("website", "Website"),
                FormField::detail("headline", "Headline"),
                FormField::detail_multi("summary", "Summary"),
            ],
            Self::Experience => vec![
                FormField::main("title", "Title"),
                FormField::main("organization", "Organization"),
                FormField::main("location", "Location"),
                FormField::main("start_date", "Start (YYYY-MM)"),
                FormField::main("end_date", "End (YYYY-MM or present)"),
                FormField::detail("employment_type", "Employment type"),
                FormField::detail_multi("notes", "Notes"),
            ],
            Self::Education => vec![
                FormField::main("institution", "Institution"),
                FormField::main("degree", "Degree"),
                FormField::main("minor", "Minor"),
                FormField::main("gpa", "GPA"),
                FormField::main("graduation", "Graduation"),
                FormField::detail("status", "Status"),
                FormField::main("location", "Location"),
                FormField::detail_multi("notes", "Notes"),
            ],
            Self::Project => vec![
                FormField::main("name", "Name"),
                FormField::detail("project_type", "Type"),
                FormField::detail("status", "Status"),
                FormField::main("date", "Date"),
                FormField::main("url", "URL"),
                FormField::main("github", "GitHub"),
                FormField::detail_multi("notes", "Notes"),
            ],
            Self::Skill => vec![
                FormField::main("name", "Name"),
                FormField::detail("category", "Category"),
                FormField::detail("heading", "Résumé heading"),
                FormField::detail("skill_kind", "Kind"),
                FormField::detail("years", "Years"),
                FormField::detail("started", "Started"),
                FormField::detail("aliases", "Job-description spellings (comma-separated)"),
                FormField::detail(
                    "needs_context",
                    "Match only near these words (comma-separated)",
                ),
                FormField::detail_multi("notes", "Notes"),
            ],
            Self::Award => vec![
                FormField::main("name", "Name"),
                FormField::main("issuer", "Issuer"),
                FormField::main("date", "Date"),
                FormField::detail_multi("notes", "Notes"),
            ],
            Self::Certification => vec![
                FormField::main("name", "Name"),
                FormField::main("issuer", "Issuer"),
                FormField::main("date", "Date"),
                FormField::detail("expires", "Expires"),
                FormField::detail("credential_id", "Credential ID"),
                FormField::main("url", "URL"),
                FormField::detail_multi("notes", "Notes"),
            ],
            Self::Class => vec![
                FormField::main("code", "Course code (e.g. CS 3520)"),
                FormField::main("name", "Name"),
                FormField::detail("semester", "Semester"),
                FormField::detail("institution", "Institution"),
                FormField::detail_multi("notes", "Notes"),
            ],
            Self::Publication => vec![
                FormField::main("title", "Title"),
                FormField::detail("pub_type", "Publication type"),
                FormField::main("venue", "Venue"),
                FormField::main("date", "Date"),
                FormField::main("url", "URL"),
                FormField::main("coauthors", "Coauthors (comma-separated)"),
                FormField::detail_multi("notes", "Notes"),
            ],
            Self::Bullet => vec![FormField::main("text", "Text")],
        }
    }

    pub fn descriptor(self) -> KindDescriptor {
        let fields = self
            .form_fields()
            .into_iter()
            .map(|mut f| {
                f.printable = is_printable(self, f.name);
                f.shareable = is_shareable(self, f.name);
                f
            })
            .collect();
        KindDescriptor {
            kind: self.as_str(),
            label: self.label(),
            id_prefix: self.mint_prefix(),
            has_bullets: self.has_bullets(),
            fields,
        }
    }
}

/// Descriptors for library kinds shown in Desktop (excludes bullet).
pub fn library_kind_descriptors() -> Vec<KindDescriptor> {
    [
        EntityKind::Profile,
        EntityKind::Experience,
        EntityKind::Education,
        EntityKind::Project,
        EntityKind::Skill,
        EntityKind::Award,
        EntityKind::Certification,
        EntityKind::Class,
        EntityKind::Publication,
    ]
    .into_iter()
    .map(EntityKind::descriptor)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_fields_include_name_and_detail_notes() {
        let fields = EntityKind::Skill.form_fields();
        assert!(fields.iter().any(|f| f.name == "name" && !f.detail));
        assert!(fields
            .iter()
            .any(|f| f.name == "notes" && f.detail && f.multiline));
    }

    #[test]
    fn library_kinds_exclude_bullet() {
        let kinds: Vec<_> = library_kind_descriptors()
            .into_iter()
            .map(|d| d.kind)
            .collect();
        assert!(!kinds.contains(&"bullet"));
        assert!(kinds.contains(&"experience"));
    }
}
