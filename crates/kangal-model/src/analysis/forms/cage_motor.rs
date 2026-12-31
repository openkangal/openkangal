// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cage Motor study: a motor whose rotor carries bars joined by rings, from
//! standing still to the speed of the field, at a voltage and a frequency
//! (docs/design/machines.md, "Cage motors").

use super::machine::{count, has_losses, has_values, line_chart, FLUX, PHASE, PHASE_ID};
use super::room::{choice, number};
use super::{always, FieldId, Moves, Setting, StudyForm, TableForm, Takes, Watched, PLAIN};
use crate::analysis::conditions::Load;
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "cage_motor";

const SPEED: (&str, Q) = ("ana_axis_machine_speed", Q::AngularVelocity);

pub static CAGE_MOTOR: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Cage Motor",
        family: Family::Electric,
        question: "map_ask_cage",
        command: "ana_case_cage",
        prompt: "prompt_ana_case_cage",
        basis: Basis::Own,
        loads: Some(|l: &Load| l.is_form(PHASE_ID)),
        has_values,
        needing: |_| Some(Needs::of(Needing::Magnetostatic)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "torque")),
            SensorKind::Form(Watched::new(ID, "current")),
            SensorKind::Form(Watched::new(ID, "efficiency")),
            SensorKind::Form(Watched::new(ID, "most_torque")),
            SensorKind::Form(Watched::new(ID, "start_torque")),
            SensorKind::Form(Watched::new(ID, "start_current")),
            SensorKind::Form(Watched::new(ID, "heat")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        count("pairs", "f_ana_machine_pairs", [2, 1, 100]),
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
        number("off", "f_ana_cage_off", Q::Length, [0.0, -1e4, 1e4]),
        choice(
            "place",
            "f_ana_cage_place",
            &["inside", "outside"],
            &["ana_cage_inside", "ana_cage_outside"],
        ),
        count("drawn", "f_ana_machine_drawn", [1, 1, 200]),
        // mm² of a ring; its radius, 0: that of the bars.
        number("ring", "f_ana_cage_ring", Q::Area, [200.0, 1e-2, 1e6]),
        number(
            "ring_radius",
            "f_ana_cage_ring_radius",
            Q::Length,
            [0.0, 0.0, 1e4],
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
        count("span", "f_ana_machine_span", [0, 0, 500]),
        count("paths", "f_ana_machine_paths", [1, 1, 100]),
        number("filled", "f_ana_machine_filled", Q::Real, [0.45, 0.01, 1.0]),
        number("end", "f_ana_machine_end", Q::Length, [0.0, 0.0, 1e4]),
        choice(
            "joined",
            "f_ana_machine_joined",
            &["star", "delta"],
            &["ana_machine_star", "ana_machine_delta"],
        ),
        number(
            "voltage",
            "f_ana_cage_voltage",
            Q::Voltage,
            [400.0, 1e-3, 1e6],
        ),
        number(
            "frequency",
            "f_ana_cage_frequency",
            Q::Frequency,
            [50.0, 1e-2, 1e5],
        ),
        number(
            "speed",
            "f_ana_machine_speed",
            Q::AngularVelocity,
            [1440.0, 0.0, 1e6],
        ),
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
        Setting {
            when: has_losses,
            ..number("loss", "f_ana_machine_loss", Q::Real, [0.0, 0.0, 100.0])
        },
        Setting {
            when: has_losses,
            ..number("sheet", "f_ana_machine_sheet", Q::Length, [0.0, 0.0, 5.0])
        },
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
    ],
    list: None,
    joints: false,
    loads: &[&PHASE],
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
            id: "speeds",
            name: "f_ana_cage_speed_table",
            columns: &[
                ("ana_col_machine_speed", Q::AngularVelocity),
                ("ana_col_cage_slip", Q::Real),
                ("ana_col_machine_torque", Q::Moment),
                ("ana_col_machine_current", Q::Current),
                ("ana_col_machine_factor", Q::Real),
                ("ana_col_cage_heat", Q::Power),
                ("ana_col_cage_bar", Q::Current),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        line_chart(
            "torque",
            "f_ana_cage_torque_chart",
            SPEED,
            ("ana_axis_machine_torque", Q::Moment),
        ),
        line_chart(
            "current",
            "f_ana_cage_current_chart",
            SPEED,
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
        told("slip", "ana_cage_slip", "Slip", Q::Real),
        told("current", "ana_cage_current", "Current", Q::Current),
        told("cosine", "ana_cage_cosine", "Power Factor", Q::Real),
        told(
            "idle_current",
            "ana_cage_idle_current",
            "Current without Load",
            Q::Current,
        ),
        told(
            "start_current",
            "ana_cage_start_current",
            "Current at the Start",
            Q::Current,
        ),
        told(
            "start_torque",
            "ana_cage_start_torque",
            "Torque at the Start",
            Q::Moment,
        ),
        told(
            "most_torque",
            "ana_machine_most_torque",
            "Largest Torque",
            Q::Moment,
        ),
        told(
            "most_slip",
            "ana_cage_most_slip",
            "Slip of the Largest Torque",
            Q::Real,
        ),
        told("heat", "ana_machine_heat", "Heat", Q::Power),
        told(
            "copper",
            "ana_machine_copper",
            "Heat of the Windings",
            Q::Power,
        ),
        told("cage", "ana_cage_heat", "Heat of the Cage", Q::Power),
        told("iron", "ana_machine_iron", "Heat of the Iron", Q::Power),
        told(
            "bar_current",
            "ana_cage_bar_current",
            "Current of a Bar",
            Q::Current,
        ),
        told(
            "ring_current",
            "ana_cage_ring_current",
            "Current of a Ring",
            Q::Current,
        ),
        told("factor", "ana_machine_factor", "Winding Factor", Q::Real),
        told(
            "resistance",
            "ana_machine_resistance",
            "Resistance of a Phase",
            Q::Resistance,
        ),
        told(
            "ends",
            "ana_machine_ends",
            "Inductance of the Coil Ends",
            Q::Inductance,
        ),
        told(
            "density",
            "ana_machine_density",
            "Current Density",
            Q::CurrentDensity,
        ),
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
    ],
    fields: &[Shown::Form(FieldId(&FLUX))],
    step: Some(("ana_axis_machine_rotor", Q::Angle)),
};
