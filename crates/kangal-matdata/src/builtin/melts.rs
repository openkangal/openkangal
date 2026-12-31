// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the plastics of the built-in library behave as they are moulded
//! (docs/design/material-data.md, "Sources"; docs/design/moulding.md, "The
//! melt"). Only constants whose authors measured them and published them
//! openly.

use crate::material::Material;
use crate::slot::Slot;
use crate::unit::Unit;
use crate::value::{Quality, Value};

const WEN: &str = "Wen et al., Polymers 13 (2021) 4094, tables 1 and 2 (CC BY)";
const HUBMANN: &str = "Hubmann et al., Polymers 15 (2023) 3147 (CC BY)";
const PINA: &str = "Pina-Estany et al., Int. Commun. Heat Mass Transfer 81 (2017) 131";
const PADILHA: &str = "Padilha J\u{fa}nior et al., Pol\u{ed}meros 25 (2015) 3 (CC BY)";
const CRYSTALS: &str = "Polymers 12 (2020) 2063 (CC BY): a homopolymer crystallizes, DSC";

/// One melt: its limit in Pa, viscosity in Pa·s, temperatures in K.
struct Flow {
    name: &'static str,
    /// Which one was measured.
    grade: &'static str,
    source: &'static str,
    exponent: f64,
    limit: f64,
    viscosity: f64,
    reference: f64,
    /// K/MPa.
    by_pressure: f64,
    fall: f64,
    span: f64,
    freezes: (f64, &'static str),
    /// W/(m·K).
    conductivity: f64,
    /// J/(cm³·K).
    capacity: f64,
    heat: &'static str,
}

const FLOWS: &[Flow] = &[
    Flow {
        name: "PS",
        grade: "Polyrex PG-33",
        source: WEN,
        exponent: 0.261,
        limit: 2.42e4,
        viscosity: 1.94e13,
        reference: 363.15,
        by_pressure: 0.0,
        fall: 31.29,
        span: 51.57,
        freezes: (370.86, PADILHA),
        conductivity: 0.259,
        capacity: 2.08,
        heat: WEN,
    },
    Flow {
        name: "ABS",
        grade: "Polylac PA-757",
        source: WEN,
        exponent: 0.277,
        limit: 6.17e4,
        viscosity: 7.14e13,
        reference: 363.15,
        by_pressure: 0.0,
        fall: 31.99,
        span: 51.57,
        freezes: (363.15, WEN),
        conductivity: 0.235,
        capacity: 2.27,
        heat: WEN,
    },
    Flow {
        name: "PP",
        grade: "Globalene 6331, homopolymer",
        source: WEN,
        exponent: 0.310,
        limit: 1.59e4,
        viscosity: 3.92e19,
        reference: 263.15,
        by_pressure: 0.0,
        fall: 46.48,
        span: 51.57,
        freezes: (384.45, CRYSTALS),
        conductivity: 0.279,
        capacity: 2.05,
        heat: WEN,
    },
    Flow {
        name: "PC",
        grade: "Lexan OQ1028, an easy flowing grade",
        source: HUBMANN,
        exponent: 0.0,
        limit: 1.1e6,
        viscosity: 6.0e11,
        reference: 413.15,
        by_pressure: 0.2,
        fall: 30.0,
        span: 51.6,
        freezes: (417.06, PADILHA),
        conductivity: 0.173,
        // 1700 J/(kg·K) at 1.06 g/cm³, that of the melt at 300 °C.
        capacity: 1.80,
        heat: PINA,
    },
];

/// `b1` to `b4` of the melt and of the solid, `b5` to `b9`; cm³/g, K, MPa.
const VOLUMES: &[(&str, [f64; 13])] = &[
    (
        "PS",
        [
            0.9767, 0.000506, 154.65, 0.0030, 0.9748, 0.000213, 275.87, 0.0018, 370.86, 0.3924,
            0.0, 0.0, 0.0,
        ],
    ),
    (
        "PC",
        [
            0.8590, 0.000553, 151.39, 0.0034, 0.8575, 0.000192, 249.21, 0.0021, 417.06, 0.2687,
            0.0, 0.0, 0.0,
        ],
    ),
    (
        "PP",
        [
            1.3082, 0.0010, 66.84, 0.0048, 1.1804, 0.000517, 110.82, 0.0064, 452.86, 0.0057,
            0.3644, 0.1429, 0.1133,
        ],
    ),
    (
        "PMMA",
        [
            0.8603, 0.000511, 277.56, 0.0075, 0.8625, 0.000275, 257.75, 0.0045, 375.30, 0.3485,
            0.0, 0.0, 0.0,
        ],
    ),
    (
        "PA6",
        [
            1.0002, 0.000659, 132.00, 0.0029, 0.9600, 0.000489, 125.96, 0.0078, 501.95, 0.0835,
            0.0406, 0.0890, 0.0029,
        ],
    ),
];

const TAIT: [Slot; 13] = [
    Slot::TaitMelt1,
    Slot::TaitMelt2,
    Slot::TaitMelt3,
    Slot::TaitMelt4,
    Slot::TaitSolid1,
    Slot::TaitSolid2,
    Slot::TaitSolid3,
    Slot::TaitSolid4,
    Slot::Tait5,
    Slot::Tait6,
    Slot::Tait7,
    Slot::Tait8,
    Slot::Tait9,
];

fn find<'a>(materials: &'a mut [Material], name: &str) -> &'a mut Material {
    let own = materials.iter_mut().find(|m| m.name == name);
    own.unwrap_or_else(|| panic!("no material {name}"))
}

/// Gives the plastics what is known of their melts.
pub(super) fn give(materials: &mut [Material]) {
    for f in FLOWS {
        let own = find(materials, f.name);
        let measured = format!("Measured on {}; another grade flows otherwise", f.grade);
        let mut put = |slot: Slot, value: Value, source: &str| {
            let value = value.sourced(Quality::Measured, source).note(&measured);
            own.set_slot(slot, Some(value)).expect("the unit fits");
        };
        for (slot, v) in [
            (Slot::MeltExponent, f.exponent),
            (Slot::MeltLimit, f.limit),
            (Slot::MeltViscosity, f.viscosity),
            (Slot::MeltReference, f.reference),
            (Slot::MeltByPressure, f.by_pressure),
            (Slot::MeltFall, f.fall),
            (Slot::MeltSpan, f.span),
        ] {
            put(slot, Value::constant(v, slot.usual_unit()), f.source);
        }
        let (freezes, source) = f.freezes;
        put(
            Slot::MeltFreezes,
            Value::constant(freezes, Unit::Kelvin),
            source,
        );
        for (slot, v) in [
            (Slot::MeltConductivity, f.conductivity),
            (Slot::MeltCapacity, f.capacity),
        ] {
            put(slot, Value::constant(v, slot.usual_unit()), f.heat);
        }
    }
    for (name, values) in VOLUMES {
        let own = find(materials, name);
        let crystals = values[10] > 0.0;
        let count = if crystals { 13 } else { 10 };
        for (slot, v) in TAIT.into_iter().zip(values).take(count) {
            let value = Value::constant(*v, slot.usual_unit()).sourced(Quality::Measured, PADILHA);
            own.set_slot(slot, Some(value)).expect("the unit fits");
        }
    }
}
