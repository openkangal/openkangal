// SPDX-License-Identifier: AGPL-3.0-or-later
//! The graphs of the examples that work with patterns of points and
//! copies: wheel, panel, stair and stand.

use super::parts::{INPUTS, LAYOUT};
use super::{Draft, Out};
use glam::DVec3;
use kangal_artisan::{NodeId, Value};

/// Its place in the drawing of the graph.
type Place = (f32, f32);

fn point(d: &mut Draft, (column, row): Place, x: Out, y: Out) -> Out {
    let p = d.node("vector.point@1", column, row);
    d.wire(x, p, "x");
    d.wire(y, p, "y");
    (p, "point")
}

fn circle(d: &mut Draft, (column, row): Place, diameter: Out) -> Out {
    let r = d.formula("a / 2", column, row, &[diameter]);
    let c = d.node("curve.circle@1", column + 1.0, row);
    d.wire(r, c, "radius");
    (c, "curve")
}

fn ids(outputs: &[Out]) -> Vec<NodeId> {
    outputs.iter().map(|o| o.0).collect()
}

/// A toothed wheel: points round the axis, two on the tip circle and two on
/// the root circle in turns, joined to one outline.
pub(super) fn wheel(d: &mut Draft) {
    let teeth = d.slider("Teeth", 0.0, [6.0, 18.0, 60.0], true);
    let tip = d.slider("Tip diameter", 1.0, [40.0, 120.0, 300.0], false);
    let tooth = d.slider("Tooth height", 2.0, [2.0, 9.0, 30.0], false);
    let bore = d.slider("Bore", 3.0, [4.0, 24.0, 80.0], false);
    let width = d.slider("Width", 4.0, [4.0, 20.0, 80.0], false);
    d.group(
        "Dimensions",
        INPUTS,
        &ids(&[teeth, tip, tooth, bore, width]),
    );

    let corners = d.formula("a * 4", 1.0, 0.0, &[teeth]);
    let series = d.node("seq.series@1", 2.0, 0.0);
    d.wire(corners, series, "count");
    let number = (series, "series");
    // Which of the four corners of its tooth a point is.
    let corner = d.node("math.modulo@1", 3.0, 1.2);
    d.wire(number, corner, "a");
    d.set(corner, "b", 4.0);
    let on_tip = d.node("math.compare@1", 4.0, 1.2);
    d.wire((corner, "remainder"), on_tip, "a");
    d.set(on_tip, "b", 1.5);
    let tip_radius = d.formula("a / 2", 1.0, 1.4, &[tip]);
    let root_radius = d.formula("a / 2 - b", 1.0, 2.8, &[tip, tooth]);
    let radius = d.node("logic.if@1", 5.0, 1.2);
    d.wire((on_tip, "result"), radius, "condition");
    d.wire(tip_radius, radius, "yes");
    d.wire(root_radius, radius, "no");
    let radius = (radius, "value");
    let x = d.formula(
        "b * cos(a * 360deg / c)",
        6.0,
        0.0,
        &[number, radius, corners],
    );
    let y = d.formula(
        "b * sin(a * 360deg / c)",
        6.0,
        1.8,
        &[number, radius, corners],
    );
    let place = point(d, (7.0, 0.6), x, y);
    let outline = d.node("curve.polyline@1", 8.0, 0.6);
    d.wire(place, outline, "points");
    d.value(outline, "closed", Value::Bool(true));
    d.group("Teeth", LAYOUT, &[corner, on_tip, radius.0]);

    let bore = circle(d, (7.0, 2.6), bore);
    let body = d.node("solid.pad@1", 9.0, 0.6);
    d.wire((outline, "curve"), body, "profile");
    d.wire(bore, body, "profile");
    d.wire(width, body, "length");
    d.output(10.0, 0.6, (body, "body"));
}

/// A plate whose round openings grow with their distance from a point.
pub(super) fn panel(d: &mut Draft) {
    let columns = d.slider("Columns", 0.0, [2.0, 9.0, 20.0], true);
    let rows = d.slider("Rows", 1.0, [2.0, 6.0, 20.0], true);
    let spacing = d.slider("Spacing", 2.0, [15.0, 40.0, 100.0], false);
    let from_x = d.slider("Calm point x", 3.0, [0.0, 90.0, 800.0], false);
    let from_y = d.slider("Calm point y", 4.0, [0.0, 60.0, 800.0], false);
    let thickness = d.slider("Thickness", 5.0, [1.0, 6.0, 30.0], false);
    let sliders = [columns, rows, spacing, from_x, from_y, thickness];
    d.group("Dimensions", INPUTS, &ids(&sliders));

    let grid = d.node("vector.grid@1", 1.0, 0.0);
    for (from, port) in [
        (spacing, "spacing_x"),
        (spacing, "spacing_y"),
        (columns, "count_x"),
        (rows, "count_y"),
    ] {
        d.wire(from, grid, port);
    }
    let places = d.node("tree.flatten@1", 2.0, 0.0);
    d.wire((grid, "points"), places, "tree");
    let places = (places, "tree");
    let calm = point(d, (1.0, 3.0), from_x, from_y);
    let distance = d.node("vector.distance@1", 3.0, 1.2);
    d.wire(places, distance, "a");
    d.wire(calm, distance, "b");
    let bounds = d.node("seq.bounds@1", 4.0, 2.4);
    d.wire((distance, "distance"), bounds, "numbers");
    let smallest = d.formula("a * 0.08", 3.0, 3.4, &[spacing]);
    let largest = d.formula("a * 0.42", 3.0, 4.6, &[spacing]);
    let sizes = d.node("seq.domain@1", 4.0, 3.4);
    d.wire(smallest, sizes, "start");
    d.wire(largest, sizes, "end");
    let radius = d.node("seq.remap@1", 5.0, 1.2);
    d.wire((distance, "distance"), radius, "value");
    d.wire((bounds, "domain"), radius, "source");
    d.wire((sizes, "domain"), radius, "target");
    d.group("Sizes", LAYOUT, &[distance, bounds, sizes, radius]);
    let holes = d.node("curve.circle@1", 6.0, 0.0);
    d.wire(places, holes, "plane");
    d.wire((radius, "result"), holes, "radius");

    // The outline: half a spacing more than the grid on every side.
    let low = d.formula("0 - a / 2", 5.0, 3.4, &[spacing]);
    let high_x = d.formula("a * (b - 0.5)", 5.0, 4.6, &[spacing, columns]);
    let high_y = d.formula("a * (b - 0.5)", 5.0, 5.8, &[spacing, rows]);
    let outline = d.node("curve.polyline@1", 7.0, 3.4);
    for (k, (x, y)) in [(low, low), (high_x, low), (high_x, high_y), (low, high_y)]
        .into_iter()
        .enumerate()
    {
        let corner = point(d, (6.0, 2.4 + 1.2 * k as f32), x, y);
        d.wire(corner, outline, "points");
    }
    d.value(outline, "closed", Value::Bool(true));
    let body = d.node("solid.pad@1", 8.0, 0.6);
    d.wire((outline, "curve"), body, "profile");
    d.wire((holes, "curve"), body, "profile");
    d.wire(thickness, body, "length");
    d.output(9.0, 0.6, (body, "body"));
}

/// Steps turned and raised round a column.
pub(super) fn stair(d: &mut Draft) {
    let steps = d.slider("Steps", 0.0, [3.0, 14.0, 40.0], true);
    let rise = d.slider("Rise", 1.0, [80.0, 180.0, 250.0], false);
    let turn = d.slider("Turn per step in degrees", 2.0, [5.0, 24.0, 60.0], false);
    let length = d.slider("Step length", 3.0, [300.0, 900.0, 1500.0], false);
    let depth = d.slider("Step depth", 4.0, [150.0, 300.0, 500.0], false);
    let column = d.slider("Column diameter", 5.0, [60.0, 160.0, 400.0], false);
    d.group(
        "Dimensions",
        INPUTS,
        &ids(&[steps, rise, turn, length, depth, column]),
    );

    let series = d.node("seq.series@1", 1.0, 0.0);
    d.wire(steps, series, "count");
    let number = (series, "series");
    let reach = d.formula("a / 2", 1.0, 2.4, &[length]);
    let middle = d.node("vector.point@1", 2.0, 2.4);
    d.wire(reach, middle, "x");
    let step = d.node("solid.box@1", 3.0, 2.4);
    d.wire((middle, "point"), step, "plane");
    d.wire(length, step, "x");
    d.wire(depth, step, "y");
    d.set(step, "z", 40.0);
    let angle = d.node("math.radians@1", 3.0, 1.2);
    let degrees = d.formula("a * b", 2.0, 1.2, &[number, turn]);
    d.wire(degrees, angle, "value");
    let turned = d.node("transform.rotate@1", 4.0, 1.2);
    d.wire((step, "body"), turned, "geometry");
    d.wire((angle, "result"), turned, "angle");
    let height = d.formula("(a + 0.7) * b", 2.0, 0.0, &[number, rise]);
    let lift = d.node("vector.point@1", 3.0, 0.0);
    d.wire(height, lift, "z");
    let raised = d.node("transform.move@1", 5.0, 0.6);
    d.wire((turned, "geometry"), raised, "geometry");
    d.wire((lift, "point"), raised, "vector");
    d.group("Steps", LAYOUT, &[step, angle, turned, lift, raised]);

    let foot = circle(d, (3.0, 4.6), column);
    let top = d.formula("a * b", 4.0, 5.8, &[steps, rise]);
    let shaft = d.node("solid.pad@1", 5.0, 4.6);
    d.wire(foot, shaft, "profile");
    d.wire(top, shaft, "length");
    let body = d.node("solid.boolean@1", 6.0, 0.6);
    d.option(body, "operation", Value::Text("union".into()));
    d.wire((shaft, "body"), body, "body");
    d.wire((raised, "geometry"), body, "tools");
    d.output(7.0, 0.6, (body, "body"));
}

/// A stand for a phone: a profile of computed corners, and a hole for the
/// cable.
pub(super) fn stand(d: &mut Draft) {
    let length = d.slider("Base length", 0.0, [70.0, 110.0, 200.0], false);
    let rest = d.slider("Rest length", 1.0, [40.0, 90.0, 200.0], false);
    let angle = d.slider("Lean in degrees", 2.0, [45.0, 68.0, 85.0], false);
    let lip = d.slider("Lip height", 3.0, [6.0, 16.0, 40.0], false);
    let wall = d.slider("Wall", 4.0, [3.0, 6.0, 12.0], false);
    let width = d.slider("Width", 5.0, [30.0, 70.0, 150.0], false);
    d.group(
        "Dimensions",
        INPUTS,
        &ids(&[length, rest, angle, lip, wall, width]),
    );

    let zero = d.formula("0", 1.0, 0.0, &[]);
    let inside = d.formula("a - b", 1.0, 1.4, &[length, wall]);
    // The foot of the rest's front, its top, and the same behind it.
    let foot = d.formula("a * 0.65", 1.0, 2.8, &[length]);
    let top_x = d.formula("a - b * cos(c * 1deg)", 2.0, 0.0, &[foot, rest, angle]);
    let top_y = d.formula("a + b * sin(c * 1deg)", 2.0, 1.8, &[wall, rest, angle]);
    let back_x = d.formula("a - b * sin(c * 1deg)", 3.0, 0.0, &[top_x, wall, angle]);
    let back_y = d.formula("a - b * cos(c * 1deg)", 3.0, 1.8, &[top_y, wall, angle]);
    let heel = d.formula("a - b / sin(c * 1deg)", 2.0, 3.6, &[foot, wall, angle]);
    let corners = [
        (zero, zero),
        (length, zero),
        (length, lip),
        (inside, lip),
        (inside, wall),
        (foot, wall),
        (top_x, top_y),
        (back_x, back_y),
        (heel, wall),
        (zero, wall),
    ];
    let outline = d.node("curve.polyline@1", 5.0, 3.0);
    let mut nodes = Vec::new();
    for (k, (x, z)) in corners.into_iter().enumerate() {
        let p = d.node("vector.point@1", 4.0, 1.2 * k as f32);
        d.wire(x, p, "x");
        d.wire(z, p, "z");
        d.wire((p, "point"), outline, "points");
        nodes.push(p);
    }
    d.group("Corners", LAYOUT, &nodes);
    d.value(outline, "closed", Value::Bool(true));
    let half = d.formula("a / 2", 5.0, 5.0, &[width]);
    let body = d.node("solid.pad@1", 6.0, 3.0);
    d.wire((outline, "curve"), body, "profile");
    d.wire(half, body, "length");
    d.wire(half, body, "second");

    let place_x = d.formula("(a + b) / 2", 5.0, 6.4, &[foot, inside]);
    let place = d.node("vector.point@1", 6.0, 6.0);
    d.wire(place_x, place, "x");
    d.wire(wall, place, "z");
    let up = d.node("vector.plane@1", 7.0, 6.0);
    d.wire((place, "point"), up, "origin");
    d.value(up, "normal", Value::Vector(DVec3::Z));
    let through = d.formula("a + 1", 6.0, 7.6, &[wall]);
    let cable = d.node("solid.hole@1", 7.0, 3.0);
    d.wire((body, "body"), cable, "body");
    d.wire((up, "plane"), cable, "places");
    d.wire(through, cable, "depth");
    d.set(cable, "diameter", 14.0);
    d.output(8.0, 3.0, (cable, "body"));
}
