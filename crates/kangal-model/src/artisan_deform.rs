// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks that bend space (artisan-core.md §18): bend, twist, taper, shear
//! and pull a curve, surface or body. They call the kernel's `deform`, which
//! the Deform command uses; a stretch is a block of its own.

use crate::artisan_geometry::Shape;
use crate::artisan_nodes::{input_shape, node, num, port, set_shape, ALL};
use glam::DVec3;
use kangal_artisan::node::{Call, Group, NodeDef, PortSpec, RunFn};
use kangal_artisan::{Value, ValueType as T};
use kangal_kernel::deform::{deformed, Axis, Deformation};

fn apply(c: &mut Call, how: &Deformation) -> Result<(), String> {
    let made = input_shape(c, 0, &ALL, |s| {
        deformed(&s.solid, how).map_err(|e| format!("not deformed: {e}"))
    })?;
    set_shape(c, 0, Shape::of_body(made))
}

/// The axis on inputs 1 and 2, with the direction across it on input 3.
fn axis(c: &Call, directed: bool) -> Result<Axis, String> {
    let side = if directed { c.vec3(3)? } else { DVec3::ZERO };
    Axis::new(c.vec3(1)?, c.vec3(2)?, side)
        .ok_or_else(|| "the axis needs two different points".to_owned())
}

fn bend(c: &mut Call) -> Result<(), String> {
    let (axis, angle) = (axis(c, true)?, c.num(4)?);
    apply(c, &Deformation::Bend { axis, angle })
}

fn twist(c: &mut Call) -> Result<(), String> {
    let (axis, angle) = (axis(c, false)?, c.num(3)?);
    apply(c, &Deformation::Twist { axis, angle })
}

fn taper(c: &mut Call) -> Result<(), String> {
    let (axis, factor) = (axis(c, false)?, c.num(3)?);
    apply(c, &Deformation::Taper { axis, factor })
}

fn shear(c: &mut Call) -> Result<(), String> {
    let (axis, offset) = (axis(c, true)?, c.num(4)?);
    apply(c, &Deformation::Shear { axis, offset })
}

fn pull(c: &mut Call) -> Result<(), String> {
    let (center, vector, radius) = (c.vec3(1)?, c.vec3(2)?, c.num(3)?);
    apply(
        c,
        &Deformation::Pull {
            center,
            radius,
            vector,
        },
    )
}

fn amount(name: &'static str, v: f64, summary: &'static str) -> PortSpec {
    port(name, T::Number, summary).default(num(v))
}

/// The ports of the axis, then `more`.
fn along(more: Vec<PortSpec>) -> Vec<PortSpec> {
    let mut out = vec![
        port("start", T::Point, "Where the axis starts; it stays there.")
            .default(Value::Point(DVec3::ZERO)),
        port(
            "end",
            T::Point,
            "Where the axis ends and the whole change is reached.",
        )
        .default(Value::Point(DVec3::Z * 100.0)),
    ];
    out.extend(more);
    out
}

fn toward() -> PortSpec {
    port(
        "side",
        T::Vector,
        "The direction it goes to, across the axis.",
    )
    .default(Value::Vector(DVec3::X))
}

fn block(
    id: &'static str,
    title: &'static str,
    summary: &'static str,
    ports: Vec<PortSpec>,
    run: RunFn,
) -> NodeDef {
    let mut inputs = vec![port("geometry", T::Geometry, "The curve, surface or body.")];
    inputs.extend(ports);
    let out = vec![port("geometry", T::Geometry, "The changed geometry.")];
    node(
        id,
        title,
        Group::Transform,
        summary,
        inputs,
        out,
        vec![],
        run,
    )
}

/// The blocks of this file, for the part's registry.
pub fn deform_nodes() -> Vec<NodeDef> {
    let turn = |summary| amount("angle", std::f64::consts::FRAC_PI_4, summary);
    vec![
        block(
            "transform.bend@1",
            "Bend",
            "Bends geometry so that a straight axis becomes an arc of the same length.",
            along(vec![toward(), turn("The angle of the arc, in radians.")]),
            bend,
        ),
        block(
            "transform.twist@1",
            "Twist",
            "Turns geometry about an axis, more and more from its start to its end.",
            along(vec![turn("The angle at the end, in radians.")]),
            twist,
        ),
        block(
            "transform.taper@1",
            "Taper",
            "Makes geometry narrower or wider from the start of an axis to its end.",
            along(vec![amount(
                "factor",
                0.8,
                "How many times as wide it is at the end.",
            )]),
            taper,
        ),
        block(
            "transform.shear@1",
            "Shear",
            "Leans geometry over: its end moves sideways and its start stays.",
            along(vec![
                toward(),
                amount("distance", 5.0, "How far the end moves, in mm."),
            ]),
            shear,
        ),
        block(
            "transform.pull@1",
            "Pull",
            "Pulls geometry out at a point, less and less away from it.",
            vec![
                port("point", T::Point, "Where it is pulled.").default(Value::Point(DVec3::ZERO)),
                port("vector", T::Vector, "How far and where to.")
                    .default(Value::Vector(DVec3::Z * 5.0)),
                amount(
                    "radius",
                    30.0,
                    "From this distance on nothing moves, in mm.",
                ),
            ],
            pull,
        ),
    ]
}
