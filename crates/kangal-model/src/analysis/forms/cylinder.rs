// SPDX-License-Identifier: AGPL-3.0-or-later
//! Engine Cylinder: pressure, work and heat of a piston engine's cylinder by one or two zones
//! of gas, without a mesh (docs/design/cylinder.md).

use super::machine::line_chart;
use super::room::{choice, number};
use super::{always, Moves, Setting, Settings, StudyForm, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "cylinder";
const DEGREE: f64 = std::f64::consts::PI / 180.0;

pub(super) const fn by(when: fn(&Settings) -> bool, own: Setting) -> Setting {
    Setting { when, ..own }
}

pub(super) const fn switch(id: &'static str, key: &'static str, on: bool) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(on),
        when: always,
    }
}

/// Usual value and limits in degrees from the top at which it burns.
const fn angle(id: &'static str, key: &'static str, [usual, least, most]: [f64; 3]) -> Setting {
    let limits = [usual * DEGREE, least * DEGREE, most * DEGREE];
    number(id, key, Q::Angle, limits)
}

const fn wall(id: &'static str, key: &'static str, usual: f64) -> Setting {
    by(
        has_walls,
        number(id, key, Q::Temperature, [usual, 220.0, 1500.0]),
    )
}

const fn size(id: &'static str, key: &'static str, usual: f64) -> Setting {
    by(whole, number(id, key, Q::Length, [usual, 0.01, 1000.0]))
}

const fn share(id: &'static str, key: &'static str) -> Setting {
    by(whole, number(id, key, Q::Real, [0.7, 0.01, 1.0]))
}

fn whole(s: &Settings) -> bool {
    s.chosen("over") == "whole"
}

fn is_shut(s: &Settings) -> bool {
    !whole(s)
}

fn burns(s: &Settings) -> bool {
    s.is_on("burns")
}

fn burns_twice(s: &Settings) -> bool {
    burns(s) && s.is_on("second")
}

fn apart(s: &Settings) -> bool {
    burns(s) && s.chosen("zones") == "two"
}

fn has_walls(s: &Settings) -> bool {
    s.is_on("walls")
}

/// Only then the gas not yet burnt has a temperature of its own.
fn may_knock(s: &Settings) -> bool {
    apart(s) || !burns(s)
}

fn by_law(s: &Settings) -> bool {
    may_knock(s) && s.chosen("knock") == "law"
}

/// Does it ask when the gas ignites by the steps of a file? Kerosene is no gas of such a file.
pub(in crate::analysis) fn ignites_by_scheme(s: &Settings) -> bool {
    may_knock(s) && s.chosen("knock") == "scheme" && s.chosen("fuel") != "kerosene"
}

const ANGLE: (&str, Q) = ("ana_axis_cyl_angle", Q::Angle);
const PRESSURE: (&str, Q) = ("ana_axis_cyl_pressure", Q::Pressure);

pub static CYLINDER: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Engine Cylinder",
        family: Family::Flow,
        question: "map_ask_cylinder",
        command: "ana_case_cylinder",
        prompt: "prompt_ana_case_cylinder",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "power")),
            SensorKind::Form(Watched::new(ID, "top_pressure")),
            SensorKind::Form(Watched::new(ID, "efficiency")),
            SensorKind::Form(Watched::new(ID, "mean_pressure")),
            SensorKind::Form(Watched::new(ID, "moment")),
            SensorKind::Form(Watched::new(ID, "knock_sum")),
            SensorKind::Form(Watched::new(ID, "nitric")),
            SensorKind::Form(Watched::new(ID, "filled")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        number("bore", "f_ana_cyl_bore", Q::Length, [86.0, 1.0, 2000.0]),
        number("stroke", "f_ana_cyl_stroke", Q::Length, [86.0, 1.0, 5000.0]),
        number("rod", "f_ana_cyl_rod", Q::Length, [143.0, 1.0, 1e4]),
        number("squeeze", "f_ana_cyl_squeeze", Q::Real, [10.0, 1.5, 40.0]),
        Setting {
            id: "count",
            key: "f_ana_cyl_count",
            takes: Takes::Count {
                usual: 1,
                least: 1,
                most: 100,
            },
            when: always,
        },
        number(
            "speed",
            "f_ana_cyl_speed",
            Q::AngularVelocity,
            [3000.0, 1.0, 50_000.0],
        ),
        choice(
            "fuel",
            "f_ana_flame_fuel",
            &["methane", "propane", "hydrogen", "kerosene"],
            &[
                "ana_fuel_methane",
                "ana_fuel_propane",
                "ana_fuel_hydrogen",
                "ana_fuel_kerosene",
            ],
        ),
        number(
            "air_ratio",
            "f_ana_flame_air_ratio",
            Q::Real,
            [1.0, 0.5, 10.0],
        ),
        choice(
            "over",
            "f_ana_cyl_over",
            &["shut", "whole"],
            &["ana_cyl_shut", "ana_cyl_whole"],
        ),
        number(
            "pressure",
            "f_ana_cyl_pressure",
            Q::Pressure,
            [0.1, 1e-3, 2.0],
        ),
        number(
            "temperature",
            "f_ana_cyl_temperature",
            Q::Temperature,
            [330.0, 220.0, 1000.0],
        ),
        by(
            is_shut,
            number("left", "f_ana_cyl_left", Q::Real, [5.0, 0.0, 80.0]),
        ),
        by(
            is_shut,
            angle("shuts", "f_ana_cyl_shuts", [-140.0, -180.0, -1.0]),
        ),
        by(
            is_shut,
            angle("ends", "f_ana_cyl_ends", [130.0, 1.0, 180.0]),
        ),
        by(
            whole,
            number(
                "behind",
                "f_ana_cyl_behind",
                Q::Pressure,
                [0.105, 1e-3, 2.0],
            ),
        ),
        size("in_across", "f_ana_cyl_in_across", 45.0),
        size("in_lift", "f_ana_cyl_in_lift", 11.0),
        share("in_counts", "f_ana_cyl_in_counts"),
        by(
            whole,
            angle("in_opens", "f_ana_cyl_in_opens", [350.0, 180.0, 500.0]),
        ),
        by(
            whole,
            angle("in_closes", "f_ana_cyl_in_closes", [580.0, 540.0, 700.0]),
        ),
        size("out_across", "f_ana_cyl_out_across", 38.0),
        size("out_lift", "f_ana_cyl_out_lift", 10.0),
        share("out_counts", "f_ana_cyl_out_counts"),
        by(
            whole,
            angle("out_opens", "f_ana_cyl_out_opens", [130.0, 40.0, 180.0]),
        ),
        by(
            whole,
            angle("out_closes", "f_ana_cyl_out_closes", [370.0, 270.0, 500.0]),
        ),
        switch("burns", "f_ana_cyl_burns", true),
        by(
            burns,
            angle("fire_from", "f_ana_cyl_fire_from", [-20.0, -120.0, 90.0]),
        ),
        by(
            burns,
            angle("fire_lasts", "f_ana_cyl_fire_lasts", [50.0, 0.1, 180.0]),
        ),
        by(
            burns,
            number("fire_a", "f_ana_cyl_fire_a", Q::Real, [5.0, 0.1, 20.0]),
        ),
        by(
            burns,
            number("fire_m", "f_ana_cyl_fire_m", Q::Real, [2.0, 0.0, 10.0]),
        ),
        by(burns, switch("second", "f_ana_cyl_second", false)),
        by(
            burns_twice,
            number(
                "second_share",
                "f_ana_cyl_second_share",
                Q::Real,
                [20.0, 0.0, 100.0],
            ),
        ),
        by(
            burns_twice,
            angle("second_from", "f_ana_cyl_second_from", [0.0, -120.0, 120.0]),
        ),
        by(
            burns_twice,
            angle("second_lasts", "f_ana_cyl_second_lasts", [60.0, 0.1, 180.0]),
        ),
        by(
            burns,
            choice(
                "zones",
                "f_ana_cyl_zones",
                &["two", "one"],
                &["ana_cyl_two_zones", "ana_cyl_one_zone"],
            ),
        ),
        switch("walls", "f_ana_cyl_walls", true),
        wall("head", "f_ana_cyl_head", 480.0),
        wall("piston", "f_ana_cyl_piston", 500.0),
        wall("sleeve", "f_ana_cyl_sleeve", 420.0),
        by(
            has_walls,
            number("times", "f_ana_cyl_times", Q::Real, [1.0, 0.0, 10.0]),
        ),
        by(
            may_knock,
            choice(
                "knock",
                "f_ana_cyl_knock",
                &["not", "law", "scheme"],
                &[
                    "ana_cyl_knock_not",
                    "ana_cyl_knock_law",
                    "ana_cyl_knock_scheme",
                ],
            ),
        ),
        // 0 and refused until it is typed: no fuel is the usual one.
        by(
            by_law,
            number("wait", "f_ana_cyl_wait", Q::Time, [0.0, 0.0, 1e6]),
        ),
        by(
            by_law,
            number("wait_n", "f_ana_cyl_wait_n", Q::Real, [0.0, 0.0, 5.0]),
        ),
        // K
        by(
            by_law,
            number("wait_b", "f_ana_cyl_wait_b", Q::Real, [0.0, 0.0, 50_000.0]),
        ),
        by(apart, switch("nitric", "f_ana_cyl_nitric", false)),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "goes",
            name: "ana_cyl_table_goes",
            columns: &[
                ("ana_veh_col_where", Q::Real),
                ("ana_cyl_col_energy", Q::Energy),
                ("ana_veh_col_share", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "by_walls",
            name: "ana_cyl_table_walls",
            columns: &[
                ("ana_cyl_col_times", Q::Real),
                ("ana_cyl_work", Q::Energy),
                ("ana_cyl_top_pressure", Q::Pressure),
                ("ana_cyl_col_to_walls", Q::Energy),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        line_chart("pressure", "ana_cyl_chart_pressure", ANGLE, PRESSURE),
        line_chart(
            "round",
            "ana_cyl_chart_round",
            ("ana_axis_cyl_volume", Q::Volume),
            PRESSURE,
        ),
        line_chart(
            "warmth",
            "ana_cyl_chart_warmth",
            ANGLE,
            ("ana_axis_cyl_warmth", Q::Temperature),
        ),
        line_chart(
            "burnt",
            "ana_cyl_chart_burnt",
            ANGLE,
            ("ana_axis_cyl_burnt", Q::Real),
        ),
        line_chart(
            "film",
            "ana_cyl_chart_film",
            ANGLE,
            ("ana_axis_cyl_film", Q::HeatTransfer),
        ),
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("power", "ana_cyl_power", "Power on the Piston", Q::Power),
        told("moment", "ana_cyl_moment", "Moment from the Gas", Q::Moment),
        told("work", "ana_cyl_work", "Work of a Cycle", Q::Energy),
        told(
            "mean_pressure",
            "ana_cyl_mean_pressure",
            "Mean Pressure",
            Q::Pressure,
        ),
        // Percent.
        told(
            "efficiency",
            "ana_cyl_efficiency",
            "Work of the Heat",
            Q::Real,
        ),
        told(
            "top_pressure",
            "ana_cyl_top_pressure",
            "Largest Pressure",
            Q::Pressure,
        ),
        told(
            "top_angle",
            "ana_cyl_top_angle",
            "Angle of the Largest Pressure",
            Q::Angle,
        ),
        told("hottest", "ana_cyl_hottest", "Hottest Gas", Q::Temperature),
        // In an hour.
        told("fuel", "ana_cyl_fuel", "Fuel of an Hour", Q::Mass),
        // Percent.
        told("filled", "ana_cyl_filled", "How Full", Q::Real),
        told("left", "ana_cyl_left", "Burnt Gas Left", Q::Real),
        told("passed", "ana_cyl_passed", "Fuel Passed Through", Q::Real),
        told(
            "smoke",
            "ana_cyl_smoke",
            "Smoke Leaves With",
            Q::Temperature,
        ),
        told(
            "film_mean",
            "ana_cyl_film_mean",
            "Mean Heat Transfer",
            Q::HeatTransfer,
        ),
        told(
            "gas_mean",
            "ana_cyl_gas_mean",
            "Gas as the Walls Feel It",
            Q::Temperature,
        ),
        told("knock_sum", "ana_cyl_knock_sum", "Sum of Waiting", Q::Real),
        told("knock_at", "ana_cyl_knock_at", "Knocks At", Q::Angle),
        // Percent.
        told(
            "knock_left",
            "ana_cyl_knock_left",
            "Not Burnt When It Knocks",
            Q::Real,
        ),
        // Parts in a million of the dry smoke.
        told("nitric", "ana_cyl_nitric", "Nitric Oxide", Q::Real),
    ],
    fields: &[],
    step: None,
};

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;

    #[test]
    fn only_what_counts_is_asked() {
        let usual = Filled::usual(&CYLINDER);
        let is_asked = |f: &Filled<StudyForm>, id: &str| {
            let own = CYLINDER.settings.iter().find(|s| s.id == id).unwrap();
            (own.when)(&f.settings)
        };
        assert!(is_asked(&usual, "shuts") && !is_asked(&usual, "in_lift"));
        assert!(is_asked(&usual, "knock") && !is_asked(&usual, "wait"));
        let whole = usual.with("over", 1.0).unwrap();
        assert!(is_asked(&whole, "in_lift") && !is_asked(&whole, "left"));
        let one = usual.with("zones", 1.0).unwrap();
        assert!(!is_asked(&one, "knock") && !is_asked(&one, "nitric"));
        let cold = one.with("burns", 0.0).unwrap();
        assert!(is_asked(&cold, "knock") && !is_asked(&cold, "fire_from"));
        let by = usual.with("knock", 2.0).unwrap();
        assert!(ignites_by_scheme(&by.settings));
        let vapour = by.with("fuel", 3.0).unwrap();
        assert!(!ignites_by_scheme(&vapour.settings));
    }
}
