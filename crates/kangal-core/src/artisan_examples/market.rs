// SPDX-License-Identifier: AGPL-3.0-or-later
//! Examples that fit themselves to things one can buy
//! (docs/design/market-items.md).

use super::parts::{INPUTS, LAYOUT};
use super::{Draft, Out};
use crate::item::block::{CATALOGUE, DATA};
use crate::item::read::from_text;
use crate::item::standard::{FAMILY, STANDARD};
use kangal_artisan::{NodeId, Value};

fn text(t: &str) -> Value {
    Value::Text(t.to_owned())
}

/// The options of a block that finds its item by a need.
fn ask(d: &mut Draft, block: NodeId, need: &str, best: &str) {
    d.option(block, "need", text(need));
    d.option(block, "best", text(best));
}

/// A ring of `outside` and `inside` diameter, `width` high.
fn ring(d: &mut Draft, outside: Out, inside: Out, width: Out) {
    let body = d.node("solid.extrude@1", 4.0, 0.5);
    for (diameter, row) in [(outside, 0.0), (inside, 1.4)] {
        let radius = d.formula("a / 2", 2.0, row, &[diameter]);
        let circle = d.node("curve.circle@1", 3.0, row);
        d.wire(radius, circle, "radius");
        d.wire((circle, "curve"), body, "profile");
    }
    d.wire(width, body, "height");
    d.output(5.0, 0.5, (body, "body"));
}

/// The housing of the smallest bearing that goes on a shaft.
pub(super) fn housing(d: &mut Draft) {
    let shaft = d.slider("Shaft", 0.0, [10.0, 20.0, 60.0], false);
    let wall = d.slider("Wall", 1.0, [2.0, 8.0, 30.0], false);
    d.group("Needs", INPUTS, &[shaft.0, wall.0]);
    let bearing = d.node(STANDARD, 1.0, 0.0);
    d.option(bearing, FAMILY, text("deep_groove_bearing"));
    ask(d, bearing, "Bore >= shaft", "Outer diameter");
    d.wire(shaft, bearing, "shaft");
    d.group("Bearing", LAYOUT, &[bearing]);
    let seat = (bearing, "Outer diameter");
    let outside = d.formula("a + 2 * b", 1.0, 5.0, &[seat, wall]);
    ring(d, outside, seat, (bearing, "Width"));
}

/// Gears of one series, as they would stand in one's own table.
const GEARS: &str = "\
Name,Teeth,Outer diameter (mm),Bore (mm),Width (mm),Mass (g)
Z20,20,44,10,20,180
Z25,25,54,12,20,290
Z30,30,64,12,20,
Z40,40,84,15,20,760
Z50,50,104,15,20,1200
";

/// The points of the outline each tooth has: four up one flank and four
/// down the other.
const FLANKS: f64 = 8.0;

/// The outline of a spur gear with `teeth` teeth and the tip diameter
/// `outside`: involute flanks of 20 degrees, teeth 2.25 modules high and half
/// a pitch thick, without shift. Below the base circle a flank is straight.
fn toothed(d: &mut Draft, teeth: Out, outside: Out) -> Out {
    let module = d.formula("a / (b + 2)", 2.0, 0.0, &[outside, teeth]);
    let count = d.formula("a * 8", 2.0, 1.2, &[teeth]);
    let series = d.node("seq.series@1", 3.0, 1.2);
    d.wire(count, series, "count");
    let number = (series, "series");
    // Which point of its tooth it is.
    let place = d.node("math.modulo@1", 4.0, 1.2);
    d.wire(number, place, "a");
    d.set(place, "b", FLANKS);
    let place = (place, "remainder");
    let radius = d.formula(
        "b / 2 - 2.25 * c * (1 - min(a, 7 - a) / 3)",
        5.0,
        0.0,
        &[place, outside, module],
    );
    // The pressure angle there, and half the angle the tooth takes up.
    let pressure = d.formula(
        "acos(min(1, (b / 2 - c) * cos(20deg) / a)) * pi / 180deg",
        6.0,
        1.2,
        &[radius, outside, module],
    );
    let half = d.formula(
        "pi / (2 * b) + tan(20deg) - pi / 9 - tan(a * 180deg / pi) + a",
        7.0,
        1.2,
        &[pressure, teeth],
    );
    let turn = d.formula(
        "(a - c) * pi / (4 * b) + d * (2 * floor(c / 4) - 1)",
        8.0,
        1.2,
        &[number, teeth, place, half],
    );
    let point = d.node("vector.point@1", 10.0, 0.6);
    for (text, port, row) in [
        ("a * cos(b * 180deg / pi)", "x", 0.0),
        ("a * sin(b * 180deg / pi)", "y", 1.2),
    ] {
        let along = d.formula(text, 9.0, row, &[radius, turn]);
        d.wire(along, point, port);
    }
    let outline = d.node("curve.polyline@1", 11.0, 0.6);
    d.wire((point, "point"), outline, "points");
    d.value(outline, "closed", Value::Bool(true));
    d.group("Teeth", LAYOUT, &[radius.0, pressure.0, half.0, turn.0]);
    (outline, "curve")
}

/// The smallest gear of a series that has teeth enough.
pub(super) fn gear(d: &mut Draft) {
    let teeth = d.slider("Teeth at least", 0.0, [10.0, 28.0, 50.0], true);
    let series = d.node(CATALOGUE, 1.0, 0.0);
    if let Ok(table) = from_text(GEARS) {
        d.option(series, DATA, crate::item::written(&table));
    }
    ask(d, series, "Teeth >= wanted", "Teeth");
    d.wire(teeth, series, "wanted");
    d.0.names.insert(series, "Gear series".to_owned());
    let outline = toothed(d, (series, "Teeth"), (series, "Outer diameter"));
    let radius = d.formula("a / 2", 10.0, 2.4, &[(series, "Bore")]);
    let bore = d.node("curve.circle@1", 11.0, 2.4);
    d.wire(radius, bore, "radius");
    let body = d.node("solid.extrude@1", 12.0, 0.6);
    d.wire(outline, body, "profile");
    d.wire((bore, "curve"), body, "profile");
    d.wire((series, "Width"), body, "height");
    d.output(13.0, 0.6, (body, "body"));
}
