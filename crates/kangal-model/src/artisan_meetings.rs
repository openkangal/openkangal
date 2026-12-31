// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks for where things meet (docs/design/artisan-core.md §18): two
//! planes, two bodies that touch or run into each other, and a body cut by
//! many tools into all its pieces.

use crate::artisan_features::nearest;
use crate::artisan_geometry::{shape_of, Shape};
use crate::artisan_nodes::{kplane, list, node, num, port};
use crate::artisan_solids::body_in;
use glam::DVec3;
use kangal_artisan::node::{Call, Group, NodeDef};
use kangal_artisan::{GeometryKind, Value, ValueType as T};
use kangal_kernel::boolean::split::{plane_cutter, split, Keep, SplitError};
use kangal_kernel::boolean::{intersect, BooleanResult};
use kangal_kernel::brep::Solid;
use kangal_kernel::tol;

/// The most pieces a body is cut into.
const MAX_PIECES: usize = 1_000;

fn two_planes(c: &mut Call) -> Result<(), String> {
    let (a, b) = (kplane(&c.plane(0)?)?, kplane(&c.plane(1)?)?);
    let (na, nb) = (a.normal(), b.normal());
    let along = na.cross(nb);
    let l2 = along.length_squared();
    if l2 < 1e-18 {
        c.warn("the planes are parallel: they meet nowhere");
        return Ok(());
    }
    // The point of the line nearest to the first plane's origin.
    let away = (b.origin - a.origin).dot(nb);
    let p = a.origin + along.cross(na) * (away / l2);
    c.set(0, Value::Point(p));
    c.set(1, Value::Vector(along.normalize()));
    c.set(2, num(na.angle_between(nb)));
    Ok(())
}

fn clash(c: &mut Call) -> Result<(), String> {
    let (a, b) = (body_in(c, 0)?, body_in(c, 1)?);
    if let BooleanResult::Solid { solid, .. } =
        intersect(&a, &b).map_err(|e| format!("the bodies cannot be compared: {e}"))?
    {
        let volume = kangal_kernel::measure::solid_properties(&solid).map_or(0.0, |p| p.volume);
        let state = Value::Text("clash".into());
        c.set(0, state);
        c.set(1, Value::Bool(true));
        c.set(2, num(volume));
        c.set(3, num(0.0));
        c.set(4, Shape::new(GeometryKind::Body, solid, None)?.into_value());
        return Ok(());
    }
    let (ga, gb) = (c.geometry(0)?, c.geometry(1)?);
    let (Some(a), Some(b)) = (ga.downcast::<Shape>(), gb.downcast::<Shape>()) else {
        return Err("the bodies were not made by this part".into());
    };
    let gap = nearest(c, a, b).ok_or("the distance cannot be measured")?;
    let touch = gap.distance <= tol::LINEAR;
    let state = if touch { "contact" } else { "clear" };
    c.set(0, Value::Text(state.into()));
    c.set(1, Value::Bool(false));
    c.set(2, num(0.0));
    c.set(3, num(gap.distance));
    Ok(())
}

/// The sheets that cut `body`: planes as squares larger than it.
fn cutters(c: &Call, body: &Solid) -> Result<Vec<Solid>, String> {
    let mut out = Vec::new();
    for v in c.list(1) {
        out.push(match &v {
            Value::Plane(p) => {
                let p = kplane(p)?;
                plane_cutter(p.origin, p.normal(), body).ok_or("a plane cannot be used")?
            }
            _ => match shape_of(&v) {
                Some(s) if s.kind == GeometryKind::Surface => s.solid.clone(),
                _ => {
                    return Err(format!(
                        "planes and surfaces cut a body, not {}",
                        v.ty().name()
                    ))
                }
            },
        });
    }
    Ok(out)
}

/// The two sides of `piece`; one when the cutter passes it by.
fn sides(piece: Solid, cutter: &Solid) -> Result<Vec<Solid>, String> {
    let mut out = Vec::new();
    for keep in [Keep::Front, Keep::Back] {
        match split(&piece, cutter, keep) {
            Ok(half) => out.push(half.body),
            Err(SplitError::Empty) => {}
            Err(e) => return Err(format!("no split: {e}")),
        }
    }
    if out.is_empty() {
        out.push(piece);
    }
    Ok(out)
}

fn split_into_pieces(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let cutters = cutters(c, &body)?;
    let mut pieces = vec![body];
    for (k, cutter) in cutters.iter().enumerate() {
        let mut next = Vec::new();
        for piece in pieces {
            if c.cancelled() {
                return Ok(());
            }
            next.extend(sides(piece, cutter).map_err(|e| format!("tool {}: {e}", k + 1))?);
        }
        if next.len() > MAX_PIECES {
            return Err(format!("more than {MAX_PIECES} pieces"));
        }
        pieces = next;
    }
    let made: Result<Vec<Value>, String> = pieces
        .into_iter()
        .map(|p| Ok(Shape::new(GeometryKind::Body, p, None)?.into_value()))
        .collect();
    c.set_list(0, made?);
    Ok(())
}

/// The blocks of this file, for the part's registry.
pub fn meeting_nodes() -> Vec<NodeDef> {
    let g = Group::Topology;
    let xz = Value::Plane(kangal_artisan::Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    });
    vec![
        node(
            "intersect.planes@1",
            "Planes meet",
            g,
            "Gives the line in which two planes meet, as a point on it and its direction.",
            vec![
                port("a", T::Plane, "The first plane.").default(crate::artisan_nodes::xy()),
                port("b", T::Plane, "The second plane.").default(xz),
            ],
            vec![
                port("point", T::Point, "A point on the line."),
                port("direction", T::Vector, "The unit direction of the line."),
                port("angle", T::Number, "The angle between the planes, in radians."),
            ],
            vec![],
            two_planes,
        ),
        node(
            "body.clash@1",
            "Clash",
            g,
            "Says whether two bodies run into each other, touch or are clear, by how much, and gives the volume they share.",
            vec![
                port("a", T::Body, "The first body."),
                port("b", T::Body, "The second body."),
            ],
            vec![
                port("state", T::Text, "clash, contact or clear."),
                port("clash", T::Bool, "They share a volume."),
                port("volume", T::Number, "The volume they share, in mm3."),
                port("distance", T::Number, "The gap between them, in mm."),
                port("body", T::Body, "What they share."),
            ],
            vec![],
            clash,
        ),
        node(
            "solid.pieces@1",
            "Cut into pieces",
            Group::Solids,
            "Cuts a body with many planes and surfaces and keeps all the pieces.",
            vec![
                port("body", T::Body, "The body."),
                list("tools", T::Any, "The planes and surfaces; each reaches through the body."),
            ],
            vec![list("bodies", T::Body, "The pieces.")],
            vec![],
            split_into_pieces,
        ),
    ]
}
