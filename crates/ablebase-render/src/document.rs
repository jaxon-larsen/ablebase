use serde::Serialize;
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParagraphKind {
    Title,
    Contact,
    Heading,
    Entry,

    Bullet,
    Body,
}

#[derive(Debug, Serialize)]
pub struct TextRun {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
}

impl TextRun {
    pub(crate) fn new(text: &str, block_id: Option<&str>) -> Self {
        Self {
            text: text.into(),
            block_id: block_id.map(str::to_owned),
            href: None,
        }
    }

    /// Dates follow the tab. A short one must not break across lines, while
    /// long custom wording still wraps normally.
    pub(crate) fn short_date(&self) -> Option<(&str, &str)> {
        self.text
            .rsplit_once('\t')
            .filter(|(_, date)| date.chars().count() <= 40 && !date.contains(['\r', '\n']))
    }

    pub(crate) fn link(label: &str, url: &str) -> Self {
        let url = url.trim();
        let href = url.split_once(':').and_then(|(scheme, _)| {
            matches!(
                scheme.to_ascii_lowercase().as_str(),
                "http" | "https" | "mailto"
            )
            .then(|| url.to_owned())
        });
        Self {
            text: label.into(),
            block_id: None,
            href,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Paragraph {
    pub kind: ParagraphKind,
    pub runs: Vec<TextRun>,
}

/// Built from the printed name only, never a private draft label.
pub(crate) fn document_title(name: Option<&str>) -> String {
    name.map_or_else(|| "Résumé".into(), |name| format!("{name} – Résumé"))
}
