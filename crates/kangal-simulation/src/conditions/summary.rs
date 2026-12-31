// SPDX-License-Identifier: AGPL-3.0-or-later
//! A condition in words: the line of the tree and the rows of the report.
//! Design note: docs/design/analysis-conditions.md.

use super::{Condition, KindSpec, Support, SupportNeed, Value, HELD};
use crate::selection::{EntityKind, SelectionSet};

/// The name with what it does: "Pressure.1: 5 MPa on 3 faces". The kind is
/// added when the user's name does not say it.
pub fn tree_line(c: &Condition, selections: &SelectionSet) -> String {
    let kind = c.spec().map_or(c.kind.as_str(), |s| s.name);
    let named = c.name.to_lowercase().contains(&kind.to_lowercase());
    let kind = if named {
        String::new()
    } else {
        format!("{kind}, ")
    };
    let off = if c.on { "" } else { " (off)" };
    format!("{}: {kind}{}{off}", c.name, summary(c, selections))
}

/// Values, direction and supports: "1.2 kN along X on Face.3".
pub fn summary(c: &Condition, selections: &SelectionSet) -> String {
    let mut parts = Vec::new();
    if let Some(spec) = c.spec() {
        let held: Vec<&str> = spec
            .choices
            .iter()
            .filter(|k| c.choice(k.key) == Some(HELD))
            .map(|k| k.label)
            .collect();
        if !held.is_empty() {
            parts.push(format!("{} held", held.join(", ")));
        }
        let given = value_rows(c, spec);
        let bare = given.len() == 1 && !spec.values.first().is_some_and(|v| v.label == "X");
        let texts: Vec<String> = given
            .into_iter()
            .map(|(label, text)| {
                if bare {
                    text
                } else {
                    format!("{} {text}", in_sentence(label))
                }
            })
            .collect();
        if !texts.is_empty() {
            parts.push(texts.join(", "));
        }
    }
    parts.extend(c.direction.as_ref().map(|d| d.describe()));
    let on = supports(c, selections);
    parts.push(if on == NO_SUPPORT {
        on
    } else {
        format!("on {on}")
    });
    parts.join(" ")
}

/// Label and text of everything the report says about a condition.
pub fn report_rows(c: &Condition, selections: &SelectionSet) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    let mut row = |label: &str, text: String| rows.push((label.to_string(), text));
    let spec = c.spec();
    row("Kind", spec.map_or(c.kind.clone(), |s| s.name.to_string()));
    if !c.on {
        row("State", "Off, not computed".into());
    }
    row("Support", supports(c, selections));
    if let Some(spec) = spec {
        for choice in spec.choices {
            let chosen = c.choice(choice.key).unwrap_or_default();
            let text = choice
                .options
                .iter()
                .find(|o| o.0 == chosen)
                .map_or(chosen, |o| o.1);
            row(choice.label, text.to_string());
        }
        for (label, text) in value_rows(c, spec) {
            row(label, text);
        }
    }
    if let Some(d) = &c.direction {
        row("Direction", d.describe());
    }
    if let Some(a) = &c.axis_system {
        row("Axis system", a.shown().to_string());
    }
    rows
}

/// The values that count, defaults included, so nothing hidden is computed.
fn value_rows(c: &Condition, spec: &'static KindSpec) -> Vec<(&'static str, String)> {
    let text = |v| {
        c.value_or_default(v)
            .map(|value| (v.label, value_text(&value)))
    };
    spec.values.iter().filter_map(text).collect()
}

fn value_text(v: &Value) -> String {
    match v {
        Value::Constant { value, unit } if unit.is_empty() => number(*value),
        Value::Constant { value, unit } => format!("{} {unit}", number(*value)),
        Value::Formula { text } => format!("= {text}"),
        Value::Table(t) => {
            let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
            for r in &t.rows {
                low = low.min(r[1]);
                high = high.max(r[1]);
            }
            if t.rows.is_empty() {
                return format!("empty table over {}", t.over.word());
            }
            format!(
                "{} to {} {} over {}",
                number(low),
                number(high),
                t.unit,
                t.over.word()
            )
        }
    }
}

const NO_SUPPORT: &str = "no support";

fn supports(c: &Condition, selections: &SelectionSet) -> String {
    if c.supports.is_empty() {
        let whole = c
            .spec()
            .is_some_and(|s| s.support_need == SupportNeed::WholeOrSome);
        return if whole { "the whole model" } else { NO_SUPPORT }.to_string();
    }
    let mut parts = Vec::new();
    for kind in [
        EntityKind::Body,
        EntityKind::Face,
        EntityKind::Edge,
        EntityKind::Vertex,
    ] {
        let mut of_kind = c.supports.iter().filter_map(|s| match s {
            Support::Entity(e) if e.kind == kind => Some(e),
            _ => None,
        });
        match (of_kind.next(), of_kind.count()) {
            (None, _) => {}
            (Some(one), 0) if !one.label.is_empty() => parts.push(one.label.clone()),
            (Some(_), more) => parts.push(kind.count(more + 1)),
        }
    }
    for s in &c.supports {
        if let Support::Selection(id) = s {
            parts.push(
                selections
                    .get(*id)
                    .map_or("a missing selection".into(), |s| s.name.clone()),
            );
        }
    }
    parts.join(", ")
}

/// A label inside a sentence: "Ambient temperature" → "ambient temperature",
/// but "X" stays.
fn in_sentence(label: &str) -> String {
    if label.chars().count() == 1 {
        label.to_string()
    } else {
        label.to_lowercase()
    }
}

/// A number with up to six significant digits and no idle zeros.
pub fn number(x: f64) -> String {
    let size = x.abs();
    if x == 0.0 || !x.is_finite() {
        return if x == 0.0 { "0".into() } else { x.to_string() };
    }
    if !(1e-4..1e7).contains(&size) {
        let text = format!("{x:.5e}");
        let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
        return format!("{}e{power}", trimmed(digits));
    }
    let decimals = (5 - size.log10().floor() as i32).max(0) as usize;
    trimmed(&format!("{x:.decimals$}")).to_string()
}

fn trimmed(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}
