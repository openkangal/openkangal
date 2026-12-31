// SPDX-License-Identifier: AGPL-3.0-or-later
//! The block *Curve from a table* (docs/design/table-curve.md): the points of
//! a text of numbers and the curve through them, read and made as the
//! command of the workbenches does.

use crate::artisan_geometry::{Profile, Shape};
use crate::artisan_nodes::{kplane, node, num, opt, port, set_shape, xy};
use crate::artisan_solids::choice;
use crate::doc::FeatureId;
use crate::projection::wire_elements;
use crate::table_curve::{curve_of, shape_of, TableCurve, TableUnit, TableWay};
use crate::wireframe::wire_body;
use kangal_artisan::node::{Call, Group, NodeDef};
use kangal_artisan::{Value, ValueType as T};
use kangal_kernel::geom::Plane;
use kangal_kernel::point_curve::Made;

/// Three numbers of columns, `1, 2, 3`; empty: the first with numbers.
fn columns(text: &str, table: &str) -> Result<[usize; 3], String> {
    if text.trim().is_empty() {
        let shape = shape_of(table).ok_or("the table has no line with numbers")?;
        return Ok(shape.suggested);
    }
    let mut out = [0; 3];
    let parts: Vec<&str> = text.split(',').collect();
    if parts.len() > 3 {
        return Err(format!("'{text}' names more than three columns"));
    }
    for (slot, part) in out.iter_mut().zip(parts) {
        let part = part.trim();
        *slot = part
            .parse()
            .map_err(|_| format!("'{part}' is no number of a column"))?;
    }
    Ok(out)
}

/// A flat curve keeps its profile (it can be extruded).
fn shape(made: &Made, plane: &Plane) -> Result<Shape, String> {
    let flat = wire_body(FeatureId(0), &made.pieces).ok().filter(|wire| {
        let points = &wire.solid.vertices;
        points.iter().all(|p| {
            let off = (*p - plane.origin).dot(plane.normal()).abs();
            off <= kangal_kernel::tol::LINEAR
        })
    });
    let curves = flat.and_then(|wire| wire_elements(plane, &wire).ok());
    match curves {
        Some(curves) => Shape::of_profile(Profile {
            plane: *plane,
            curves: curves.into_iter().map(|c| c.1).collect(),
        }),
        None => Shape::of_pieces(&made.pieces),
    }
}

fn table(c: &mut Call) -> Result<(), String> {
    let plane = kplane(&c.plane(0)?)?;
    let text = c.text(1)?;
    let (closed, scale, tolerance, corner) = (c.bool(2)?, c.num(3)?, c.num(4)?, c.num(5)?);
    if text.trim().is_empty() {
        c.warn("the table is empty; no curve is made");
        return Ok(());
    }
    let units: Vec<(&str, TableUnit)> = ["um", "mm", "cm", "m", "in", "ft"]
        .into_iter()
        .zip(TableUnit::ALL)
        .collect();
    let lines = choice(c, "way", &[("spline", false), ("lines", true)])?;
    let way = match (lines, tolerance > 0.0) {
        (true, _) => TableWay::Lines,
        (false, true) => TableWay::Smoothed,
        (false, false) => TableWay::Through,
    };
    let def = TableCurve {
        columns: columns(&c.option_text("columns"), &text)?,
        text,
        unit: choice(c, "unit", &units)?,
        way,
        tolerance,
        closed,
        corner_angle: (corner > 0.0).then(|| corner.to_radians()),
        scale,
        ..Default::default()
    };
    let (made, _) =
        curve_of(&def, Some(&plane), [None; 2]).map_err(|e| e.text(crate::i18n::Lang::En))?;
    let points = def.points().map(|t| t.points).unwrap_or_default();
    let normal = plane.normal();
    let placed = points.iter().map(|p| {
        let p = *p * scale;
        Value::Point(plane.origin + plane.x * p.x + plane.y * p.y + normal * p.z)
    });
    c.set_list(0, placed.collect());
    c.set(2, num(made.deviation));
    // Only what lies in the plane of the block has a profile there.
    let flat = points.iter().all(|p| p.z == 0.0);
    let shape = match flat {
        true => shape(&made, &plane),
        false => Shape::of_pieces(&made.pieces),
    };
    set_shape(c, 1, shape)
}

/// The block of this file, for the part's registry.
pub fn table_curve_nodes() -> Vec<NodeDef> {
    vec![node(
        "curve.table@1",
        "Curve from a table",
        Group::Curves,
        "Reads the points of a table of numbers and draws the curve through them. A flat curve can be extruded.",
        vec![
            port("plane", T::Plane, "The plane; the columns run along its x, its y and its normal.").default(xy()),
            port("table", T::Text, "The table: a point in each line, its numbers separated by commas, semicolons, tabs or blanks. Lines of words at the top are left out."),
            port("closed", T::Bool, "The curve comes back to its first point.").default(Value::Bool(false)),
            port("scale", T::Number, "The size, times the table's.").default(num(1.0)),
            port("tolerance", T::Number, "Above zero: a smoother curve that passes every point within this many mm.").default(num(0.0)),
            port("corner", T::Number, "Above zero: a corner wherever the points turn by more, in degrees.").default(num(0.0)),
        ],
        vec![
            port("points", T::Point, "The points of the table, in place."),
            port("curve", T::Curve, "The curve."),
            port("deviation", T::Number, "How far the farthest point lies off the curve, in mm."),
        ],
        vec![
            opt("columns", Value::Text(String::new()), "The columns of the coordinates, such as 1, 2, 3; 0 leaves one at zero. Empty: the first with numbers."),
            opt("unit", Value::Text("mm".into()), "The unit of the table: um, mm, cm, m, in or ft."),
            opt("way", Value::Text("spline".into()), "spline or lines."),
        ],
        table,
    )]
}
