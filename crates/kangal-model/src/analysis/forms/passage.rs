// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blade Passage study: the flow through a wheel of equal blades, such as a fan or
//! a pump, computed in one of its passages, or through several rows of blades one behind
//! the other: head, power and efficiency over the flow (docs/design/blade-passage.md).

use super::{
    always, ChartForm, Filled, LoadForm, Moves, Setting, Settings, StudyForm, Symbol, TableForm,
    Takes,
};
use super::{Watched, BLOWING, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, Load, SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "blade_passage";
const STILL_ID: &str = "still_body";
const ROW_ID: &str = "blade_row";

/// A body that does not turn: the housing.
static STILL: LoadForm = LoadForm {
    id: STILL_ID,
    base: "Still Body",
    command: "ana_still_body",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_passage_case",
};

/// Blades that are a row of their own, before or behind those of the case.
static ROW: LoadForm = LoadForm {
    id: ROW_ID,
    base: "Blade Row",
    command: "ana_blade_row",
    faces: FacesNeeded::Some,
    settings: &[
        count("blades", "f_ana_passage_blades", [11, 3, 400]),
        // Times the speed of the case; 0: vanes that stand.
        number("part", "f_ana_row_part", Q::Real, [0.0, -20.0, 20.0]),
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_passage_case",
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

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

const fn choice(
    id: &'static str,
    key: &'static str,
    ids: &'static [&'static str],
    keys: &'static [&'static str],
    usual: usize,
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Choice { ids, keys, usual },
        when: always,
    }
}

impl Filled<StudyForm> {
    /// Does it tell the heat between a flow and the walls it passes?
    pub(in crate::analysis) fn gives_film(&self) -> bool {
        let s = &self.settings;
        self.of.id == ID && is_pressed(s) && s.is_on("warm_walls")
    }

    /// The same, set so that it does where it can.
    pub(in crate::analysis) fn giving_film(mut self) -> Self {
        if self.of.id == ID {
            let hot = self.settings.with("fluid", FAST_AIR);
            let hot = hot.and_then(|s| s.with("warm_walls", 1.0));
            self.settings = hot.unwrap_or(self.settings);
        }
        self
    }
}

/// The place of a gas that is pressed together among the fluids.
const FAST_AIR: f64 = 3.0;

/// Is it a gas that is pressed together?
fn is_pressed(s: &Settings) -> bool {
    matches!(s.chosen("fluid"), "fast_air" | "burnt_gas")
}

fn is_burnt(s: &Settings) -> bool {
    s.chosen("fluid") == "burnt_gas"
}

fn is_even(s: &Settings) -> bool {
    !is_pressed(s)
}

/// Asked for since files were saved with the others.
pub(super) const LATER: &[&str] = &["gap_cells"];

pub static PASSAGE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Blade Passage",
        family: Family::Flow,
        question: "map_ask_passage",
        command: "ana_case_passage",
        prompt: "prompt_ana_case_passage",
        basis: Basis::Own,
        loads: Some(|l: &Load| l.is_form(STILL_ID) || l.is_form(ROW_ID) || l.is_form(BLOWING.id)),
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "rise")),
            SensorKind::Form(Watched::new(ID, "efficiency")),
            SensorKind::Form(Watched::new(ID, "power")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        count("blades", "f_ana_passage_blades", [7, 3, 400]),
        choice(
            "axis",
            "f_ana_wheel_axis",
            &["x", "y", "z"],
            &["ana_toward_x", "ana_toward_y", "ana_toward_z"],
            2,
        ),
        number(
            "speed",
            "f_ana_passage_speed",
            Q::AngularVelocity,
            [1500.0, -1e6, 1e6],
        ),
        choice(
            "comes",
            "f_ana_passage_comes",
            &["from_above", "from_below"],
            &["ana_passage_from_above", "ana_passage_from_below"],
            0,
        ),
        choice(
            "leaves",
            "f_ana_passage_leaves",
            &["along", "outwards"],
            &["ana_passage_along", "ana_passage_outwards"],
            0,
        ),
        choice(
            "fluid",
            "f_ana_passage_fluid",
            &["water", "air", "own", "fast_air", "burnt_gas"],
            &[
                "ana_medium_water",
                "ana_medium_air",
                "ana_medium_own",
                "ana_passage_fast_air",
                "ana_passage_burnt_gas",
            ],
            0,
        ),
        Setting {
            when: is_burnt,
            ..choice(
                "fuel",
                "f_ana_flame_fuel",
                &["methane", "propane", "hydrogen", "kerosene"],
                &[
                    "ana_fuel_methane",
                    "ana_fuel_propane",
                    "ana_fuel_hydrogen",
                    "ana_fuel_kerosene",
                ],
                0,
            )
        },
        Setting {
            when: is_burnt,
            ..number(
                "air_ratio",
                "f_ana_flame_air_ratio",
                Q::Real,
                [3.0, 1.0, 50.0],
            )
        },
        Setting {
            when: |s| s.chosen("fluid") == "own",
            ..number(
                "density",
                "f_ana_fluid_density",
                Q::Real,
                [1000.0, 1e-3, 3e4],
            )
        },
        Setting {
            when: |s| s.chosen("fluid") == "own",
            ..number(
                "viscosity",
                "f_ana_fluid_viscosity",
                Q::Real,
                [1.0, 1e-4, 1e6],
            )
        },
        // m³/h.
        Setting {
            when: is_even,
            ..number("flow", "f_ana_passage_flow", Q::Real, [100.0, 1e-4, 1e8])
        },
        // In front, brought to rest; absolute.
        Setting {
            when: is_pressed,
            ..number(
                "total",
                "f_ana_passage_total",
                Q::Pressure,
                [0.101_325, 1e-4, 100.0],
            )
        },
        Setting {
            when: is_pressed,
            ..number(
                "warmth",
                "f_ana_passage_warmth",
                Q::Temperature,
                [293.15, 100.0, 2500.0],
            )
        },
        // Pressure behind over that in front.
        Setting {
            when: is_pressed,
            ..number("back", "f_ana_passage_back", Q::Real, [1.1, 0.02, 20.0])
        },
        Setting {
            when: |s| is_pressed(s) && s.count("points") > 1,
            ..number(
                "back_least",
                "f_ana_passage_back_least",
                Q::Real,
                [1.0, 0.02, 20.0],
            )
        },
        count("points", "f_ana_passage_points", [1, 1, 12]),
        Setting {
            when: |s| is_even(s) && s.count("points") > 1,
            ..number(
                "lowest",
                "f_ana_passage_lowest",
                Q::Real,
                [60.0, 5.0, 100.0],
            )
        },
        Setting {
            when: |s| is_even(s) && s.count("points") > 1,
            ..number(
                "highest",
                "f_ana_passage_highest",
                Q::Real,
                [130.0, 100.0, 300.0],
            )
        },
        // Lines of a map: the speed of the case and slower ones.
        count("lines", "f_ana_passage_lines", [1, 1, 10]),
        Setting {
            when: |s| s.count("lines") > 1,
            ..number(
                "slowest",
                "f_ana_passage_slowest",
                Q::Real,
                [50.0, 5.0, 99.0],
            )
        },
        number("swirl", "f_ana_passage_swirl", Q::Angle, [0.0, -1.3, 1.3]),
        // The heat of the gas on its walls needs their temperature.
        Setting {
            id: "warm_walls",
            key: "f_ana_passage_warm_walls",
            takes: Takes::Switch(false),
            when: is_pressed,
        },
        Setting {
            when: |s| is_pressed(s) && s.is_on("warm_walls"),
            ..number(
                "wall_warmth",
                "f_ana_passage_wall_warmth",
                Q::Temperature,
                [900.0, 100.0, 2500.0],
            )
        },
        Setting {
            when: |s| s.chosen("leaves") == "along",
            ..number("gap", "f_ana_passage_gap", Q::Length, [0.5, 0.0, 1000.0])
        },
        number("before", "f_ana_passage_before", Q::Real, [1.0, 0.05, 20.0]),
        Setting {
            when: |s| s.chosen("leaves") == "along",
            ..number("behind", "f_ana_passage_behind", Q::Real, [2.0, 0.05, 20.0])
        },
        Setting {
            id: "hub_goes_on",
            key: "f_ana_passage_hub",
            takes: Takes::Switch(true),
            when: always,
        },
        choice(
            "cells",
            "f_ana_flow_cells",
            &["coarse", "usual", "fine"],
            &[
                "ana_flow_cells_coarse",
                "ana_flow_cells_usual",
                "ana_flow_cells_fine",
            ],
            1,
        ),
        number("cell_size", "f_ana_cell_size", Q::Length, [0.0, 0.0, 1e4]),
        count("at_walls", "f_ana_cells_at_walls", [1, 0, 5]),
        // Twice as many halve the cells there once more.
        count("gap_cells", "f_ana_passage_gap_cells", [4, 2, 16]),
    ],
    list: None,
    joints: false,
    loads: &[&STILL, &ROW],
    fields: &[],
    tables: &[
        TableForm {
            id: "rows",
            name: "f_ana_passage_rows",
            columns: &[
                ("ana_col_row", Q::Real),
                ("ana_col_row_blades", Q::Real),
                ("ana_col_map_speed", Q::AngularVelocity),
                ("ana_passage_power", Q::Power),
                ("ana_passage_rise", Q::SoundPressure),
                ("ana_passage_efficiency", Q::Real),
                ("ana_passage_leaves_at", Q::Angle),
            ],
            of_steps: false,
        },
        // In the order and the units in which the maps of the network are typed.
        TableForm {
            id: "map",
            name: "f_ana_passage_map",
            columns: &[
                ("ana_col_map_speed", Q::AngularVelocity),
                ("ana_passage_mass", Q::Real),
                ("ana_col_map_ratio", Q::Real),
                ("ana_col_map_efficiency", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "points",
            name: "f_ana_passage_table",
            columns: &[
                ("ana_col_passage_flow", Q::Real),
                ("ana_passage_rise", Q::SoundPressure),
                ("ana_passage_head", Q::Real),
                ("ana_passage_power", Q::Power),
                ("ana_passage_efficiency", Q::Real),
                ("ana_passage_leaves_at", Q::Angle),
            ],
            of_steps: true,
        },
        TableForm {
            id: "shares",
            name: "f_ana_passage_shares",
            columns: &[
                ("ana_col_row", Q::Real),
                ("ana_col_share", Q::Real),
                ("ana_col_radius_before", Q::Length),
                ("ana_col_radius_behind", Q::Length),
                ("ana_col_total_before", Q::SoundPressure),
                ("ana_col_total_behind", Q::SoundPressure),
                ("ana_col_warm_before", Q::Temperature),
                ("ana_col_warm_behind", Q::Temperature),
                ("ana_col_angle_before", Q::Angle),
                ("ana_col_angle_behind", Q::Angle),
                ("ana_col_turned_before", Q::Real),
                ("ana_col_turned_behind", Q::Real),
                ("ana_col_slows", Q::Real),
                ("ana_col_row_loss", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "holes",
            name: "f_ana_passage_holes",
            columns: &[
                ("ana_blowing_wall", Q::Real),
                ("ana_col_holes", Q::Real),
                ("ana_passage_mass", Q::Real),
                ("ana_col_blowing", Q::Real),
                ("ana_col_push", Q::Real),
                ("ana_col_slot", Q::Length),
                ("ana_col_hole_cells", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "rises",
            name: "f_ana_passage_rises",
            x: ("ana_col_passage_flow", Q::Real),
            y: ("ana_passage_rise", Q::SoundPressure),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "efficiencies",
            name: "f_ana_passage_efficiencies",
            x: ("ana_col_passage_flow", Q::Real),
            y: ("ana_passage_efficiency", Q::Real),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "map",
            name: "f_ana_passage_map",
            x: ("ana_passage_mass", Q::Real),
            y: ("ana_col_map_ratio", Q::Real),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "round_blade",
            name: "f_ana_passage_round_blade",
            x: ("ana_col_along_blade", Q::Real),
            y: ("ana_col_blade_pressure", Q::Real),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "round_blade_mach",
            name: "f_ana_passage_round_blade_mach",
            x: ("ana_col_along_blade", Q::Real),
            y: ("ana_col_blade_mach", Q::Real),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
};

/// At the flow the study names. Pa stand in the unit of a sound.
static GIVES: Gives = Gives {
    numbers: &[
        told("rise", "ana_passage_rise", "Total Rise", Q::SoundPressure),
        told(
            "rise_static",
            "ana_passage_rise_static",
            "Static Rise",
            Q::SoundPressure,
        ),
        // m.
        told("head", "ana_passage_head", "Head", Q::Real),
        told("power", "ana_passage_power", "Power of the Wheel", Q::Power),
        told("torque", "ana_passage_torque", "Torque", Q::Moment),
        // Percent.
        told(
            "efficiency",
            "ana_passage_efficiency",
            "Efficiency",
            Q::Real,
        ),
        told(
            "leaves_at",
            "ana_passage_leaves_at",
            "Swirl Behind",
            Q::Angle,
        ),
        told("thrust", "ana_passage_thrust", "Thrust", Q::Force),
        told(
            "tip_speed",
            "ana_passage_tip_speed",
            "Tip Speed",
            Q::Velocity,
        ),
        // Percent; of the power found again in what leaves.
        told(
            "found_again",
            "ana_passage_found_again",
            "Power Found Again",
            Q::Real,
        ),
        // Of a gas that is pressed together; kg/s.
        told("mass", "ana_passage_mass", "Mass Flow", Q::Real),
        told("ratio", "ana_passage_ratio", "Pressure Ratio", Q::Real),
        told(
            "warmer",
            "ana_passage_warmer",
            "Warmer Behind",
            Q::TemperatureDifference,
        ),
        // From the walls into the gas; below 0 the gas warms them.
        told("heat", "ana_passage_heat", "Heat of the Walls", Q::Power),
        // Of a liquid, or a gas far below the speed of sound; by the diameter and turns a second.
        told(
            "power_number",
            "ana_passage_power_number",
            "Power Number",
            Q::Real,
        ),
        told(
            "flow_number",
            "ana_passage_flow_number",
            "Flow Number",
            Q::Real,
        ),
    ],
    fields: &[
        Shown::Speed,
        Shown::Mach,
        Shown::FlowPressure,
        Shown::WallShear,
        Shown::Temperature,
        Shown::HeatFlux,
        Shown::Film,
    ],
    // m³/h.
    step: Some(("ana_col_passage_flow", Q::Real)),
};
