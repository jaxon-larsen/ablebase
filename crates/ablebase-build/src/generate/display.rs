//! Presentation of Library facts copied into a new draft. Facts stay as entered.
use ablebase_core::builder::Record;
use std::collections::BTreeMap;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn is_year(text: &str) -> bool {
    text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit())
}

/// A year, a year and month, or a month already written out. None leaves the text alone.
fn known_date(raw: &str) -> Option<String> {
    let text = raw.trim();
    if is_year(text) {
        return Some(text.into());
    }
    if let Some((year, month)) = text.split_once('-') {
        let index: usize = month.parse().ok()?;
        let name = MONTHS.get(index.checked_sub(1)?)?;
        return (is_year(year) && month.len() <= 2).then(|| format!("{} {year}", &name[..3]));
    }
    written_month(text).map(|_| text.into())
}

/// The year and month number of text such as "May 2027" or "Sept. 2027".
fn written_month(text: &str) -> Option<(&str, usize)> {
    let (month, year) = text.split_once(' ')?;
    let (month, year) = (month.trim_end_matches('.').to_lowercase(), year.trim());
    let index = MONTHS.iter().position(|name| {
        let name = name.to_lowercase();
        month == name || month == name[..3] || (month == "sept" && name == "september")
    })?;
    is_year(year).then_some((year, index + 1))
}

/// The Library date behind résumé wording, and whether it was marked expected.
/// Ranking sorts Library dates as text, so wording must not be stored there.
pub(crate) fn stored_graduation(wording: &str) -> Option<(String, bool)> {
    let text = wording.trim();
    let (text, expected) = match text.split_once(' ') {
        Some((first, rest)) if first.eq_ignore_ascii_case("expected") => (rest.trim(), true),
        _ => (text, false),
    };
    let date = match written_month(text) {
        Some((year, month)) => format!("{year}-{month:02}"),
        None => known_date(text).map(|_| text.to_owned())?,
    };
    Some((date, expected))
}

fn date(raw: &str) -> String {
    let text = raw.trim();
    if ["present", "current"]
        .iter()
        .any(|word| text.eq_ignore_ascii_case(word))
    {
        return "Present".into();
    }
    known_date(text).unwrap_or_else(|| text.into())
}

fn dates(record: &Record) -> String {
    let mut parts: Vec<String> = Vec::new();
    for key in ["start_date", "end_date", "date"] {
        if let Some(raw) = record.data[key].as_str().filter(|s| !s.trim().is_empty()) {
            let text = date(raw);
            if parts.last() != Some(&text) {
                parts.push(text);
            }
        }
    }
    parts.join(" – ")
}

/// Replace the raw dates and statuses in a copied entry with résumé wording.
pub(super) fn apply(record: &Record, fields: &mut BTreeMap<String, String>) {
    let dates = dates(record);
    if dates.is_empty() {
        fields.remove("dates");
    } else {
        fields.insert("dates".into(), dates);
    }
    if record.preset == "project" {
        fields.remove("status");
        return;
    }
    if record.preset != "education" {
        return;
    }
    let Some(raw) = fields.get("graduation").cloned() else {
        return;
    };
    let status = fields
        .get("status")
        .map(|s| s.trim().replace(['_', '-'], " ").to_lowercase())
        .unwrap_or_default();
    let in_progress = matches!(status.as_str(), "in progress" | "expected");
    let finished = matches!(status.as_str(), "complete" | "completed" | "graduated");
    let expected = raw.trim().to_lowercase().starts_with("expected");
    if let Some(date) = known_date(&raw) {
        let text = if in_progress {
            format!("Expected {date}")
        } else {
            date
        };
        fields.insert("graduation".into(), text);
        if in_progress || finished {
            fields.remove("status");
        }
    } else if expected && in_progress {
        fields.remove("status");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_format_only_when_recognized() {
        for (raw, expected) in [
            ("2026", "2026"),
            ("2026-08", "Aug 2026"),
            (" 2026-8 ", "Aug 2026"),
            ("present", "Present"),
            ("Current", "Present"),
            ("May 2027", "May 2027"),
            ("2026-13", "2026-13"),
            ("2026-00", "2026-00"),
            ("2026-08-05", "2026-08-05"),
            ("Summer 2026", "Summer 2026"),
            ("été 2026", "été 2026"),
        ] {
            assert_eq!(date(raw), expected, "{raw}");
        }
    }
}
