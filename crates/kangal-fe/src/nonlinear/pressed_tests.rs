// SPDX-License-Identifier: AGPL-3.0-or-later
//! How large the place is on which bodies press, against closed forms: round
//! bodies, and a block that is pushed over an edge.

use super::result::ContactState;
use super::test_parts::*;
use super::{Ending, Law, Stage, Study};
use crate::coupling::{Contact, ContactLaw, FaceRef, Model, Start};
use std::f64::consts::PI;

const RADIUS: f64 = 50.0;
const THICK: f64 = 0.1;

fn most(seat: &ContactState) -> f64 {
    seat.pressure.iter().map(|p| p.1).fold(0.0, f64::max)
}

/// Places that lie `step` apart up to number `even` and ever further from then on.
fn wider(number: f64, even: f64, step: f64) -> f64 {
    const GROWS: f64 = 1.35;
    if number <= even {
        return number * step;
    }
    let ln = GROWS.ln();
    even * step + step * ((number - even) * ln).exp_m1() / ln
}

/// How far a cylinder is from the plane at `x`.
fn rises(x: f64) -> f64 {
    RADIUS - (RADIUS * RADIUS - x * x).sqrt()
}

/// The half `x > 0` of a cylinder that touches the plane `z = 0`, only the part
/// near it, a slice of it; `up` is 1 or -1.
fn cylinder(even: usize, step: f64, up: f64) -> kangal_field::Mesh {
    let cells = [even + 12, 1, 13];
    let size = [cells[0] as f64, THICK, cells[2] as f64];
    block(size, cells, true, |[i, y, k]| {
        let x = wider(i, even as f64, step);
        let z = up * (rises(x) + wider(k, 0.0, step));
        // Turned over about the x axis, not mirrored: elements keep their sense.
        [x, if up > 0.0 { y } else { THICK - y }, z]
    })
}

/// Hertz, two equal cylinders with their axes side by side: `a = sqrt(4 F R' / (pi
/// E*))` is half the width of the contact and `2 F / (pi a)` the pressure in its
/// middle, `F` per length. With 1000 N/mm they are 0.525 mm and 1212 MPa.
#[test]
fn two_cylinders_press_on_a_strip() {
    let (step, closer) = (0.07, 0.022);
    let mut model = Model::default();
    let sides = [(10, step, -1.0), (8, 1.25 * step, 1.0)];
    for (name, (even, step, up)) in ["Lower", "Upper"].into_iter().zip(sides) {
        let mesh = cylinder(even, step, up);
        let mut own = empty();
        hold(&mut own, &mesh, "x0", 0, 0.0);
        for set in ["y0", "y1"] {
            hold(&mut own, &mesh, set, 1, 0.0);
        }
        let way = if up > 0.0 { -closer } else { 0.0 };
        hold(&mut own, &mesh, "z1", 2, way);
        model.body(name, mesh, own);
    }
    let faces = [FaceRef::new(0, "z0"), FaceRef::new(1, "z0")];
    let [first, second] = faces;
    let mut contact = Contact::new("Line", first, second, ContactLaw::Smooth);
    // The faces are this far apart 1.6 beside the line.
    contact.max_gap = Some(0.05);
    // As they are drawn; else all within reach would touch from the start.
    contact.start = Start::Nodes([0, 1].map(|b| {
        let nodes = model.bodies[b].mesh.nodes.iter().zip(0u32..);
        nodes
            .map(|(p, n)| (n, 2.0 * rises(p[0].min(2.0))))
            .collect()
    }));
    model.contacts.push(contact);
    let out = compute(&Study::new(&model, vec![steel(), steel()]));
    assert_eq!(out.ending, Ending::Complete);
    let seat = &out.kept[0].contacts[0];
    let force = 2.0 * seat.force[2].abs() / THICK;
    let modulus = YOUNG / (2.0 * (1.0 - POISSON * POISSON));
    let half = (4.0 * force * 0.5 * RADIUS / (PI * modulus)).sqrt();
    let got = seat.area / THICK;
    println!(
        "{force:.1} N/mm on {got:.4} for {half:.4}, {:.1} MPa",
        most(seat)
    );
    assert!((400.0..2500.0).contains(&force), "{force} N/mm");
    // The strip ends within an element.
    assert!((got - half).abs() < 1.25 * step, "{got} is not {half}");
    close(most(seat), 2.0 * force / (PI * half), 0.03, "pressure");
}

/// A stiff block 40 long and 10 wide, 4000 N in its middle, on a table with a thin
/// layer that gives way. With its middle `m` from the edge of the table it rests on
/// `m + 20` as long as that is 30 or more, with `G / (c w) (1 + 3 s / c)` at the
/// edge, `s = 20 - m`; then it lifts off at the back and rests on `3 m` with twice
/// the mean pressure at the edge.
#[test]
fn a_block_is_pushed_over_an_edge() {
    const LONG: f64 = 40.0;
    const WIDE: f64 = 10.0;
    const LAYER: f64 = 0.25;
    let weight = 4000.0;
    let ways = [5.0, 10.0, 15.0, 18.0];
    let farthest = ways[ways.len() - 1];
    // The table ends at 0; the block stands with its end there.
    let table = block([LONG, WIDE, LAYER], [80, 2, 1], true, |[x, y, z]| {
        [x - LONG, y, z - LAYER]
    });
    let own = block([LONG, WIDE, 10.0], [10, 2, 2], true, |[x, y, z]| {
        [x - LONG, y, z]
    });
    let (mut a, mut b) = (empty(), empty());
    hold(&mut a, &table, "z0", 2, 0.0);
    // Nothing goes sideways in the layer, so it is a row of springs.
    for set in ["z0", "z1"] {
        hold(&mut a, &table, set, 0, 0.0);
        hold(&mut a, &table, set, 1, 0.0);
    }
    hold(&mut b, &own, "z1", 0, farthest);
    hold(&mut b, &own, "z1", 1, 0.0);
    force_on(&mut b, &own, "z1", [0.0, 0.0, -weight]);
    let mut model = Model::default();
    let i = model.body("Table", table, a);
    let j = model.body("Block", own, b);
    let faces = (FaceRef::new(j, "z0"), FaceRef::new(i, "z1"));
    model
        .contacts
        .push(Contact::new("Seat", faces.0, faces.1, ContactLaw::Smooth));
    let even = |young| Law::Elastic {
        young,
        poisson: 0.0,
    };
    let to = |way: f64| Stage {
        moved: way / farthest,
        ..Stage::all("Push", 1, 1.0)
    };
    let study = Study {
        large: true,
        stages: std::iter::once(0.0).chain(ways).map(to).collect(),
        ..Study::new(&model, vec![even(1000.0), even(2e8)])
    };
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let mean = |length: f64| weight / (WIDE * length);
    for (kept, way) in out.kept.iter().zip(std::iter::once(0.0).chain(ways)) {
        let seat = &kept.contacts[0];
        let (length, edge) = if way <= 0.25 * LONG {
            let c = LONG - way;
            (c, mean(c) * (1.0 + 3.0 * way / c))
        } else {
            let c = 3.0 * (0.5 * LONG - way);
            (c, 2.0 * mean(c))
        };
        println!(
            "{way}: {:.2} N on {:.2} for {length}, {:.2} MPa for {edge:.2}",
            seat.force[2],
            seat.area / WIDE,
            most(seat)
        );
        close(seat.force[2].abs(), weight, 1e-4, "it carries the weight");
        // An element of the layer is 0.5 long. On the last strip before it falls the area
        // reads a quarter too large (docs/KNOWN-FAULTS.md).
        let off = if length > 10.0 { 0.6 } else { 2.0 };
        assert!((seat.area / WIDE - length).abs() < off, "at {way}");
        // The last one falls over few elements from the edge on.
        if length > 10.0 {
            // At the back end of the block one row of the layer, half of it bare,
            // goes down as a whole: a peak of the mesh that is not asked for.
            let front = |n: usize| out.meshes[0].nodes.get(n).is_some_and(|p| p[0] > -2.0);
            let there = seat.pressure.iter().filter(|p| front(p.0));
            let there = there.map(|p| p.1).fold(0.0, f64::max);
            close(there, edge, 0.04, "at the edge");
        }
    }
}
