// SPDX-License-Identifier: AGPL-3.0-or-later
//! Recorded steps as the text of a macro.
//!
//! What was there before the recording is named by its name in the tree;
//! what the steps made, by its kind and count among what the run makes
//! (`made("Sketch", 1)`), so that the text fits another document.

use crate::json::to_text;
use crate::names::{face_call, FeatureText};
use crate::steps;
use crate::text::{HEADER, VERSION};
use kangal_core::interface::macros::Recorded;
use kangal_core::journal::{PickRec, Settings, Step, Val};
use kangal_core::session::Session;
use kangal_script::{number_text, quoted};
use serde_json::Value;

/// The text of a macro that does `recorded` again.
pub fn write(session: &Session, recorded: &Recorded) -> String {
    let names = |id: u64| feature_text(session, recorded, id);
    let mut out = format!("{HEADER}{VERSION}\n// {}\n", one_line(&recorded.name));
    out.push_str(&settings_text(&recorded.start.settings));
    out.push('\n');
    for step in &recorded.steps {
        if let Some(line) = step_text(step, &names) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

fn settings_text(settings: &Settings) -> String {
    let value = serde_json::to_value(settings).unwrap_or_default();
    format!("settings({});", to_text("", &value, &|id| id.to_string()))
}

fn feature_text(session: &Session, recorded: &Recorded, id: u64) -> String {
    let first = recorded.next_id;
    let features = &session.cx.doc.state.features;
    let found = features.iter().find(|f| f.id.0 == id);
    if id >= first {
        let own = |f: &&kangal_core::doc::Feature| f.id.0 >= first;
        // One of them is gone: counting by kind would miss it.
        let all = session.cx.doc.state.next_id.saturating_sub(first);
        let whole = features.iter().filter(own).count() as u64 == all;
        return match found.filter(|_| whole) {
            Some(f) => {
                let kind = f.kind.tag();
                let same = |o: &&kangal_core::doc::Feature| o.kind.tag() == kind && o.id.0 <= id;
                let count = features.iter().filter(own).filter(same).count();
                format!("made({}, {count})", quoted(kind))
            }
            None => format!("made({})", id - first + 1),
        };
    }
    // By the name it had when the recording began: a step may rename it.
    let there = &recorded.start.objects;
    let Some(name) = there.get(&id) else {
        return format!("object({id})");
    };
    match there.range(..id).filter(|(_, n)| *n == name).count() {
        0 => format!("feature({})", quoted(name)),
        n => format!("feature({}, {})", quoted(name), n + 1),
    }
}

/// `step` as a line; `None` for one that is nothing to do again.
fn step_text(step: &Step, names: FeatureText) -> Option<String> {
    Some(match step {
        Step::GroupStart
        | Step::GroupEnd
        | Step::KeepMacro { .. }
        | Step::RememberResult { .. } => return None,
        Step::KeepComputation { .. } | Step::ForgetComputation { .. } => {
            "// a plugin computed something: not part of a macro".into()
        }
        Step::ChangeResult { .. } => {
            "// a plugin made its result again: not part of a macro".into()
        }
        Step::AddShape { .. } => "// a generator gave a shape: not part of a macro".into(),
        Step::Settings { settings } => settings_text(settings),
        Step::Note { text } => format!("// {}", one_line(text)),
        Step::Set { key, value } => set_text(key, value, names),
        Step::Live { key, value, hold } => {
            let value = value.as_ref().map(value_text);
            let value = value.unwrap_or_else(|| "nil".into());
            let hold = if *hold { ", true" } else { "" };
            format!("live({}, {value}{hold});", quoted(key))
        }
        step => call_text(step, names)?,
    })
}

/// A step of the table (`steps.rs`) as its call.
fn call_text(step: &Step, names: FeatureText) -> Option<String> {
    let Ok(Value::Object(mut entries)) = serde_json::to_value(step) else {
        return None;
    };
    let name = entries.remove("step")?;
    let name = name.as_str()?;
    if entries.get("tol").and_then(Value::as_f64) == Some(0.0) {
        entries.remove("tol");
    }
    let table = steps::find(name).map_or(&[][..], |s| s.values);
    let mut values = Vec::new();
    for key in table {
        let Some(value) = entries.remove(*key) else {
            break;
        };
        values.push(to_text(key, &value, names));
    }
    if !entries.is_empty() {
        values.push(to_text("", &Value::Object(entries), names));
    }
    Some(format!("{name}({});", values.join(", ")))
}

fn set_text(key: &str, value: &Val, names: FeatureText) -> String {
    let row = quoted(key);
    match value {
        Val::Button => format!("press({row});"),
        Val::Formula { text } => format!("formula({row}, {});", quoted(text)),
        Val::Slot { filled, active } => {
            let filled = filled
                .as_ref()
                .map_or("nil".into(), |p| pick_text(p, names));
            let active = if *active { "" } else { ", false" };
            format!("box({row}, {filled}{active});")
        }
        value => format!("set({row}, {});", value_text(value)),
    }
}

fn pick_text(pick: &PickRec, names: FeatureText) -> String {
    match pick {
        PickRec::Feature { feature } => names(feature.0),
        PickRec::Face { face } => face_call(face, names),
        other => {
            let value = serde_json::to_value(other).unwrap_or_default();
            to_text("", &value, names)
        }
    }
}

fn value_text(value: &Val) -> String {
    match value {
        Val::Length { v } | Val::Number { v } => number_text(*v),
        Val::Angle { v } => angle_text(*v),
        Val::Integer { v } => v.to_string(),
        Val::Bool { v } => v.to_string(),
        Val::Choice { selected, option } => match option {
            Some(option) => quoted(option),
            None => selected.to_string(),
        },
        Val::List { selected } => selected.map_or("nil".into(), |i| i.to_string()),
        Val::Text { v } => quoted(v),
        Val::Colour { v } => v.as_deref().map_or("nil".into(), quoted),
        // Written by `set_text`.
        Val::Slot { .. } | Val::Button | Val::Formula { .. } => "nil".into(),
    }
}

/// An angle in degrees when that reads back as the same angle, else in
/// radians: a run is exact.
pub(crate) fn angle_text(radians: f64) -> String {
    let degrees = radians.to_degrees();
    let short = (degrees * 1e9).round() / 1e9;
    [short, degrees]
        .into_iter()
        .find(|d| d.to_radians() == radians)
        .map_or_else(|| format!("rad({})", number_text(radians)), number_text)
}
