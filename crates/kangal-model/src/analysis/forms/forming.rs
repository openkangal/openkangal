// SPDX-License-Identifier: AGPL-3.0-or-later
//! Forming study: a flat blank drawn between rigid tools, trimmed and let go;
//! and Blank Estimate: the blank a finished shape was made of
//! (docs/design/sheet-forming.md).

use super::forming_tools::{on_faces, BEAD, BLANK, CUT, DIE, HOLDER, MIRROR, PUNCH};
use super::{always, ChartForm, FieldForm, FieldId, LoadForm, Moves, Setting, Settings};
use super::{StudyForm, Symbol, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{SensorKind, Shown, StudyKind};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property};

const ID: &str = "forming";
/// Asked for since later than the others.
const LATER: &[&str] = &["sinks", "correct", "rounds", "off"];
const BLANK_ID: &str = "blank_estimate";
const LAWS: Takes = Takes::Choice {
    ids: &["even", "hill", "barlat"],
    keys: &["ana_yield_even", "ana_yield_hill", "ana_yield_barlat"],
    usual: 0,
};

const fn number(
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

/// Is the sheet unlike in its directions?
fn rolled(s: &Settings) -> bool {
    s.get("law") != 0.0
}

fn barlat(s: &Settings) -> bool {
    s.get("law") == 2.0
}

fn released(s: &Settings) -> bool {
    s.is_on("release")
}

fn corrected(s: &Settings) -> bool {
    released(s) && s.is_on("correct")
}

const fn ratio(
    id: &'static str,
    key: &'static str,
    when: fn(&Settings) -> bool,
    most: f64,
) -> Setting {
    Setting {
        when,
        ..number(id, key, Q::Real, [1.0, 0.05, most])
    }
}

static FORMED: LoadForm = on_faces(
    "formed_faces",
    ["Formed Faces", "ana_formed_faces", "err_ana_no_blank_case"],
    Symbol::Line,
    &[],
);

const fn field(
    id: &'static str,
    name: &'static str,
    quantity: Q,
    is_size: bool,
    small_is_bad: bool,
) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size,
        is_directed: false,
        small_is_bad,
    }
}

pub static SHEET_THICKNESS: FieldForm = field(
    "sheet_thickness",
    "ana_field_sheet_thickness",
    Q::Length,
    true,
    true,
);
/// Below zero where the sheet got thicker.
pub static SHEET_THINNING: FieldForm = field(
    "sheet_thinning",
    "ana_field_sheet_thinning",
    Q::Real,
    false,
    false,
);
pub static NECKING_USED: FieldForm = field(
    "necking_used",
    "ana_field_necking_used",
    Q::Real,
    true,
    false,
);
pub static SHEET_PRESSED: FieldForm = field(
    "sheet_pressed",
    "ana_field_sheet_pressed",
    Q::Real,
    true,
    false,
);

/// How far corrected tools lie off the drawn ones where the sheet touches them.
pub static TOOL_MOVED: FieldForm = FieldForm {
    is_directed: true,
    ..field("tool_moved", "ana_field_tool_moved", Q::Length, true, false)
};

/// The same three of the other kind: a field belongs to one form.
pub static BLANK_THICKNESS: FieldForm = field(
    "blank_shape_thickness",
    "ana_field_sheet_thickness",
    Q::Length,
    true,
    true,
);
pub static BLANK_THINNING: FieldForm = field(
    "blank_shape_thinning",
    "ana_field_sheet_thinning",
    Q::Real,
    false,
    false,
);
pub static BLANK_NECKING: FieldForm = field(
    "blank_shape_necking",
    "ana_field_necking_used",
    Q::Real,
    true,
    false,
);

const LIMITS: ChartForm = ChartForm {
    id: "limits",
    name: "f_ana_forming_limits",
    x: ("ana_axis_minor_strain", Q::Real),
    y: ("ana_axis_major_strain", Q::Real),
    logarithmic: [false; 2],
};

pub static FORMING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Forming",
        family: Family::Shape,
        question: "map_ask_forming",
        command: "ana_case_forming",
        prompt: "prompt_ana_case_forming",
        basis: Basis::Own,
        needs_load: Some((|l| l.is_form(DIE.id), "ana_missing_forming_die")),
        // The tools are rigid: any material does. The blank is looked at when
        // it is computed.
        has_values: |_| true,
        needing: |_| {
            Some(Needs::reading(&[
                Property::StressStrain,
                Property::YieldStrength,
            ]))
        },
        gives: &FORMING_GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "thinnest")),
            SensorKind::Form(Watched::new(ID, "necking")),
            SensorKind::Form(Watched::new(ID, "punch_force")),
            SensorKind::Form(Watched::new(ID, "sprung")),
            SensorKind::Form(Watched::new(ID, "off")),
        ],
        first_sensors: 3,
        reads_density: true,
        settings: |kind| match kind {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        ..PLAIN
    },
    settings: &[
        number(
            "stroke",
            "f_ana_forming_stroke",
            Q::Length,
            [10.0, 0.01, 10_000.0],
        ),
        number(
            "holder",
            "f_ana_forming_holder_force",
            Q::Force,
            [0.0, 0.0, 1e9],
        ),
        number(
            "friction",
            "f_ana_forming_friction",
            Q::Real,
            [0.1, 0.0, 0.9],
        ),
        number("size", "f_ana_forming_size", Q::Length, [0.0, 0.0, 1000.0]),
        Setting {
            id: "law",
            key: "f_ana_forming_law",
            takes: LAWS,
            when: always,
        },
        Setting {
            when: rolled,
            ..number("rolled", "f_ana_forming_rolled", Q::Angle, [0.0, -7.0, 7.0])
        },
        ratio("r0", "f_ana_forming_r0", rolled, 10.0),
        ratio("r45", "f_ana_forming_r45", rolled, 10.0),
        ratio("r90", "f_ana_forming_r90", rolled, 10.0),
        ratio("s45", "f_ana_forming_s45", barlat, 3.0),
        ratio("s90", "f_ana_forming_s90", barlat, 3.0),
        ratio("both", "f_ana_forming_both", barlat, 3.0),
        ratio("r_both", "f_ana_forming_r_both", barlat, 10.0),
        Setting {
            id: "lattice",
            key: "f_ana_forming_lattice",
            takes: Takes::Choice {
                ids: &["face", "body"],
                keys: &["ana_lattice_face", "ana_lattice_body"],
                usual: 0,
            },
            when: barlat,
        },
        number("limit", "f_ana_forming_limit", Q::Real, [0.0, 0.0, 2.0]),
        Setting {
            id: "release",
            key: "f_ana_forming_release",
            takes: Takes::Switch(true),
            when: always,
        },
        Setting {
            when: released,
            ..number(
                "trim",
                "f_ana_forming_trim",
                Q::Length,
                [0.0, 0.0, 10_000.0],
            )
        },
        Setting {
            id: "sinks",
            key: "f_ana_forming_sinks",
            takes: Takes::Choice {
                ids: &["no", "with", "against"],
                keys: &["ana_sinks_no", "ana_sinks_with", "ana_sinks_against"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "correct",
            key: "f_ana_forming_correct",
            takes: Takes::Switch(false),
            when: released,
        },
        Setting {
            id: "rounds",
            key: "f_ana_forming_rounds",
            takes: Takes::Count {
                usual: 3,
                least: 1,
                most: 6,
            },
            when: corrected,
        },
        // 0: a tenth of the thickness, and 0.1 mm at least.
        Setting {
            when: corrected,
            ..number("off", "f_ana_forming_off", Q::Length, [0.0, 0.0, 100.0])
        },
        Setting {
            id: "shapes",
            key: "f_ana_forming_shapes",
            takes: Takes::Count {
                usual: 12,
                least: 1,
                most: 100,
            },
            when: always,
        },
        number("speed", "f_ana_forming_speed", Q::Real, [5.0, 0.01, 50.0]),
    ],
    list: None,
    joints: false,
    loads: &[&BLANK, &PUNCH, &DIE, &HOLDER, &MIRROR, &BEAD, &CUT],
    fields: &[
        &SHEET_THICKNESS,
        &SHEET_THINNING,
        &NECKING_USED,
        &SHEET_PRESSED,
        &TOOL_MOVED,
    ],
    tables: &[
        TableForm {
            id: "depths",
            name: "f_ana_forming_depths",
            columns: &[
                ("ana_col_punch_depth", Q::Length),
                ("ana_col_thinnest", Q::Length),
                ("ana_col_thickest", Q::Length),
                ("ana_col_necking", Q::Real),
            ],
            of_steps: true,
        },
        TableForm {
            id: "stages",
            name: "f_ana_forming_stages",
            columns: &[
                ("f_ana_forming_stage", Q::Real),
                ("f_ana_forming_stroke", Q::Length),
                ("ana_punch_force", Q::Force),
                ("ana_forming_kinetic", Q::Real),
                ("ana_sprung", Q::Length),
            ],
            of_steps: false,
        },
        TableForm {
            id: "rounds",
            name: "f_ana_forming_rounds_table",
            columns: &[
                ("ana_col_round", Q::Real),
                ("ana_part_off", Q::Length),
                ("ana_col_part_off_mean", Q::Length),
                ("ana_col_round_factor", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "force",
            name: "f_ana_forming_force",
            x: ("ana_col_punch_depth", Q::Length),
            y: ("ana_punch_force", Q::Force),
            logarithmic: [false; 2],
        },
        LIMITS,
    ],
    moves: Moves::TrueSize,
    sized: false,
};

static FORMING_GIVES: Gives = Gives {
    numbers: &[
        told("thinnest", "ana_thinnest", "Thinnest Place", Q::Length),
        told("thickest", "ana_thickest", "Thickest Place", Q::Length),
        told("necking", "ana_necking", "Necking Limit Used", Q::Real),
        told("punch_force", "ana_punch_force", "Punch Force", Q::Force),
        told("sprung", "ana_sprung", "Springback", Q::Length),
        told("kinetic", "ana_forming_kinetic", "Kinetic Share", Q::Real),
        told("sunk", "ana_sunk", "Sag Before Pressing", Q::Length),
        told("off", "ana_part_off", "Part Off Its Shape", Q::Length),
        told(
            "first_off",
            "ana_part_first_off",
            "Part Off, Drawn Tools",
            Q::Length,
        ),
        told(
            "tools_moved",
            "ana_tools_moved",
            "Correction of the Tools",
            Q::Length,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&SHEET_THICKNESS)),
        Shown::Form(FieldId(&SHEET_THINNING)),
        Shown::Form(FieldId(&NECKING_USED)),
        Shown::Form(FieldId(&SHEET_PRESSED)),
        Shown::Form(FieldId(&TOOL_MOVED)),
        Shown::PlasticStrain,
        Shown::VonMises,
        Shown::Displacement,
    ],
    step: Some(("ana_col_punch_depth", Q::Length)),
};

pub static BLANK_ESTIMATE: StudyForm = StudyForm {
    id: BLANK_ID,
    kind: Kind {
        base: "Blank Estimate",
        family: Family::Shape,
        question: "map_ask_blank",
        command: "ana_case_blank",
        prompt: "prompt_ana_case_blank",
        basis: Basis::Own,
        needs_load: Some((|l| l.is_form(FORMED.id), "ana_missing_formed_faces")),
        has_values: |m| m.young_modulus > 0.0,
        needing: |_| {
            Some(Needs::reading(&[
                Property::StressStrain,
                Property::YieldStrength,
            ]))
        },
        gives: &BLANK_GIVES,
        shows: Shows::Form(BLANK_ID),
        sensors: &[
            SensorKind::Form(Watched::new(BLANK_ID, "area")),
            SensorKind::Form(Watched::new(BLANK_ID, "thinnest")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        number(
            "thickness",
            "f_ana_blank_thickness",
            Q::Length,
            [1.0, 0.01, 100.0],
        ),
        Setting {
            id: "axis",
            key: "f_ana_blank_axis",
            takes: Takes::Choice {
                ids: &["x", "y", "z"],
                keys: &["ana_toward_x", "ana_toward_y", "ana_toward_z"],
                usual: 2,
            },
            when: always,
        },
        number("size", "f_ana_forming_size", Q::Length, [0.0, 0.0, 1000.0]),
        ratio("r", "f_ana_blank_r", always, 10.0),
        number("limit", "f_ana_forming_limit", Q::Real, [0.0, 0.0, 2.0]),
    ],
    list: None,
    joints: false,
    loads: &[&FORMED],
    fields: &[&BLANK_THICKNESS, &BLANK_THINNING, &BLANK_NECKING],
    tables: &[TableForm {
        id: "outline",
        name: "f_ana_blank_outline",
        columns: &[
            ("ana_col_edge", Q::Real),
            ("ana_col_blank_x", Q::Length),
            ("ana_col_blank_y", Q::Length),
        ],
        of_steps: false,
    }],
    charts: &[LIMITS],
    moves: Moves::TrueSize,
    sized: false,
};

static BLANK_GIVES: Gives = Gives {
    numbers: &[
        told("area", "ana_blank_area", "Blank Area", Q::Area),
        told("length", "ana_blank_length", "Blank Length", Q::Length),
        told("width", "ana_blank_width", "Blank Width", Q::Length),
        told("thinnest", "ana_thinnest", "Thinnest Place", Q::Length),
        told("necking", "ana_necking", "Necking Limit Used", Q::Real),
    ],
    fields: &[
        Shown::Form(FieldId(&BLANK_THICKNESS)),
        Shown::Form(FieldId(&BLANK_THINNING)),
        Shown::Form(FieldId(&BLANK_NECKING)),
        Shown::Displacement,
    ],
    step: Some(("ana_blank_step", Q::Real)),
};
