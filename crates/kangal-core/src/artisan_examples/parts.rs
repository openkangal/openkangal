// SPDX-License-Identifier: AGPL-3.0-or-later
//! The graphs of the examples, one function each.

use super::{Draft, Out};
use kangal_artisan::Value;

/// The colours of the groups: what the user sets, and what is computed.
pub(super) const INPUTS: [u8; 3] = [70, 120, 190];
pub(super) const LAYOUT: [u8; 3] = [90, 150, 90];

/// A disc with a bore and a circle of bolt holes.
pub(super) fn flange(d: &mut Draft) {
    let outer = d.slider("Outer diameter", 0.0, [60.0, 160.0, 300.0], false);
    let bore = d.slider("Bore", 1.0, [10.0, 60.0, 100.0], false);
    let pitch = d.slider("Bolt circle", 2.0, [40.0, 120.0, 260.0], false);
    let count = d.slider("Bolts", 3.0, [3.0, 8.0, 24.0], true);
    let hole = d.slider("Bolt hole", 4.0, [3.0, 13.0, 30.0], false);
    let height = d.slider("Thickness", 5.0, [4.0, 18.0, 60.0], false);
    let sliders = [outer, bore, pitch, count, hole, height].map(|o| o.0);
    d.group("Dimensions", INPUTS, &sliders);

    let circle = |d: &mut Draft, diameter: Out, row: f32| -> Out {
        let r = d.formula("a / 2", 1.0, row, &[diameter]);
        let c = d.node("curve.circle@1", 2.0, row);
        d.wire(r, c, "radius");
        (c, "curve")
    };
    let outline = circle(d, outer, 0.0);
    let bore = circle(d, bore, 1.4);
    let pitch = circle(d, pitch, 2.8);
    let divide = d.node("curve.divide@1", 3.0, 2.8);
    d.wire(pitch, divide, "curve");
    d.wire(count, divide, "count");
    let planes = d.node("vector.plane@1", 4.0, 2.8);
    d.wire((divide, "points"), planes, "origin");
    let radius = d.formula("a / 2", 4.0, 4.2, &[hole]);
    let holes = d.node("curve.circle@1", 5.0, 2.8);
    d.wire((planes, "plane"), holes, "plane");
    d.wire(radius, holes, "radius");
    d.group("Bolt circle", LAYOUT, &[divide, planes, holes, radius.0]);

    let body = d.node("solid.extrude@1", 6.0, 0.5);
    for curve in [outline, bore, (holes, "curve")] {
        d.wire(curve, body, "profile");
    }
    d.wire(height, body, "height");
    d.output(7.0, 0.5, (body, "body"));
}

/// Circles stacked along z, their radii following a bell curve, lofted.
pub(super) fn vase(d: &mut Draft) {
    let height = d.slider("Height", 0.0, [60.0, 180.0, 400.0], false);
    let floors = d.slider("Sections", 1.0, [3.0, 7.0, 15.0], true);
    let neck = d.slider("Neck radius", 2.0, [10.0, 28.0, 60.0], false);
    let belly = d.slider("Belly radius", 3.0, [20.0, 62.0, 120.0], false);
    d.group("Dimensions", INPUTS, &[height.0, floors.0, neck.0, belly.0]);
    let whole = d.node("seq.domain@1", 1.0, 0.0);
    d.set(whole, "start", 0.0);
    d.wire(height, whole, "end");
    let steps = d.formula("a - 1", 1.0, 1.4, &[floors]);
    let levels = d.node("seq.range@1", 2.0, 0.0);
    d.wire((whole, "domain"), levels, "domain");
    d.wire(steps, levels, "steps");
    let radii = d.node("seq.domain@1", 1.0, 2.8);
    d.wire(neck, radii, "start");
    d.wire(belly, radii, "end");
    let mapper = d.node("seq.graph_map@1", 3.0, 1.6);
    d.option(mapper, "curve", Value::Text("bell".into()));
    d.wire((levels, "range"), mapper, "value");
    d.wire((whole, "domain"), mapper, "source");
    d.wire((radii, "domain"), mapper, "target");
    d.group("Profile", LAYOUT, &[mapper, radii]);
    let point = d.node("vector.point@1", 3.0, 0.0);
    d.wire((levels, "range"), point, "z");
    let plane = d.node("vector.plane@1", 4.0, 0.0);
    d.wire((point, "point"), plane, "origin");
    let circle = d.node("curve.circle@1", 5.0, 0.6);
    d.wire((plane, "plane"), circle, "plane");
    d.wire((mapper, "result"), circle, "radius");
    let body = d.node("solid.loft@1", 6.0, 0.6);
    d.wire((circle, "curve"), body, "sections");
    d.output(7.0, 0.6, (body, "body"));
}
