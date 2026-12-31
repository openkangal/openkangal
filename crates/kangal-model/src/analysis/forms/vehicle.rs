// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vehicle over a Course: what a road or rail vehicle takes from its battery,
//! its engine or both over a table of speed (docs/design/vehicles.md).

use super::machine::line_chart;
use super::room::{choice, number};
use super::{always, Moves, Setting, Settings, StudyForm, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "vehicle";

fn by_parts(s: &Settings) -> bool {
    s.chosen("road") != "coasted"
}

fn has_battery(s: &Settings) -> bool {
    s.chosen("source") != "engine"
}

fn has_engine(s: &Settings) -> bool {
    s.chosen("source") != "battery"
}

const fn by(when: fn(&Settings) -> bool, own: Setting) -> Setting {
    Setting { when, ..own }
}

const fn part(id: &'static str, key: &'static str, usual: f64, least: f64) -> Setting {
    number(id, key, Q::Real, [usual, least, 1.0])
}

const TIME: (&str, Q) = ("ana_blk_col_time", Q::Time);

pub static VEHICLE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Vehicle over a Course",
        family: Family::Motion,
        question: "map_ask_vehicle",
        command: "ana_case_vehicle",
        prompt: "prompt_ana_case_vehicle",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "battery_each")),
            SensorKind::Form(Watched::new(ID, "fuel_each")),
            SensorKind::Form(Watched::new(ID, "most_power")),
            SensorKind::Form(Watched::new(ID, "most_force")),
            SensorKind::Form(Watched::new(ID, "coasts")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "course",
            key: "f_ana_veh_course",
            takes: Takes::Table {
                x: "ana_axis_time",
                y: "ana_axis_veh_speed",
            },
            when: always,
        },
        choice(
            "unit",
            "f_ana_veh_unit",
            &["km_h", "m_s"],
            &["ana_veh_km_h", "ana_veh_m_s"],
        ),
        number("mass", "f_ana_veh_mass", Q::Mass, [1500.0, 1e-3, 1e8]),
        number("turning", "f_ana_veh_turning", Q::Mass, [50.0, 0.0, 1e7]),
        choice(
            "road",
            "f_ana_veh_road",
            &["parts", "coasted"],
            &["ana_veh_parts", "ana_veh_coasted"],
        ),
        by(by_parts, part("rolling", "f_ana_veh_rolling", 0.010, 0.0)),
        by(
            by_parts,
            number("area", "f_ana_veh_area", Q::Area, [650_000.0, 0.0, 1e9]),
        ),
        by(
            by_parts,
            number("air", "f_ana_veh_air", Q::Density, [1.2, 0.0, 100.0]),
        ),
        by(
            by_parts,
            number("wind", "f_ana_veh_wind", Q::Velocity, [0.0, 0.0, 1e5]),
        ),
        by(
            |s| !by_parts(s),
            number("held", "f_ana_veh_held", Q::Force, [150.0, 0.0, 1e8]),
        ),
        by(
            |s| !by_parts(s),
            number("by_speed", "f_ana_veh_by_speed", Q::Real, [0.0, 0.0, 1e7]),
        ),
        by(
            |s| !by_parts(s),
            number("by_square", "f_ana_veh_by_square", Q::Real, [0.4, 0.0, 1e6]),
        ),
        number("slope", "f_ana_veh_slope", Q::Angle, [0.0, -1.0, 1.0]),
        part("through", "f_ana_veh_through", 0.85, 0.01),
        by(has_battery, part("back", "f_ana_veh_back", 0.6, 0.0)),
        number("others", "f_ana_veh_others", Q::Power, [300.0, 0.0, 1e8]),
        number(
            "most_power",
            "f_ana_veh_most_power",
            Q::Power,
            [0.0, 0.0, 1e10],
        ),
        number(
            "most_force",
            "f_ana_veh_most_force",
            Q::Force,
            [0.0, 0.0, 1e9],
        ),
        choice(
            "source",
            "f_ana_veh_source",
            &["battery", "engine", "both"],
            &["ana_veh_battery", "ana_veh_engine", "ana_veh_both"],
        ),
        by(
            has_battery,
            number(
                "voltage",
                "f_ana_veh_voltage",
                Q::Voltage,
                [350.0, 1e-3, 1e6],
            ),
        ),
        by(
            has_battery,
            number(
                "resistance",
                "f_ana_veh_resistance",
                Q::Resistance,
                [0.1, 0.0, 1e6],
            ),
        ),
        by(
            has_engine,
            number("idle", "f_ana_veh_idle", Q::Power, [5000.0, 0.0, 1e9]),
        ),
        by(
            has_engine,
            number("by_power", "f_ana_veh_by_power", Q::Real, [2.2, 1.0, 100.0]),
        ),
        // W for each kW².
        by(
            has_engine,
            number("bent", "f_ana_veh_bent", Q::Real, [15.0, 0.0, 1e9]),
        ),
        by(
            has_engine,
            Setting {
                id: "rests",
                key: "f_ana_veh_rests",
                takes: Takes::Switch(false),
                when: always,
            },
        ),
        number(
            "coast_from",
            "f_ana_veh_coast_from",
            Q::Velocity,
            [100.0 / 3.6 * 1000.0, 0.0, 1e6],
        ),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[TableForm {
        id: "goes",
        name: "ana_veh_table_goes",
        columns: &[
            ("ana_veh_col_where", Q::Real),
            ("ana_veh_col_energy", Q::Real),
            ("ana_veh_col_share", Q::Real),
        ],
        of_steps: false,
    }],
    charts: &[
        line_chart(
            "speed",
            "ana_veh_chart_speed",
            TIME,
            ("ana_axis_veh_speed", Q::Real),
        ),
        line_chart(
            "power",
            "ana_veh_chart_power",
            TIME,
            ("ana_axis_veh_power", Q::Power),
        ),
        line_chart(
            "battery",
            "ana_veh_chart_battery",
            TIME,
            ("ana_veh_col_energy", Q::Real),
        ),
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("way", "ana_veh_way", "Way", Q::Length),
        told(
            "wheels_each",
            "ana_veh_wheels_each",
            "Energy at the Wheels",
            Q::Real,
        ),
        told(
            "battery_each",
            "ana_veh_battery_each",
            "Energy of the Battery",
            Q::Real,
        ),
        told(
            "fuel_each",
            "ana_veh_fuel_each",
            "Energy of the Fuel",
            Q::Real,
        ),
        told("alone_each", "ana_veh_alone_each", "Engine alone", Q::Real),
        told("worth", "ana_veh_worth", "Worth of the Battery", Q::Real),
        told(
            "most_power",
            "ana_veh_most_power",
            "Largest Power",
            Q::Power,
        ),
        told(
            "most_force",
            "ana_veh_most_force",
            "Largest Force",
            Q::Force,
        ),
        told("coasts", "ana_veh_coasts", "Coasting Way", Q::Length),
        told(
            "coasts_time",
            "ana_veh_coasts_time",
            "Coasting Time",
            Q::Time,
        ),
    ],
    fields: &[],
    step: None,
};

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;

    #[test]
    fn only_what_belongs_to_the_source_is_asked() {
        let usual = Filled::usual(&VEHICLE);
        let is_asked = |f: &Filled<StudyForm>, id: &str| {
            let own = VEHICLE.settings.iter().find(|s| s.id == id).unwrap();
            (own.when)(&f.settings)
        };
        assert!(is_asked(&usual, "voltage") && !is_asked(&usual, "idle"));
        let both = usual.with("source", 2.0).unwrap();
        assert!(is_asked(&both, "voltage") && is_asked(&both, "idle"));
        assert!(is_asked(&both, "rolling") && !is_asked(&both, "held"));
    }
}
