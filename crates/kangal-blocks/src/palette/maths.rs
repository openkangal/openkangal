// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is counted, at once or over time.

use super::{boxed, Joints, Setting, Sort, Takes, Usual};
use crate::part::Part;
use crate::signals::{Bent, Function, Integral, Product, Weighted};
use kangal_artisan::node::Group;
use Usual::{Number, Text};

const VALUE: &[(&str, &str)] = &[("value", "What comes out")];
const INPUT: &[Takes] = &[Takes("input", None, "What goes in")];

pub(super) const SORTS: &[Sort] = &[
    Sort {
        id: "time.sum@1",
        title: "Sum",
        summary: "a + b + c + d; what has no wire is 0.",
        group: Group::Maths,
        takes: &[
            Takes("a", Some(0.0), "The first number"),
            Takes("b", Some(0.0), "The second number"),
            Takes("c", Some(0.0), "The third number"),
            Takes("d", Some(0.0), "The fourth number"),
        ],
        gives: VALUE,
        joints: Joints::None,
        options: &[],
        make: |_| boxed(Weighted::of(&[1.0; 4])),
    },
    Sort {
        id: "time.difference@1",
        title: "Difference",
        summary: "a less b.",
        group: Group::Maths,
        takes: &[
            Takes("a", Some(0.0), "The first number"),
            Takes("b", Some(0.0), "What is taken off it"),
        ],
        gives: VALUE,
        joints: Joints::None,
        options: &[],
        make: |_| boxed(Weighted::of(&[1.0, -1.0])),
    },
    Sort {
        id: "time.gain@1",
        title: "Gain",
        summary: "So many times the input, and a number.",
        group: Group::Maths,
        takes: INPUT,
        gives: VALUE,
        joints: Joints::None,
        options: &[
            Setting("times", Number(1.0), "So many times"),
            Setting("plus", Number(0.0), "What is added"),
        ],
        make: |g| {
            boxed(Weighted {
                weights: vec![g.number("times")?],
                plus: g.number("plus")?,
            })
        },
    },
    Sort {
        id: "time.product@1",
        title: "Product",
        summary: "a times b.",
        group: Group::Maths,
        takes: &[
            Takes("a", Some(1.0), "The first number"),
            Takes("b", Some(1.0), "The second number"),
        ],
        gives: VALUE,
        joints: Joints::None,
        options: &[],
        make: |_| boxed(Product(2)),
    },
    Sort {
        id: "time.divide@1",
        title: "Quotient",
        summary: "a divided by b.",
        group: Group::Maths,
        takes: &[
            Takes("a", None, "What is divided"),
            Takes("b", None, "By what"),
        ],
        gives: VALUE,
        joints: Joints::None,
        options: &[],
        make: |_| boxed(Function::Divide),
    },
    Sort {
        id: "time.power@1",
        title: "Power",
        summary: "a to the power of b.",
        group: Group::Maths,
        takes: &[
            Takes("a", None, "What is multiplied by itself"),
            Takes("b", Some(2.0), "How often"),
        ],
        gives: VALUE,
        joints: Joints::None,
        options: &[],
        make: |_| boxed(Function::Power),
    },
    Sort {
        id: "time.function@1",
        title: "Function",
        summary: "A function of one number; angles count in radians.",
        group: Group::Maths,
        takes: INPUT,
        gives: VALUE,
        joints: Joints::None,
        options: &[Setting(
            "kind",
            Text("sin"),
            "sin, cos, tan, atan, root, exp, ln or size (without its sign)",
        )],
        make: |g| {
            let all = [
                ("sin", Some(Function::Sine)),
                ("cos", Some(Function::Cosine)),
                ("tan", Some(Function::Tangent)),
                ("atan", Some(Function::ArcTangent)),
                ("root", Some(Function::Root)),
                ("exp", Some(Function::Exponential)),
                ("ln", Some(Function::Logarithm)),
                ("size", None),
            ];
            Ok(match g.one_of("kind", &all)? {
                Some(own) => Box::new(own) as Box<dyn Part>,
                None => Box::new(Bent::size()) as Box<dyn Part>,
            })
        },
    },
    Sort {
        id: "time.table@1",
        title: "Table",
        summary: "Goes straight from one row of a table to the next, and is level beyond them.",
        group: Group::Maths,
        takes: INPUT,
        gives: VALUE,
        joints: Joints::None,
        options: &[Setting(
            "rows",
            Text("0 0; 1 1"),
            "Pairs of input and value: 0 0; 1 5; 2 6",
        )],
        make: |g| Ok(Box::new(Bent::table(g.rows("rows")?)?)),
    },
    Sort {
        id: "time.integral@1",
        title: "Integral",
        summary: "Adds its input up over time, within limits.",
        group: Group::Maths,
        takes: INPUT,
        gives: VALUE,
        joints: Joints::None,
        options: &[
            Setting("start", Number(0.0), "What it begins with"),
            Setting("low", Number(-1e300), "It stops there on its way down"),
            Setting("high", Number(1e300), "It stops there on its way up"),
        ],
        make: |g| {
            let limits = [g.number("low")?, g.number("high")?];
            Ok(Box::new(Integral::new(g.number("start")?, limits)?))
        },
    },
];
