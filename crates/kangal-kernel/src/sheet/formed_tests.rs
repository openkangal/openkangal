// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tubes, cones and transition pieces against sizes worked out by hand
//! (docs/design/sheetmetal-rolled.md). The sheet is 2 mm thick.

use super::*;
use crate::measure::solid_properties;
use crate::profile::circle_points;
use std::f64::consts::TAU;

const T: f64 = 2.0;
const HALF: KFactor = KFactor::Value(0.5);

fn params() -> SheetParams {
    SheetParams::new(T, 4.0)
}

fn volume(solid: &Solid) -> f64 {
    solid_properties(solid).unwrap().volume
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} is not {b}");
}

/// A tube 100 across outside and 60 long.
fn pipe(sweep: f64, slit: f64) -> TubeSpec {
    TubeSpec {
        centre: DVec2::ZERO,
        radius: 50.0,
        size: RollSize::Outer,
        start: 0.0,
        sweep,
        slit,
        straight: [0.0; 2],
        from: 0.0,
        to: 60.0,
        k: HALF,
    }
}

#[test]
fn a_tube_is_as_long_as_its_middle_layer() {
    for (sweep, slit, long) in [
        (TAU, 0.0, 307.876080),
        (TAU, 1.0, 306.876080),
        (PI, 0.0, 153.938040),
    ] {
        let made = tube(&Plane::XY, &pipe(sweep, slit), &params()).unwrap();
        let flat = made.part.flat_pattern().unwrap();
        let e = flat.extent();
        close(e.x.max(e.y), long);
        close(e.x.min(e.y), 60.0);
        // With K at the middle the metal is neither stretched nor pressed.
        close(volume(&made.solid), long * 60.0 * T);
        close(flat.region.outer.exact_area(), long * 60.0);
    }
    // Told by the other faces it is the same tube.
    for (size, radius) in [(RollSize::Inner, 48.0), (RollSize::Middle, 49.0)] {
        let spec = TubeSpec {
            size,
            radius,
            ..pipe(TAU, 1.0)
        };
        let made = tube(&Plane::XY, &spec, &params()).unwrap();
        close(volume(&made.solid), 306.876080 * 60.0 * T);
    }
}

#[test]
fn a_tube_takes_an_opening_and_a_clamp_has_straight_ends() {
    // On the plane that touches the tube where the sheet begins, 100 mm on.
    let made = tube(&Plane::XY, &pipe(TAU, 0.0), &params()).unwrap();
    let wall = made.part.walls[0].plane;
    let sign = |x: f64| {
        let center = DVec2::new(x, -30.0);
        Region {
            outer: Loop {
                points: circle_points(center, 10.0),
                kind: LoopKind::Circle {
                    center,
                    radius: 10.0,
                },
                src: vec![0],
                segs: Vec::new(),
            },
            holes: Vec::new(),
        }
    };
    let (part, solid, _) = cutout_over_bends(&made.part, &wall, &[sign(100.0)], 0).unwrap();
    let flat = part.flat_pattern().unwrap();
    assert_eq!(flat.region.holes.len(), 1);
    // Cut along the radii, the hole takes what it takes from the flat sheet.
    let left = (307.876080 * 60.0 - PI * 100.0) * T;
    assert!((volume(&solid) - left).abs() < 1e-3 * left);
    // Without a slit there is no edge along the tube but the seam.
    let free = solid.edges.iter().filter(|e| e.seam).count();
    assert_eq!(free, 2);

    let clamp = TubeSpec {
        straight: [20.0, 15.0],
        ..pipe(1.5 * PI, 0.0)
    };
    let made = tube(&Plane::XY, &clamp, &params()).unwrap();
    assert_eq!((made.part.walls.len(), made.part.bends.len()), (2, 1));
    let long = 1.5 * PI * 49.0 + 35.0;
    close(volume(&made.solid), long * 60.0 * T);
    let closed = TubeSpec {
        straight: [20.0, 15.0],
        ..pipe(TAU, 0.0)
    };
    assert!(tube(&Plane::XY, &closed, &params()).is_err());
}

#[test]
fn a_line_of_arcs_alone_is_a_sheet() {
    // Two quarters, one to the left and one to the right.
    let points = [(0.0, 0.0), (20.0, 20.0), (40.0, 40.0)].map(|p| DVec2::new(p.0, p.1));
    let arc = |x: f64, y: f64, ccw: bool| Seg::Arc {
        center: DVec2::new(x, y),
        radius: 20.0,
        ccw,
    };
    let segs = [arc(0.0, 20.0, true), arc(40.0, 20.0, false)];
    let line = line_bends(&points, &segs, MaterialSide::Symmetric, T, 4.0).unwrap();
    assert_eq!(line.straights(), vec![0.0; 3]);
    let ends = [0.0, 30.0];
    let made = bent_line(&Plane::XY, &line, &[HALF; 2], ends, &params(), 0).unwrap();
    let long = PI * 20.0;
    close(volume(&made.0.solid), long * 30.0 * T);
    let e = made.0.part.flat_pattern().unwrap().extent();
    close(e.x.max(e.y), long);
}

fn funnel() -> ConeSpec {
    ConeSpec {
        centre: DVec2::ZERO,
        radii: [30.0, 50.0],
        height: 60.0,
        size: RollSize::Middle,
        level: false,
        start: 0.0,
        sweep: TAU,
        slit: 0.0,
        k: HALF,
    }
}

/// The radii and the angle of a ring sector.
fn sector(l: &Loop) -> (f64, f64, f64) {
    let r: Vec<f64> = l.points.iter().map(|p| p.length()).collect();
    let half = l.points[1].to_angle();
    (r[2], r[0], 2.0 * half)
}

#[test]
fn a_cone_is_a_ring_sector() {
    let made = cone(&Plane::XY, &funnel(), &params()).unwrap();
    let flat = made.part.flat_pattern().unwrap().region.outer;
    let (near, far, angle) = sector(&flat);
    close(near, 94.868330);
    close(far, 158.113883);
    close(angle.to_degrees(), 113.841996);
    close(flat.exact_area(), 15895.341225);
    close(volume(&made.solid), 15895.341225 * T);
    // Told by its outer face.
    let outside = ConeSpec {
        size: RollSize::Outer,
        ..funnel()
    };
    let made = cone(&Plane::XY, &outside, &params()).unwrap();
    let (near, far, angle) = sector(&made.part.flat_pattern().unwrap().region.outer);
    close(near * angle / TAU, 29.051317);
    close(far * angle / TAU, 49.051317);
    // Upside down and the other way up it is the same sheet.
    for spec in [
        ConeSpec {
            radii: [50.0, 30.0],
            ..funnel()
        },
        ConeSpec {
            height: -60.0,
            ..funnel()
        },
    ] {
        let made = cone(&Plane::XY, &spec, &params()).unwrap();
        close(volume(&made.solid), 15895.341225 * T);
    }
    // Level ends: between two planes 60 apart.
    let level = ConeSpec {
        level: true,
        slit: 1.0,
        ..funnel()
    };
    let made = cone(&Plane::XY, &level, &params()).unwrap();
    let z = made.solid.vertices.iter().map(|p| p.z);
    let (lo, hi) = z.fold((f64::MAX, f64::MIN), |(a, b), z| (a.min(z), b.max(z)));
    close(lo, 0.0);
    close(hi, 60.0);
}

fn square(side: f64) -> Loop {
    let h = side / 2.0;
    let points = [(-h, -h), (h, -h), (h, h), (-h, h)].map(|p| DVec2::new(p.0, p.1));
    Loop::polygon(points.to_vec(), vec![0, 1, 2, 3])
}

fn circle(center: DVec2, radius: f64) -> Loop {
    Loop {
        points: circle_points(center, radius),
        kind: LoopKind::Circle { center, radius },
        src: vec![0],
        segs: Vec::new(),
    }
}

fn duct(steps: usize, middle: DVec2) -> TransitionSpec {
    TransitionSpec {
        ends: [square(100.0), circle(middle, 30.0)],
        height: 80.0,
        steps: [steps, 4],
        seam: -PI / 2.0,
        folded: None,
    }
}

#[test]
fn square_to_round_is_laid_flat_by_its_true_lengths() {
    for (steps, area) in [(4, 24668.970870), (1024, 24690.662975)] {
        let made = transition(&Plane::XY, &duct(steps, DVec2::ZERO), &params()).unwrap();
        close(made.part.walls[0].region.outer.exact_area(), area);
    }
    // Folded at the lines, all angles as in the example; the corner is so much
    // shorter that nothing is left out at K one half and radius 0.
    let mut spec = duct(4, DVec2::ZERO);
    spec.folded = Some((4.0, HALF));
    let made = transition(&Plane::XY, &spec, &params()).unwrap();
    let formed = made.part.formed.clone().unwrap();
    assert_eq!(formed.lines.len(), 4 * 5);
    let turns: Vec<f64> = formed.lines[..5]
        .iter()
        .map(|l| l.turn.to_degrees())
        .collect();
    for (got, want) in turns
        .iter()
        .zip([12.367061, 21.580626, 20.105701, 21.580626, 12.367061])
    {
        assert!((got - want).abs() < 1e-5, "{turns:?}");
    }
    let whole = 24668.970870;
    let area = made.part.walls[0].region.outer.exact_area();
    // Every fold turned by `a` takes 2 (R + T / 2) tan(a / 2) - a (R + T / 2) off
    // the width, 0.004 to 0.023 mm here, all along its line: 26.33 mm² in all.
    // Where five folds meet in a corner of the square they share its loss, so
    // the sheet loses somewhat less than that.
    let narrower = |a: f64| 5.0 * (2.0 * (0.5 * a).tan() - a);
    let less: f64 = (formed.lines.iter())
        .map(|l| narrower(l.turn) * l.ends[0].distance(l.ends[1]))
        .sum();
    assert!((less - 26.33).abs() < 0.03, "{less}");
    assert!((0.8 * less..less).contains(&(whole - area)), "{area}");
    assert!(made.part.flat_pattern().is_ok());
    // The solid stands between both planes and is about as heavy.
    let solid = volume(&made.solid);
    assert!((solid - whole * T).abs() < 0.03 * whole * T, "{solid}");
    let z = made.solid.vertices.iter().map(|p| p.z);
    let (lo, hi) = z.fold((f64::MAX, f64::MIN), |(a, b), z| (a.min(z), b.max(z)));
    close(lo, 0.0);
    close(hi, 80.0);
}

#[test]
fn a_transition_beside_its_axis_and_what_is_refused() {
    let made = transition(&Plane::XY, &duct(4, DVec2::new(15.0, 0.0)), &params()).unwrap();
    assert!(made.part.flat_pattern().is_ok());
    // Round to round beside each other, downwards.
    let oblique = TransitionSpec {
        ends: [
            circle(DVec2::ZERO, 50.0),
            circle(DVec2::new(20.0, 0.0), 30.0),
        ],
        height: -60.0,
        steps: [16, 8],
        seam: 0.0,
        folded: None,
    };
    let made = transition(&Plane::XY, &oblique, &params()).unwrap();
    assert!(volume(&made.solid) > 0.0);
    // A corner that points inwards.
    let notch = [
        (0.0, 0.0),
        (40.0, 0.0),
        (40.0, 40.0),
        (20.0, 10.0),
        (0.0, 40.0),
    ];
    let mut bad = duct(4, DVec2::ZERO);
    bad.ends[0] = Loop::polygon(
        notch.map(|p| DVec2::new(p.0, p.1)).to_vec(),
        vec![0, 1, 2, 3, 4],
    );
    assert!(transition(&Plane::XY, &bad, &params()).is_err());
    // A cone takes no further step.
    let made = cone(&Plane::XY, &funnel(), &params()).unwrap();
    let hole = Region {
        outer: circle(DVec2::new(120.0, 0.0), 5.0),
        holes: Vec::new(),
    };
    assert!(cutout(&made.part, &Plane::XY, &[hole], 0).is_err());
}
