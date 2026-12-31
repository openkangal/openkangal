// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of how a flow is computed: its heat, whether it swirls and its cells.

use super::{choice, eddies, rounds, row, shine};
use crate::analysis::{FlowCells, FlowHeat, FlowLayers, Flowing, Swirls, Toward};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const HEAT: &str = "f_ana_flow_heat";
const FOLLOWS: &str = "f_ana_flow_follows";
const RUBS_WARM: &str = "f_ana_flow_rubs_warm";
const IN_SOLID: &str = "f_ana_heat_in_solid";
const DOWN: &str = "f_ana_down";
const SWIRLS: &str = "f_ana_swirls";
const CELLS: &str = "f_ana_flow_cells";
pub(super) const CELL_SIZE: &str = "f_ana_cell_size";
const AT_WALLS: &str = "f_ana_cells_at_walls";
const LAYERS: &str = "f_ana_flow_layers";

/// `stands`: the bodies stand on a floor, below them.
pub(super) fn rows(own: &Flowing, stands: bool, out: &mut Vec<Field>) {
    out.push(choice(HEAT, FlowHeat::KEYS, &FlowHeat::ALL, own.heat));
    if own.takes_warmth() {
        if own.medium.in_library().is_some() {
            out.push(row(FOLLOWS, FieldValue::Bool(own.follows)));
        }
        out.push(row(RUBS_WARM, FieldValue::Bool(own.rubs_warm)));
    }
    if own.heat != FlowHeat::None && own.burns.is_none() {
        out.push(row(IN_SOLID, FieldValue::Bool(own.in_solid)));
    }
    shine::rows(own, out);
    if stands || own.heat == FlowHeat::Rising || shine::needs_down(own) {
        out.push(choice(DOWN, Toward::KEYS, &Toward::ALL, own.down));
    }
    out.push(choice(SWIRLS, Swirls::KEYS, &Swirls::ALL, own.swirls));
    eddies::rows(own, out);
    if own.cell_size == 0.0 {
        out.push(choice(CELLS, FlowCells::KEYS, &FlowCells::ALL, own.cells));
    }
    let count = |key, value: u32, limits: [u32; 2]| {
        let [min, max] = limits.map(i64::from);
        let value = value.into();
        row(key, FieldValue::Integer { value, min, max })
    };
    out.extend([
        row(CELL_SIZE, FieldValue::Length(own.cell_size)),
        count(AT_WALLS, own.at_walls, Flowing::AT_WALLS),
        choice(LAYERS, FlowLayers::KEYS, &FlowLayers::ALL, own.layers),
    ]);
    rounds::rows(own, out);
}

/// Takes `value` of row `key`, when it is one of these.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    rounds::set(own, key, value);
    eddies::set(own, key, value);
    match (key, value) {
        (HEAT, FieldValue::Choice { selected, .. }) => {
            own.heat = FlowHeat::ALL.get(selected).copied().unwrap_or(own.heat);
        }
        (DOWN, FieldValue::Choice { selected, .. }) => {
            own.down = Toward::ALL.get(selected).copied().unwrap_or(own.down);
        }
        (SWIRLS, FieldValue::Choice { selected, .. }) => {
            own.swirls = Swirls::ALL.get(selected).copied().unwrap_or(own.swirls);
        }
        (CELLS, FieldValue::Choice { selected, .. }) => {
            own.cells = FlowCells::ALL.get(selected).copied().unwrap_or(own.cells);
        }
        (LAYERS, FieldValue::Choice { selected, .. }) => {
            own.layers = FlowLayers::ALL.get(selected).copied().unwrap_or(own.layers);
        }
        (IN_SOLID, FieldValue::Bool(on)) => own.in_solid = on,
        (FOLLOWS, FieldValue::Bool(on)) => own.follows = on,
        (RUBS_WARM, FieldValue::Bool(on)) => own.rubs_warm = on,
        (CELL_SIZE, FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => own.cell_size = v,
        (AT_WALLS, FieldValue::Integer { value, .. }) => {
            let [least, most] = Flowing::AT_WALLS.map(i64::from);
            own.at_walls = value.clamp(least, most) as u32;
        }
        _ => {}
    }
}

pub(super) fn said(
    own: &Flowing,
    f: &NumberFormat,
    lang: Lang,
    out: &mut Vec<(&'static str, String)>,
) {
    let word = |key: &str| tr(lang, key).to_owned();
    out.push((HEAT, word(FlowHeat::KEYS[own.heat as usize])));
    if own.follows_warmth() {
        out.push((FOLLOWS, word("ana_yes")));
    }
    if own.rubs_warm && own.takes_warmth() {
        out.push((RUBS_WARM, word("ana_yes")));
    }
    shine::said(own, (f, lang), out);
    if own.cell_size > 0.0 {
        out.push((CELL_SIZE, f.result(Quantity::Length, own.cell_size)));
    } else {
        out.push((CELLS, word(FlowCells::KEYS[own.cells as usize])));
    }
    out.push((AT_WALLS, own.at_walls.to_string()));
    if own.layers != FlowLayers::Mesh {
        out.push((LAYERS, word(FlowLayers::KEYS[own.layers as usize])));
    }
    if own.swirls == Swirls::Frictionless {
        out.push((SWIRLS, word(Swirls::KEYS[own.swirls as usize])));
    }
    eddies::said(own, f, lang, out);
    rounds::said(own, lang, out);
}
