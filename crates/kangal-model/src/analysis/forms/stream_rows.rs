// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the kinds with one even fluid among parts that move ask of it: where it is, which
//! one, how it comes, how fine the cells are (docs/design/flow-structure.md).

use super::{always, Setting, Settings, Takes};
use crate::units::Quantity as Q;

pub(super) const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity,
            usual,
            least,
            most,
        },
        when: always,
    }
}

pub(super) const fn count(
    id: &'static str,
    key: &'static str,
    [usual, least, most]: [u32; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

pub(super) const fn choice(
    id: &'static str,
    key: &'static str,
    ids: &'static [&'static str],
    keys: &'static [&'static str],
    usual: usize,
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Choice { ids, keys, usual },
        when: always,
    }
}

fn is_around(s: &Settings) -> bool {
    s.chosen("place") == "around"
}

fn is_own(s: &Settings) -> bool {
    s.chosen("fluid") == "own"
}

pub(super) const PLACE: Setting = choice(
    "place",
    "f_ana_fsi_place",
    &["through", "around"],
    &["ana_fsi_through", "ana_fsi_around"],
    0,
);
pub(super) const FLUID: Setting = choice(
    "fluid",
    "f_ana_passage_fluid",
    &["water", "air", "own"],
    &["ana_medium_water", "ana_medium_air", "ana_medium_own"],
    0,
);
/// kg/m³.
pub(super) const DENSITY: Setting = Setting {
    when: is_own,
    ..number(
        "density",
        "f_ana_fluid_density",
        Q::Real,
        [1000.0, 1e-3, 3e4],
    )
};
/// mPa s.
pub(super) const VISCOSITY: Setting = Setting {
    when: is_own,
    ..number(
        "viscosity",
        "f_ana_fluid_viscosity",
        Q::Real,
        [1.0, 1e-4, 1e6],
    )
};
pub(super) const SPEED: Setting = Setting {
    when: is_around,
    ..number("speed", "f_ana_fsi_speed", Q::Velocity, [1000.0, 1e-3, 1e5])
};
pub(super) const TOWARD: Setting = Setting {
    when: is_around,
    ..choice(
        "toward",
        "f_ana_fsi_toward",
        &["x", "y", "z", "neg_x", "neg_y", "neg_z"],
        &[
            "ana_toward_x",
            "ana_toward_y",
            "ana_toward_z",
            "ana_toward_neg_x",
            "ana_toward_neg_y",
            "ana_toward_neg_z",
        ],
        0,
    )
};
/// Which way the ground lies the parts stand on.
pub(super) const GROUND: Setting = Setting {
    when: is_around,
    ..choice(
        "ground",
        "f_ana_fsi_ground",
        &["none", "x", "y", "z", "neg_x", "neg_y", "neg_z"],
        &[
            "ana_fsi_no_ground",
            "ana_toward_x",
            "ana_toward_y",
            "ana_toward_z",
            "ana_toward_neg_x",
            "ana_toward_neg_y",
            "ana_toward_neg_z",
        ],
        0,
    )
};
pub(super) const SWIRLS: Setting = choice(
    "swirls",
    "f_ana_fsi_swirls",
    &["told", "laminar", "turbulent"],
    &[
        "ana_swirls_told",
        "ana_swirls_laminar",
        "ana_swirls_turbulent",
    ],
    0,
);
pub(super) const CELLS: Setting = choice(
    "cells",
    "f_ana_flow_cells",
    &["coarse", "usual", "fine"],
    &[
        "ana_flow_cells_coarse",
        "ana_flow_cells_usual",
        "ana_flow_cells_fine",
    ],
    1,
);
pub(super) const CELL_SIZE: Setting =
    number("cell_size", "f_ana_cell_size", Q::Length, [0.0, 0.0, 1e4]);
pub(super) const AT_WALLS: Setting = count("at_walls", "f_ana_cells_at_walls", [1, 0, 5]);
/// Of a steady flow.
pub(super) const ROUNDS: Setting = count("flow_rounds", "f_ana_flow_rounds", [1500, 10, 100_000]);
