// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cell Constants study: a lattice, a honeycomb, a drawn cell that repeats, or
//! pieces laid by chance, told as one even material with directions and by the
//! waves that run through it, without a mesh
//! (docs/design/even-cell.md).

use super::{always, ChartForm, Moves, Setting, Settings, StudyForm, TableForm, Takes};
use super::{Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{SensorKind, StudyKind};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property};

const ID: &str = "cell";
/// What files of earlier versions do not have.
const LATER: &[&str] = &[
    "filler_poisson",
    "filler_growth",
    "filler_conductivity",
    "bands",
];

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

/// A pattern of walls or bars, whose filled share is typed.
fn is_pattern(s: &Settings) -> bool {
    !matches!(s.chosen("cell"), "honeycomb" | "body" | "balls" | "rods")
}

/// Pieces laid by chance.
fn is_strewn(s: &Settings) -> bool {
    matches!(s.chosen("cell"), "balls" | "rods")
}

fn is_rods(s: &Settings) -> bool {
    s.chosen("cell") == "rods"
}

fn has_filler(s: &Settings) -> bool {
    !is_honeycomb(s) && s.get("filler") > 0.0
}

/// Those that can be told by their waves.
fn has_sides(s: &Settings) -> bool {
    is_pattern(s) || is_body(s)
}

fn has_bands(s: &Settings) -> bool {
    has_sides(s) && s.is_on("bands")
}

fn is_honeycomb(s: &Settings) -> bool {
    s.chosen("cell") == "honeycomb"
}

fn is_body(s: &Settings) -> bool {
    s.chosen("cell") == "body"
}

fn has_range(s: &Settings) -> bool {
    is_pattern(s) && s.is_on("range")
}

pub static CELL: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Cell Constants",
        family: Family::Structure,
        question: "map_ask_cell",
        command: "ana_case_cell",
        prompt: "prompt_ana_case_cell",
        basis: Basis::Own,
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| {
            Some(Needs::reading(&[
                Property::Elasticity,
                Property::Expansion,
                Property::Conductivity,
            ]))
        },
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "young_x")),
            SensorKind::Form(Watched::new(ID, "young_z")),
            SensorKind::Form(Watched::new(ID, "density")),
            SensorKind::Form(Watched::new(ID, "change")),
        ],
        first_sensors: 1,
        reads_density: true,
        settings: |kind| match kind {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "cell",
            key: "f_ana_cell_kind",
            takes: Takes::Choice {
                ids: &[
                    "gyroid",
                    "schwarz_p",
                    "diamond",
                    "iwp",
                    "neovius",
                    "frd",
                    "cubic",
                    "bcc",
                    "fcc",
                    "octet",
                    "kelvin",
                    "honeycomb",
                    "body",
                    "balls",
                    "rods",
                ],
                keys: &[
                    "ana_fill_gyroid",
                    "ana_fill_schwarz_p",
                    "ana_fill_diamond",
                    "ana_fill_iwp",
                    "ana_fill_neovius",
                    "ana_fill_frd",
                    "ana_fill_cubic",
                    "ana_fill_bcc",
                    "ana_fill_fcc",
                    "ana_fill_octet",
                    "ana_fill_kelvin",
                    "ana_cell_honeycomb",
                    "ana_cell_body",
                    "ana_cell_balls",
                    "ana_cell_rods",
                ],
                usual: 0,
            },
            when: always,
        },
        // Percent.
        Setting {
            when: |s| is_pattern(s) || is_strewn(s),
            ..number("share", "f_ana_cell_share", Q::Real, [20.0, 1.0, 95.0])
        },
        Setting {
            id: "range",
            key: "f_ana_cell_range",
            takes: Takes::Switch(true),
            when: is_pattern,
        },
        Setting {
            when: has_range,
            ..number("least", "f_ana_cell_least", Q::Real, [10.0, 1.0, 95.0])
        },
        Setting {
            when: has_range,
            ..number("most", "f_ana_cell_most", Q::Real, [40.0, 1.0, 95.0])
        },
        Setting {
            id: "steps",
            key: "f_ana_cell_steps",
            takes: Takes::Count {
                usual: 4,
                least: 2,
                most: 20,
            },
            when: has_range,
        },
        Setting {
            when: is_rods,
            ..number("slender", "f_ana_cell_slender", Q::Real, [4.0, 1.5, 10.0])
        },
        // Percent; the rest lies along Z.
        Setting {
            when: is_rods,
            ..number("lie_x", "f_ana_cell_lie_x", Q::Real, [34.0, 0.0, 100.0])
        },
        Setting {
            when: is_rods,
            ..number("lie_y", "f_ana_cell_lie_y", Q::Real, [33.0, 0.0, 100.0])
        },
        Setting {
            id: "pieces",
            key: "f_ana_cell_pieces",
            takes: Takes::Count {
                usual: 20,
                least: 4,
                most: 200,
            },
            when: is_strewn,
        },
        Setting {
            id: "seed",
            key: "f_ana_cell_seed",
            takes: Takes::Count {
                usual: 1,
                least: 1,
                most: 100_000,
            },
            when: is_strewn,
        },
        Setting {
            when: is_honeycomb,
            ..number("foil", "f_ana_cell_foil", Q::Length, [0.05, 1e-4, 1e3])
        },
        Setting {
            when: is_honeycomb,
            ..number("width", "f_ana_cell_width", Q::Length, [5.0, 1e-3, 1e5])
        },
        Setting {
            id: "doubled",
            key: "f_ana_cell_doubled",
            takes: Takes::Switch(true),
            when: is_honeycomb,
        },
        // 0: those of the box around the body.
        Setting {
            when: is_body,
            ..number("side_x", "f_ana_cell_side_x", Q::Length, [0.0, 0.0, 1e5])
        },
        Setting {
            when: is_body,
            ..number("side_y", "f_ana_cell_side_y", Q::Length, [0.0, 0.0, 1e5])
        },
        Setting {
            when: is_body,
            ..number("side_z", "f_ana_cell_side_z", Q::Length, [0.0, 0.0, 1e5])
        },
        Setting {
            when: |s| !is_honeycomb(s),
            ..number("filler", "f_ana_cell_filler", Q::Pressure, [0.0, 0.0, 1e7])
        },
        Setting {
            when: |s| !is_honeycomb(s),
            ..number(
                "filler_density",
                "f_ana_cell_filler_density",
                Q::Density,
                [0.0, 0.0, 3e4],
            )
        },
        // 0: that of the solid.
        Setting {
            when: has_filler,
            ..number(
                "filler_poisson",
                "f_ana_cell_filler_poisson",
                Q::Real,
                [0.0, 0.0, 0.499],
            )
        },
        // 1e-6/K; 0: not known, as the next one, W/(m K).
        Setting {
            when: has_filler,
            ..number(
                "filler_growth",
                "f_ana_cell_filler_growth",
                Q::Real,
                [0.0, -100.0, 1000.0],
            )
        },
        Setting {
            when: |s| !is_honeycomb(s),
            ..number(
                "filler_conductivity",
                "f_ana_cell_filler_conductivity",
                Q::Real,
                [0.0, 0.0, 1e4],
            )
        },
        Setting {
            id: "voxels",
            key: "f_ana_cell_voxels",
            takes: Takes::Count {
                usual: 24,
                least: 12,
                most: 96,
            },
            when: |s| !is_honeycomb(s),
        },
        Setting {
            id: "bands",
            key: "f_ana_cell_bands",
            takes: Takes::Switch(false),
            when: has_sides,
        },
        // Of the cell of a pattern; a body has its own.
        Setting {
            when: |s| has_bands(s) && is_pattern(s),
            ..number("side", "f_ana_cell_side", Q::Length, [5.0, 1e-3, 1e5])
        },
        Setting {
            id: "curves",
            key: "f_ana_cell_curves",
            takes: Takes::Count {
                usual: 8,
                least: 3,
                most: 24,
            },
            when: has_bands,
        },
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "constants",
            name: "f_ana_cell_constants",
            columns: &[
                ("ana_col_cell_share", Q::Real),
                ("ana_cell_density", Q::Density),
                ("ana_col_cell_young_x", Q::Pressure),
                ("ana_col_cell_young_y", Q::Pressure),
                ("ana_col_cell_young_z", Q::Pressure),
                ("ana_col_cell_poisson_yz", Q::Real),
                ("ana_col_cell_poisson_xz", Q::Real),
                ("ana_col_cell_poisson_xy", Q::Real),
                ("ana_col_cell_shear_yz", Q::Pressure),
                ("ana_col_cell_shear_xz", Q::Pressure),
                ("ana_col_cell_shear_xy", Q::Pressure),
                ("ana_col_cell_change", Q::Real),
            ],
            of_steps: false,
        },
        WARMTH,
        TableForm {
            id: "stops",
            name: "f_ana_cell_stops",
            columns: &[
                ("ana_col_cell_above", Q::Real),
                ("ana_col_cell_from", Q::Frequency),
                ("ana_col_cell_to", Q::Frequency),
                ("ana_col_cell_wide", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "young",
            name: "f_ana_cell_young",
            x: ("ana_col_cell_share", Q::Real),
            y: ("ana_axis_cell_young", Q::Pressure),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "shear",
            name: "f_ana_cell_shear",
            x: ("ana_col_cell_share", Q::Real),
            y: ("ana_axis_cell_shear", Q::Pressure),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "waves",
            name: "f_ana_cell_waves",
            x: ("ana_axis_cell_phase", Q::Real),
            y: ("ana_axis_cell_wave", Q::Frequency),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
};

/// For the lines of a table of constants, what a rise of the temperature does:
/// growth in 1e-6/K, then W/(m K). A cell that is not known is empty.
pub(super) const WARMTH: TableForm = TableForm {
    id: "warmth",
    name: "f_ana_cell_warmth",
    columns: &[
        ("ana_col_cell_share", Q::Real),
        ("ana_col_cell_growth_x", Q::Real),
        ("ana_col_cell_growth_y", Q::Real),
        ("ana_col_cell_growth_z", Q::Real),
        ("ana_col_cell_conductivity_x", Q::Real),
        ("ana_col_cell_conductivity_y", Q::Real),
        ("ana_col_cell_conductivity_z", Q::Real),
    ],
    of_steps: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("young_x", "ana_col_cell_young_x", "E along X", Q::Pressure),
        told("young_y", "ana_col_cell_young_y", "E along Y", Q::Pressure),
        told("young_z", "ana_col_cell_young_z", "E along Z", Q::Pressure),
        told("shear_yz", "ana_col_cell_shear_yz", "G in YZ", Q::Pressure),
        told("shear_xz", "ana_col_cell_shear_xz", "G in XZ", Q::Pressure),
        told("shear_xy", "ana_col_cell_shear_xy", "G in XY", Q::Pressure),
        told("density", "ana_cell_density", "Cell Density", Q::Density),
        // Percent.
        told("share", "ana_col_cell_share", "Filled Share", Q::Real),
        // The wall or the radius of a bar as a part of the cell's side.
        told("size", "ana_cell_size", "Wall over Cell", Q::Real),
        // Percent.
        told("change", "ana_cell_change", "Change by Fineness", Q::Real),
        told("of_most", "ana_cell_of_most", "Of the Stiffest", Q::Real),
        // 1e-6/K, then W/(m K).
        told(
            "growth_x",
            "ana_col_cell_growth_x",
            "Growth along X",
            Q::Real,
        ),
        told(
            "growth_y",
            "ana_col_cell_growth_y",
            "Growth along Y",
            Q::Real,
        ),
        told(
            "growth_z",
            "ana_col_cell_growth_z",
            "Growth along Z",
            Q::Real,
        ),
        told(
            "conductivity_x",
            "ana_col_cell_conductivity_x",
            "Conductivity along X",
            Q::Real,
        ),
        told(
            "conductivity_y",
            "ana_col_cell_conductivity_y",
            "Conductivity along Y",
            Q::Real,
        ),
        told(
            "conductivity_z",
            "ana_col_cell_conductivity_z",
            "Conductivity along Z",
            Q::Real,
        ),
        // Percent.
        told("doubt", "ana_cell_doubt", "Doubt by Chance", Q::Real),
        told("stop_from", "ana_cell_stop_from", "Stop from", Q::Frequency),
        told("stop_to", "ana_cell_stop_to", "Stop to", Q::Frequency),
    ],
    fields: &[],
    step: None,
};
