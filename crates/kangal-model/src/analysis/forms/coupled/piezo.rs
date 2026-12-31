// SPDX-License-Identifier: AGPL-3.0-or-later
//! Piezo Part study: ceramics with electrodes and what they are joined to, under
//! steady voltages, in their natural motions and over the frequency.

use super::{asked, count, field, holds, is_elastic, pushes};
use crate::analysis::forms::room::{choice, number};
use crate::analysis::forms::{
    ChartForm, FieldForm, FieldId, LoadForm, Moves, Setting, Settings, StudyForm, Symbol,
    TableForm, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "piezo";
const ELECTRODE_ID: &str = "piezo_electrode";
const CERAMIC_ID: &str = "ceramic_values";
/// V.
const HIGHEST: f64 = 1e6;

static ELECTRODE: LoadForm = LoadForm {
    id: ELECTRODE_ID,
    base: "Electrode",
    command: "ana_piezo_electrode",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "state",
            "f_ana_electrode_state",
            &["voltage", "open"],
            &["ana_electrode_driven", "ana_electrode_open"],
        ),
        asked(
            number(
                "voltage",
                "f_ana_electrode_voltage",
                Q::Voltage,
                [100.0, -HIGHEST, HIGHEST],
            ),
            |s| s.chosen("state") == "voltage",
        ),
    ],
    // 0 V is a voltage too.
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_piezo_case",
};

/// In 1e-12 m²/N.
const fn gives_way(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Real, [usual, -1e4, 1e4])
}

/// In 1e-12 C/N.
const fn charge(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Real, [usual, -1e5, 1e5])
}

/// Over that of empty space, free to strain.
const fn permittivity(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Real, [usual, 1.0, 1e6])
}

const fn axis(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Real, [usual, -1e6, 1e6])
}

/// The usual ones are one measured set (S. Sherrit, arXiv 0711.2657, table 5).
static CERAMIC: LoadForm = LoadForm {
    id: CERAMIC_ID,
    base: "Ceramic Values",
    command: "ana_ceramic_values",
    faces: FacesNeeded::Some,
    settings: &[
        axis("axis_x", "f_ana_ceramic_axis_x", 0.0),
        axis("axis_y", "f_ana_ceramic_axis_y", 0.0),
        axis("axis_z", "f_ana_ceramic_axis_z", 1.0),
        gives_way("s11", "f_ana_ceramic_s11", 12.1),
        gives_way("s12", "f_ana_ceramic_s12", -3.74),
        gives_way("s13", "f_ana_ceramic_s13", -5.41),
        gives_way("s33", "f_ana_ceramic_s33", 13.8),
        gives_way("s55", "f_ana_ceramic_s55", 37.0),
        charge("d31", "f_ana_ceramic_d31", -108.0),
        charge("d33", "f_ana_ceramic_d33", 219.0),
        charge("d15", "f_ana_ceramic_d15", 415.0),
        permittivity("e11", "f_ana_ceramic_e11", 1197.0),
        permittivity("e33", "f_ana_ceramic_e33", 1103.0),
        // Usual for soft ceramics.
        number(
            "quality",
            "f_ana_ceramic_quality",
            Q::Real,
            [100.0, 1.0, 1e6],
        ),
        number(
            "tangent",
            "f_ana_ceramic_tangent",
            Q::Real,
            [0.02, 0.0, 1.0],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_piezo_case",
};

fn seeks(s: &Settings, what: &str) -> bool {
    s.chosen("seeks") == what
}

static POTENTIAL: FieldForm = field("piezo_potential", "ana_field_potential", Q::Voltage, false);
static FIELD: FieldForm = FieldForm {
    is_directed: true,
    ..field("piezo_field", "ana_field_electric", Q::ElectricField, true)
};

const fn over(id: &'static str, name: &'static str, y: (&'static str, Q), log: bool) -> ChartForm {
    ChartForm {
        id,
        name,
        x: ("ana_axis_piezo_frequency", Q::Frequency),
        y,
        logarithmic: [false, log],
    }
}

pub static PIEZO: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Piezo Part",
        family: Family::Electric,
        question: "map_ask_piezo",
        command: "ana_case_piezo",
        prompt: "prompt_ana_case_piezo",
        basis: Basis::Own,
        held: Held::CanFloat,
        restraints: holds,
        loads: Some(|l| pushes(l) || l.is_form(ELECTRODE_ID) || l.is_form(CERAMIC_ID)),
        needs_load: Some((|l| l.is_form(CERAMIC_ID), "ana_missing_ceramic")),
        has_values: |m| is_elastic(m) && m.density > 0.0,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "moved")),
            SensorKind::Form(Watched::new(ID, "stress")),
            SensorKind::Form(Watched::new(ID, "strongest")),
            SensorKind::Form(Watched::new(ID, "capacitance")),
            SensorKind::Form(Watched::new(ID, "lowest_frequency")),
            SensorKind::Form(Watched::new(ID, "coupling")),
            SensorKind::Form(Watched::new(ID, "least_impedance")),
            SensorKind::Form(Watched::new(ID, "least_at")),
        ],
        first_sensors: 1,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        choice(
            "seeks",
            "f_ana_piezo_seeks",
            &["steady", "motions", "swing"],
            &["ana_piezo_steady", "ana_piezo_motions", "ana_piezo_swing"],
        ),
        // kV/mm; 0: not judged.
        asked(
            number(
                "against",
                "f_ana_piezo_against",
                Q::ElectricField,
                [0.0, 0.0, 1000.0],
            ),
            |s| seeks(s, "steady"),
        ),
        asked(count("modes", "f_ana_piezo_modes", [6, 1, 50]), |s| {
            seeks(s, "motions")
        }),
        asked(
            number("from", "f_ana_piezo_from", Q::Frequency, [1e4, 1e-3, 1e9]),
            |s| seeks(s, "swing"),
        ),
        asked(
            number("to", "f_ana_piezo_to", Q::Frequency, [1e5, 1e-3, 1e9]),
            |s| seeks(s, "swing"),
        ),
        asked(
            count("frequencies", "f_ana_piezo_frequencies", [40, 1, 1000]),
            |s| seeks(s, "swing"),
        ),
    ],
    list: None,
    joints: false,
    loads: &[&ELECTRODE, &CERAMIC],
    fields: &[&POTENTIAL, &FIELD],
    tables: &[
        TableForm {
            id: "electrodes",
            name: "f_ana_piezo_electrode_table",
            columns: &[
                ("ana_col_electrode", Q::Real),
                ("ana_col_voltage", Q::Voltage),
                ("ana_col_charge", Q::Charge),
            ],
            of_steps: false,
        },
        TableForm {
            id: "motions",
            name: "f_ana_piezo_motion_table",
            columns: &[
                ("ana_col_piezo_joined", Q::Frequency),
                ("ana_col_piezo_open", Q::Frequency),
                ("ana_col_piezo_coupling", Q::Real),
            ],
            of_steps: true,
        },
    ],
    charts: &[
        over(
            "impedance",
            "f_ana_piezo_impedance_chart",
            ("ana_axis_piezo_impedance", Q::Resistance),
            true,
        ),
        over(
            "phase",
            "f_ana_piezo_phase_chart",
            ("ana_axis_piezo_phase", Q::Real),
            false,
        ),
        over(
            "moved",
            "f_ana_piezo_moved_chart",
            ("ana_axis_piezo_moved", Q::Length),
            true,
        ),
    ],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("moved", "ana_piezo_moved", "Largest Way", Q::Length),
        told("stress", "ana_piezo_stress", "Largest Stress", Q::Pressure),
        told(
            "strongest",
            "ana_piezo_strongest",
            "Strongest Field",
            Q::ElectricField,
        ),
        told(
            "capacitance",
            "ana_piezo_capacitance",
            "Capacitance",
            Q::Capacitance,
        ),
        told(
            "lowest_frequency",
            "ana_piezo_lowest",
            "Lowest Frequency",
            Q::Frequency,
        ),
        told("coupling", "ana_piezo_coupling", "Best Coupling", Q::Real),
        told(
            "least_impedance",
            "ana_piezo_least",
            "Least Impedance",
            Q::Resistance,
        ),
        told(
            "least_at",
            "ana_piezo_least_at",
            "Frequency of the Least Impedance",
            Q::Frequency,
        ),
    ],
    fields: &[
        Shown::Displacement,
        Shown::VonMises,
        Shown::Form(FieldId(&POTENTIAL)),
        Shown::Form(FieldId(&FIELD)),
    ],
    step: Some(("ana_shape", Q::Frequency)),
};
