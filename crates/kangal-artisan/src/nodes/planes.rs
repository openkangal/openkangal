// SPDX-License-Identifier: AGPL-3.0-or-later
//! More nodes for planes, vectors and sets of points
//! (docs/design/artisan-core.md §17).

use super::{def, item, list, tree};
use crate::node::{Call, Group};
use crate::registry::Registry;
use crate::tree::{Path, Tree};
use crate::value::{Plane, Value, ValueType as T};
use glam::{DQuat, DVec3};
use std::f64::consts::{FRAC_PI_3, TAU};

/// Shorter than this a direction is none.
const TINY: f64 = 1e-9;
/// The most points one grid makes.
const MAX_POINTS: i64 = 1_000_000;

/// The plane at `origin` with its x axis along `x` and `y` on the side of
/// its y axis.
fn plane_of(origin: DVec3, x: DVec3, y: DVec3) -> Option<Plane> {
    let x = x.try_normalize()?;
    let y = (y - x * y.dot(x)).try_normalize()?;
    Some(Plane { origin, x, y })
}

fn set_plane(c: &mut Call, p: Option<Plane>, why: &str) -> Result<(), String> {
    match p {
        Some(p) => c.set(0, Value::Plane(p)),
        None => c.warn(format!("{why}; that item is left out")),
    }
    Ok(())
}

fn three_points(c: &mut Call) -> Result<(), String> {
    let (a, b, p) = (c.vec3(0)?, c.vec3(1)?, c.vec3(2)?);
    let flat = (b - a).cross(p - a).length() <= TINY * (b - a).length().max(1.0);
    let plane = if flat {
        None
    } else {
        plane_of(a, b - a, p - a)
    };
    set_plane(c, plane, "three points on a line give no plane")
}

fn axes(c: &mut Call) -> Result<(), String> {
    let plane = plane_of(c.vec3(0)?, c.vec3(1)?, c.vec3(2)?);
    set_plane(c, plane, "parallel axes give no plane")
}

fn offset(c: &mut Call) -> Result<(), String> {
    let (mut p, d, turn) = (c.plane(0)?, c.num(1)?, c.num(2)?);
    let q = DQuat::from_axis_angle(p.normal(), turn);
    p.origin += p.normal() * d;
    (p.x, p.y) = (q * p.x, q * p.y);
    c.set(0, Value::Plane(p));
    Ok(())
}

fn parts(c: &mut Call) -> Result<(), String> {
    let p = c.plane(0)?;
    c.set(0, Value::Point(p.origin));
    c.set(1, Value::Vector(p.x));
    c.set(2, Value::Vector(p.y));
    c.set(3, Value::Vector(p.normal()));
    Ok(())
}

fn angle(c: &mut Call) -> Result<(), String> {
    let (a, b) = (c.vec3(0)?, c.vec3(1)?);
    if a.length() < TINY || b.length() < TINY {
        c.warn("a vector without length has no angle; that item is left out");
        return Ok(());
    }
    // By the tangent: exact near 0 and 180 degrees too.
    c.set(0, Value::Number(a.cross(b).length().atan2(a.dot(b))));
    Ok(())
}

fn turn(c: &mut Call) -> Result<(), String> {
    let (v, axis, a) = (c.vec3(0)?, c.vec3(1)?, c.num(2)?);
    let axis = axis.try_normalize().ok_or("the axis has no direction")?;
    c.set(0, Value::Vector(DQuat::from_axis_angle(axis, a) * v));
    Ok(())
}

fn polar(p: &Plane, angle: f64, radius: f64, height: f64) -> DVec3 {
    p.at(radius * angle.cos(), radius * angle.sin()) + p.normal() * height
}

fn polar_point(c: &mut Call) -> Result<(), String> {
    let p = polar(&c.plane(0)?, c.num(1)?, c.num(2)?, c.num(3)?);
    c.set(0, Value::Point(p));
    Ok(())
}

/// Two counts whose product a grid can hold.
fn counts(c: &Call, a: usize, b: usize) -> Result<(i64, i64), String> {
    let (m, n) = (c.int(a)?, c.int(b)?);
    let fits = m >= 0 && n >= 0 && m.saturating_mul(n) <= MAX_POINTS;
    fits.then_some((m, n))
        .ok_or_else(|| format!("{m} x {n} is not between none and {MAX_POINTS} points"))
}

fn polar_grid(c: &mut Call) -> Result<(), String> {
    let (p, step) = (c.plane(0)?, c.num(1)?);
    let (rings, spokes) = counts(c, 2, 3)?;
    let mut out = Tree::new();
    for ring in 0..rings {
        let r = step * (ring + 1) as f64;
        let at = |k| polar(&p, TAU * k as f64 / spokes as f64, r, 0.0);
        let points = (0..spokes).map(|k| Value::Point(at(k)));
        out.append(Path::new(&[ring as u32]), points.collect::<Vec<_>>());
    }
    c.set_tree(0, out);
    Ok(())
}

fn hex_grid(c: &mut Call) -> Result<(), String> {
    let (p, step) = (c.plane(0)?, c.num(1)?);
    let (columns, rows) = counts(c, 2, 3)?;
    let height = step * FRAC_PI_3.sin();
    let mut out = Tree::new();
    for row in 0..rows {
        // Every second row stands in the gaps of the one before.
        let shift = if row % 2 == 1 { 0.5 } else { 0.0 };
        let at = |k| p.at((k as f64 + shift) * step, row as f64 * height);
        let points = (0..columns).map(|k| Value::Point(at(k)));
        out.append(Path::new(&[row as u32]), points.collect::<Vec<_>>());
    }
    c.set_tree(0, out);
    Ok(())
}

fn points(c: &Call, port: usize) -> Vec<DVec3> {
    let read = |v: &Value| match v {
        Value::Point(p) => Some(*p),
        _ => None,
    };
    c.list(port).iter().filter_map(read).collect()
}

fn distinct(c: &mut Call) -> Result<(), String> {
    let near = c.num(1)?.max(0.0);
    let mut kept: Vec<DVec3> = Vec::new();
    let mut map = Vec::new();
    for p in points(c, 0) {
        let found = kept.iter().position(|q| q.distance(p) <= near);
        let k = found.unwrap_or(kept.len());
        if found.is_none() {
            kept.push(p);
        }
        map.push(Value::Integer(k as i64));
    }
    c.set_list(0, kept.into_iter().map(Value::Point).collect());
    c.set_list(1, map);
    Ok(())
}

fn closest_of(c: &mut Call) -> Result<(), String> {
    let p = c.vec3(0)?;
    let mut order: Vec<(f64, usize, DVec3)> = points(c, 1)
        .into_iter()
        .enumerate()
        .map(|(i, q)| (q.distance(p), i, q))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    order.truncate(c.int(2)?.max(0) as usize);
    c.set_list(0, order.iter().map(|o| Value::Point(o.2)).collect());
    c.set_list(
        1,
        order.iter().map(|o| Value::Integer(o.1 as i64)).collect(),
    );
    c.set_list(2, order.iter().map(|o| Value::Number(o.0)).collect());
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    let g = Group::Vectors;
    let origin = || Value::Point(DVec3::ZERO);
    let point = |name, summary| item(name, T::Point, summary).default(origin());
    let vector = |name, v, summary| item(name, T::Vector, summary).default(Value::Vector(v));
    let number = |name, v, summary| item(name, T::Number, summary).default(Value::Number(v));
    let whole = |name, v, summary| item(name, T::Integer, summary).default(Value::Integer(v));
    let base =
        || item("plane", T::Plane, "The plane.").default(Value::Plane(Plane::xy(DVec3::ZERO)));
    let plane = || vec![item("plane", T::Plane, "The plane.")];
    let mut add = |id, title, summary, inputs, outputs, run| {
        r.add(def(id, title, g, summary, inputs, outputs, run));
    };
    add(
        "plane.three_points@1",
        "Plane through three points",
        "Makes the plane through three points.",
        vec![
            point("origin", "Its origin."),
            item("on_x", T::Point, "A point on its x axis.").default(Value::Point(DVec3::X)),
            item("side", T::Point, "A point on the side of its y axis.")
                .default(Value::Point(DVec3::Y)),
        ],
        plane(),
        three_points,
    );
    add(
        "plane.axes@1",
        "Plane from axes",
        "Makes the plane at a point along two directions.",
        vec![
            point("origin", "Its origin."),
            vector("x", DVec3::X, "Its x axis."),
            vector("y", DVec3::Y, "Its y axis, made square to x."),
        ],
        plane(),
        axes,
    );
    add(
        "plane.offset@1",
        "Move plane",
        "Moves a plane along its normal and turns it about it.",
        vec![
            base(),
            number("distance", 10.0, "How far along the normal."),
            number("turn", 0.0, "The turn, in radians."),
        ],
        plane(),
        offset,
    );
    add(
        "plane.parts@1",
        "Plane parts",
        "Takes a plane apart.",
        vec![base()],
        vec![
            item("origin", T::Point, "Its origin."),
            item("x", T::Vector, "Its x axis."),
            item("y", T::Vector, "Its y axis."),
            item("normal", T::Vector, "Its normal."),
        ],
        parts,
    );
    add(
        "vector.angle@1",
        "Angle between",
        "Measures the angle between two vectors.",
        vec![
            vector("a", DVec3::X, "The first."),
            vector("b", DVec3::Y, "The second."),
        ],
        vec![item(
            "angle",
            T::Number,
            "The angle, in radians, at most half a turn.",
        )],
        angle,
    );
    add(
        "vector.turn@1",
        "Turn vector",
        "Turns a vector about an axis.",
        vec![
            vector("vector", DVec3::X, "The vector."),
            vector("axis", DVec3::Z, "The direction of the axis."),
            number("angle", 0.0, "The angle, in radians."),
        ],
        vec![item("vector", T::Vector, "The turned vector.")],
        turn,
    );
    add(
        "vector.polar@1",
        "Polar point",
        "Makes a point by its angle and its distance from the origin of a plane.",
        vec![
            base(),
            number("angle", 0.0, "The angle from the x axis, in radians."),
            number("radius", 10.0, "The distance from the origin."),
            number("height", 0.0, "The height over the plane."),
        ],
        vec![item("point", T::Point, "The point.")],
        polar_point,
    );
    let branches = |summary| vec![tree("points", T::Point, summary)];
    add(
        "vector.polar_grid@1",
        "Polar grid",
        "Makes points on rings round the origin of a plane.",
        vec![
            base(),
            number("spacing", 10.0, "From one ring to the next."),
            whole("rings", 3, "How many rings."),
            whole("spokes", 12, "How many points on each."),
        ],
        branches("The points, one branch per ring."),
        polar_grid,
    );
    add(
        "vector.hex_grid@1",
        "Triangular grid",
        "Makes rows of points in which every point is as far from all its neighbours.",
        vec![
            base(),
            number("spacing", 10.0, "The distance between neighbours."),
            whole("columns", 5, "How many points in a row."),
            whole("rows", 5, "How many rows."),
        ],
        branches("The points, one branch per row."),
        hex_grid,
    );
    add(
        "vector.distinct@1",
        "Distinct points",
        "Gives points that lie together only once.",
        vec![
            list("points", T::Point, "The points."),
            number("near", 1e-3, "How close together counts as the same."),
        ],
        vec![
            list("points", T::Point, "The points left."),
            list(
                "indices",
                T::Integer,
                "For each point given, which one stands for it.",
            ),
        ],
        distinct,
    );
    add(
        "vector.closest_of@1",
        "Closest points",
        "Finds the points of a set that are nearest to a point, the nearest first.",
        vec![
            point("point", "The point."),
            list("set", T::Point, "The points searched."),
            whole("count", 1, "How many to give."),
        ],
        vec![
            list("points", T::Point, "The nearest points."),
            list("indices", T::Integer, "Their places in the set."),
            list("distances", T::Number, "How far they are."),
        ],
        closest_of,
    );
}

#[cfg(test)]
mod tests {
    use crate::nodes::testing::*;
    use crate::{Input, Output, Value};
    use glam::DVec3;

    fn p(x: f64, y: f64, z: f64) -> Value {
        Value::Point(DVec3::new(x, y, z))
    }

    fn i(v: Value) -> Input {
        Input::Item(v)
    }

    fn whole(v: i64) -> Input {
        Input::Item(Value::Integer(v))
    }

    fn plane(v: Value) -> crate::Plane {
        match v {
            Value::Plane(p) => p,
            v => panic!("{v:?}"),
        }
    }

    fn point(v: &Value) -> DVec3 {
        match v {
            Value::Point(p) | Value::Vector(p) => *p,
            v => panic!("{v:?}"),
        }
    }

    #[test]
    fn planes_are_made_moved_and_taken_apart() {
        let given = vec![
            i(p(0.0, 0.0, 5.0)),
            i(p(2.0, 0.0, 5.0)),
            i(p(1.0, 3.0, 5.0)),
        ];
        let made = plane(run("plane.three_points@1", given).item(0));
        assert!((made.normal() - DVec3::Z).length() < 1e-12);
        let on_line = vec![
            i(p(0.0, 0.0, 0.0)),
            i(p(1.0, 1.0, 0.0)),
            i(p(2.0, 2.0, 0.0)),
        ];
        assert!(run("plane.three_points@1", on_line).none(0));
        let quarter = n(std::f64::consts::FRAC_PI_2);
        let moved = plane(
            run(
                "plane.offset@1",
                vec![i(Value::Plane(made)), n(3.0), quarter],
            )
            .item(0),
        );
        assert!((moved.origin - DVec3::Z * 8.0).length() < 1e-12);
        assert!((moved.x - DVec3::Y).length() < 1e-12);
        let parts = run("plane.parts@1", vec![i(Value::Plane(moved))]);
        assert!((point(&parts.item(3)) - DVec3::Z).length() < 1e-12);
    }

    #[test]
    fn grids_are_even_and_points_are_found() {
        let xy = || i(Value::Plane(crate::Plane::xy(DVec3::ZERO)));
        let grid = run("vector.hex_grid@1", vec![xy(), n(10.0), whole(3), whole(2)]);
        let Output::Tree(t) = &grid.outputs[0] else {
            panic!("a tree")
        };
        let all: Vec<DVec3> = t.values().map(point).collect();
        assert_eq!(all.len(), 6);
        assert!((all[0].distance(all[3]) - 10.0).abs() < 1e-12);
        assert!((all[1].distance(all[3]) - 10.0).abs() < 1e-12);
        let rings = run(
            "vector.polar_grid@1",
            vec![xy(), n(5.0), whole(2), whole(4)],
        );
        let Output::Tree(t) = &rings.outputs[0] else {
            panic!("a tree")
        };
        assert!(t
            .values()
            .skip(4)
            .all(|v| (point(v).length() - 10.0).abs() < 1e-12));

        let set = || Input::List(vec![p(9.0, 0.0, 0.0), p(1.0, 0.0, 0.0), p(1.0, 1e-4, 0.0)]);
        let near = run(
            "vector.closest_of@1",
            vec![i(p(0.0, 0.0, 0.0)), set(), whole(1)],
        );
        assert_eq!(near.list(1), [Value::Integer(1)]);
        let once = run("vector.distinct@1", vec![set(), n(1e-3)]);
        assert_eq!(once.list(0).len(), 2);
        assert_eq!(once.list(1)[2], Value::Integer(1));
    }

    #[test]
    fn vectors_turn_and_have_angles() {
        let v = |x, y| i(Value::Vector(DVec3::new(x, y, 0.0)));
        let a = num(run("vector.angle@1", vec![v(1.0, 0.0), v(-1.0, 0.0)]).item(0));
        assert!((a - std::f64::consts::PI).abs() < 1e-12);
        let z = i(Value::Vector(DVec3::Z));
        let t = run(
            "vector.turn@1",
            vec![v(2.0, 0.0), z, n(std::f64::consts::FRAC_PI_2)],
        );
        assert!((point(&t.item(0)) - DVec3::Y * 2.0).length() < 1e-12);
    }
}
