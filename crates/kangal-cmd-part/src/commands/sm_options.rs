// SPDX-License-Identifier: AGPL-3.0-or-later
//! The refinements Wall On Edge, Flange, Hem, Tear Drop and Bend From Flat
//! share under More (docs/design/general-options.md, "Sheet metal"): the
//! part of the edge the wall stands on with the relief beside it, and a K
//! factor of the bend's own with who decides it.

use crate::body::Failure;
use crate::command::{Field, FieldValue};
use crate::doc::SmKFactor;
use crate::i18n::Lang;
use crate::sheet_metal::{SmBendK, SmBendRelief, SmLimitWay, SmLimits};
use kangal_cmd_base::shop::factor_words;

const LIMITED: &str = "f_sm_limits";
const START: &str = "f_sm_limit_start";
const END: &str = "f_sm_limit_end";
const WAY: &str = "f_sm_limit_way";
const WAYS: &[&str] = &[
    "sm_way_distances",
    "sm_way_centred",
    "sm_way_start",
    "sm_way_end",
];
const WIDTH: &str = "f_sm_limit_width";
const CENTRE: &str = "f_sm_limit_centre";
const RELIEF_OWN: &str = "f_sm_limit_relief_own";
const RELIEF_DEPTH: &str = "f_sm_limit_relief_depth";
const RELIEF_WIDTH: &str = "f_sm_limit_relief_width";
const RELIEF: &str = "f_sm_limit_relief";
const RELIEFS: &[&str] = &[
    "sm_relief_part",
    "sm_relief_none",
    "sm_relief_square",
    "sm_relief_round",
];
const OWN_K: &str = "f_sm_own_k";
const K: &str = "f_sm_k_own";
const K_FROM: &str = "f_sm_k_from";

/// The rows of the part of the edge; `part` are the depth and the width of the
/// part's relief, shown until this wall has its own.
pub(super) fn limit_rows(limits: &Option<SmLimits>, part: [f64; 2]) -> Vec<Field> {
    let l = limits.unwrap_or_default();
    let row = |key, value| Field { key, value };
    let mut rows = vec![row(LIMITED, FieldValue::Bool(limits.is_some()))];
    if limits.is_some() {
        rows.push(row(
            WAY,
            FieldValue::Choice {
                options: WAYS,
                selected: match l.way {
                    SmLimitWay::Distances => 0,
                    SmLimitWay::Centred => 1,
                    SmLimitWay::FromStart => 2,
                    SmLimitWay::FromEnd => 3,
                },
            },
        ));
    }
    if matches!(l.way, SmLimitWay::Distances | SmLimitWay::FromStart) {
        rows.push(row(START, FieldValue::Length(l.start)));
    }
    if matches!(l.way, SmLimitWay::Distances | SmLimitWay::FromEnd) {
        rows.push(row(END, FieldValue::Length(l.end)));
    }
    if l.way != SmLimitWay::Distances {
        rows.push(row(WIDTH, FieldValue::Length(l.width)));
    }
    if l.way == SmLimitWay::Centred {
        rows.push(row(CENTRE, FieldValue::Number(l.centre)));
    }
    rows.push(Field {
        key: RELIEF,
        value: FieldValue::Choice {
            options: RELIEFS,
            selected: match l.relief {
                SmBendRelief::Part => 0,
                SmBendRelief::None => 1,
                SmBendRelief::Square => 2,
                SmBendRelief::Round => 3,
            },
        },
    });
    // The sizes stand only where there can be a relief.
    if limits.is_some() && l.relief != SmBendRelief::None {
        let own = l.relief_depth.is_some() || l.relief_width.is_some();
        rows.push(row(RELIEF_OWN, FieldValue::Bool(own)));
        if own {
            let depth = l.relief_depth.unwrap_or(part[0]);
            let width = l.relief_width.unwrap_or(part[1]);
            rows.push(row(RELIEF_DEPTH, FieldValue::Length(depth)));
            rows.push(row(RELIEF_WIDTH, FieldValue::Length(width)));
        }
    }
    rows
}

/// The K factor the bends of a dialog get, or why there is none.
pub(super) struct Decided(Result<SmBendK, Failure>);

impl Default for Decided {
    fn default() -> Self {
        Decided(Ok(SmBendK::default()))
    }
}

impl Decided {
    pub(super) fn of(made: Result<SmBendK, Failure>) -> Decided {
        Decided(made)
    }

    /// The factor; 0 while there is none.
    pub(super) fn k(&self) -> f64 {
        self.0.as_ref().map_or(0.0, |d| d.k)
    }

    /// The text of the row that says who decided it.
    pub(super) fn text(&self, key: &str, lang: Lang) -> Option<String> {
        (key == K_FROM).then(|| match &self.0 {
            Ok(of) => factor_words(of, lang),
            Err(why) => why.text(lang),
        })
    }
}

/// The rows of the bend's own K factor; `part` is what decides otherwise,
/// shown until the bend has one.
pub(super) fn k_rows(k: &Option<SmKFactor>, part: f64) -> [Field; 3] {
    let shown = match k {
        Some(SmKFactor::Value(k)) => *k,
        _ => part,
    };
    [
        Field {
            key: OWN_K,
            value: FieldValue::Bool(k.is_some()),
        },
        Field {
            key: K,
            value: FieldValue::Number(shown),
        },
        Field {
            key: K_FROM,
            value: FieldValue::Text,
        },
    ]
}

/// Whether one of these rows takes a value now.
pub(super) fn enabled(limits: &Option<SmLimits>, k: &Option<SmKFactor>, key: &str) -> bool {
    match key {
        START | END | RELIEF => limits.is_some(),
        K => k.is_some(),
        _ => true,
    }
}

/// Takes a value of one of the edge rows.
pub(super) fn set_limits(
    limits: &mut Option<SmLimits>,
    part: [f64; 2],
    key: &str,
    value: FieldValue,
) {
    match (key, value, limits.as_mut()) {
        (LIMITED, FieldValue::Bool(on), _) => {
            *limits = on.then(|| limits.unwrap_or_default());
        }
        (START, FieldValue::Length(v), Some(l)) => l.start = v,
        (END, FieldValue::Length(v), Some(l)) => l.end = v,
        (WIDTH, FieldValue::Length(v), Some(l)) => l.width = v,
        (CENTRE, FieldValue::Number(v), Some(l)) => l.centre = v,
        (WAY, FieldValue::Choice { selected, .. }, Some(l)) => {
            l.way = match selected {
                1 => SmLimitWay::Centred,
                2 => SmLimitWay::FromStart,
                3 => SmLimitWay::FromEnd,
                _ => SmLimitWay::Distances,
            };
            // A width to begin with.
            if l.way != SmLimitWay::Distances && l.width <= 0.0 {
                l.width = 10.0;
            }
        }
        (RELIEF_OWN, FieldValue::Bool(on), Some(l)) => {
            l.relief_depth = on.then_some(part[0]);
            l.relief_width = on.then_some(part[1]);
        }
        (RELIEF_DEPTH, FieldValue::Length(v), Some(l)) => l.relief_depth = Some(v),
        (RELIEF_WIDTH, FieldValue::Length(v), Some(l)) => l.relief_width = Some(v),
        (RELIEF, FieldValue::Choice { selected, .. }, Some(l)) => {
            l.relief = match selected {
                1 => SmBendRelief::None,
                2 => SmBendRelief::Square,
                3 => SmBendRelief::Round,
                _ => SmBendRelief::Part,
            }
        }
        _ => {}
    }
}

/// Takes a value of the K factor rows.
pub(super) fn set_k(k: &mut Option<SmKFactor>, part: f64, key: &str, value: FieldValue) {
    match (key, value) {
        (OWN_K, FieldValue::Bool(on)) => *k = on.then(|| k.unwrap_or(SmKFactor::Value(part))),
        (K, FieldValue::Number(v)) if k.is_some() => *k = Some(SmKFactor::Value(v)),
        _ => {}
    }
}
