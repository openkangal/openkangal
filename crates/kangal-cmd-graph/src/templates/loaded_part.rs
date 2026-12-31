// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part under loads, such as a bracket: strong, stiff and lasting enough,
//! and as light as can be.

use super::{part, Set, Template};
use kangal_loop::{REQUIREMENT, SEARCH, VARIABLE};

const LEAST: &[(&str, Set)] = &[("at_least", Set::Yes)];

pub(super) static TEMPLATE: Template = Template {
    name: "graph_template_part",
    about: "graph_template_part_about",
    parts: &[
        part("Dimension to vary", VARIABLE, [0.0, 0.0])
            .set(&[("low", Set::Number(2.0)), ("high", Set::Number(12.0))]),
        part("Strength", "study.static@1", [0.0, 1.0]),
        part("Vibration", "study.frequency@1", [1.0, 0.0]).with(&[("modes", 3.0)]),
        part("Life", "study.fatigue@1", [1.0, 2.6]),
        part("First mode", "list.item@1", [2.0, 0.0]),
        part("Strong enough", REQUIREMENT, [2.0, 1.2])
            .set(LEAST)
            .with(&[("limit", 1.5)]),
        part("Stiff enough", REQUIREMENT, [2.6, 0.0])
            .set(LEAST)
            .with(&[("limit", 100.0)]),
        part("Lasts long enough", REQUIREMENT, [2.0, 2.6])
            .set(LEAST)
            .with(&[("limit", 1.0)]),
        part("As light as possible", SEARCH, [3.4, 1.2]),
    ],
    wires: &[
        [("Strength", "loaded"), ("Vibration", "loaded")],
        [("Strength", "solution"), ("Life", "solution")],
        [("Strength", "safety_factor"), ("Strong enough", "value")],
        [("Vibration", "frequencies"), ("First mode", "list")],
        [("First mode", "item"), ("Stiff enough", "value")],
        [("Life", "fatigue_safety"), ("Lasts long enough", "value")],
        [("Strength", "mass"), ("As light as possible", "least")],
        [("Strong enough", "use"), ("As light as possible", "limits")],
        [("Stiff enough", "use"), ("As light as possible", "limits")],
        [
            ("Lasts long enough", "use"),
            ("As light as possible", "limits"),
        ],
    ],
};
