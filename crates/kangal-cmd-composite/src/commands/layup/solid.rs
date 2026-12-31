// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lay by a solid: the rows of the dialog that say how a body is filled with
//! plies, and what is told of them.

use crate::command::{Cell, Field, FieldValue, Sheet, SheetRow};
use crate::i18n::{tr, Lang};
use crate::layup::{Laid, OutOf, OutOfCore, Squeezed, Told};
use crate::units::{NumberFormat, Quantity as Q};

pub const SOLID: &str = "f_layup_from";
pub const ORDER: &str = "f_layup_order";
pub const FOUND: &str = "f_layup_found";
pub const FILLS: &str = "f_layup_fills";
pub const FINDINGS: &str = "f_layup_findings";
const INSIDE: &str = "f_layup_inside";
const SMALLEST: &str = "f_layup_smallest";
const ENDS: &str = "f_layup_ends";
const SQUEEZE: &str = "f_layup_squeeze";
const LEFT: &str = "f_layup_left";
const CORE: &str = "f_layup_core";
const UNDER: &str = "f_layup_core_under";
const LEAST: &str = "f_layup_core_least";
const BODY: &str = "f_layup_core_body";

const REACHES: &[&str] = &["layup_in_middle", "layup_in_whole", "layup_in_filled"];
/// Share of a ply that has to lie inside, in the order of [`REACHES`].
const SHARES: [f64; 3] = [0.5, 1.0, 0.0];
const ORDERS: &[&str] = &["layup_ends_bare", "layup_ends_covered"];

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// The rows most fillings need, below the box of the solid.
pub fn usual(x: &OutOf) -> Vec<Field> {
    let selected = SHARES.iter().position(|s| *s == x.inside);
    vec![
        row(ORDER, FieldValue::Edit),
        row(
            INSIDE,
            FieldValue::Choice {
                options: REACHES,
                // A share between them comes from a file: the nearest name.
                selected: selected.unwrap_or(0),
            },
        ),
        row(SMALLEST, FieldValue::Length(x.smallest)),
    ]
}

/// What came of it.
pub fn result(laid: Option<&Laid>, row_chosen: Option<usize>, notes: bool) -> Vec<Field> {
    let Some(laid) = laid else {
        return Vec::new();
    };
    let table = FieldValue::Table {
        rows: laid.plies.len(),
        selected: row_chosen,
    };
    let mut out = vec![row(FOUND, table), row(FILLS, FieldValue::Text)];
    if notes {
        out.push(row(FINDINGS, FieldValue::Text));
    }
    out
}

/// The rows below More.
pub fn rest(x: &OutOf) -> Vec<Field> {
    let mut out = Vec::new();
    // Plies under and over a core keep to their sides.
    if x.core.is_none() {
        out.push(row(
            ENDS,
            FieldValue::Choice {
                options: ORDERS,
                selected: usize::from(x.covered),
            },
        ));
    }
    out.push(row(SQUEEZE, FieldValue::Number(100.0 * x.squeeze)));
    out.push(row(LEFT, FieldValue::Length(x.left)));
    out.push(row(CORE, FieldValue::Bool(x.core.is_some())));
    if let Some(c) = x.core {
        out.push(row(
            UNDER,
            FieldValue::Integer {
                value: c.under as i64,
                min: 0,
                max: 1000,
            },
        ));
        out.push(row(LEAST, FieldValue::Length(c.least)));
        out.push(row(BODY, FieldValue::Bool(c.body)));
    }
    out
}

/// Takes a value of these rows; `false`: it is none of them.
pub fn set(x: &mut OutOf, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (INSIDE, FieldValue::Choice { selected, .. }) => {
            x.inside = SHARES.get(*selected).copied().unwrap_or(x.inside);
        }
        (SMALLEST, FieldValue::Length(v)) => x.smallest = *v,
        (ENDS, FieldValue::Choice { selected, .. }) => x.covered = *selected == 1,
        (SQUEEZE, FieldValue::Number(v)) => x.squeeze = 0.01 * v,
        (LEFT, FieldValue::Length(v)) => x.left = *v,
        (CORE, FieldValue::Bool(v)) => x.core = v.then(OutOfCore::default),
        (UNDER, FieldValue::Integer { value, .. }) => {
            if let Some(c) = &mut x.core {
                c.under = usize::try_from(*value).unwrap_or(0);
            }
        }
        (LEAST, FieldValue::Length(v)) => {
            if let Some(c) = &mut x.core {
                c.least = *v;
            }
        }
        (BODY, FieldValue::Bool(v)) => {
            if let Some(c) = &mut x.core {
                c.body = *v;
            }
        }
        _ => return false,
    }
    true
}

/// The plies that were found, the first on the surface.
pub fn sheet(laid: Option<&Laid>, f: &NumberFormat, lang: Lang) -> Sheet {
    let heads = [
        "cmp_col_ply",
        "cmp_col_material",
        "cmp_col_angle",
        "cmp_col_thickness",
        "cmp_col_pieces",
    ];
    let columns = heads.iter().map(|k| tr(lang, k).to_owned()).collect();
    let Some(laid) = laid else {
        return Sheet {
            columns,
            rows: Vec::new(),
        };
    };
    let row = |n: usize| {
        let layer = &laid.plies[n].layer;
        let material = laid.materials.get(layer.material);
        let own = material.map_or(0.0, |m| m.thickness);
        SheetRow::of(vec![
            Cell::text(laid.names[n].clone()),
            Cell::text(material.map_or("", |m| &m.name)),
            Cell::text(layer.angle.to_string()),
            Cell::text(f.result(Q::Length, layer.thickness.unwrap_or(own))),
            Cell::text(laid.pieces[n].len().to_string()),
        ])
    };
    Sheet {
        columns,
        rows: (0..laid.plies.len()).map(row).collect(),
    }
}

/// `text` with its marks `{}` filled in turn.
fn say(lang: Lang, key: &str, values: &[String]) -> String {
    let text = tr(lang, key).to_owned();
    values.iter().fold(text, |t, v| t.replacen("{}", v, 1))
}

/// How much of the solid the plies are.
pub fn fills(laid: &Laid, told: &Told, f: &NumberFormat, lang: Lang) -> String {
    let volume = |v: f64| f.result(Q::Volume, v);
    let count = laid.plies.len().to_string();
    let values = [count, volume(told.plies), volume(told.solid)];
    let mut out = say(lang, "layup_fills", &values);
    if let Some(core) = &told.core {
        out.push_str("; ");
        out.push_str(&say(lang, "layup_core_is", &[volume(core.volume)]));
    }
    out
}

/// What to look at, parted by semicolons; empty when there is nothing.
/// `allowed`: length to height the ends of plies are held against.
pub fn findings(x: &OutOf, told: &Told, allowed: f64, f: &NumberFormat, lang: Lang) -> String {
    let volume = |v: f64| f.result(Q::Volume, v);
    let percent = |by: f64| format!("{:+.1} %", 100.0 * (by - 1.0));
    let mut out = Vec::new();
    if told.lost.0 > 0 {
        let own = [told.lost.0.to_string(), volume(told.lost.1)];
        out.push(say(lang, "layup_lost", &own));
    }
    // A hair below is the slope that was asked for.
    if let Some(slope) = told.slope.filter(|s| *s < allowed * (1.0 - 1e-6)) {
        let own = [format!("{slope:.1}"), format!("{allowed:.0}")];
        out.push(say(lang, "layup_steep", &own));
    }
    if told.beyond > 1e-3 * told.solid {
        out.push(say(lang, "layup_beyond", &[volume(told.beyond)]));
    }
    match told.squeezed {
        Squeezed::NotAsked => {}
        Squeezed::By(by) => out.push(say(lang, "layup_squeezed", &[percent(by)])),
        Squeezed::TooMuch(by) => out.push(say(lang, "layup_squeezed_not", &[percent(by)])),
        Squeezed::Uneven => out.push(say(lang, "layup_uneven", &[])),
    }
    if x.core.is_some() && told.core.is_none() {
        out.push(say(lang, "layup_no_core", &[]));
    }
    out.join("; ")
}
