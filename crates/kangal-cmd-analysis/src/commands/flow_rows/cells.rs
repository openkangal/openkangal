// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of what a flow is computed on, of gaps that are closed, and of how its cells get
//! smaller by themselves (docs/design/flow-following.md, docs/design/flow-sections.md).

use super::{number, row};
use crate::analysis::{FlowBending, FlowClosing, FlowRefine, FlowSection, Flowing};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const SECTION: &str = "f_ana_flow_section";
const AXIS: &str = "f_ana_flow_section_axis";
const AT: &str = "f_ana_flow_section_at";
const THROUGH: [&str; 3] = [
    "f_ana_flow_section_x",
    "f_ana_flow_section_y",
    "f_ana_flow_section_z",
];
const ACROSS_OWN: &str = "f_ana_flow_across_own";
const ACROSS: &str = "f_ana_flow_across";
const BENDING: &str = "f_ana_flow_bending";
const ANGLE: &str = "f_ana_flow_bending_angle";
const LEAST: &str = "f_ana_flow_bending_least";
const REFINE: &str = "f_ana_flow_refine";
const WITHIN: &str = "f_ana_flow_refine_within";
const ROUNDS: &str = "f_ana_flow_refine_rounds";
const NUMBERS: &str = "f_ana_flow_refine_numbers";
const CLOSING: &str = "f_ana_flow_closing";
const GAP: &str = "f_ana_flow_closing_gap";
const INNER: [&str; 3] = [
    "f_ana_flow_closing_x",
    "f_ana_flow_closing_y",
    "f_ana_flow_closing_z",
];
/// Cells across a gap, when a number is typed.
const SIX: u32 = 6;

fn on(key: &'static str, on: bool) -> Field {
    row(key, FieldValue::Bool(on))
}

fn length(key: &'static str, value: f64) -> Field {
    row(key, FieldValue::Length(value))
}

fn count(key: &'static str, value: u32, limits: [u32; 2]) -> Field {
    let [min, max] = limits.map(i64::from);
    let value = value.into();
    row(key, FieldValue::Integer { value, min, max })
}

/// `hollow`: the fluid is in the hollow of bodies.
pub(super) fn rows(own: &Flowing, hollow: bool, out: &mut Vec<Field>) {
    let choice = |key, options, selected| row(key, FieldValue::Choice { options, selected });
    out.push(choice(SECTION, FlowSection::KEYS, own.section.index()));
    if let Some(axis) = own.section.axis() {
        out.push(choice(AXIS, FlowSection::AXES, usize::from(axis)));
    }
    match own.section {
        FlowSection::Whole => {}
        FlowSection::Flat { at, .. } => out.push(length(AT, at)),
        FlowSection::Round { through, .. } => {
            out.extend(THROUGH.into_iter().zip(through).map(|(k, v)| length(k, v)));
        }
    }
    out.push(on(ACROSS_OWN, own.across.is_some()));
    out.extend(own.across.map(|v| count(ACROSS, v, Flowing::ACROSS)));
    out.push(on(BENDING, own.bending.is_some()));
    if let Some(b) = own.bending {
        out.extend([number(ANGLE, b.angle), length(LEAST, b.least)]);
    }
    if own.takes_refining() {
        out.push(on(REFINE, own.refine.is_some()));
        if let Some(r) = own.refine {
            out.extend([
                number(WITHIN, 100.0 * r.within),
                count(ROUNDS, r.rounds, FlowRefine::ROUNDS),
                on(NUMBERS, r.numbers),
            ]);
        }
    }
    if hollow {
        out.push(on(CLOSING, own.closing.is_some()));
        if let Some(c) = own.closing {
            out.push(length(GAP, c.gap));
            out.extend(INNER.into_iter().zip(c.inner).map(|(k, v)| length(k, v)));
        }
    }
}

/// Takes `value` of row `key`, when it is one of these.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    let above = |v: f64| v > 0.0 && v.is_finite();
    match value {
        FieldValue::Choice { selected, .. } if key == SECTION => {
            // Its place stays while the kind does.
            if selected != own.section.index() {
                own.section = FlowSection::of_index(selected);
            }
        }
        FieldValue::Choice { selected, .. } if key == AXIS && selected < 3 => {
            match &mut own.section {
                FlowSection::Whole => {}
                FlowSection::Flat { axis, .. } | FlowSection::Round { axis, .. } => {
                    *axis = selected as u8;
                }
            }
        }
        FieldValue::Bool(on) => match key {
            ACROSS_OWN => own.across = on.then_some(SIX),
            BENDING => own.bending = on.then_some(FlowBending::USUAL),
            REFINE => own.refine = on.then_some(FlowRefine::USUAL),
            CLOSING => own.closing = on.then_some(FlowClosing::USUAL),
            NUMBERS => {
                if let Some(r) = &mut own.refine {
                    r.numbers = on;
                }
            }
            _ => {}
        },
        FieldValue::Integer { value, .. } => {
            let within =
                |[least, most]: [u32; 2]| value.clamp(i64::from(least), i64::from(most)) as u32;
            match key {
                ACROSS => own.across = own.across.map(|_| within(Flowing::ACROSS)),
                ROUNDS => {
                    if let Some(r) = &mut own.refine {
                        r.rounds = within(FlowRefine::ROUNDS);
                    }
                }
                _ => {}
            }
        }
        FieldValue::Number(v) if above(v) => match (key, &mut own.bending, &mut own.refine) {
            (ANGLE, Some(b), _) => b.angle = v.min(90.0),
            (WITHIN, _, Some(r)) => r.within = (0.01 * v).min(0.5),
            _ => {}
        },
        FieldValue::Length(v) if v.is_finite() => set_length(own, key, v),
        _ => {}
    }
}

fn set_length(own: &mut Flowing, key: &str, v: f64) {
    let place = |keys: [&str; 3]| keys.iter().position(|k| *k == key);
    match &mut own.section {
        FlowSection::Flat { at, .. } if key == AT => *at = v,
        FlowSection::Round { through, .. } => {
            if let Some(k) = place(THROUGH) {
                through[k] = v;
            }
        }
        _ => {}
    }
    if let (Some(b), LEAST, true) = (&mut own.bending, key, v > 0.0) {
        b.least = v;
    }
    if let Some(c) = &mut own.closing {
        if key == GAP && v > 0.0 {
            c.gap = v;
        }
        if let Some(k) = place(INNER) {
            c.inner[k] = v;
        }
    }
}

/// What is not as usual, for the report.
pub(super) fn said(
    own: &Flowing,
    hollow: bool,
    (f, lang): (&NumberFormat, Lang),
    out: &mut Vec<(&'static str, String)>,
) {
    let word = |key: &str| tr(lang, key).to_owned();
    let length = |v| f.result(Quantity::Length, v);
    let place = |p: [f64; 3]| p.map(length).join(", ");
    let number = |v| f.result_number(Quantity::Real, v);
    if let Some(axis) = own.section.axis() {
        out.push((SECTION, word(FlowSection::KEYS[own.section.index()])));
        let name = word(FlowSection::AXES[usize::from(axis.min(2))]);
        let at = match own.section {
            FlowSection::Round { through, .. } => place(through),
            FlowSection::Flat { at, .. } => length(at),
            FlowSection::Whole => String::new(),
        };
        out.push((AXIS, format!("{name}, {at}")));
    }
    out.extend(own.across.map(|v| (ACROSS, v.to_string())));
    if let Some(b) = own.bending {
        out.push((ANGLE, number(b.angle)));
        out.push((LEAST, length(b.least)));
    }
    if let Some(r) = own.refine.filter(|_| own.takes_refining()) {
        out.push((WITHIN, number(100.0 * r.within)));
        out.push((ROUNDS, r.rounds.to_string()));
    }
    if let Some(c) = own.closing.filter(|_| hollow) {
        out.push((GAP, length(c.gap)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::FlowOverTime;

    #[test]
    fn only_what_counts_is_asked_for() {
        let has = |own: &Flowing, hollow, key| {
            let mut out = Vec::new();
            rows(own, hollow, &mut out);
            out.iter().any(|f| f.key == key)
        };
        let mut own = Flowing::USUAL;
        assert!(has(&own, true, CLOSING) && !has(&own, false, CLOSING));
        assert!(has(&own, true, REFINE) && !has(&own, true, AXIS));
        // Over time all cells would have to be made anew in every step.
        own.time = Some(FlowOverTime::USUAL);
        assert!(!has(&own, true, REFINE));
        let selected = 2;
        let options = FlowSection::KEYS;
        set(&mut own, SECTION, FieldValue::Choice { options, selected });
        assert!(has(&own, true, THROUGH[1]) && !has(&own, true, AT));
        let mut said_now = Vec::new();
        let words = (&NumberFormat::default(), Lang::En);
        said(&Flowing::USUAL, true, words, &mut said_now);
        assert!(said_now.is_empty(), "nothing unusual: {said_now:?}");
    }
}
