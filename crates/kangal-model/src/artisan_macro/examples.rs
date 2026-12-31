// SPDX-License-Identifier: AGPL-3.0-or-later
//! Macros to start from.

/// A macro with the names of its inputs and outputs.
pub struct Example {
    pub name: &'static str,
    pub inputs: &'static str,
    pub outputs: &'static str,
    pub text: &'static str,
}

/// The first is what a new block has.
pub const EXAMPLES: &[Example] = &[
    Example {
        name: "Even spacing",
        inputs: "length = 100, largest = 30, margin = 10",
        outputs: "count, spacing, places",
        text: "\
// Holes along a length, at most `largest` from each other.
let free = length - 2 * margin;
if free <= 0 { fail(\"the margins leave no room\"); }
let gaps = max(1, ceil(free / largest));
count = gaps + 1;
spacing = free / gaps;
places = [];
for i in 0..count { places.push(margin + i * spacing); }
",
    },
    Example {
        name: "Next size of a series",
        inputs: "wanted = 23, sizes: list",
        outputs: "size, spare",
        text: "\
// The smallest size of a list that is large enough.
for s in sizes {
    if s >= wanted && (size == nil || s < size) { size = s; }
}
if size == nil { fail(`no size reaches ${wanted}`); }
spare = size - wanted;
",
    },
    Example {
        name: "Points on a spiral",
        inputs: "radius = 20, growth = 5, turns = 3, steps = 24",
        outputs: "points: point",
        text: "\
// `steps` points in each turn; the radius grows by `growth` a turn.
points = [];
for i in 0..=round(turns * steps) {
    let turn = i / steps;
    let r = radius + growth * turn;
    points.push([r * cos(360 * turn), r * sin(360 * turn), 0]);
}
",
    },
];
