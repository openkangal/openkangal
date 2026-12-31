// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moving Field study: coils with currents or voltages over time, the
//! currents they drive in metal, and a body that moves (docs/design/
//! moving-fields.md): relays, valves, brakes, magnets that fall.

use super::alternating::STILL;
use super::circuit::TURNED;
use super::machine::{count, line_chart};
use super::magnetic::{MAGNET, STACK};
use super::room::{self, choice, number};
use super::{
    FieldForm, FieldId, LoadForm, Moves, Setting, Settings, StudyForm, Symbol, TableForm, Takes,
    Watched, PLAIN,
};
use crate::analysis::conditions::Load;
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use crate::material::Material;
use crate::units::Quantity as Q;
use kangal_matdata::{Family as Of, Needs, StudyKind as Needing, ROOM_TEMPERATURE};

const ID: &str = "moving_field";
const COIL_ID: &str = "timed_coil";
const MOVES_ID: &str = "moving_body";
/// A and V.
const HIGHEST: f64 = 1e8;

const fn when(when: fn(&Settings) -> bool, own: Setting) -> Setting {
    Setting { when, ..own }
}

fn on_voltage(s: &Settings) -> bool {
    s.chosen("fed") == "voltage"
}

fn is_free(s: &Settings) -> bool {
    s.chosen("how") == "free"
}

fn is_sine(s: &Settings) -> bool {
    s.chosen("course") == "sine"
}

fn by_tables(s: &Settings) -> bool {
    s.chosen("way") == "tables"
}

static COIL: LoadForm = LoadForm {
    id: COIL_ID,
    base: "Coil over Time",
    command: "ana_timed_coil",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "fed",
            "f_ana_timed_fed",
            &["voltage", "current"],
            &["ana_timed_voltage", "ana_timed_current"],
        ),
        when(
            on_voltage,
            number(
                "voltage",
                "f_ana_timed_volts",
                Q::Voltage,
                [24.0, -HIGHEST, HIGHEST],
            ),
        ),
        when(
            on_voltage,
            number(
                "outside",
                "f_ana_timed_outside",
                Q::Resistance,
                [0.0, 0.0, 1e9],
            ),
        ),
        when(
            |s| !on_voltage(s),
            number(
                "current",
                "f_ana_timed_amperes",
                Q::Current,
                [1.0, -HIGHEST, HIGHEST],
            ),
        ),
        number("turns", "f_ana_coil_turns", Q::Real, [1000.0, 1.0, 1e6]),
        number("filled", "f_ana_coil_filled", Q::Real, [0.6, 0.01, 1.0]),
        TURNED,
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_moving_field",
};

static MOVING: LoadForm = LoadForm {
    id: MOVES_ID,
    base: "Moving Body",
    command: "ana_moving_body",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "along",
            "f_ana_mover_along",
            &["x", "y", "z"],
            &["ana_toward_x", "ana_toward_y", "ana_toward_z"],
        ),
        choice(
            "how",
            "f_ana_mover_how",
            &["free", "speed"],
            &["ana_moving_free", "ana_moving_speed"],
        ),
        when(
            |s| !is_free(s),
            number(
                "speed",
                "f_ana_mover_speed",
                Q::Velocity,
                [100.0, -1e6, 1e6],
            ),
        ),
        // 0: that of the bodies.
        when(
            is_free,
            number("mass", "f_ana_moving_mass", Q::Mass, [0.0, 0.0, 1e6]),
        ),
        Setting {
            id: "weight",
            key: "f_ana_moving_weight",
            takes: Takes::Switch(true),
            when: is_free,
        },
        when(
            is_free,
            number("load", "f_ana_moving_load", Q::Force, [0.0, -1e9, 1e9]),
        ),
        when(
            is_free,
            number(
                "stiffness",
                "f_ana_moving_stiffness",
                Q::Real,
                [0.0, 0.0, 1e9],
            ),
        ),
        when(
            is_free,
            number("damping", "f_ana_moving_damping", Q::Real, [0.0, 0.0, 1e9]),
        ),
        when(
            is_free,
            number("low", "f_ana_moving_low", Q::Length, [-1.0, -1e4, 0.0]),
        ),
        when(
            is_free,
            number("high", "f_ana_moving_high", Q::Length, [1.0, 0.0, 1e4]),
        ),
        when(
            is_free,
            number("back", "f_ana_moving_back", Q::Real, [0.2, 0.0, 0.99]),
        ),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_moving_field",
};

const fn directed(id: &'static str, name: &'static str, quantity: Q) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size: true,
        is_directed: true,
        small_is_bad: false,
    }
}

static FLUX: FieldForm = directed("moving_flux", "ana_field_flux", Q::FluxDensity);
static CURRENT: FieldForm = directed("moving_current", "ana_field_current", Q::CurrentDensity);

/// A metal could be iron: it has to say how it answers a field.
fn has_values(m: &Material) -> bool {
    let data = m.full_data();
    data.family != Of::Metal
        || data.magnetization_at(ROOM_TEMPERATURE).is_ok()
        || data.permeability_at(ROOM_TEMPERATURE).is_ok()
}

fn is_own(l: &Load) -> bool {
    let own = [COIL_ID, MOVES_ID, MAGNET.id, STACK.id, STILL.id];
    own.iter().any(|id| l.is_form(id))
}

const TIME: (&str, Q) = ("ana_col_time", Q::Time);

pub static MOVING_FIELD: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Moving Field",
        family: Family::Electric,
        question: "map_ask_moving_field",
        command: "ana_case_moving_field",
        prompt: "prompt_ana_case_moving_field",
        basis: Basis::Own,
        loads: Some(is_own),
        needs_load: Some((
            |l| l.is_form(COIL_ID) || l.is_form(MAGNET.id),
            "ana_missing_timed_coil",
        )),
        has_values,
        needing: |_| Some(Needs::of(Needing::Magnetostatic)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "lands")),
            SensorKind::Form(Watched::new(ID, "lands_with")),
            SensorKind::Form(Watched::new(ID, "way")),
            SensorKind::Form(Watched::new(ID, "pull")),
            SensorKind::Form(Watched::new(ID, "current")),
            SensorKind::Form(Watched::new(ID, "heat")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        choice(
            "way",
            "f_ana_mover_way",
            &["field", "tables"],
            &["ana_moving_by_field", "ana_moving_by_tables"],
        ),
        choice(
            "course",
            "f_ana_moving_course",
            &["constant", "sine", "table"],
            &["ana_moving_constant", "ana_moving_sine", "ana_moving_table"],
        ),
        when(
            is_sine,
            number(
                "frequency",
                "f_ana_mover_frequency",
                Q::Frequency,
                [50.0, 1e-6, 1e9],
            ),
        ),
        when(
            is_sine,
            number("ahead", "f_ana_ahead", Q::Real, [0.0, -360.0, 360.0]),
        ),
        Setting {
            id: "parts",
            key: "f_ana_moving_parts",
            takes: Takes::Table {
                x: "ana_axis_time",
                y: "ana_axis_moving_part",
            },
            when: |s| s.chosen("course") == "table",
        },
        number("end", "f_ana_moving_end", Q::Time, [0.05, 1e-9, 1e5]),
        when(
            |s| !by_tables(s),
            number("within", "f_ana_moving_within", Q::Real, [1e-3, 1e-6, 0.1]),
        ),
        when(by_tables, count("ways", "f_ana_moving_ways", [7, 3, 40])),
        when(
            by_tables,
            count("currents", "f_ana_moving_currents", [8, 2, 40]),
        ),
        number(
            "permeability",
            "f_ana_room_permeability",
            Q::Real,
            [1.0, 1.0, 1e6],
        ),
        room::SIZE,
        room::CUT_X,
        room::CUT_Y,
        room::CUT_Z,
        room::flat(&["ana_flux_along", "ana_flux_across"]),
        room::outside(&["ana_field_open", "ana_room_shielded", "ana_room_iron"]),
    ],
    list: None,
    joints: false,
    loads: &[&COIL, &MOVING, &MAGNET, &STACK, &STILL],
    fields: &[&FLUX, &CURRENT],
    tables: &[
        TableForm {
            id: "windings",
            name: "f_ana_winding_table",
            columns: &[
                ("ana_col_winding", Q::Real),
                ("ana_col_turns", Q::Real),
                ("ana_col_resistance", Q::Resistance),
                ("ana_col_moving_most", Q::Current),
                ("ana_col_moving_last", Q::Current),
                ("ana_col_linkage", Q::MagneticFlux),
            ],
            of_steps: false,
        },
        TableForm {
            id: "hits",
            name: "f_ana_moving_hits",
            columns: &[TIME, ("ana_col_moving_speed", Q::Velocity)],
            of_steps: false,
        },
        TableForm {
            id: "course",
            name: "f_ana_moving_rows",
            columns: &[
                TIME,
                ("ana_col_moving_way", Q::Length),
                ("ana_col_moving_speed", Q::Velocity),
                ("ana_col_moving_pull", Q::Force),
                ("ana_col_loss", Q::Power),
            ],
            of_steps: false,
        },
        TableForm {
            id: "last_forces",
            name: "f_ana_moving_forces",
            columns: &[
                ("ana_col_body", Q::Real),
                ("ana_col_force_x", Q::Force),
                ("ana_col_force_y", Q::Force),
                ("ana_col_force_z", Q::Force),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        line_chart(
            "ways",
            "ana_chart_moving_way",
            TIME,
            ("ana_col_moving_way", Q::Length),
        ),
        line_chart(
            "speeds",
            "ana_chart_moving_speed",
            TIME,
            ("ana_col_moving_speed", Q::Velocity),
        ),
        line_chart(
            "currents",
            "ana_chart_moving_current",
            TIME,
            ("ana_col_current", Q::Current),
        ),
        line_chart(
            "pulls",
            "ana_chart_moving_pull",
            TIME,
            ("ana_col_moving_pull", Q::Force),
        ),
        line_chart(
            "heats",
            "ana_chart_moving_heat",
            TIME,
            ("ana_col_loss", Q::Power),
        ),
    ],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("lands", "ana_moving_lands", "Lands after", Q::Time),
        told(
            "lands_with",
            "ana_moving_lands_with",
            "Lands with",
            Q::Velocity,
        ),
        told("way", "ana_moving_way", "Way at the End", Q::Length),
        told(
            "fastest",
            "ana_moving_fastest",
            "Highest Speed",
            Q::Velocity,
        ),
        told("pull", "ana_moving_pull", "Largest Pull", Q::Force),
        told(
            "current",
            "ana_moving_current",
            "Largest Current",
            Q::Current,
        ),
        told("heat", "ana_mover_heat", "Heat in Metal", Q::Energy),
        told("mass", "ana_moving_mass", "Moving Mass", Q::Mass),
    ],
    fields: &[Shown::Form(FieldId(&FLUX)), Shown::Form(FieldId(&CURRENT))],
    step: None,
};

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;

    #[test]
    fn a_table_is_asked_for_only_when_it_is_the_course() {
        let usual = Filled::usual(&MOVING_FIELD);
        assert!(usual.settings.table().is_none());
        let own = usual.with("course", 2.0).unwrap();
        assert_eq!(own.settings.table().map(|s| s.id), Some("parts"));
    }
}
