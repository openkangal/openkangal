// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bits, numbers of a few bits, and a system found from two signals.

use super::{boxed, sort, Given, Joints, Setting, Sort, Takes, Usual};
use crate::signals::{Counter, Digits, Latch, Pair};
use crate::BlockError;
use kangal_artisan::node::Group;
use kangal_artisan::Node;
use Usual::Number;

/// Two signals from which a linear system is found after the run.
pub const FOUND: &str = "time.found_system@1";

/// What is asked of a [`FOUND`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    pub every: f64,
    pub order: Option<usize>,
    pub late: usize,
}

pub(super) fn asked(node: &Node, name: &str) -> Result<Asked, BlockError> {
    let Some(sort) = sort(&node.ty) else {
        return BlockError::drawn(format!("{name}: this version has no such block"));
    };
    let g = Given { node, sort, name };
    let whole = |id: &str, most: f64| -> Result<usize, BlockError> {
        let v = g.number(id)?;
        match (0.0..=most).contains(&v) && v.fract() == 0.0 {
            true => Ok(v as usize),
            false => g.wrong(format_args!("{id} is a whole number from 0 to {most}")),
        }
    };
    Ok(Asked {
        every: g.above_0("beat")?,
        order: Some(whole("order", 6.0)?).filter(|o| *o > 0),
        late: whole("late", 10_000.0)?,
    })
}

pub(super) const SORTS: &[Sort] = &[
    Sort {
        id: "time.counter@1",
        title: "Counter",
        summary: "Counts how often its input comes on (above 0.5); after its last number it goes on with 0.",
        group: Group::Control,
        takes: &[Takes("input", None, "What is counted")],
        gives: &[("count", "How often it came on")],
        joints: Joints::None,
        options: &[Setting("bits", Number(8.0), "With 2 bits it counts 0, 1, 2, 3")],
        make: |g| boxed(Counter::new(g.number("bits")?)?),
    },
    Sort {
        id: "time.latch@1",
        title: "Set and Reset",
        summary: "Remembers one bit: it comes on with set and goes off with reset, which counts more.",
        group: Group::Control,
        takes: &[
            Takes("set", None, "Above 0.5 it comes on"),
            Takes("reset", Some(0.0), "Above 0.5 it goes off"),
        ],
        gives: &[("value", "1 or 0")],
        joints: Joints::None,
        options: &[],
        make: |_| boxed(Latch),
    },
    Sort {
        id: "time.digits@1",
        title: "Signal to Number",
        summary: "Reads its input at each beat as a whole number of some bits, as a converter does.",
        group: Group::Control,
        takes: &[Takes("input", None, "From 0 to the range; what lies outside is cut")],
        gives: &[
            ("number", "The whole number"),
            ("back", "What it stands for: off by half a step at most"),
        ],
        joints: Joints::None,
        options: &[
            Setting("bits", Number(8.0), "How many, 1 to 32"),
            Setting("range", Number(5.0), "The input that gives the largest number"),
            Setting("beat", Number(0.01), "From one reading to the next, s"),
        ],
        make: |g| {
            let (bits, range) = (g.number("bits")?, g.number("range")?);
            boxed(Digits::new(bits, range, g.number("beat")?)?)
        },
    },
    Sort {
        id: FOUND,
        title: "Found System",
        summary: "After the run a linear system is found that makes the output of the input, both as they were at even beats. Give it measured signals by Table over Time, or two places of the diagram.",
        group: Group::Output,
        takes: &[
            Takes("input", None, "What goes into the system; it has to move"),
            Takes("output", None, "What comes out of it"),
        ],
        gives: &[],
        joints: Joints::None,
        options: &[
            Setting("beat", Number(0.1), "From one reading to the next, s"),
            Setting("order", Number(0.0), "1 to 6; 0: the smallest that fits as well as the best"),
            Setting("late", Number(1.0), "Beats from the input to its first effect"),
        ],
        make: |g| boxed(Pair::new(g.number("beat")?)?),
    },
];
