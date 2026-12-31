// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Deform to the tool of a part whose corners close
//! (docs/design/composites.md, "Corners that close").

use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::shaping::Cure;

const ALONG: &str = "f_cure_along";
const THROUGH: &str = "f_cure_through";
const COOLED: &str = "f_cure_cooled";
const SHRINK_ALONG: &str = "f_cure_shrink_along";
const SHRINK_THROUGH: &str = "f_cure_shrink_through";
const TOOL: &str = "f_cure_tool";
const WARMED: &str = "f_cure_warmed";
const MEASURED: &str = "f_cure_measured";
pub(super) const TOLD: &str = "f_cure_told";

pub(super) fn values(x: &Cure) -> Vec<Field> {
    let row = |key, value| Field { key, value };
    let number = |key, v| row(key, FieldValue::Number(v));
    vec![
        number(ALONG, x.growth[0]),
        number(THROUGH, x.growth[1]),
        number(COOLED, x.cooled),
        number(SHRINK_ALONG, x.shrink[0]),
        number(SHRINK_THROUGH, x.shrink[1]),
        row(MEASURED, FieldValue::Angle(x.measured)),
        number(TOOL, x.tool),
        number(WARMED, x.warmed),
        row(TOLD, FieldValue::Text),
    ]
}

/// Takes a row's value; whether it was one of these.
pub(super) fn set(x: &mut Cure, key: &str, value: &FieldValue) -> bool {
    let (v, place) = match (key, value) {
        (MEASURED, FieldValue::Angle(v)) => (v, &mut x.measured),
        (ALONG, FieldValue::Number(v)) => (v, &mut x.growth[0]),
        (THROUGH, FieldValue::Number(v)) => (v, &mut x.growth[1]),
        (COOLED, FieldValue::Number(v)) => (v, &mut x.cooled),
        (SHRINK_ALONG, FieldValue::Number(v)) => (v, &mut x.shrink[0]),
        (SHRINK_THROUGH, FieldValue::Number(v)) => (v, &mut x.shrink[1]),
        (TOOL, FieldValue::Number(v)) => (v, &mut x.tool),
        (WARMED, FieldValue::Number(v)) => (v, &mut x.warmed),
        _ => return false,
    };
    *place = *v;
    true
}

pub(super) fn told(x: &Cure, lang: Lang) -> String {
    let [part, tool] = x.right_angle();
    let own = [format!("{:+.3}", part - 90.0), format!("{tool:.3}")];
    let text = tr(lang, "cure_told").to_owned();
    own.iter().fold(text, |t, v| t.replacen("{}", v, 1))
}
