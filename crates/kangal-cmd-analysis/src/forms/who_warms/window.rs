// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who Warms Whom in the window: its command, words, help and icon.

use super::{entries, WhomEngine};
use crate::analysis::WHO_WARMS_WHOM;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &WHO_WARMS_WHOM,
    engine: Engine::Mesh(&WhomEngine),
    entries: Some(entries),
    create: |_| study(&WHO_WARMS_WHOM),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_who_warms_whom", CASE)],
};

/// Two warm parts, each warming the other.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.08, 0.34),
            (0.34, 0.34),
            (0.34, 0.66),
            (0.08, 0.66),
            (0.08, 0.34),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.66, 0.34),
            (0.92, 0.34),
            (0.92, 0.66),
            (0.66, 0.66),
            (0.66, 0.34),
        ],
    ),
    Stroke::Arrow(Accent, (0.38, 0.42), (0.62, 0.42)),
    Stroke::Arrow(Accent, (0.62, 0.58), (0.38, 0.58)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_who_warms_whom", "Who Warms Whom", ""),
    (
        "prompt_ana_case_who_warms_whom",
        "Choose the study of heat and give the bodies their limits, then OK",
        "",
    ),
    (
        "map_ask_who_warms_whom",
        "Which heat makes which part how much warmer, and which part is nearest to its limit?",
        "",
    ),
    ("ana_feed_told_heats", "Tells apart the heats of", ""),
    ("f_ana_feed_told_heats", "Study of heat", ""),
    ("ana_missing_told_heats", "a Steady Heat study", ""),
    ("f_ana_whom_air", "Air around", ""),
    ("f_ana_whom_bodies", "Bodies", ""),
    ("f_ana_whom_limited", "Has a limit", ""),
    ("f_ana_whom_limit", "At most", ""),
    (
        "f_ana_whom_inside",
        "From its inside to its case, K/W (0: the body itself)",
        "",
    ),
    ("f_ana_whom_limits", "Bodies against their limits", ""),
    ("ana_col_whom_body", "Body", ""),
    ("ana_col_whom_warm", "Warmest", ""),
    ("ana_col_whom_limit", "Limit", ""),
    ("ana_col_whom_reserve", "Below it", ""),
    ("ana_col_whom_share", "Used (%)", ""),
    ("ana_col_whom_first", "Most from", ""),
    ("ana_col_whom_second", "Next from", ""),
    ("ana_col_whom_by", "Warmer by", ""),
    ("ana_col_whom_by_second", "Warmer by", ""),
    ("f_ana_whom_table", "Who warms whom", ""),
    ("ana_col_whom_place", "Warmest place of", ""),
    ("ana_col_whom_heat", "Heat", ""),
    ("ana_col_whom_per_watt", "K for each W", ""),
    ("ana_col_whom_power", "Its heat", ""),
    ("ana_whom_highest", "Highest temperature", ""),
    ("ana_whom_share", "Most used of a limit (%)", ""),
    ("ana_whom_reserve", "Least below a limit", ""),
    ("ana_whom_strongest", "Most warmth for each W (K/W)", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-cmd-analysis/src/forms/who_warms/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/who_warms/outcome.rs",
    "crates/kangal-cmd-analysis/src/engines/heat_whom.rs",
    "crates/kangal-analysis/src/heat/whom.rs",
    "docs/design/cooling-items.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_who_warms_whom",
    summary: en("Tells how much warmer each heat of a study makes each part, and lists the parts against their limits."),
    when: en("When several parts heat each other and one gets too warm: to see which heat to lower, which part to move, and what another power would do without computing again."),
    steps: &[
        en("Set up a Steady Heat study with a heat source or a heat flow for each part that makes heat, and compute it."),
        en("Click Who Warms Whom and choose that study."),
        en("Give the bodies that have one their limit, click OK, then Compute."),
        en("Results lists the bodies by how much of their limit they use, with the two heats that warm them most, and below it every place with every heat."),
    ],
    inputs: &[
        en("Air around: what the used part of a limit is counted from."),
        en("Limit of a body. For a component whose limit holds inside, also the resistance from its inside to its case: the heat made in that body alone goes through it."),
    ],
    creates: en("Who Warms Whom.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("K for each W times another power, added up over the heats, gives the temperatures for that power. With still air, radiation or materials that follow the temperature this holds near the state computed only, and the results say so. It computes the state once for each heat and twice more. Regulated heat, and heat from flows, currents or other studies, is refused."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, WHO_WARMS_WHOM); forms::who_warms -> kangal_analysis::heat::who_warms_whom", FILES, "Analysis::studies (analysis::Study), Study::entries"),
}];
