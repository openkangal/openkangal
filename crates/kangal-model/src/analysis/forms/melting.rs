// SPDX-License-Identifier: AGPL-3.0-or-later
//! Melting and Sintering study: what a beam melts, how a layer cools in a
//! vacuum, how two metals bow, and how a part of powder shrinks and sags in an
//! oven, by formula (docs/design/melting-and-sintering.md).

use super::{always, ChartForm, Moves, Setting, Settings, StudyForm};
use super::{TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property, StudyKind as Needing};

const ID: &str = "melting";
/// 0 °C in K.
const ZERO: f64 = 273.15;

const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
    when: fn(&Settings) -> bool,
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
        when,
    }
}

fn is_pool(s: &Settings) -> bool {
    s.chosen("what") == "pool"
}

fn is_bed(s: &Settings) -> bool {
    s.chosen("what") == "bed"
}

fn is_strip(s: &Settings) -> bool {
    s.chosen("what") == "strip"
}

fn is_oven(s: &Settings) -> bool {
    s.chosen("what") == "oven"
}

fn melts_as_typed(s: &Settings) -> bool {
    is_pool(s) && s.chosen("melts_by") == "typed"
}

fn is_held(s: &Settings) -> bool {
    is_oven(s) && s.chosen("course") == "held"
}

fn has_span(s: &Settings) -> bool {
    is_oven(s) && s.get("span") > 0.0
}

pub static MELTING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Melting and Sintering",
        family: Family::Heat,
        question: "map_ask_melting",
        command: "ana_case_melting",
        prompt: "prompt_ana_case_melting",
        basis: Basis::Own,
        has_values: |m| m.density > 0.0,
        needing: |_| {
            let warm = Needs::of(Needing::ThermalTransient);
            let all = [Property::Expansion, Property::YieldStrength];
            Some(all.into_iter().fold(warm, Needs::refine))
        },
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "width")),
            SensorKind::Form(Watched::new(ID, "depth")),
            SensorKind::Form(Watched::new(ID, "solid")),
            SensorKind::Form(Watched::new(ID, "sag")),
        ],
        first_sensors: 1,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "what",
            key: "f_ana_melting_what",
            takes: Takes::Choice {
                ids: &["pool", "bed", "strip", "oven"],
                keys: &[
                    "ana_melting_pool",
                    "ana_melting_bed",
                    "ana_melting_strip",
                    "ana_melting_oven",
                ],
                usual: 0,
            },
            when: always,
        },
        // A beam or arc over a thick plate.
        number(
            "power",
            "f_ana_melting_power",
            Q::Power,
            [200.0, 1e-3, 1e6],
            is_pool,
        ),
        // Percent.
        number(
            "stays",
            "f_ana_melting_stays",
            Q::Real,
            [40.0, 0.1, 100.0],
            is_pool,
        ),
        number(
            "speed",
            "f_ana_melting_speed",
            Q::Velocity,
            [800.0, 1e-3, 1e5],
            is_pool,
        ),
        // Four standard deviations; 0: a point.
        number(
            "spot",
            "f_ana_melting_spot",
            Q::Length,
            [0.08, 0.0, 100.0],
            is_pool,
        ),
        number(
            "plate",
            "f_ana_melting_plate",
            Q::Temperature,
            [ZERO + 80.0, 1.0, 5000.0],
            is_pool,
        ),
        Setting {
            id: "melts_by",
            key: "f_ana_melting_melts_by",
            takes: Takes::Choice {
                ids: &["material", "typed"],
                keys: &["ana_melting_by_material", "ana_melting_by_typed"],
                usual: 0,
            },
            when: is_pool,
        },
        number(
            "melts",
            "f_ana_melting_melts",
            Q::Temperature,
            [ZERO + 1400.0, 1.0, 5000.0],
            melts_as_typed,
        ),
        number(
            "apart",
            "f_ana_melting_apart",
            Q::Length,
            [0.1, 1e-4, 100.0],
            is_pool,
        ),
        number(
            "layer",
            "f_ana_melting_layer",
            Q::Length,
            [0.03, 1e-4, 100.0],
            is_pool,
        ),
        // A layer that only radiates.
        number(
            "thick",
            "f_ana_melting_thick",
            Q::Length,
            [2.0, 1e-3, 1e3],
            is_bed,
        ),
        number(
            "area",
            "f_ana_melting_area",
            Q::Area,
            [22_500.0, 1e-3, 1e8],
            is_bed,
        ),
        number(
            "from",
            "f_ana_melting_from",
            Q::Temperature,
            [ZERO + 1000.0, 1.0, 5000.0],
            is_bed,
        ),
        number(
            "room",
            "f_ana_melting_room",
            Q::Temperature,
            [ZERO + 600.0, 1.0, 5000.0],
            is_bed,
        ),
        number(
            "shines",
            "f_ana_melting_shines",
            Q::Real,
            [0.7, 0.01, 1.0],
            is_bed,
        ),
        number(
            "time",
            "f_ana_melting_time",
            Q::Time,
            [60.0, 1e-3, 1e7],
            is_bed,
        ),
        // Two metals, the material of the body below.
        number(
            "below",
            "f_ana_melting_below",
            Q::Length,
            [2.0, 1e-4, 1e4],
            is_strip,
        ),
        number(
            "above",
            "f_ana_melting_above",
            Q::Length,
            [1.0, 1e-4, 1e4],
            is_strip,
        ),
        number(
            "young",
            "f_ana_melting_young",
            Q::Pressure,
            [110e3, 1e-3, 1e7],
            is_strip,
        ),
        // 1e-6/K
        number(
            "grows",
            "f_ana_melting_grows",
            Q::Real,
            [17.0, -100.0, 1000.0],
            is_strip,
        ),
        number(
            "cools",
            "f_ana_melting_cools",
            Q::TemperatureDifference,
            [100.0, -5000.0, 5000.0],
            is_strip,
        ),
        number(
            "length",
            "f_ana_melting_length",
            Q::Length,
            [100.0, 1e-3, 1e5],
            is_strip,
        ),
        // Powder in an oven. Percent.
        number(
            "solid",
            "f_ana_melting_solid",
            Q::Real,
            [60.0, 5.0, 99.0],
            is_oven,
        ),
        Setting {
            id: "course",
            key: "f_ana_melting_course",
            takes: Takes::Choice {
                ids: &["held", "table"],
                keys: &["ana_melting_held", "ana_melting_table"],
                usual: 0,
            },
            when: is_oven,
        },
        number(
            "warmth",
            "f_ana_melting_warmth",
            Q::Temperature,
            [ZERO + 1350.0, 1.0, 5000.0],
            is_held,
        ),
        number(
            "hold",
            "f_ana_melting_hold",
            Q::Time,
            [3600.0, 1.0, 1e8],
            is_held,
        ),
        // MPa·s, of the solid.
        number(
            "viscosity",
            "f_ana_melting_viscosity",
            Q::Real,
            [15_000.0, 1e-6, 1e15],
            is_oven,
        ),
        number(
            "measured_at",
            "f_ana_melting_measured_at",
            Q::Temperature,
            [ZERO + 1350.0, 1.0, 5000.0],
            is_oven,
        ),
        // kJ/mol
        number(
            "energy",
            "f_ana_melting_energy",
            Q::Real,
            [0.0, 0.0, 2000.0],
            is_oven,
        ),
        // N/m
        number(
            "surface",
            "f_ana_melting_surface",
            Q::Real,
            [1.27, 1e-3, 10.0],
            is_oven,
        ),
        // µm, µm³/s and kJ/mol
        number(
            "grain",
            "f_ana_melting_grain",
            Q::Real,
            [1.0, 1e-3, 1e4],
            is_oven,
        ),
        number(
            "coarsens",
            "f_ana_melting_coarsens",
            Q::Real,
            [0.0, 0.0, 1e9],
            is_oven,
        ),
        number(
            "coarsens_energy",
            "f_ana_melting_coarsens_energy",
            Q::Real,
            [0.0, 0.0, 2000.0],
            |s| is_oven(s) && s.get("coarsens") > 0.0,
        ),
        number(
            "pull",
            "f_ana_melting_pull",
            Q::Pressure,
            [0.0, -1000.0, 1000.0],
            is_oven,
        ),
        // 0: nothing spans.
        number(
            "span",
            "f_ana_melting_span",
            Q::Length,
            [0.0, 0.0, 1e4],
            is_oven,
        ),
        number(
            "height",
            "f_ana_melting_height",
            Q::Length,
            [2.0, 1e-3, 1e4],
            has_span,
        ),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "stays",
            name: "f_ana_melting_stays_table",
            columns: &[
                ("ana_col_melting_stays", Q::Real),
                ("ana_col_melting_width", Q::Length),
                ("ana_col_melting_depth", Q::Length),
                ("ana_col_melting_behind", Q::Length),
                ("ana_col_melting_filled", Q::Real),
                ("ana_col_melting_apart", Q::Length),
            ],
            of_steps: false,
        },
        TableForm {
            id: "stress",
            name: "f_ana_melting_stress_table",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_col_melting_stress", Q::Pressure),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "pool",
            name: "f_ana_melting_pool_chart",
            x: ("ana_axis_melting_along", Q::Length),
            y: ("ana_axis_melting_across", Q::Length),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "sets",
            name: "f_ana_melting_sets_chart",
            x: ("ana_axis_melting_depth", Q::Length),
            y: ("ana_axis_melting_cooling", Q::Real),
            logarithmic: [false, true],
        },
        ChartForm {
            id: "warmth",
            name: "f_ana_melting_warmth_chart",
            x: ("ana_axis_melting_time", Q::Time),
            y: ("ana_axis_melting_warmth", Q::Temperature),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "solid",
            name: "f_ana_melting_solid_chart",
            x: ("ana_axis_melting_time", Q::Time),
            y: ("ana_axis_melting_share", Q::Real),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "sag",
            name: "f_ana_melting_sag_chart",
            x: ("ana_axis_melting_time", Q::Time),
            y: ("ana_axis_melting_sag", Q::Length),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("width", "ana_melting_width", "Pool Width", Q::Length),
        told("depth", "ana_melting_depth", "Pool Depth", Q::Length),
        told("behind", "ana_melting_behind", "Pool Tail", Q::Length),
        // K/mm and K/s.
        told("gradient", "ana_melting_gradient", "Slope at Tail", Q::Real),
        told("cooling", "ana_melting_cooling", "Cooling at Tail", Q::Real),
        // Up to 1 nothing is left between the tracks.
        told("filled", "ana_melting_filled", "Track Rule", Q::Real),
        told(
            "after",
            "ana_melting_after",
            "Layer Afterwards",
            Q::Temperature,
        ),
        told("holding", "ana_melting_holding", "Power to Hold", Q::Power),
        told("rise", "ana_melting_rise", "Bow of the Strip", Q::Length),
        told(
            "stress",
            "ana_melting_stress",
            "Largest Stress",
            Q::Pressure,
        ),
        // Percent.
        told("solid", "ana_melting_solid", "Solid Share", Q::Real),
        told("shrinks", "ana_melting_shrinks", "Shrinks by", Q::Real),
        told("oversize", "ana_melting_oversize", "Size to Print", Q::Real),
        told("sag", "ana_melting_sag", "Sag of the Span", Q::Length),
        told(
            "held",
            "ana_melting_held_stress",
            "Stress when Held",
            Q::Pressure,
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
    fn it_asks_only_for_what_was_chosen() {
        let asked = |f: Filled<_>| -> Vec<&str> { f.settings.asked().map(|(s, _)| s.id).collect() };
        let usual = Filled::usual(&MELTING);
        assert!(asked(usual).contains(&"spot") && !asked(usual).contains(&"melts"));
        let oven = usual.with("what", 3.0).unwrap();
        assert!(asked(oven).contains(&"hold") && !asked(oven).contains(&"height"));
        let table = oven.with("course", 1.0).unwrap();
        assert!(!asked(table).contains(&"warmth"));
        assert!(asked(table.with("span", 40.0).unwrap()).contains(&"height"));
        let bed = usual.with("what", 1.0).unwrap();
        assert_eq!(
            asked(bed),
            ["what", "thick", "area", "from", "room", "shines", "time"]
        );
    }
}
