//! Formatting proposals use the export renderer. No evidence selection runs here.
use super::*;

pub(super) fn suggest(doc: &mut Document) -> Result<Value> {
    let target = doc.page_target as usize;
    if target == 0 {
        return Err(Error::InvalidParams(
            "Choose a page target before fitting".into(),
        ));
    }
    let measure = |d: &Document| {
        ResolvedDocument::resolve(d)?
            .measure()
            .map(|(pages, _)| pages)
    };
    let before = measure(doc)?;
    if before <= target {
        return Ok(json!({"before":before,"status":"already_fits"}));
    }
    let original = doc.style.clone();
    // Never enlarge a custom setting or reduce it below these readability floors.
    let mut steps = Vec::new();
    let mut style = original.clone();
    for fraction in [0.25, 0.5, 0.75, 1.] {
        if original.margin > 24. {
            style.margin = (original.margin - (original.margin - 24.) * fraction)
                .round()
                .min(original.margin);
            steps.push(style.clone());
        }
    }
    if original.leading > 2. || original.gap > 4. {
        for fraction in [0.5, 1.] {
            style.leading = original.leading - (original.leading - 2.).max(0.) * fraction;
            style.gap = original.gap - (original.gap - 4.).max(0.) * fraction;
            steps.push(style.clone());
        }
    }
    while style.size > 9. {
        style.size = (style.size - 0.5).max(9.);
        steps.push(style.clone());
    }
    for candidate in steps {
        doc.style = candidate;
        if measure(doc)? <= target {
            return Ok(json!({"before":before,"status":"fitted"}));
        }
    }
    doc.style = original;
    Ok(json!({"before":before,"status":"overflow"}))
}
