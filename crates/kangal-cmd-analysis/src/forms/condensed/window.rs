// SPDX-License-Identifier: AGPL-3.0-or-later
//! Condensed Part study in the window: its commands, words and icons. The
//! help is in `help.rs`.

use super::{help::HELP, CondensedEngine};
use crate::analysis::{CONDENSED, KEPT_PLACE};
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &CONDENSED,
    engine: Engine::Mesh(&CondensedEngine),
    entries: None,
    create: |_| study(&CONDENSED),
    loads: &[|_| load(&KEPT_PLACE)],
    group: "tb_ana_condensed",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_condensed", CASE), ("ana_kept_place", PLACE)],
};

/// A part, and the two places and the line that are left of it.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[
            (0.08, 0.1),
            (0.92, 0.1),
            (0.92, 0.34),
            (0.62, 0.34),
            (0.62, 0.46),
            (0.38, 0.46),
            (0.38, 0.34),
            (0.08, 0.34),
        ],
    ),
    Stroke::Dot(Accent, (0.14, 0.78), 0.06),
    Stroke::Dot(Accent, (0.86, 0.78), 0.06),
    Stroke::Line(
        Accent,
        &[
            (0.14, 0.78),
            (0.32, 0.7),
            (0.5, 0.67),
            (0.68, 0.7),
            (0.86, 0.78),
        ],
    ),
];

/// A face gathered in one point.
const PLACE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.86), (0.86, 0.86)]),
    Stroke::Line(Accent, &[(0.18, 0.86), (0.5, 0.3)]),
    Stroke::Line(Accent, &[(0.4, 0.86), (0.5, 0.3)]),
    Stroke::Line(Accent, &[(0.6, 0.86), (0.5, 0.3)]),
    Stroke::Line(Accent, &[(0.82, 0.86), (0.5, 0.3)]),
    Stroke::Dot(Accent, (0.5, 0.26), 0.07),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_condensed", "Condensed Part", ""),
    (
        "prompt_ana_case_condensed",
        "Say up to which frequency the part is to be right, then OK",
        "",
    ),
    (
        "map_ask_condensed",
        "What is left of a part when only the places it is joined at and a few motions count?",
        "",
    ),
    ("tb_ana_condensed", "CONDENSED PART", ""),
    ("ana_kept_place", "Kept Place", ""),
    (
        "ana_missing_kept_place",
        "a place other parts are joined to (Kept Place)",
        "",
    ),
    (
        "err_ana_no_condensed",
        "Add a Condensed Part study first",
        "",
    ),
    ("ana_feed_condensed", "Condensed part", ""),
    ("f_ana_feed_condensed", "Part that bends", ""),
    ("f_ana_feed_condensed_second", "Second part that bends", ""),
    ("f_ana_feed_condensed_third", "Third part that bends", ""),
    ("f_ana_feed_housing", "Bearings stand on", ""),
    ("f_ana_cnd_joins", "Its faces", ""),
    ("ana_cnd_stiff", "Keep their shape", ""),
    (
        "ana_cnd_mean",
        "Stay soft, the place goes with their mean",
        "",
    ),
    ("f_ana_cnd_keeps", "Motions kept", ""),
    ("ana_cnd_up_to", "By frequency", ""),
    ("ana_cnd_count", "By number", ""),
    ("f_ana_cnd_highest", "Right up to", ""),
    ("f_ana_cnd_motions", "Number of motions", ""),
    ("f_ana_cnd_way", "They are those", ""),
    ("ana_cnd_held", "With the kept places held", ""),
    ("ana_cnd_free", "Of the free part", ""),
    ("f_ana_cnd_damping", "Damping, % of the critical one", ""),
    ("f_ana_cnd_bends", "For parts that bend in a mechanism", ""),
    ("f_ana_cnd_stiffens", "Pulls and turning stiffen it", ""),
    ("f_ana_cnd_quickest", "Shapes above follow at rest", ""),
    ("f_ana_cnd_state", "State matrices in the file", ""),
    ("f_ana_cnd_shown", "Motions shown", ""),
    (
        "f_ana_cnd_table_motions",
        "Motions of the condensed part",
        "",
    ),
    ("ana_col_cnd_frequency", "Frequency", ""),
    ("ana_col_cnd_too_high", "Too high by, %", ""),
    ("f_ana_cnd_table_places", "Kept places", ""),
    ("ana_col_cnd_place", "Place", ""),
    ("ana_col_cnd_x", "X", ""),
    ("ana_col_cnd_y", "Y", ""),
    ("ana_col_cnd_z", "Z", ""),
    ("ana_cnd_lowest", "Lowest frequency", ""),
    ("ana_cnd_too_high", "Frequencies too high by at most, %", ""),
    ("ana_cnd_left_out", "First motion left out", ""),
    ("ana_cnd_kept", "Unknowns kept", ""),
    ("ana_cnd_before", "Unknowns before", ""),
];
