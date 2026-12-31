// SPDX-License-Identifier: AGPL-3.0-or-later
//! A small turbojet, as an example of a long chain: the gas path is sized
//! part after part, both wheels are turned, the hot one also heated by the gas
//! that reaches it; strength, vibration, bursting and life follow, and the
//! shaft on its bearings. Every block is a general one; nothing in
//! the program knows of an engine.

use super::{part, Set, Template};
use kangal_loop::{REQUIREMENT, VARIABLE};

const LEAST: &[(&str, Set)] = &[("at_least", Set::Yes)];

pub(super) static TEMPLATE: Template = Template {
    name: "graph_template_engine",
    about: "graph_template_engine_about",
    parts: &[
        part("Compressor", "sizing.compressor@1", [0.0, 0.0]).with(&[
            ("mass_flow", 0.4),
            ("pressure_ratio", 3.0),
            ("diameter", 90.0),
        ]),
        part("Combustor", "sizing.heating@1", [1.0, 0.0]).with(&[
            ("mass_flow", 0.4),
            ("wanted", 1050.0),
            ("loss", 0.06),
        ]),
        part("Losses of the shaft", "math.divide@1", [1.0, 2.0]).with(&[("b", 0.97)]),
        part("Turbine", "sizing.axial_turbine@1", [2.0, 0.0]).with(&[("tip", 90.0)]),
        part("Nozzle", "sizing.nozzle@1", [3.0, 0.0]),
        part("Thrust", REQUIREMENT, [4.0, 0.0])
            .set(LEAST)
            .with(&[("limit", 150.0)]),
        part("Compressor diameter", VARIABLE, [1.0, 3.0]),
        part("Turbine diameter", VARIABLE, [3.0, 2.0]),
        part("Turbine hub", VARIABLE, [3.0, 3.0]),
        part("Compressor width", VARIABLE, [1.0, 7.0]),
        part("Compressor eye", VARIABLE, [1.0, 8.0]),
        part("Speed of the compressor", "design.condition@1", [2.0, 7.0]),
        part("Strength of the compressor", "study.static@1", [3.0, 7.0]),
        part("Compressor strong enough", REQUIREMENT, [5.0, 7.0])
            .set(LEAST)
            .with(&[("limit", 1.3)]),
        part("Bursting of the compressor", "study.burst@1", [4.0, 8.0]),
        part("Compressor does not burst", REQUIREMENT, [5.0, 8.2])
            .set(LEAST)
            .with(&[("limit", 1.2)]),
        part("Speed of the wheel", "design.condition@1", [2.0, 4.0]),
        part("Gas at the wheel", "design.condition@1", [1.0, 5.0]),
        part("Heat in the wheel", "study.heat@1", [2.0, 5.0]),
        part("Strength of the wheel", "study.static@1", [3.0, 4.2]),
        part("Vibration of the wheel", "study.frequency@1", [4.0, 2.0]),
        part("Life of the wheel", "study.fatigue@1", [4.0, 5.0]),
        part("Bursting of the wheel", "study.burst@1", [4.0, 3.4]),
        part("Creep of the wheel", "study.creep_life@1", [4.0, 6.2]),
        part("Wheel does not burst", REQUIREMENT, [5.0, 2.4])
            .set(LEAST)
            .with(&[("limit", 1.2)]),
        part("Speeds looked at", "math.multiply@1", [1.0, 9.4]).with(&[("b", 3.0)]),
        part("Balls of the bearings", "study.rolling@1", [2.0, 9.4]),
        part("Bearings last", REQUIREMENT, [3.0, 10.6])
            .set(LEAST)
            .with(&[("limit", 100.0)]),
        part("Shaft on its bearings", "study.rotor@1", [3.0, 9.4]),
        part("Critical over running speed", "math.divide@1", [4.0, 9.4]),
        part("Runs below its critical speed", REQUIREMENT, [5.0, 9.4])
            .set(LEAST)
            .with(&[("limit", 1.2)]),
        part("Strong enough", REQUIREMENT, [5.0, 3.6])
            .set(LEAST)
            .with(&[("limit", 1.3)]),
        part("Lasts long enough", REQUIREMENT, [5.0, 5.0])
            .set(LEAST)
            .with(&[("limit", 1.0)]),
    ],
    wires: &[
        [
            ("Compressor", "outlet_temperature"),
            ("Combustor", "temperature"),
        ],
        [("Compressor", "outlet_pressure"), ("Combustor", "pressure")],
        [("Compressor", "power"), ("Losses of the shaft", "a")],
        [("Losses of the shaft", "result"), ("Turbine", "power")],
        [("Compressor", "speed"), ("Turbine", "speed")],
        [("Combustor", "outlet_flow"), ("Turbine", "mass_flow")],
        [
            ("Combustor", "outlet_temperature"),
            ("Turbine", "temperature"),
        ],
        [("Combustor", "outlet_pressure"), ("Turbine", "pressure")],
        [("Combustor", "outlet_flow"), ("Nozzle", "mass_flow")],
        [("Turbine", "outlet_temperature"), ("Nozzle", "temperature")],
        [("Turbine", "outlet_pressure"), ("Nozzle", "pressure")],
        [("Nozzle", "thrust"), ("Thrust", "value")],
        [("Compressor", "diameter"), ("Compressor diameter", "value")],
        [("Turbine", "tip_diameter"), ("Turbine diameter", "value")],
        [("Turbine", "hub_diameter"), ("Turbine hub", "value")],
        [("Compressor", "speed"), ("Speed of the wheel", "value")],
        [("Compressor", "width"), ("Compressor width", "value")],
        [("Compressor", "eye_diameter"), ("Compressor eye", "value")],
        [
            ("Compressor", "speed"),
            ("Speed of the compressor", "value"),
        ],
        [
            ("Speed of the compressor", "condition"),
            ("Strength of the compressor", "conditions"),
        ],
        [
            ("Strength of the compressor", "safety_factor"),
            ("Compressor strong enough", "value"),
        ],
        [
            ("Strength of the compressor", "solution"),
            ("Bursting of the compressor", "solution"),
        ],
        [
            ("Bursting of the compressor", "burst_times"),
            ("Compressor does not burst", "value"),
        ],
        [
            ("Combustor", "outlet_temperature"),
            ("Gas at the wheel", "value"),
        ],
        [
            ("Gas at the wheel", "condition"),
            ("Heat in the wheel", "conditions"),
        ],
        [
            ("Strength of the wheel", "solution"),
            ("Bursting of the wheel", "solution"),
        ],
        [
            ("Heat in the wheel", "temperature"),
            ("Bursting of the wheel", "warmth"),
        ],
        [
            ("Bursting of the wheel", "burst_times"),
            ("Wheel does not burst", "value"),
        ],
        [
            ("Strength of the wheel", "solution"),
            ("Creep of the wheel", "solution"),
        ],
        [
            ("Heat in the wheel", "temperature"),
            ("Creep of the wheel", "course_of_heat"),
        ],
        [
            ("Compressor", "speed"),
            ("Balls of the bearings", "running"),
        ],
        [
            ("Balls of the bearings", "life"),
            ("Bearings last", "value"),
        ],
        [
            ("Balls of the bearings", "bearing"),
            ("Shaft on its bearings", "bearing"),
        ],
        [
            ("Compressor", "speed"),
            ("Shaft on its bearings", "running"),
        ],
        [("Compressor", "speed"), ("Speeds looked at", "a")],
        [
            ("Speeds looked at", "result"),
            ("Balls of the bearings", "most"),
        ],
        [
            ("Speeds looked at", "result"),
            ("Shaft on its bearings", "most"),
        ],
        [
            ("Shaft on its bearings", "critical_speed"),
            ("Critical over running speed", "a"),
        ],
        [
            ("Compressor", "speed"),
            ("Critical over running speed", "b"),
        ],
        [
            ("Critical over running speed", "result"),
            ("Runs below its critical speed", "value"),
        ],
        [
            ("Heat in the wheel", "temperature"),
            ("Strength of the wheel", "temperature"),
        ],
        [
            ("Speed of the wheel", "condition"),
            ("Strength of the wheel", "conditions"),
        ],
        [
            ("Strength of the wheel", "loaded"),
            ("Vibration of the wheel", "loaded"),
        ],
        [
            ("Strength of the wheel", "solution"),
            ("Life of the wheel", "solution"),
        ],
        [
            ("Strength of the wheel", "safety_factor"),
            ("Strong enough", "value"),
        ],
        [
            ("Life of the wheel", "fatigue_safety"),
            ("Lasts long enough", "value"),
        ],
    ],
};
