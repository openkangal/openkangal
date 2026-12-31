// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pieces of crossing curves, against counts and lengths worked out by hand.

use super::crossing::{crossing, Crossing, CrossingError};
use crate::body::wire;
use crate::brep::Solid;
use crate::curve::{Circle, Curve, Line};
use crate::wireframe::length;
use glam::DVec3;
use std::f64::consts::TAU;

fn line(a: DVec3, b: DVec3) -> Solid {
    wire(&[(Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])]).unwrap()
}

fn long(made: &Crossing, wires: &[&Solid], pieces: &[usize]) -> f64 {
    let runs = pieces.iter().flat_map(|&k| {
        let p = &made.pieces[k];
        p.runs.iter().map(move |r| (p.curve, r))
    });
    runs.map(|(c, (e, [a, b]))| length(&wires[c].edges[*e].curve, *a, *b))
        .sum()
}

/// Five lines from each point of a regular pentagon to the next but one.
fn star() -> Vec<Solid> {
    let at = |k: usize| {
        let a = TAU * (0.25 + (k % 5) as f64 / 5.0);
        50.0 * DVec3::new(a.cos(), a.sin(), 0.0)
    };
    (0..5).map(|k| line(at(k), at(k + 2))).collect()
}

#[test]
fn a_star_has_ten_nodes_and_its_outline_ten_pieces() {
    let lines = star();
    let wires: Vec<&Solid> = lines.iter().collect();
    let made = crossing(&wires).unwrap();
    assert_eq!((made.nodes.len(), made.pieces.len()), (10, 15));
    let outline = made.outline(&wires, DVec3::Z).unwrap();
    assert_eq!(outline.len(), 10);
    let round = long(&made, &wires, &outline);
    assert!((round - 363.271264).abs() < 1e-5, "{round}");
    // Seen from the other side it is the same line.
    assert_eq!(made.outline(&wires, DVec3::NEG_Z), Some(outline));
    // The middle third of a line is the piece between the two that cross it.
    let (k, off) = made
        .nearest(&wires, 0.5 * (made.nodes[0] + made.nodes[1]))
        .unwrap();
    assert!(off < 1e-9 && made.pieces[k].curve == 0);
}

/// Lines that go on past their crossings: what hangs over is no outline.
#[test]
fn ends_that_hang_over_are_left_out_of_the_outline() {
    let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
    let lines = [
        line(p(-5.0, 0.0), p(45.0, 0.0)),
        line(p(-5.0, 30.0), p(45.0, 30.0)),
        line(p(0.0, -5.0), p(0.0, 35.0)),
        line(p(40.0, -5.0), p(40.0, 35.0)),
    ];
    let wires: Vec<&Solid> = lines.iter().collect();
    let made = crossing(&wires).unwrap();
    assert_eq!(made.pieces.len(), 12);
    let outline = made.outline(&wires, DVec3::Z).unwrap();
    assert_eq!(outline.len(), 4);
    assert!((long(&made, &wires, &outline) - 140.0).abs() < 1e-9);
}

/// Two circles of radius 10 whose middles are 10 apart: each has a long piece
/// of two thirds of a turn and a short one of a third.
#[test]
fn two_circles_have_an_outline_of_their_long_pieces() {
    let circle = |x: f64| {
        let c = Circle {
            center: DVec3::new(x, 0.0, 0.0),
            x: DVec3::X,
            y: DVec3::Y,
            radius: 10.0,
        };
        wire(&[(Curve::Circle(c), [0.0, TAU])]).unwrap()
    };
    let both = [circle(0.0), circle(10.0)];
    let wires: Vec<&Solid> = both.iter().collect();
    let made = crossing(&wires).unwrap();
    assert_eq!((made.nodes.len(), made.pieces.len()), (2, 4));
    let outline = made.outline(&wires, DVec3::Z).unwrap();
    let round = long(&made, &wires, &outline);
    assert!(
        (round - 2.0 * 10.0 * TAU * 2.0 / 3.0).abs() < 1e-6,
        "{round}"
    );
}

#[test]
fn lines_on_top_of_each_other_are_refused() {
    let p = |x: f64| DVec3::new(x, 0.0, 0.0);
    let (a, b) = (line(p(0.0), p(10.0)), line(p(5.0), p(15.0)));
    assert_eq!(
        crossing(&[&a, &b]),
        Err(CrossingError::Overlap {
            first: 0,
            second: 1
        })
    );
}
