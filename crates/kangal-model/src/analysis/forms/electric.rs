// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electric Field study: voltages and charges on bodies, the field in them
//! and around them, what insulators let through and lose (docs/design/electro.md).

use super::room::{self, choice, number};
use super::{
    always, FieldForm, FieldId, Filled, LoadForm, Moves, Setting, Settings, StudyForm, Symbol,
};
use super::{TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use crate::material::Material;
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, StudyKind as Needing, ROOM_TEMPERATURE};

const ID: &str = "electric";
const VOLTAGE_ID: &str = "voltage";
const CHARGE_ID: &str = "charge";
const INSULATOR_ID: &str = "insulator_values";
/// V.
const HIGHEST: f64 = 1e8;
/// nC.
const MOST: f64 = 1e12;

static VOLTAGE: LoadForm = LoadForm {
    id: VOLTAGE_ID,
    base: "Voltage",
    command: "ana_electrode_voltage",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "voltage",
            "f_ana_voltage",
            Q::Voltage,
            [100.0, -HIGHEST, HIGHEST],
        ),
        number(
            "ahead",
            "f_ana_voltage_ahead",
            Q::Real,
            [0.0, -360.0, 360.0],
        ),
    ],
    // 0 V is a voltage too.
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_electric_case",
};

static CHARGE: LoadForm = LoadForm {
    id: CHARGE_ID,
    base: "Charge",
    command: "ana_charge",
    faces: FacesNeeded::Some,
    settings: &[
        number("charge", "f_ana_charge", Q::Charge, [1.0, -MOST, MOST]),
        choice(
            "place",
            "f_ana_charge_place",
            &["faces", "inside"],
            &["ana_charge_on_faces", "ana_charge_inside"],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_electric_case",
};

fn differs(s: &Settings) -> bool {
    s.is_on("differs")
}

/// A value along Y or Z, asked for once it may differ.
const fn other(id: &'static str, key: &'static str, most: f64) -> Setting {
    Setting {
        when: differs,
        ..number(id, key, Q::Real, [0.0, 0.0, most])
    }
}

/// Of a permittivity, and of a resistivity in ohm m.
const BEST: f64 = 1e5;
const DRIEST: f64 = 1e20;

/// Values of its own for an insulator; what is 0 stays as in the material,
/// or as along X.
static INSULATOR: LoadForm = LoadForm {
    id: INSULATOR_ID,
    base: "Insulator Values",
    command: "ana_insulator_values",
    faces: FacesNeeded::Some,
    settings: &[
        Setting {
            id: "differs",
            key: "f_ana_insulator_differs",
            takes: Takes::Switch(false),
            when: always,
        },
        number(
            "permittivity",
            "f_ana_insulator_permittivity",
            Q::Real,
            [0.0, 0.0, BEST],
        ),
        other("permittivity_y", "f_ana_insulator_permittivity_y", BEST),
        other("permittivity_z", "f_ana_insulator_permittivity_z", BEST),
        number(
            "resistivity",
            "f_ana_insulator_resistivity",
            Q::Real,
            [0.0, 0.0, DRIEST],
        ),
        other("resistivity_y", "f_ana_insulator_resistivity_y", DRIEST),
        other("resistivity_z", "f_ana_insulator_resistivity_z", DRIEST),
        number("loss", "f_ana_insulator_loss", Q::Real, [0.0, 0.0, 10.0]),
    ],
    idle_without: &[
        "permittivity",
        "permittivity_y",
        "permittivity_z",
        "resistivity",
        "resistivity_y",
        "resistivity_z",
        "loss",
    ],
    symbol: Symbol::Line,
    no_study: "err_ana_no_electric_case",
};

/// Do its insulators leak or lose, so that they get warm?
fn leaks(s: &Settings) -> bool {
    s.chosen("stands") != "at_once"
}

impl Filled<StudyForm> {
    /// Do its losses warm the bodies as it is set?
    pub fn gives_heat(&self) -> bool {
        match self.of.id == ID {
            true => leaks(&self.settings),
            false => self.of.gives_heat(),
        }
    }

    /// The same, set so that they do where they can.
    pub(in crate::analysis) fn giving_heat(self) -> Self {
        match self.of.id == ID && !self.gives_heat() {
            true => self.with("stands", 1.0).unwrap_or(self),
            false => self,
        }
    }
}

/// V, of the skin.
static POTENTIAL: FieldForm = FieldForm {
    id: "electric_potential",
    name: "ana_field_potential",
    quantity: Q::Voltage,
    is_size: false,
    is_directed: false,
    small_is_bad: false,
};

static FIELD: FieldForm = FieldForm {
    id: "electric_field",
    name: "ana_field_electric",
    quantity: Q::ElectricField,
    is_size: true,
    is_directed: true,
    small_is_bad: false,
};

/// The field over the dielectric strength.
static STRENGTH_USED: FieldForm = FieldForm {
    id: "electric_strength_used",
    name: "ana_field_strength_used",
    quantity: Q::Real,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

fn has_gas(s: &Settings) -> bool {
    s.chosen("gas") != "not"
}

fn is_typed(s: &Settings) -> bool {
    s.chosen("gas") == "typed"
}

/// A value of a gas that is typed.
const fn of_gas(id: &'static str, key: &'static str, range: [f64; 3]) -> Setting {
    Setting {
        when: is_typed,
        ..number(id, key, Q::Real, range)
    }
}

/// Is it a conductor, or an insulator whose permittivity is known?
fn has_values(m: &Material) -> bool {
    let data = m.full_data();
    data.conducts_at(ROOM_TEMPERATURE) || data.permittivity_at(ROOM_TEMPERATURE).is_ok()
}

pub static ELECTRIC: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Electric Field",
        family: Family::Electric,
        question: "map_ask_electric",
        command: "ana_case_electric",
        prompt: "prompt_ana_case_electric",
        basis: Basis::Own,
        loads: Some(|l| {
            [VOLTAGE_ID, CHARGE_ID, INSULATOR_ID]
                .iter()
                .any(|id| l.is_form(id))
        }),
        needs_load: Some((
            |l| l.is_form(VOLTAGE_ID) || l.is_form(CHARGE_ID),
            "ana_missing_voltage",
        )),
        has_values,
        needing: |_| Some(Needs::of(Needing::Electrostatic)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "strongest")),
            SensorKind::Form(Watched::new(ID, "strength_used")),
            SensorKind::Form(Watched::new(ID, "start_voltage")),
            SensorKind::Form(Watched::new(ID, "capacitance")),
            SensorKind::Form(Watched::new(ID, "energy")),
            SensorKind::Form(Watched::new(ID, "loss")),
            SensorKind::Form(Watched::new(ID, "leak_resistance")),
            SensorKind::Form(Watched::new(ID, "loss_tangent")),
        ],
        first_sensors: 1,
        refines: true,
        ..PLAIN
    },
    settings: &[
        choice(
            "stands",
            "f_ana_electric_stands",
            &["at_once", "settled", "alternating"],
            &[
                "ana_electric_at_once",
                "ana_electric_settled",
                "ana_electric_alternating",
            ],
        ),
        Setting {
            when: |s| s.chosen("stands") == "alternating",
            ..number(
                "frequency",
                "f_ana_electric_frequency",
                Q::Frequency,
                [50.0, 1e-6, 1e9],
            )
        },
        number(
            "permittivity",
            "f_ana_room_permittivity",
            Q::Real,
            [1.0, 1.0, 1000.0],
        ),
        number(
            "strength",
            "f_ana_room_strength",
            Q::ElectricField,
            [3.0, 0.0, 1000.0],
        ),
        choice(
            "gas",
            "f_ana_gap_gas",
            &["not", "air", "typed"],
            &["ana_gap_not", "ana_gap_air", "ana_gap_typed"],
        ),
        Setting {
            when: has_gas,
            // MPa: 1.013 bar.
            ..number(
                "gas_pressure",
                "f_ana_gap_pressure",
                Q::Pressure,
                [0.1013, 1e-6, 10.0],
            )
        },
        Setting {
            when: has_gas,
            ..number(
                "gas_temperature",
                "f_ana_gap_temperature",
                Q::Temperature,
                [293.15, 100.0, 2000.0],
            )
        },
        of_gas("gas_a", "f_ana_gap_a", [112.5, 1e-3, 1e5]),
        of_gas("gas_b", "f_ana_gap_b", [2737.5, 1e-3, 1e6]),
        of_gas("gas_back", "f_ana_gap_back", [0.01, 1e-9, 1.0]),
        room::SIZE,
        room::CUT_X,
        room::CUT_Y,
        room::CUT_Z,
        room::flat(&["ana_field_along", "ana_field_across"]),
        room::outside(&["ana_field_open", "ana_room_insulated", "ana_room_grounded"]),
    ],
    list: None,
    joints: false,
    loads: &[&VOLTAGE, &CHARGE, &INSULATOR],
    fields: &[&POTENTIAL, &FIELD, &STRENGTH_USED],
    tables: &[
        TableForm {
            id: "electrodes",
            name: "f_ana_electrode_table",
            columns: &[
                ("ana_col_electrode", Q::Real),
                ("ana_col_voltage", Q::Voltage),
                ("ana_col_charge", Q::Charge),
            ],
            of_steps: false,
        },
        TableForm {
            id: "capacitances",
            name: "f_ana_capacitance_table",
            columns: &[
                ("ana_col_from", Q::Real),
                ("ana_col_to", Q::Real),
                ("ana_col_between", Q::Capacitance),
                ("ana_col_maxwell", Q::Capacitance),
            ],
            of_steps: false,
        },
        TableForm {
            id: "fields",
            name: "f_ana_field_table",
            columns: &[
                ("ana_col_where", Q::Real),
                ("ana_col_strongest", Q::ElectricField),
                ("ana_col_strength_used", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "gap_start",
            name: "f_ana_spark_table",
            columns: &[
                ("ana_col_gap_from", Q::Real),
                ("ana_col_gap_x", Q::Length),
                ("ana_col_gap_y", Q::Length),
                ("ana_col_gap_z", Q::Length),
                ("ana_col_gap_field", Q::ElectricField),
                ("ana_col_gap_reach", Q::Length),
                ("ana_col_gap_growth", Q::Real),
                ("ana_col_gap_line", Q::Length),
            ],
            of_steps: false,
        },
        TableForm {
            id: "leaks",
            name: "f_ana_leak_table",
            columns: &[
                ("ana_col_from", Q::Real),
                ("ana_col_to", Q::Real),
                ("ana_col_leak_resistance", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "leak_currents",
            name: "f_ana_leak_current_table",
            columns: &[
                ("ana_col_electrode", Q::Real),
                ("ana_col_leak_current", Q::Real),
                ("ana_col_leak_share", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "leak_heat",
            name: "f_ana_leak_heat_table",
            columns: &[("ana_col_body", Q::Real), ("ana_col_leak_heat", Q::Real)],
            of_steps: false,
        },
        TableForm {
            id: "forces",
            name: "f_ana_force_table",
            columns: &[
                ("ana_col_body", Q::Real),
                ("ana_col_force_x", Q::Force),
                ("ana_col_force_y", Q::Force),
                ("ana_col_force_z", Q::Force),
                ("ana_col_torque_x", Q::Moment),
                ("ana_col_torque_y", Q::Moment),
                ("ana_col_torque_z", Q::Moment),
            ],
            of_steps: false,
        },
    ],
    charts: &[],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "strongest",
            "ana_electric_strongest",
            "Strongest Field",
            Q::ElectricField,
        ),
        told(
            "strength_used",
            "ana_electric_strength_used",
            "Strength Used",
            Q::Real,
        ),
        told(
            "start_voltage",
            "ana_gap_voltage",
            "Voltage at Which the Gas Starts",
            Q::Voltage,
        ),
        told(
            "start_times",
            "ana_gap_times",
            "Start over the Voltages",
            Q::Real,
        ),
        told(
            "capacitance",
            "ana_electric_capacitance",
            "Capacitance",
            Q::Capacitance,
        ),
        told(
            "energy",
            "ana_electric_energy",
            "Energy of the Field",
            Q::Energy,
        ),
        told(
            "loss",
            "ana_electric_loss",
            "Heat in the Insulators",
            Q::Power,
        ),
        told(
            "leak_resistance",
            "ana_electric_leak_resistance",
            "Leak Resistance",
            Q::Resistance,
        ),
        told(
            "loss_tangent",
            "ana_electric_loss_tangent",
            "Loss Tangent",
            Q::Real,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&FIELD)),
        Shown::Form(FieldId(&POTENTIAL)),
        Shown::Form(FieldId(&STRENGTH_USED)),
    ],
    step: None,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::builtin;

    #[test]
    fn only_what_leaks_or_loses_gets_warm() {
        let usual = Filled::usual(&ELECTRIC);
        assert!(!usual.gives_heat() && usual.giving_heat().gives_heat());
        let swings = usual.with("stands", 2.0).unwrap();
        assert!(swings.gives_heat() && swings.giving_heat() == swings);
    }

    #[test]
    fn what_conducts_or_insulates_is_known() {
        for name in ["Copper Cu-ETP", "Steel S235", "PTFE", "Borosilicate glass"] {
            assert!(has_values(&builtin(name).unwrap()), "{name}");
        }
        assert!(!has_values(&builtin("Rubber").unwrap()));
    }
}
