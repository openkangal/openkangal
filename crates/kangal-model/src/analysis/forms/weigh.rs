// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weigh Changes: what each dimension does to several results at once, from
//! their adjoints (docs/design/adjoint.md, "Several results").

use super::shape::number;
use super::{Moves, Setting, StudyForm, TableForm, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows};
use crate::units::Quantity as Q;

const ID: &str = "weigh_changes";

/// The adjoints that go in, by the names of their inputs.
pub const WEIGHED: [&str; 4] = ["weighed_1", "weighed_2", "weighed_3", "weighed_4"];

const WEIGHED_FEED: Feed = Feed {
    what: WEIGHED[0],
    name: "ana_feed_weighed_1",
    row: "f_ana_feed_weighed_1",
    needed: None,
    from: |s| s.kind.form().is_some_and(|f| f.of.id == super::ADJOINT.id),
    same_mesh: false,
    adds_up: false,
    choice: FeedChoice::Whole,
};

const fn weight(id: &'static str, key: &'static str) -> Setting {
    number(id, key, Q::Real, [1.0, 0.0, 1e6])
}

pub static WEIGH: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Weigh Changes",
        family: Family::Shape,
        question: "map_ask_weigh_changes",
        command: "ana_case_weigh",
        prompt: "prompt_ana_case_weigh",
        basis: Basis::Solutions,
        held: Held::ByInputs,
        has_values: |_| true,
        feeds: &[
            Feed {
                what: WEIGHED[0],
                name: "ana_feed_weighed_1",
                row: "f_ana_feed_weighed_1",
                needed: Some("ana_missing_weighed"),
                ..WEIGHED_FEED
            },
            Feed {
                what: WEIGHED[1],
                name: "ana_feed_weighed_2",
                row: "f_ana_feed_weighed_2",
                needed: Some("ana_missing_weighed"),
                ..WEIGHED_FEED
            },
            Feed {
                what: WEIGHED[2],
                name: "ana_feed_weighed_3",
                row: "f_ana_feed_weighed_3",
                needed: None,
                ..WEIGHED_FEED
            },
            Feed {
                what: WEIGHED[3],
                name: "ana_feed_weighed_4",
                row: "f_ana_feed_weighed_4",
                needed: None,
                ..WEIGHED_FEED
            },
        ],
        gives: &GIVES,
        shows: Shows::Form(ID),
        ..PLAIN
    },
    settings: &[
        weight("weight_1", "f_ana_weight_1"),
        weight("weight_2", "f_ana_weight_2"),
        weight("weight_3", "f_ana_weight_3"),
        weight("weight_4", "f_ana_weight_4"),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "together",
            name: "f_ana_weigh_together",
            columns: &[
                ("ana_col_parameter", Q::Real),
                ("ana_col_parameter_now", Q::Real),
                ("ana_col_weigh_larger_helps", Q::Real),
                ("ana_col_weigh_larger_harms", Q::Real),
                ("ana_col_weigh_sum", Q::Real),
                ("ana_col_weigh_all", Q::Real),
                ("ana_col_make_it", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "each",
            name: "f_ana_weigh_each",
            columns: &[
                ("ana_col_parameter", Q::Real),
                ("ana_col_weigh_result", Q::Real),
                ("ana_col_weigh_change", Q::Real),
                ("ana_col_weigh_is", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    numbers: &[told(
        "common",
        "ana_weigh_common",
        "Gain For All At Once",
        Q::Real,
    )],
    fields: &[],
    step: None,
};
