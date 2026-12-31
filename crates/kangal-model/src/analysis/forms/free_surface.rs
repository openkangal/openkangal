// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free Surface study: a liquid and the gas above it in the hollow of the parts, computed in
//! cells over time (docs/design/flow-two-fluids.md). The Splashing study follows parcels
//! instead: it takes walls that move against each other, this one knows the gas, the pressure
//! and the tension of the surface.

use super::particles::{count, number, LONGEST, START, STOP};
use super::{always, ChartForm, FieldForm, FieldId, LoadForm, Moves, Setting, Settings, StudyForm};
use super::{Symbol, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, Load, SensorKind, Shown, StudyKind};
use crate::units::Quantity as Q;

const ID: &str = "free_surface";
/// The names of its own loads in files.
pub const FREE_INLET: &str = "free_inlet";
pub const FREE_OPENING: &str = "free_opening";
pub const LIQUID_BODY: &str = "liquid_body";
pub const FREE_LEVEL: &str = "free_level";
/// Asked for since files were saved with this form.
const LATER: &[&str] = &["shut"];

static INLET: LoadForm = LoadForm {
    id: FREE_INLET,
    base: "Liquid Inlet",
    command: "ana_free_inlet",
    faces: FacesNeeded::Some,
    settings: &[
        // l/min; below 0 it is drawn out.
        number("volume", "f_ana_free_volume", Q::Real, [10.0, -1e7, 1e7]),
        START,
        STOP,
    ],
    idle_without: &["volume"],
    symbol: Symbol::Into,
    no_study: "err_ana_no_free_case",
};

static OPENING: LoadForm = LoadForm {
    id: FREE_OPENING,
    base: "Open Mouth",
    command: "ana_free_opening",
    faces: FacesNeeded::Some,
    settings: &[number(
        "pressure",
        "f_ana_free_pressure",
        Q::Pressure,
        [0.0, -10.0, 100.0],
    )],
    idle_without: &[],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_free_case",
};

static BODY: LoadForm = LoadForm {
    id: LIQUID_BODY,
    base: "Liquid Body",
    command: "ana_liquid_body",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_free_case",
};

fn has_waves(s: &Settings) -> bool {
    s.is_on("waves")
}

static LEVEL: LoadForm = LoadForm {
    id: FREE_LEVEL,
    base: "Water Level",
    command: "ana_free_level",
    faces: FacesNeeded::Some,
    settings: &[
        // Over the lowest place of the room.
        number("height", "f_ana_free_level", Q::Length, [50.0, 1e-3, 1e6]),
        Setting {
            id: "swallows",
            key: "f_ana_free_swallows",
            takes: Takes::Switch(true),
            when: always,
        },
        Setting {
            id: "waves",
            key: "f_ana_free_waves",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            when: has_waves,
            ..number(
                "crest",
                "f_ana_free_wave_height",
                Q::Length,
                [5.0, 1e-6, 1e5],
            )
        },
        Setting {
            when: has_waves,
            ..number(
                "period",
                "f_ana_free_wave_period",
                Q::Time,
                [1.0, 1e-4, 1e4],
            )
        },
    ],
    idle_without: &[],
    symbol: Symbol::Into,
    no_study: "err_ana_no_free_case",
};

/// On the surface; the walls have none.
pub static SURFACE_SPEED: FieldForm = FieldForm {
    id: "surface_speed",
    name: "ana_surface_speed",
    quantity: Q::Velocity,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};
/// On the walls; the surface has none.
pub static HIGHEST_PRESSURE: FieldForm = FieldForm {
    id: "highest_pressure",
    name: "ana_free_hardest",
    quantity: Q::Pressure,
    is_size: false,
    is_directed: false,
    small_is_bad: false,
};

fn is_shaken(s: &Settings) -> bool {
    s.chosen("moves") == "shaken"
}

fn is_pushed(s: &Settings) -> bool {
    s.chosen("moves") == "pushed"
}

fn is_tense(s: &Settings) -> bool {
    s.is_on("tension")
}

pub static FREE_SURFACE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Free Surface",
        family: Family::Flow,
        question: "map_ask_free_surface",
        command: "ana_case_free_surface",
        prompt: "prompt_ana_case_free_surface",
        basis: Basis::Own,
        loads: Some(|l| matches!(l, Load::Acceleration(_))),
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        over_time: true,
        sensors: &[
            SensorKind::Form(Watched::new(ID, "highest")),
            SensorKind::Form(Watched::new(ID, "largest_force")),
            SensorKind::Form(Watched::new(ID, "hardest_push")),
            SensorKind::Form(Watched::new(ID, "inside")),
        ],
        first_sensors: 2,
        settings: |kind| match kind {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        ..PLAIN
    },
    settings: &[
        number(
            "density",
            "f_ana_liquid_density",
            Q::Density,
            [998.0, 1.0, 25_000.0],
        ),
        number(
            "viscosity",
            "f_ana_liquid_viscosity",
            Q::Real,
            [1.0, 0.0, 1e7],
        ),
        number(
            "gas_density",
            "f_ana_free_gas_density",
            Q::Density,
            [1.2, 1e-2, 1000.0],
        ),
        number(
            "gas_viscosity",
            "f_ana_free_gas_viscosity",
            Q::Real,
            [0.018, 0.0, 1e5],
        ),
        number("filled", "f_ana_free_filled", Q::Real, [50.0, 0.0, 100.0]),
        Setting {
            id: "is_room",
            key: "f_ana_free_is_room",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            id: "moves",
            key: "f_ana_free_moves",
            takes: Takes::Choice {
                ids: &["stands", "shaken", "pushed"],
                keys: &["ana_free_stands", "ana_free_shaken", "ana_free_pushed"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "along",
            key: "f_ana_moving_along",
            takes: Takes::Choice {
                ids: &["x", "y", "z"],
                keys: &["ana_moving_x", "ana_moving_y", "ana_moving_z"],
                usual: 0,
            },
            when: |s| is_shaken(s) || is_pushed(s),
        },
        Setting {
            when: is_shaken,
            ..number("way", "f_ana_moving_way", Q::Length, [5.0, 0.0, 1e4])
        },
        Setting {
            when: is_shaken,
            ..number(
                "frequency",
                "f_ana_moving_frequency",
                Q::Frequency,
                [1.0, 0.0, 1000.0],
            )
        },
        // m/s²; against the axis when it is below 0.
        Setting {
            when: is_pushed,
            ..number("push", "f_ana_free_push", Q::Real, [3.0, -1e4, 1e4])
        },
        Setting {
            when: is_pushed,
            ..number("lasts", "f_ana_free_lasts", Q::Time, [1.0, 1e-6, LONGEST])
        },
        Setting {
            id: "sticks",
            key: "f_ana_liquid_sticks",
            takes: Takes::Switch(true),
            when: always,
        },
        Setting {
            id: "tension",
            key: "f_ana_free_tension",
            takes: Takes::Switch(false),
            when: always,
        },
        // How gas gives way that no way out is left to.
        Setting {
            id: "shut",
            key: "f_ana_free_shut",
            takes: Takes::Choice {
                ids: &["keeps", "quick", "slow"],
                keys: &[
                    "ana_free_shut_keeps",
                    "ana_free_shut_quick",
                    "ana_free_shut_slow",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: |s| s.chosen("shut") != "keeps",
            ..number(
                "around",
                "f_ana_free_around",
                Q::Pressure,
                [0.101_325, 1e-6, 1000.0],
            )
        },
        // mN/m.
        Setting {
            when: is_tense,
            ..number("strength", "f_ana_free_strength", Q::Real, [72.8, 0.0, 1e4])
        },
        Setting {
            when: is_tense,
            ..number(
                "angle",
                "f_ana_free_angle",
                Q::Angle,
                [std::f64::consts::FRAC_PI_3, 0.0, std::f64::consts::PI],
            )
        },
        Setting {
            id: "cells",
            key: "f_ana_flow_cells",
            takes: Takes::Choice {
                ids: &["coarse", "usual", "fine"],
                keys: &[
                    "ana_flow_cells_coarse",
                    "ana_flow_cells_usual",
                    "ana_flow_cells_fine",
                ],
                usual: 1,
            },
            when: |s| s.get("cell_size") == 0.0,
        },
        number("cell_size", "f_ana_cell_size", Q::Length, [0.0, 0.0, 1e4]),
        count("at_walls", "f_ana_cells_at_walls", [0, 0, 3]),
        number(
            "time",
            "f_ana_particles_time",
            Q::Time,
            [1.0, 1e-6, LONGEST],
        ),
        count("pictures", "f_ana_particles_pictures", [40, 2, 400]),
    ],
    list: None,
    joints: false,
    loads: &[&INLET, &OPENING, &BODY, &LEVEL],
    fields: &[&SURFACE_SPEED, &HIGHEST_PRESSURE],
    tables: &[TableForm {
        id: "parts",
        name: "f_ana_particles_parts",
        columns: &[
            ("ana_rep_name", Q::Real),
            ("ana_col_push_x", Q::Force),
            ("ana_col_push_y", Q::Force),
            ("ana_col_push_z", Q::Force),
            ("ana_largest_push", Q::Force),
        ],
        of_steps: false,
    }],
    charts: &[
        ChartForm {
            id: "height",
            name: "f_ana_liquid_height_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_free_height", Q::Length),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "middle",
            name: "f_ana_free_middle_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_free_middle", Q::Length),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "force",
            name: "f_ana_particles_force_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_push", Q::Force),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "pockets",
            name: "f_ana_free_pocket_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_free_pocket", Q::Pressure),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "mass",
            name: "f_ana_liquid_mass_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_mass", Q::Mass),
            logarithmic: [false, false],
        },
    ],
    moves: Moves::TrueSize,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("highest", "ana_liquid_highest", "Highest Splash", Q::Length),
        told("fastest", "ana_liquid_fastest", "Fastest Flow", Q::Velocity),
        told(
            "hardest_push",
            "ana_free_hardest",
            "Highest Pressure",
            Q::Pressure,
        ),
        told(
            "largest_force",
            "ana_largest_push",
            "Largest Force",
            Q::Force,
        ),
        told("inside", "ana_liquid_inside", "Mass Inside", Q::Mass),
        // Over that around.
        told(
            "pocket",
            "ana_free_pocket",
            "Pressure of Shut Gas",
            Q::Pressure,
        ),
        // Percent of the room at the end.
        told("filled", "ana_free_filled_end", "Filled", Q::Real),
        // 1/s, by the middle of the liquid.
        told(
            "sways",
            "ana_free_sways",
            "Sway of the Liquid",
            Q::Frequency,
        ),
        // Parts in a million.
        told("lost", "ana_free_lost", "Liquid Lost", Q::Real),
    ],
    fields: &[
        Shown::Form(FieldId(&SURFACE_SPEED)),
        Shown::Form(FieldId(&HIGHEST_PRESSURE)),
        Shown::FlowPressure,
        Shown::Share,
        Shown::Speed,
        Shown::WallShear,
    ],
    step: Some(("ana_axis_particles_time", Q::Time)),
};

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;

    /// A study saved before gas could give way computes as it did, and is not out of date.
    #[test]
    fn gas_keeps_its_volume_unless_it_is_asked_to_give_way() {
        let usual = Filled::usual(&FREE_SURFACE);
        assert_eq!(usual.settings.chosen("shut"), "keeps");
        let stamp = |f: Filled<StudyForm>| (FREE_SURFACE.kind.settings)(StudyKind::Form(f));
        assert!(!stamp(usual).contains("shut") && !stamp(usual).contains("around"));
        let quick = usual.with("shut", 1.0).unwrap();
        assert!(stamp(quick).contains("shut 1") && stamp(quick).contains("around"));
    }
}
