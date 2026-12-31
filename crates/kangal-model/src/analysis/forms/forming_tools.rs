// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Forming study is told on faces and by lines: the blank, the tools of each
//! press, beads that brake, cuts (docs/design/sheet-forming.md).

use super::stream_rows::{choice, count, number};
use super::{FacesNeeded, Line, Load, LoadForm, RowsForm, Setting, Settings, Symbol};
use crate::units::Quantity as Q;

const NO_CASE: &str = "err_ana_no_forming_case";
const BEAD_ID: &str = "forming_bead";
const CUT_ID: &str = "forming_cut";
const HOLDER_ID: &str = "forming_holder";

/// Which press of several it belongs to.
const STAGE: Setting = count("stage", "f_ana_forming_stage", [1, 1, 9]);
const RUBS_OTHERWISE: Setting = switch("rubs", "f_ana_forming_rubs", false);
const FRICTION: Setting = Setting {
    when: |s| s.is_on("rubs"),
    ..number(
        "friction",
        "f_ana_forming_friction",
        Q::Real,
        [0.1, 0.0, 0.9],
    )
};

const fn switch(id: &'static str, key: &'static str, on: bool) -> Setting {
    Setting {
        id,
        key,
        takes: super::Takes::Switch(on),
        when: super::always,
    }
}

pub(super) const fn on_faces(
    id: &'static str,
    [base, command, no_study]: [&'static str; 3],
    symbol: Symbol,
    settings: &'static [Setting],
) -> LoadForm {
    LoadForm {
        id,
        base,
        command,
        faces: FacesNeeded::Some,
        settings,
        idle_without: &[],
        symbol,
        no_study,
    }
}

pub static BLANK: LoadForm = on_faces(
    "forming_blank",
    ["Blank", "ana_forming_blank", NO_CASE],
    Symbol::Line,
    &[],
);

pub static PUNCH: LoadForm = on_faces(
    "forming_punch",
    ["Punch", "ana_forming_punch", NO_CASE],
    Symbol::OutOf,
    &[
        STAGE,
        // 0: that of the study.
        number(
            "stroke",
            "f_ana_forming_own_stroke",
            Q::Length,
            [0.0, 0.0, 10_000.0],
        ),
        Setting {
            when: |s| s.get("stage") > 1.0,
            ..switch("let_go", "f_ana_forming_let_go", true)
        },
        RUBS_OTHERWISE,
        FRICTION,
    ],
);

pub static DIE: LoadForm = on_faces(
    "forming_die",
    ["Die", "ana_forming_die", NO_CASE],
    Symbol::Line,
    &[STAGE, RUBS_OTHERWISE, FRICTION],
);

fn by_depth(s: &Settings) -> bool {
    s.chosen("holds") == "table"
}

pub static HOLDER: LoadForm = on_faces(
    HOLDER_ID,
    ["Blank Holder", "ana_forming_holder", NO_CASE],
    Symbol::OutOf,
    &[
        STAGE,
        choice(
            "holds",
            "f_ana_forming_holds",
            &["study", "own", "table"],
            &[
                "ana_holds_as_study",
                "ana_holds_with_own",
                "ana_holds_by_depth",
            ],
            0,
        ),
        Setting {
            when: |s| s.chosen("holds") == "own",
            ..number(
                "force",
                "f_ana_forming_holder_force",
                Q::Force,
                [1000.0, 0.0, 1e9],
            )
        },
        RUBS_OTHERWISE,
        FRICTION,
    ],
);

pub static MIRROR: LoadForm = on_faces(
    "forming_mirror",
    ["Blank Symmetry", "ana_forming_mirror", NO_CASE],
    Symbol::Line,
    &[],
);

/// Where a line comes from.
const LINE: Setting = choice(
    "line",
    "f_ana_forming_line",
    &["outline", "points"],
    &["ana_line_outline", "ana_line_points"],
    0,
);

fn by_points(s: &Settings) -> bool {
    s.chosen("line") == "points"
}

pub static BEAD: LoadForm = LoadForm {
    faces: FacesNeeded::Bodies,
    ..on_faces(
        BEAD_ID,
        ["Draw Bead", "ana_forming_bead", NO_CASE],
        Symbol::Line,
        &[
            STAGE,
            LINE,
            Setting {
                when: by_points,
                ..switch("closed", "f_ana_forming_closed", false)
            },
            choice(
                "holds",
                "f_ana_bead_holds",
                &["round", "typed"],
                &["ana_bead_round", "ana_bead_typed"],
                0,
            ),
            Setting {
                when: |s| s.chosen("holds") == "round",
                ..number(
                    "radius",
                    "f_ana_bead_radius",
                    Q::Length,
                    [5.0, 0.01, 1000.0],
                )
            },
            // N/mm.
            Setting {
                when: |s| s.chosen("holds") == "typed",
                ..number("hold", "f_ana_bead_hold", Q::Real, [100.0, 0.0, 1e6])
            },
            number("lift", "f_ana_bead_lift", Q::Real, [0.0, 0.0, 1e6]),
        ],
    )
};

pub static CUT: LoadForm = LoadForm {
    faces: FacesNeeded::Bodies,
    ..on_faces(
        CUT_ID,
        ["Trim Line", "ana_forming_cut", NO_CASE],
        Symbol::Line,
        &[
            STAGE,
            LINE,
            choice(
                "stays",
                "f_ana_cut_stays",
                &["inside", "outside"],
                &["ana_cut_inside", "ana_cut_outside"],
                0,
            ),
        ],
    )
};

/// What the loads of the first files with a Forming study did not ask for.
pub(super) fn later(id: &str) -> &'static [&'static str] {
    match id {
        "forming_punch" | "forming_die" | HOLDER_ID => {
            &["stage", "stroke", "let_go", "rubs", "holds"]
        }
        _ => &[],
    }
}

impl Load {
    /// Does it lie along a line on a sheet: the outline of faces, or points alone?
    pub fn is_on_sheet_line(&self) -> bool {
        self.is_form(BEAD_ID) || self.is_form(CUT_ID)
    }
}

fn from_above(rows: &[Vec<f64>]) -> Vec<Line> {
    vec![(String::new(), rows.iter().map(|r| [r[0], r[1]]).collect())]
}

/// Points of the product, mm.
const fn points(of: &'static str, least: usize) -> RowsForm {
    RowsForm {
        of,
        key: "f_ana_forming_points",
        columns: 3,
        when: by_points,
        holds: |_| true,
        rising: false,
        least,
        axes: ["ana_toward_x", "ana_toward_y"],
        lines: from_above,
    }
}

pub(super) static ROWS: &[RowsForm] = &[
    points(BEAD_ID, 2),
    points(CUT_ID, 3),
    // Depth of the punch in its press, mm, and N.
    RowsForm {
        of: HOLDER_ID,
        key: "f_ana_forming_holder_rows",
        columns: 2,
        when: by_depth,
        holds: |r| r[0] >= 0.0 && r[1] >= 0.0,
        rising: true,
        least: 2,
        axes: ["ana_col_punch_depth", "f_ana_forming_holder_force"],
        lines: from_above,
    },
];
