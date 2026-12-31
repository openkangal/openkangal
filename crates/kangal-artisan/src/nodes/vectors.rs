// SPDX-License-Identifier: AGPL-3.0-or-later
//! Point, vector and plane nodes, and the publish nodes.

use super::{def, item, tree};
use crate::node::{Call, Group};
use crate::registry::Registry;
use crate::tree::{Path, Tree};
use crate::value::{Plane, Value, ValueType as T};
use glam::DVec3;

/// Lengths below this are zero for unit vectors and normals.
const TINY: f64 = 1e-12;

fn construct(c: &mut Call) -> Result<(), String> {
    let p = DVec3::new(c.num(0)?, c.num(1)?, c.num(2)?);
    c.set(0, Value::Point(p));
    Ok(())
}

fn deconstruct(c: &mut Call) -> Result<(), String> {
    let p = c.vec3(0)?;
    c.set(0, Value::Number(p.x));
    c.set(1, Value::Number(p.y));
    c.set(2, Value::Number(p.z));
    Ok(())
}

fn two_points(c: &mut Call) -> Result<(), String> {
    let v = c.vec3(1)? - c.vec3(0)?;
    c.set(0, Value::Vector(v));
    c.set(1, Value::Number(v.length()));
    Ok(())
}

fn unit(c: &mut Call) -> Result<(), String> {
    let v = c.vec3(0)?;
    if v.length() < TINY {
        c.warn("a zero vector has no direction; that item is left out");
        return Ok(());
    }
    c.set(0, Value::Vector(v.normalize()));
    Ok(())
}

fn amplitude(c: &mut Call) -> Result<(), String> {
    let v = c.vec3(0)?;
    let a = c.num(1)?;
    if v.length() < TINY {
        c.warn("a zero vector has no direction; that item is left out");
        return Ok(());
    }
    c.set(0, Value::Vector(v.normalize() * a));
    Ok(())
}

fn plane(c: &mut Call) -> Result<(), String> {
    let o = c.vec3(0)?;
    let n = c.vec3(1)?;
    match Plane::from_normal(o, n) {
        Some(p) if n.length() >= TINY => c.set(0, Value::Plane(p)),
        _ => c.warn("a zero normal gives no plane; that item is left out"),
    }
    Ok(())
}

fn on_plane(c: &mut Call) -> Result<(), String> {
    let p = c.plane(0)?;
    let (u, v) = (c.num(1)?, c.num(2)?);
    c.set(0, Value::Point(p.at(u, v)));
    Ok(())
}

/// The most points a grid node makes in one run.
pub const MAX_GRID_POINTS: i64 = 1_000_000;

fn grid(c: &mut Call) -> Result<(), String> {
    let p = c.plane(0)?;
    let (sx, sy) = (c.num(1)?, c.num(2)?);
    let (nx, ny) = (c.int(3)?, c.int(4)?);
    if nx < 1 || ny < 1 {
        c.warn("a grid needs at least one point each way; nothing is made");
        return Ok(());
    }
    if nx.saturating_mul(ny) > MAX_GRID_POINTS {
        return Err(format!(
            "a grid of {nx} x {ny} points is above the limit of {MAX_GRID_POINTS}"
        ));
    }
    let mut t = Tree::new();
    for i in 0..nx {
        if c.cancelled() {
            return Ok(());
        }
        let column = (0..ny).map(|j| Value::Point(p.at(sx * i as f64, sy * j as f64)));
        t.append(Path::new(&[i as u32]), column);
    }
    c.set_tree(0, t);
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    let g = Group::Vectors;
    let zero = || Value::Number(0.0);
    let origin = || Value::Point(DVec3::ZERO);
    let x = || Value::Vector(DVec3::X);
    let z = || Value::Vector(DVec3::Z);
    r.add(def(
        "vector.point@1",
        "Construct point",
        g,
        "Makes a point from its x, y and z.",
        vec![
            item("x", T::Number, "The x coordinate.").default(zero()),
            item("y", T::Number, "The y coordinate.").default(zero()),
            item("z", T::Number, "The z coordinate.").default(zero()),
        ],
        vec![item("point", T::Point, "The point.")],
        construct,
    ));
    r.add(def(
        "vector.deconstruct@1",
        "Deconstruct point",
        g,
        "Gives the x, y and z of a point or vector.",
        vec![item("point", T::Point, "The point.").default(origin())],
        vec![
            item("x", T::Number, "The x coordinate."),
            item("y", T::Number, "The y coordinate."),
            item("z", T::Number, "The z coordinate."),
        ],
        deconstruct,
    ));
    r.add(def(
        "vector.two_points@1",
        "Vector two points",
        g,
        "Gives the vector from a to b and its length.",
        vec![
            item("a", T::Point, "Where it starts.").default(origin()),
            item("b", T::Point, "Where it ends.").default(origin()),
        ],
        vec![
            item("vector", T::Vector, "b minus a."),
            item("length", T::Number, "The distance from a to b."),
        ],
        two_points,
    ));
    r.add(def(
        "vector.distance@1",
        "Distance",
        g,
        "Gives the distance between two points.",
        vec![
            item("a", T::Point, "The first point.").default(origin()),
            item("b", T::Point, "The second point.").default(origin()),
        ],
        vec![item("distance", T::Number, "The distance from a to b.")],
        |c| {
            let d = c.vec3(0)?.distance(c.vec3(1)?);
            c.set(0, Value::Number(d));
            Ok(())
        },
    ));
    r.add(def(
        "vector.grid@1",
        "Point grid",
        g,
        "Makes a rectangular grid of points in a plane: one branch per column (along the plane's x axis), the points of a column going along its y axis.",
        vec![
            item("plane", T::Plane, "The plane; the first point is its origin.")
                .default(Value::Plane(Plane::xy(DVec3::ZERO))),
            item("spacing_x", T::Number, "The distance between columns.")
                .default(Value::Number(10.0)),
            item("spacing_y", T::Number, "The distance between rows.")
                .default(Value::Number(10.0)),
            item("count_x", T::Integer, "How many columns.").default(Value::Integer(5)),
            item("count_y", T::Integer, "How many points per column.")
                .default(Value::Integer(5)),
        ],
        vec![tree("points", T::Point, "The points, one branch per column.")],
        grid,
    ));
    r.add(def(
        "vector.unit@1",
        "Unit vector",
        g,
        "Gives the vector of length 1 in the same direction.",
        vec![item("vector", T::Vector, "The vector.").default(x())],
        vec![item("vector", T::Vector, "The unit vector.")],
        unit,
    ));
    r.add(def(
        "vector.amplitude@1",
        "Amplitude",
        g,
        "Gives the vector in the same direction with the given length.",
        vec![
            item("vector", T::Vector, "The vector.").default(x()),
            item("amplitude", T::Number, "The new length.").default(Value::Number(1.0)),
        ],
        vec![item("vector", T::Vector, "The vector.")],
        amplitude,
    ));
    r.add(def(
        "vector.cross@1",
        "Cross product",
        g,
        "Gives the vector square to both a and b (right-handed).",
        vec![
            item("a", T::Vector, "The first vector.").default(x()),
            item("b", T::Vector, "The second vector.").default(Value::Vector(DVec3::Y)),
        ],
        vec![item("vector", T::Vector, "a × b.")],
        |c| {
            let v = c.vec3(0)?.cross(c.vec3(1)?);
            c.set(0, Value::Vector(v));
            Ok(())
        },
    ));
    r.add(def(
        "vector.dot@1",
        "Dot product",
        g,
        "Gives the dot product of a and b.",
        vec![
            item("a", T::Vector, "The first vector.").default(x()),
            item("b", T::Vector, "The second vector.").default(x()),
        ],
        vec![item("result", T::Number, "a · b.")],
        |c| {
            let v = c.vec3(0)?.dot(c.vec3(1)?);
            c.set(0, Value::Number(v));
            Ok(())
        },
    ));
    r.add(def(
        "vector.plane@1",
        "Plane from point and normal",
        g,
        "Makes the plane through a point, square to a normal.",
        vec![
            item("origin", T::Point, "A point of the plane.").default(origin()),
            item("normal", T::Vector, "The direction square to the plane.").default(z()),
        ],
        vec![item("plane", T::Plane, "The plane.")],
        plane,
    ));
    r.add(def(
        "vector.on_plane@1",
        "Point on plane",
        g,
        "Gives the point at (u, v) in a plane's own axes.",
        vec![
            item("plane", T::Plane, "The plane.").default(Value::Plane(Plane::xy(DVec3::ZERO))),
            item("u", T::Number, "Along the plane's x axis.").default(zero()),
            item("v", T::Number, "Along the plane's y axis.").default(zero()),
        ],
        vec![item("point", T::Point, "The point.")],
        on_plane,
    ));
    let pass: crate::node::RunFn = |c| {
        let v = c.value(0)?.clone();
        c.set(0, v);
        Ok(())
    };
    r.add(def(
        "output.number@1",
        "Publish number",
        Group::Output,
        "Marks numbers to publish: each becomes a parameter of the part.",
        vec![item("value", T::Number, "The numbers.")],
        vec![item("value", T::Number, "The same numbers.")],
        pass,
    ));
    r.add(def(
        "output.point@1",
        "Publish point",
        Group::Output,
        "Marks points to publish: each becomes a point of the part.",
        vec![item("point", T::Point, "The points.")],
        vec![item("point", T::Point, "The same points.")],
        pass,
    ));
}

#[cfg(test)]
mod tests {
    use crate::nodes::testing::*;
    use crate::value::{Plane, Value};
    use crate::Input;
    use glam::DVec3;

    fn v(x: f64, y: f64, z: f64) -> Input {
        Input::Item(Value::Vector(DVec3::new(x, y, z)))
    }

    fn p(x: f64, y: f64, z: f64) -> Input {
        Input::Item(Value::Point(DVec3::new(x, y, z)))
    }

    #[test]
    fn vector_nodes() {
        assert_eq!(
            run("vector.point@1", vec![n(1.0), n(2.0), n(3.0)]).item(0),
            Value::Point(DVec3::new(1.0, 2.0, 3.0))
        );
        let d = run("vector.deconstruct@1", vec![p(1.0, 2.0, 3.0)]);
        assert_eq!(
            (num(d.item(0)), num(d.item(1)), num(d.item(2))),
            (1.0, 2.0, 3.0)
        );
        let t = run(
            "vector.two_points@1",
            vec![p(1.0, 0.0, 0.0), p(4.0, 4.0, 0.0)],
        );
        assert_eq!(t.item(0), Value::Vector(DVec3::new(3.0, 4.0, 0.0)));
        assert_eq!(num(t.item(1)), 5.0);
        assert_eq!(
            run("vector.unit@1", vec![v(0.0, 3.0, 0.0)]).item(0),
            Value::Vector(DVec3::Y)
        );
        assert!(run("vector.unit@1", vec![v(0.0, 0.0, 0.0)]).none(0));
        assert_eq!(
            run("vector.amplitude@1", vec![v(0.0, 3.0, 0.0), n(2.0)]).item(0),
            Value::Vector(DVec3::new(0.0, 2.0, 0.0))
        );
        assert_eq!(
            run("vector.cross@1", vec![v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)]).item(0),
            Value::Vector(DVec3::Z)
        );
        assert_eq!(
            num(run("vector.dot@1", vec![v(1.0, 2.0, 0.0), v(3.0, 1.0, 0.0)]).item(0)),
            5.0
        );
        let pl = run("vector.plane@1", vec![p(0.0, 0.0, 5.0), v(0.0, 0.0, 1.0)]).item(0);
        let Value::Plane(pl) = pl else { panic!() };
        assert!((pl.normal() - DVec3::Z).length() < 1e-12);
        assert!(run("vector.plane@1", vec![p(0.0, 0.0, 0.0), v(0.0, 0.0, 0.0)]).none(0));
        assert_eq!(
            run(
                "vector.on_plane@1",
                vec![
                    Input::Item(Value::Plane(Plane::xy(DVec3::Z))),
                    n(2.0),
                    n(3.0)
                ]
            )
            .item(0),
            Value::Point(DVec3::new(2.0, 3.0, 1.0))
        );
        assert_eq!(num(run("output.number@1", vec![n(4.0)]).item(0)), 4.0);
        assert_eq!(
            run("output.point@1", vec![p(1.0, 1.0, 1.0)]).item(0),
            Value::Point(DVec3::ONE)
        );
    }
}
