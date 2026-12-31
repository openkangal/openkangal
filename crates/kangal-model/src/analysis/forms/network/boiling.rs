// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a circuit needs whose fluid boils and condenses: how its friction is found, and the
//! machines of a cooling plant and of a steam plant.

use super::machines::{RATIO, RUNNING, SHAFT};
use super::*;
use crate::analysis::RowsForm;

/// Fluids that may boil, by their names in the settings.
pub(super) fn may_boil(s: &Settings) -> bool {
    matches!(s.chosen("fluid"), "steam" | "r134a")
}

/// How liquid and vapour together rub on a wall.
pub(super) const BOTH: Setting = only(
    may_boil,
    choice(
        "both",
        "f_ana_net_both",
        &["friedel", "lockhart", "quick"],
        &["ana_net_friedel", "ana_net_lockhart", "ana_net_quick_law"],
    ),
);

/// A liquid near boiling is through a short hole before it boils.
pub(super) const QUICK: Setting = switch("quick", "f_ana_net_quick", false);

const fn part(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Real, [usual, 0.01, 1.0])
}

pub(super) static DISPLACER: LoadForm = component(
    "net_displacer",
    "Compressor by Volume",
    "ana_net_displacer",
    &[
        FROM,
        TO,
        number(
            "volume",
            "f_ana_net_turn_volume",
            Q::Volume,
            [20_000.0, 1e-3, 1e12],
        ),
        choice(
            "known",
            "f_ana_net_known",
            &["even", "table"],
            &["ana_net_known_even", "ana_net_known_table"],
        ),
        only(
            |s| s.chosen("known") == "even",
            part("filled", "f_ana_net_volume_filled", 0.9),
        ),
        only(
            |s| s.chosen("known") == "even",
            part("efficiency", "f_ana_net_ideal_part", 0.7),
        ),
        SHAFT,
        RATIO,
        RUNNING,
    ],
);

pub(super) static EXPANDER: LoadForm = component(
    "net_expander",
    "Steam Turbine",
    "ana_net_expander",
    &[
        FROM,
        TO,
        number(
            "area",
            "f_ana_net_nozzle_area",
            Q::Area,
            [100.0, 1e-6, 1e12],
        ),
        part("efficiency", "f_ana_net_ideal_part", 0.75),
        number(
            "speed",
            "f_ana_net_best_speed",
            Q::AngularVelocity,
            [3000.0, 1e-3, 1e7],
        ),
        SHAFT,
        RATIO,
        RUNNING,
    ],
);

pub(super) const ROWS: RowsForm = RowsForm {
    of: "net_displacer",
    key: "f_ana_net_rows_displacer",
    columns: 3,
    when: |s| s.chosen("known") == "table",
    holds: |r| {
        let part = |v: f64| v > 0.0 && v <= 1.0;
        r[0] > 0.0 && part(r[1]) && part(r[2])
    },
    rising: true,
    least: 1,
    axes: ["ana_net_axis_ratio", "ana_net_axis_part"],
    lines: |rows| {
        let line = |k: usize| rows.iter().map(|r| [r[0], r[k]]).collect();
        vec![("filled".to_owned(), line(1)), ("work".to_owned(), line(2))]
    },
};
