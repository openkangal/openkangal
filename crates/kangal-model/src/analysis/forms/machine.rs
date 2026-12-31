// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electric Machine study: a motor or generator with magnets, computed in its
//! section while the rotor turns: voltage, torque, cogging, losses, and on
//! wish its whole range (docs/design/machines.md).

use super::magnetic::MAGNET;
use super::room::{choice, number};
use super::{always, ChartForm, FieldForm, FieldId, LoadForm, Moves, Setting, Settings};
use super::{StudyForm, Symbol, TableForm, Takes, Watched, PLAIN};
use crate::analysis::conditions::Load;
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use crate::material::Material;
use crate::units::Quantity as Q;
use kangal_matdata::{Family as Of, Needs, StudyKind as Needing, ROOM_TEMPERATURE};

const ID: &str = "electric_machine";
pub(super) const PHASE_ID: &str = "machine_phase";
/// A.
const HIGHEST: f64 = 1e6;

pub(super) const fn count(
    id: &'static str,
    key: &'static str,
    [usual, least, most]: [u32; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

/// The phase of conductors, for windings that do not follow the star of the
/// slots.
pub(super) static PHASE: LoadForm = LoadForm {
    id: PHASE_ID,
    base: "Phase",
    command: "ana_machine_phase",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "phase",
            "f_ana_machine_phase",
            &["a", "b", "c"],
            &["ana_machine_a", "ana_machine_b", "ana_machine_c"],
        ),
        choice(
            "way",
            "f_ana_machine_way",
            &["up", "down"],
            &["ana_machine_up", "ana_machine_down"],
        ),
        number("turns", "f_ana_machine_turns", Q::Real, [10.0, 1e-3, 1e5]),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_machine_case",
};

pub(super) static FLUX: FieldForm = FieldForm {
    id: "machine_flux",
    name: "ana_field_flux",
    quantity: Q::FluxDensity,
    is_size: true,
    is_directed: true,
    small_is_bad: false,
};

/// A metal could be iron: it has to say how it answers a field.
pub(super) fn has_values(m: &Material) -> bool {
    let data = m.full_data();
    data.family != Of::Metal
        || data.magnetization_at(ROOM_TEMPERATURE).is_ok()
        || data.permeability_at(ROOM_TEMPERATURE).is_ok()
}

fn is_ranged(s: &Settings) -> bool {
    s.is_on("range")
}

fn is_switched(s: &Settings) -> bool {
    s.is_on("switched")
}

fn is_supplied(s: &Settings) -> bool {
    is_ranged(s) || is_switched(s)
}

fn is_slanted(s: &Settings) -> bool {
    s.get("slant") != 0.0
}

pub(super) fn has_losses(s: &Settings) -> bool {
    s.is_on("iron_heat")
}

pub(super) const fn line_chart(
    id: &'static str,
    name: &'static str,
    x: (&'static str, Q),
    y: (&'static str, Q),
) -> ChartForm {
    ChartForm {
        id,
        name,
        x,
        y,
        logarithmic: [false; 2],
    }
}

const SPEED: (&str, Q) = ("ana_axis_machine_speed", Q::AngularVelocity);
const TORQUE: (&str, Q) = ("ana_axis_machine_torque", Q::Moment);

pub static MACHINE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Electric Machine",
        family: Family::Electric,
        question: "map_ask_machine",
        command: "ana_case_machine",
        prompt: "prompt_ana_case_machine",
        basis: Basis::Own,
        loads: Some(|l: &Load| l.is_form(PHASE_ID) || l.is_form(MAGNET.id)),
        has_values,
        needing: |_| Some(Needs::of(Needing::Magnetostatic)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "torque")),
            SensorKind::Form(Watched::new(ID, "efficiency")),
            SensorKind::Form(Watched::new(ID, "voltage")),
            SensorKind::Form(Watched::new(ID, "ripple")),
            SensorKind::Form(Watched::new(ID, "cogging")),
            SensorKind::Form(Watched::new(ID, "heat")),
            SensorKind::Form(Watched::new(ID, "coercivity_used")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        count("pairs", "f_ana_machine_pairs", [4, 1, 100]),
        choice(
            "axis",
            "f_ana_machine_axis",
            &["found", "x", "y", "z"],
            &[
                "ana_machine_axis_found",
                "ana_toward_x",
                "ana_toward_y",
                "ana_toward_z",
            ],
        ),
        number("off", "f_ana_machine_off", Q::Length, [0.0, -1e4, 1e4]),
        count("drawn", "f_ana_machine_drawn", [1, 1, 200]),
        choice(
            "magnets",
            "f_ana_machine_magnets",
            &["parallel", "round", "across", "along"],
            &[
                "ana_machine_parallel",
                "ana_machine_round",
                "ana_machine_across",
                "ana_machine_along",
            ],
        ),
        number(
            "in_slot",
            "f_ana_machine_in_slot",
            Q::Real,
            [20.0, 1e-3, 1e5],
        ),
        choice(
            "layers",
            "f_ana_machine_layers",
            &["two", "one"],
            &["ana_machine_two_layers", "ana_machine_one_layer"],
        ),
        // 0: that of a pole.
        count("span", "f_ana_machine_span", [0, 0, 500]),
        count("paths", "f_ana_machine_paths", [1, 1, 100]),
        number("filled", "f_ana_machine_filled", Q::Real, [0.45, 0.01, 1.0]),
        // 0: by the way from slot to slot.
        number("end", "f_ana_machine_end", Q::Length, [0.0, 0.0, 1e4]),
        choice(
            "joined",
            "f_ana_machine_joined",
            &["star", "delta"],
            &["ana_machine_star", "ana_machine_delta"],
        ),
        number(
            "current",
            "f_ana_machine_current",
            Q::Current,
            [10.0, 0.0, HIGHEST],
        ),
        number(
            "advance",
            "f_ana_machine_advance",
            Q::Angle,
            [0.0, -std::f64::consts::PI, std::f64::consts::PI],
        ),
        number(
            "speed",
            "f_ana_machine_speed",
            Q::AngularVelocity,
            [1500.0, 0.0, 1e6],
        ),
        // 0: as drawn.
        number("long", "f_ana_machine_long", Q::Length, [0.0, 0.0, 1e5]),
        number(
            "stacked",
            "f_ana_machine_stacked",
            Q::Real,
            [0.97, 0.5, 1.0],
        ),
        Setting {
            id: "iron_heat",
            key: "f_ana_machine_iron_heat",
            takes: Takes::Switch(true),
            when: always,
        },
        // Both 0: from the name of the steel.
        Setting {
            when: has_losses,
            ..number("loss", "f_ana_machine_loss", Q::Real, [0.0, 0.0, 100.0])
        },
        Setting {
            when: has_losses,
            ..number("sheet", "f_ana_machine_sheet", Q::Length, [0.0, 0.0, 5.0])
        },
        // 0: not known, and nothing is added.
        Setting {
            when: has_losses,
            ..number(
                "cut_loss",
                "f_ana_machine_cut_loss",
                Q::Real,
                [0.0, 0.0, 20.0],
            )
        },
        Setting {
            when: |s| has_losses(s) && s.get("cut_loss") > 0.0,
            ..number(
                "cut_depth",
                "f_ana_machine_cut_depth",
                Q::Length,
                [3.75, 0.01, 100.0],
            )
        },
        number("size", "f_ana_machine_size", Q::Length, [0.0, 0.0, 1e3]),
        count("steps", "f_ana_machine_steps", [30, 6, 180]),
        Setting {
            id: "range",
            key: "f_ana_machine_range",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            when: is_supplied,
            ..number(
                "supply",
                "f_ana_machine_supply",
                Q::Voltage,
                [300.0, 0.1, 1e6],
            )
        },
        // 0: the current above.
        Setting {
            when: is_ranged,
            ..number(
                "most_current",
                "f_ana_machine_most_current",
                Q::Current,
                [0.0, 0.0, HIGHEST],
            )
        },
        // 0: three times the speed above.
        Setting {
            when: is_ranged,
            ..number(
                "fastest",
                "f_ana_machine_fastest",
                Q::AngularVelocity,
                [0.0, 0.0, 1e6],
            )
        },
        // Over the length of the iron.
        number(
            "slant",
            "f_ana_machine_slant",
            Q::Angle,
            [0.0, -std::f64::consts::PI, std::f64::consts::PI],
        ),
        Setting {
            when: is_slanted,
            ..count("slices", "f_ana_machine_slices", [5, 2, 25])
        },
        number("aside", "f_ana_machine_aside", Q::Length, [0.0, 0.0, 1e3]),
        Setting {
            id: "switched",
            key: "f_ana_machine_switched",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            when: is_switched,
            ..number(
                "switching",
                "f_ana_machine_switching",
                Q::Frequency,
                [8000.0, 1.0, 1e7],
            )
        },
    ],
    list: None,
    joints: false,
    loads: &[&PHASE, &MAGNET],
    fields: &[&FLUX],
    tables: &[
        TableForm {
            id: "windings",
            name: "f_ana_machine_winding_table",
            columns: &[
                ("ana_col_machine_slot", Q::Real),
                ("ana_col_machine_begins", Q::Real),
                ("ana_col_machine_ends", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "losses",
            name: "f_ana_machine_loss_table",
            columns: &[
                ("ana_col_machine_where", Q::Real),
                ("ana_col_loss", Q::Power),
            ],
            of_steps: false,
        },
        TableForm {
            id: "limits",
            name: "f_ana_machine_limit_table",
            columns: &[
                ("ana_col_machine_speed", Q::AngularVelocity),
                ("ana_col_machine_torque", Q::Moment),
                ("ana_col_machine_power", Q::Power),
                ("ana_col_machine_current", Q::Current),
                ("ana_col_machine_advance", Q::Angle),
                ("ana_col_machine_voltage", Q::Voltage),
                ("ana_col_machine_efficiency", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "efficiencies",
            name: "f_ana_machine_efficiency_table",
            columns: &[
                ("ana_col_machine_speed", Q::AngularVelocity),
                ("ana_col_machine_torque", Q::Moment),
                ("ana_col_machine_efficiency", Q::Real),
                ("ana_col_machine_copper", Q::Power),
                ("ana_col_machine_iron", Q::Power),
                ("ana_col_machine_factor", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "pushes",
            name: "f_ana_machine_push_table",
            columns: &[
                ("ana_col_machine_order", Q::Real),
                ("ana_col_machine_hertz", Q::Frequency),
                ("ana_col_machine_push", Q::Pressure),
            ],
            of_steps: false,
        },
        TableForm {
            id: "teeth",
            name: "f_ana_machine_tooth_table",
            columns: &[
                ("ana_col_machine_tooth", Q::Real),
                ("ana_col_machine_hertz", Q::Frequency),
                ("ana_col_machine_outwards", Q::Force),
                ("ana_col_machine_phase_of", Q::Angle),
                ("ana_col_machine_aside", Q::Force),
                ("ana_col_machine_phase_of", Q::Angle),
                ("ana_col_machine_tilts", Q::Moment),
                ("ana_col_machine_phase_of", Q::Angle),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        line_chart(
            "voltage",
            "f_ana_machine_voltage_chart",
            ("ana_axis_machine_period", Q::Angle),
            ("ana_axis_machine_voltage", Q::Voltage),
        ),
        line_chart(
            "torque",
            "f_ana_machine_torque_chart",
            ("ana_axis_machine_period", Q::Angle),
            TORQUE,
        ),
        line_chart(
            "cogging",
            "f_ana_machine_cogging_chart",
            ("ana_axis_machine_rotor", Q::Angle),
            TORQUE,
        ),
        line_chart(
            "advances",
            "f_ana_machine_advance_chart",
            ("ana_axis_machine_advance", Q::Angle),
            TORQUE,
        ),
        line_chart("limits", "f_ana_machine_limit_chart", SPEED, TORQUE),
        line_chart(
            "efficiencies",
            "f_ana_machine_efficiency_chart",
            SPEED,
            ("ana_axis_machine_efficiency", Q::Real),
        ),
        line_chart(
            "switched",
            "f_ana_machine_switched_chart",
            ("ana_axis_machine_period", Q::Angle),
            ("ana_axis_machine_current", Q::Current),
        ),
    ],
    moves: Moves::TrueSize,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("torque", "ana_machine_torque", "Torque", Q::Moment),
        told("power", "ana_machine_power", "Power at the Shaft", Q::Power),
        told(
            "efficiency",
            "ana_machine_efficiency",
            "Efficiency",
            Q::Real,
        ),
        told("ripple", "ana_machine_ripple", "Torque Ripple", Q::Real),
        told(
            "cogging",
            "ana_machine_cogging",
            "Cogging Torque",
            Q::Moment,
        ),
        told("voltage", "ana_machine_voltage", "Voltage", Q::Voltage),
        told(
            "back_voltage",
            "ana_machine_back_voltage",
            "Voltage without Current",
            Q::Voltage,
        ),
        told(
            "distortion",
            "ana_machine_distortion",
            "Distortion of the Voltage",
            Q::Real,
        ),
        told(
            "linkage",
            "ana_machine_linkage",
            "Flux of the Magnets",
            Q::MagneticFlux,
        ),
        told("factor", "ana_machine_factor", "Winding Factor", Q::Real),
        told(
            "resistance",
            "ana_machine_resistance",
            "Resistance of a Phase",
            Q::Resistance,
        ),
        told(
            "density",
            "ana_machine_density",
            "Current Density",
            Q::CurrentDensity,
        ),
        told("heat", "ana_machine_heat", "Heat", Q::Power),
        told(
            "copper",
            "ana_machine_copper",
            "Heat of the Windings",
            Q::Power,
        ),
        told("iron", "ana_machine_iron", "Heat of the Iron", Q::Power),
        told(
            "standing_flux",
            "ana_machine_standing_flux",
            "Flux Density in the Stator",
            Q::FluxDensity,
        ),
        told(
            "turning_flux",
            "ana_machine_turning_flux",
            "Flux Density in the Rotor",
            Q::FluxDensity,
        ),
        told(
            "coercivity_used",
            "ana_magnetic_coercivity_used",
            "Coercivity Used",
            Q::Real,
        ),
        told(
            "along_d",
            "ana_machine_along_d",
            "Inductance Ld",
            Q::Inductance,
        ),
        told(
            "along_q",
            "ana_machine_along_q",
            "Inductance Lq",
            Q::Inductance,
        ),
        told(
            "most_torque",
            "ana_machine_most_torque",
            "Largest Torque",
            Q::Moment,
        ),
        told(
            "corner",
            "ana_machine_corner",
            "Speed with Full Torque",
            Q::AngularVelocity,
        ),
        told(
            "most_power",
            "ana_machine_most_power",
            "Largest Power",
            Q::Power,
        ),
        told(
            "joined_current",
            "ana_machine_joined_current",
            "Current when Joined",
            Q::Current,
        ),
        told(
            "ends",
            "ana_machine_ends",
            "Inductance of the Coil Ends",
            Q::Inductance,
        ),
        told("pulled", "ana_machine_pulled", "Pull aside", Q::Force),
        told(
            "switched_current",
            "ana_machine_switched_current",
            "Current of the Switches",
            Q::Current,
        ),
        told(
            "switched_heat",
            "ana_machine_switched_heat",
            "Heat of the Switches",
            Q::Power,
        ),
        told(
            "switched_torque",
            "ana_machine_switched_torque",
            "Torque of the Switches",
            Q::Moment,
        ),
    ],
    fields: &[Shown::Form(FieldId(&FLUX))],
    step: Some(("ana_axis_machine_rotor", Q::Angle)),
};

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;

    #[test]
    fn the_supply_is_asked_for_the_whole_range_only() {
        let usual = Filled::usual(&MACHINE);
        assert!(!is_ranged(&usual.settings) && has_losses(&usual.settings));
        assert!(is_ranged(&usual.with("range", 1.0).unwrap().settings));
        assert!(!is_slanted(&usual.settings) && !is_supplied(&usual.settings));
        assert!(is_supplied(&usual.with("switched", 1.0).unwrap().settings));
    }
}
