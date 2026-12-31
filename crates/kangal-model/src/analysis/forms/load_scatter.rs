// SPDX-License-Identifier: AGPL-3.0-or-later
//! Load Scatter study: at every place the mean and the spread of the stress
//! when loads scatter from part to part, and the share of parts above a limit
//! there (docs/design/load-scatter.md).

use super::shape::number;
use super::{FieldForm, FieldId, Moves, Setting, StudyForm, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows, StudyKind};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "load_scatter";

/// The cases whose loads scatter, by the names of their inputs.
pub const SCATTERED: [&str; 4] = ["scattered_1", "scattered_2", "scattered_3", "scattered_4"];

const fn case(
    what: &'static str,
    name: &'static str,
    row: &'static str,
    needed: Option<&'static str>,
) -> Feed {
    Feed {
        what,
        name,
        row,
        needed,
        // Only stresses that grow with their load can be taken times a factor.
        from: |s| {
            matches!(s.kind, StudyKind::Static | StudyKind::Combined)
                && s.stress_follows_loads()
                && s.refine.is_none()
        },
        same_mesh: true,
        adds_up: false,
        choice: FeedChoice::Whole,
    }
}

const fn field(id: &'static str, name: &'static str, quantity: Q) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size: true,
        is_directed: false,
        small_is_bad: false,
    }
}

pub static SCATTER_MEAN: FieldForm = field("scatter_mean", "ana_field_scatter_mean", Q::Pressure);
pub static SCATTER_SPREAD: FieldForm =
    field("scatter_spread", "ana_field_scatter_spread", Q::Pressure);
/// Percent of the parts.
pub static SCATTER_ABOVE: FieldForm = field("scatter_above", "ana_field_scatter_above", Q::Real);
pub static SCATTER_MOVED: FieldForm = field("scatter_moved", "ana_field_scatter_moved", Q::Length);
pub static SCATTER_MOVED_SPREAD: FieldForm = field(
    "scatter_moved_spread",
    "ana_field_scatter_moved_spread",
    Q::Length,
);

const fn spread(id: &'static str, key: &'static str) -> Setting {
    number(id, key, Q::Real, [10.0, 0.0, 200.0])
}

pub static LOAD_SCATTER: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Load Scatter",
        family: Family::Structure,
        question: "map_ask_load_scatter",
        command: "ana_case_load_scatter",
        prompt: "prompt_ana_case_load_scatter",
        basis: Basis::Solutions,
        held: Held::ByInputs,
        has_values: |_| true,
        feeds: &[
            case(
                SCATTERED[0],
                "ana_feed_scattered_1",
                "f_ana_feed_scattered_1",
                Some("ana_missing_scattered"),
            ),
            case(
                SCATTERED[1],
                "ana_feed_scattered_2",
                "f_ana_feed_scattered_2",
                None,
            ),
            case(
                SCATTERED[2],
                "ana_feed_scattered_3",
                "f_ana_feed_scattered_3",
                None,
            ),
            case(
                SCATTERED[3],
                "ana_feed_scattered_4",
                "f_ana_feed_scattered_4",
                None,
            ),
        ],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "stress")),
            SensorKind::Form(Watched::new(ID, "spread")),
            SensorKind::Form(Watched::new(ID, "failing")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        spread("spread_1", "f_ana_scattered_1"),
        spread("spread_2", "f_ana_scattered_2"),
        spread("spread_3", "f_ana_scattered_3"),
        spread("spread_4", "f_ana_scattered_4"),
        // 0: none.
        number(
            "limit",
            "f_ana_scattered_limit",
            Q::Pressure,
            [0.0, 0.0, 1e6],
        ),
        Setting {
            id: "parts",
            key: "f_ana_scattered_parts",
            takes: Takes::Count {
                usual: 1000,
                least: 100,
                most: 20_000,
            },
            when: super::always,
        },
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[
        &SCATTER_MEAN,
        &SCATTER_SPREAD,
        &SCATTER_ABOVE,
        &SCATTER_MOVED,
        &SCATTER_MOVED_SPREAD,
    ],
    tables: &[TableForm {
        id: "cases",
        name: "f_ana_scattered_table",
        columns: &[
            ("ana_col_scattered_case", Q::Real),
            ("ana_col_scattered_spread", Q::Real),
            ("ana_col_scattered_stress", Q::Pressure),
        ],
        of_steps: false,
    }],
    charts: &[],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "stress",
            "ana_scattered_stress",
            "Largest Mean Stress",
            Q::Pressure,
        ),
        told(
            "spread",
            "ana_scattered_spread",
            "Largest Spread",
            Q::Pressure,
        ),
        told(
            "failing",
            "ana_scattered_failing",
            "Parts Above The Limit",
            Q::Real,
        ),
        told(
            "moved",
            "ana_scattered_moved",
            "Largest Mean Displacement",
            Q::Length,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&SCATTER_MEAN)),
        Shown::Form(FieldId(&SCATTER_SPREAD)),
        Shown::Form(FieldId(&SCATTER_ABOVE)),
        Shown::Form(FieldId(&SCATTER_MOVED)),
        Shown::Form(FieldId(&SCATTER_MOVED_SPREAD)),
    ],
    step: None,
};
