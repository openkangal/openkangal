// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve Smooth: corners and jumps of curvature go within the deviation, and
//! the rest of the curve stays.

use super::*;
use crate::curve::{Circle, Line};
use std::f64::consts::{FRAC_PI_2, PI};

fn line(a: DVec3, b: DVec3) -> Piece {
    (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
}

fn p(x: f64, y: f64) -> DVec3 {
    DVec3::new(x, y, 0.0)
}

/// The largest turn (radians) and the largest jump of curvature between
/// pieces that follow each other.
fn worst(pieces: &[Piece]) -> (f64, f64) {
    let run: Vec<Stretch> = pieces.iter().map(|(c, r)| Stretch::new(c, *r)).collect();
    run.windows(2).fold((0.0, 0.0), |(turn, jump), w| {
        let (a, b) = (w[0].end(true), w[1].end(false));
        assert!(a.p.distance(b.p) < 1e-6, "a gap at {}", a.p);
        (
            f64::max(turn, a.t.angle_between(b.t)),
            f64::max(jump, (a.k - b.k).length()),
        )
    })
}

#[test]
fn a_zigzag_loses_its_corners_within_the_deviation() {
    let zigzag = [
        line(p(0.0, 0.0), p(30.0, 2.0)),
        line(p(30.0, 2.0), p(60.0, 0.0)),
        line(p(60.0, 0.0), p(62.0, 40.0)),
    ];
    for deviation in [0.01, 0.1, 1.0] {
        let options = SmoothOptions {
            deviation,
            curvature: true,
            sharpest: None,
        };
        let made = smooth(&zigzag, &options).unwrap();
        let (turn, jump) = worst(&made.pieces);
        println!("{deviation}: {:?}, turn {turn}, jump {jump}", made.places);
        assert_eq!(made.places.len(), 2);
        assert!(made.places.iter().all(|(_, off)| *off <= deviation));
        // The sharp corner uses the deviation up.
        assert!(made.places[1].1 > 0.98 * deviation);
        assert!(turn < 1e-6 && jump < 1e-6);
        let first = &made.pieces[0];
        assert_eq!(first.0.eval(first.1[0]), p(0.0, 0.0));
    }
}

#[test]
fn an_arc_after_a_line_gets_its_curvature_smoothly() {
    let arc = Circle {
        center: p(20.0, 10.0),
        x: -DVec3::Y,
        y: DVec3::X,
        radius: 10.0,
    };
    let run = [
        line(p(0.0, 0.0), p(20.0, 0.0)),
        (Curve::Circle(arc), [0.0, FRAC_PI_2]),
    ];
    let mut options = SmoothOptions {
        deviation: 0.05,
        curvature: false,
        sharpest: None,
    };
    // There is no corner.
    assert!(smooth(&run, &options).unwrap().places.is_empty());
    options.curvature = true;
    let made = smooth(&run, &options).unwrap();
    let (turn, jump) = worst(&made.pieces);
    println!("{:?}, turn {turn}, jump {jump} of 0.1", made.places);
    assert_eq!(made.places.len(), 1);
    assert!(turn < 1e-6 && jump < 1e-6);
    // Nothing is left to take out, also where the straight begins to bend.
    assert!(smooth(&made.pieces, &options).unwrap().places.is_empty());
}

#[test]
fn a_closed_square_is_smooth_all_round_either_way() {
    let c = [p(0.0, 0.0), p(20.0, 0.0), p(20.0, 20.0), p(0.0, 20.0)];
    let square: Vec<Piece> = (0..4).map(|k| line(c[k], c[(k + 1) % 4])).collect();
    let back: Vec<Piece> = (square.iter().rev())
        .map(|(c, [a, b])| (c.clone(), [*b, *a]))
        .collect();
    let options = SmoothOptions {
        deviation: 0.2,
        curvature: false,
        sharpest: None,
    };
    for run in [square, back] {
        let made = smooth(&run, &options).unwrap();
        assert_eq!(made.places.len(), 4);
        let mut round = made.pieces.clone();
        round.push(round[0].clone());
        let (turn, jump) = worst(&round);
        assert!(turn < 1e-6 && jump < 1e-6);
        let long: f64 = made.pieces.iter().map(|(c, r)| along(c, *r)).sum();
        println!("the square's length after: {long}");
        assert!(long < 80.0 && long > 20.0 * PI);
    }
}

#[test]
fn a_corner_inside_a_spline_is_found_and_nonsense_refused() {
    // Two straight halves in one curve of degree 1.
    let points = vec![p(0.0, 0.0), p(10.0, 0.0), p(20.0, 5.0)];
    let bent = BsplineCurve::new(1, vec![0.0, 0.0, 0.5, 1.0, 1.0], points, None).unwrap();
    let run = [(Curve::Bspline(Arc::new(bent)), [0.0, 1.0])];
    let mut options = SmoothOptions {
        deviation: 0.1,
        curvature: false,
        sharpest: None,
    };
    let made = smooth(&run, &options).unwrap();
    assert_eq!(made.places.len(), 1);
    assert!(worst(&made.pieces).0 < 1e-6);
    options.deviation = 0.0;
    assert_eq!(smooth(&run, &options).err(), Some(SmoothError::Deviation));
    let apart = [
        line(p(0.0, 0.0), p(1.0, 0.0)),
        line(p(2.0, 0.0), p(3.0, 0.0)),
    ];
    options.deviation = 0.1;
    assert_eq!(smooth(&apart, &options).err(), Some(SmoothError::Apart));
}

/// The curve put into a corner has no bend at its ends, so the corner lies
/// 3h/8 sin(turn/2) off it, h the length taken off each line.
#[test]
fn a_corner_takes_the_length_its_deviation_asks_for() {
    for (turn, deviation) in [(90.0_f64, 0.1), (30.0, 0.1), (90.0, 0.02)] {
        let turn = turn.to_radians();
        let far = p(turn.cos(), turn.sin()) * 50.0;
        let run = [line(p(-50.0, 0.0), DVec3::ZERO), line(DVec3::ZERO, far)];
        let options = SmoothOptions {
            deviation,
            curvature: true,
            sharpest: None,
        };
        let made = smooth(&run, &options).unwrap();
        assert_eq!(made.pieces.len(), 3);
        let half = made.pieces[1].0.eval(0.0).length();
        let want = 8.0 * deviation / (3.0 * (0.5 * turn).sin());
        assert!(half <= want * (1.0 + 1e-9), "{half} for {want}");
        assert!(half >= want * (1.0 - 5e-4), "{half} for {want}");
    }
}
