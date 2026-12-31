// SPDX-License-Identifier: AGPL-3.0-or-later
//! What faces do to a wave, and what bodies are for one when their material
//! does not say it.

use super::super::{LoadForm, Setting, Settings, Symbol};
use super::{choice, number, Q};
use crate::analysis::FacesNeeded;

const NO_STUDY: &str = "err_ana_no_wave_case";

fn is_metal(s: &Settings) -> bool {
    s.chosen("kind") == "metal"
}

fn is_foil(s: &Settings) -> bool {
    s.chosen("kind") == "foil"
}

fn conducts(s: &Settings) -> bool {
    is_metal(s) || is_foil(s)
}

fn has_coat(s: &Settings) -> bool {
    is_metal(s) && s.get("coat") > 0.0
}

fn has_balls(s: &Settings) -> bool {
    is_metal(s) && s.chosen("rough") == "balls"
}

fn has_parts(s: &Settings) -> bool {
    s.chosen("kind") == "parts"
}

const fn when(when: fn(&Settings) -> bool, own: Setting) -> Setting {
    Setting { when, ..own }
}

/// ohm mm²/m, as in the material window.
const RESISTIVITIES: [f64; 3] = [0.0172, 1e-9, 1000.0];

/// What a face is for a wave, in the place of what its bodies say.
pub static WAVE_WALL: LoadForm = LoadForm {
    id: "wave_wall",
    base: "Wave Wall",
    command: "ana_wave_wall",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "kind",
            "f_ana_wave_wall_kind",
            &[
                "perfect", "metal", "along", "open", "sheet", "foil", "parts",
            ],
            &[
                "ana_wave_wall_perfect",
                "ana_wave_wall_metal",
                "ana_wave_wall_along",
                "ana_wave_wall_open",
                "ana_wave_wall_sheet",
                "ana_wave_wall_foil",
                "ana_wave_wall_parts",
            ],
        ),
        when(
            conducts,
            number(
                "resistivity",
                "f_ana_wave_wall_resistivity",
                Q::Real,
                RESISTIVITIES,
            ),
        ),
        when(
            conducts,
            number(
                "permeability",
                "f_ana_wave_wall_permeability",
                Q::Real,
                [1.0, 0.1, 1e6],
            ),
        ),
        when(
            is_foil,
            number(
                "thickness",
                "f_ana_wave_wall_thickness",
                Q::Length,
                [1e-4, 1e-7, 10.0],
            ),
        ),
        when(
            is_metal,
            choice(
                "rough",
                "f_ana_wave_wall_rough",
                &["times", "height", "balls"],
                &[
                    "ana_wave_wall_rough_times",
                    "ana_wave_wall_rough_height",
                    "ana_wave_wall_rough_balls",
                ],
            ),
        ),
        when(
            |s| is_metal(s) && s.chosen("rough") == "times",
            number(
                "roughness",
                "f_ana_wave_wall_roughness",
                Q::Real,
                [1.0, 1.0, 10.0],
            ),
        ),
        when(
            |s| is_metal(s) && s.chosen("rough") == "height",
            number(
                "height",
                "f_ana_wave_wall_height",
                Q::Length,
                [1e-3, 0.0, 1.0],
            ),
        ),
        when(
            has_balls,
            number("ball", "f_ana_wave_wall_ball", Q::Length, [5e-4, 1e-6, 1.0]),
        ),
        when(
            has_balls,
            number("balls", "f_ana_wave_wall_balls", Q::Real, [2.0, 0.0, 100.0]),
        ),
        when(
            is_metal,
            number("coat", "f_ana_wave_wall_coat", Q::Length, [0.0, 0.0, 10.0]),
        ),
        when(
            has_coat,
            number(
                "coat_resistivity",
                "f_ana_wave_wall_coat_resistivity",
                Q::Real,
                RESISTIVITIES,
            ),
        ),
        when(
            has_coat,
            number(
                "coat_permeability",
                "f_ana_wave_wall_coat_permeability",
                Q::Real,
                [1.0, 0.1, 1e6],
            ),
        ),
        when(
            |s| s.chosen("kind") == "sheet",
            number(
                "square",
                "f_ana_wave_wall_square",
                Q::Resistance,
                [100.0, 1e-6, 1e9],
            ),
        ),
        // What is 0 is not there.
        when(
            has_parts,
            number(
                "part_resistance",
                "f_ana_wave_wall_part_resistance",
                Q::Resistance,
                [50.0, 0.0, 1e12],
            ),
        ),
        when(
            has_parts,
            number(
                "part_inductance",
                "f_ana_wave_wall_part_inductance",
                Q::Inductance,
                [0.0, 0.0, 1e9],
            ),
        ),
        when(
            has_parts,
            number(
                "part_capacitance",
                "f_ana_wave_wall_part_capacitance",
                Q::Capacitance,
                [0.0, 0.0, 1e12],
            ),
        ),
        when(
            has_parts,
            choice(
                "joined",
                "f_ana_wave_wall_joined",
                &["beside", "row"],
                &["ana_wave_wall_beside", "ana_wave_wall_row"],
            ),
        ),
        when(
            has_parts,
            number(
                "length",
                "f_ana_wave_wall_length",
                Q::Length,
                [1.0, 1e-6, 1e4],
            ),
        ),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: NO_STUDY,
};

fn is_given(s: &Settings) -> bool {
    matches!(s.chosen("law"), "fixed" | "board")
}

fn relaxes(s: &Settings) -> bool {
    s.chosen("law") == "relaxing"
}

/// What a body is for a wave, by the frequency and the direction; what is 0
/// stays as in its material, or as along X.
pub static WAVE_MATERIAL: LoadForm = LoadForm {
    id: "wave_material",
    base: "Wave Material",
    command: "ana_wave_material",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "law",
            "f_ana_wave_material_law",
            &["fixed", "board", "relaxing", "water"],
            &[
                "ana_wave_material_fixed",
                "ana_wave_material_board",
                "ana_wave_material_relaxing",
                "ana_wave_material_water",
            ],
        ),
        when(
            is_given,
            number(
                "permittivity",
                "f_ana_wave_material_permittivity",
                Q::Real,
                [0.0, 0.0, 1e5],
            ),
        ),
        when(
            is_given,
            number(
                "loss",
                "f_ana_wave_material_loss",
                Q::Real,
                [0.0, 0.0, 10.0],
            ),
        ),
        when(
            |s| s.chosen("law") == "board",
            number(
                "at",
                "f_ana_wave_material_at",
                Q::WaveFrequency,
                [1.0, 1e-3, 500.0],
            ),
        ),
        when(
            relaxes,
            number(
                "steady",
                "f_ana_wave_material_steady",
                Q::Real,
                [80.0, 1.0, 1e5],
            ),
        ),
        when(
            relaxes,
            number("end", "f_ana_wave_material_end", Q::Real, [5.0, 1.0, 1e5]),
        ),
        when(
            relaxes,
            number(
                "turning",
                "f_ana_wave_material_turning",
                Q::WaveFrequency,
                [20.0, 1e-6, 1e5],
            ),
        ),
        when(
            |s| s.chosen("law") != "water",
            number(
                "permittivity_y",
                "f_ana_wave_material_y",
                Q::Real,
                [0.0, 0.0, 1e5],
            ),
        ),
        when(
            |s| s.chosen("law") != "water",
            number(
                "permittivity_z",
                "f_ana_wave_material_z",
                Q::Real,
                [0.0, 0.0, 1e5],
            ),
        ),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: NO_STUDY,
};
