// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pump: its wheel is sized for a flow and a head, the flow through it is
//! computed, and its pressure loads the part.

use super::{part, Set, Template};
use kangal_loop::{REQUIREMENT, VARIABLE};

pub(super) static TEMPLATE: Template = Template {
    name: "graph_template_pump",
    about: "graph_template_pump_about",
    parts: &[
        part("Pump", "sizing.pump@1", [0.0, 0.0]).with(&[
            ("flow", 0.02),
            ("head", 30.0),
            ("speed", 2900.0),
        ]),
        part("Wheel diameter", VARIABLE, [1.0, 0.0]),
        part("Outlet width", VARIABLE, [1.0, 1.0]),
        part("Eye diameter", VARIABLE, [1.0, 2.0]),
        part("Flow through it", "study.flow_through@1", [2.0, 0.0]),
        part("Speed of the wheel", "design.condition@1", [1.0, 3.0]).with(&[("value", 2900.0)]),
        part("Strength", "study.static@1", [3.0, 0.0]),
        part("Strong enough", REQUIREMENT, [4.0, 0.0])
            .set(&[("at_least", Set::Yes)])
            .with(&[("limit", 1.5)]),
    ],
    wires: &[
        [("Pump", "diameter"), ("Wheel diameter", "value")],
        [("Pump", "width"), ("Outlet width", "value")],
        [("Pump", "eye_diameter"), ("Eye diameter", "value")],
        [("Flow through it", "pressure"), ("Strength", "pressure")],
        [
            ("Speed of the wheel", "condition"),
            ("Strength", "conditions"),
        ],
        [("Strength", "safety_factor"), ("Strong enough", "value")],
    ],
};
