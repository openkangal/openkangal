// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of how a flow over time is stepped and read (docs/design/flow-over-time.md): the
//! error of a step, when means begin, a place and a frequency to follow, and who hears it.

use super::flow_carried_rows::row;
use crate::analysis::{FlowListener, FlowOverTime, FlowPace, FlowSlice};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const PACE: &str = "f_ana_flow_pace";
const CROSSED: &str = "f_ana_flow_crossed";
const MEANS_OWN: &str = "f_ana_flow_means_own";
const MEANS_FROM: &str = "f_ana_flow_means_from";
const TONE_OWN: &str = "f_ana_flow_tone_own";
const TONE: &str = "f_ana_flow_tone_at";
const PLACE_OWN: &str = "f_ana_flow_place_own";
const PLACE: [&str; 3] = [
    "f_ana_flow_place_x",
    "f_ana_flow_place_y",
    "f_ana_flow_place_z",
];
const HEARD: &str = "f_ana_flow_heard";
const EAR: [&str; 3] = ["f_ana_flow_ear_x", "f_ana_flow_ear_y", "f_ana_flow_ear_z"];
const SOUND: &str = "f_ana_flow_sound";
const SLICE_OWN: &str = "f_ana_flow_slice_own";
const SLICE: [&str; 3] = [
    "f_ana_flow_slice_width",
    "f_ana_flow_slice_long",
    "f_ana_flow_slice_alike",
];

/// Hz, when a frequency is switched on.
const SOME_TONE: f64 = 10.0;

fn lengths(keys: [&'static str; 3], values: [f64; 3]) -> impl Iterator<Item = Field> {
    let all = keys.into_iter().zip(values);
    all.map(|(key, v)| row(key, FieldValue::Length(v)))
}

fn sides(s: &FlowSlice) -> [f64; 3] {
    [s.width, s.long, s.alike]
}

/// `around`: it is a stream around bodies, whose noise goes out into the open.
/// `paced`: its steps can be told by their error.
pub(super) fn rows(t: &FlowOverTime, (around, paced): (bool, bool), out: &mut Vec<Field>) {
    if paced {
        out.push(row(
            PACE,
            FieldValue::Choice {
                options: FlowPace::KEYS,
                selected: t.pace as usize,
            },
        ));
        if t.pace != FlowPace::Even {
            out.push(row(CROSSED, FieldValue::Number(t.crossed)));
        }
    }
    out.push(row(MEANS_OWN, FieldValue::Bool(t.means_from.is_some())));
    out.extend((t.means_from).map(|v| row(MEANS_FROM, FieldValue::Number(v))));
    out.push(row(PLACE_OWN, FieldValue::Bool(t.place.is_some())));
    out.extend(t.place.into_iter().flat_map(|p| lengths(PLACE, p)));
    out.push(row(TONE_OWN, FieldValue::Bool(t.tone.is_some())));
    out.extend(t.tone.map(|v| row(TONE, FieldValue::Number(v))));
    if !around {
        return;
    }
    out.push(row(HEARD, FieldValue::Bool(t.listener.is_some())));
    let Some(l) = &t.listener else { return };
    out.extend(lengths(EAR, l.at));
    out.push(row(SOUND, FieldValue::Number(l.sound)));
    out.push(row(SLICE_OWN, FieldValue::Bool(l.slice.is_some())));
    out.extend(l.slice.iter().flat_map(|s| lengths(SLICE, sides(s))));
}

/// Takes `value` of row `key`, when it is one of these. `sound`: of the fluid, m/s.
pub(super) fn set(t: &mut FlowOverTime, key: &str, value: FieldValue, sound: f64) {
    let above = |v: f64| v > 0.0 && v.is_finite();
    match value {
        FieldValue::Choice { selected, .. } if key == PACE => {
            t.pace = FlowPace::ALL.get(selected).copied().unwrap_or(t.pace);
        }
        FieldValue::Bool(on) => match key {
            MEANS_OWN => t.means_from = on.then_some(0.5 * t.runs),
            TONE_OWN => t.tone = on.then_some(SOME_TONE),
            PLACE_OWN => t.place = on.then_some([0.0; 3]),
            HEARD => {
                t.listener = on.then_some(FlowListener {
                    sound,
                    ..FlowListener::USUAL
                });
            }
            SLICE_OWN => {
                if let Some(l) = &mut t.listener {
                    l.slice = on.then_some(FlowSlice::USUAL);
                }
            }
            _ => {}
        },
        FieldValue::Number(v) => match key {
            CROSSED if above(v) => t.crossed = v,
            MEANS_FROM if v >= 0.0 && v.is_finite() => t.means_from = t.means_from.map(|_| v),
            TONE if above(v) => t.tone = t.tone.map(|_| v),
            SOUND if above(v) => {
                if let Some(l) = &mut t.listener {
                    l.sound = v;
                }
            }
            _ => {}
        },
        FieldValue::Length(v) if v.is_finite() => {
            let at = |keys: [&str; 3]| keys.iter().position(|k| *k == key);
            if let (Some(k), Some(p)) = (at(PLACE), &mut t.place) {
                p[k] = v;
            }
            let Some(l) = &mut t.listener else { return };
            if let Some(k) = at(EAR) {
                l.at[k] = v;
            }
            if let (Some(k), Some(s), true) = (at(SLICE), &mut l.slice, v > 0.0) {
                *[&mut s.width, &mut s.long, &mut s.alike][k] = v;
            }
        }
        _ => {}
    }
}

/// What is not as usual, for the report.
pub(super) fn said(
    t: &FlowOverTime,
    paced: bool,
    f: &NumberFormat,
    lang: Lang,
) -> Vec<(&'static str, String)> {
    let number = |v| f.result_number(Quantity::Real, v);
    let place = |p: [f64; 3]| p.map(|v| f.result(Quantity::Length, v)).join(", ");
    let mut out = Vec::new();
    if paced && t.pace != FlowPace::Even {
        out.push((PACE, tr(lang, FlowPace::KEYS[t.pace as usize]).to_owned()));
        out.push((CROSSED, number(t.crossed)));
    }
    out.extend(t.means_from.map(|v| (MEANS_FROM, number(v))));
    out.extend(t.place.map(|p| (PLACE_OWN, place(p))));
    out.extend(t.tone.map(|v| (TONE, number(v))));
    if let Some(l) = &t.listener {
        out.push((HEARD, place(l.at)));
        out.push((SOUND, number(l.sound)));
        out.extend(l.slice.map(|s| (SLICE_OWN, place(sides(&s)))));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_counts_is_asked_for() {
        let keys = |t: &FlowOverTime, around| {
            let mut out = Vec::new();
            rows(t, around, &mut out);
            out.iter().map(|f| f.key).collect::<Vec<_>>()
        };
        let mut t = FlowOverTime::USUAL;
        assert_eq!(
            keys(&t, (false, true)),
            [PACE, MEANS_OWN, PLACE_OWN, TONE_OWN]
        );
        set(&mut t, HEARD, FieldValue::Bool(true), 1480.0);
        assert_eq!(t.listener.unwrap().sound, 1480.0);
        assert!(
            keys(&t, (true, true)).contains(&SOUND) && !keys(&t, (false, true)).contains(&SOUND)
        );
        t.pace = FlowPace::Usual;
        assert!(keys(&t, (false, true)).contains(&CROSSED));
    }
}
