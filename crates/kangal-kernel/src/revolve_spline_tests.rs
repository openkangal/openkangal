// SPDX-License-Identifier: AGPL-3.0-or-later
//! Profiles with splines, turned: volumes by Pappus, the faces' shape, the
//! ends on the axis, closed splines, and cuts through the result.

use crate::boolean::{boolean, Operation};
use crate::brep::Solid;
use crate::check::check_solid_deep;
use crate::geom::{Frame, Plane};
use crate::measure::solid_properties;
use crate::primitive::make_box;
use crate::prism::FaceTag;
use crate::profile::{find_loops, find_paths, regions, Curve2};
use crate::revolve::{revolve, revolve_sheet, RevolveError};
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const ANGLES: [f64; 4] = [TAU, FRAC_PI_2, 1.5 * PI, 0.1];

fn xy() -> Plane {
    Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    }
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn lines(p: &[DVec2]) -> Vec<Curve2> {
    p.windows(2)
        .map(|w| Curve2::Line { a: w[0], b: w[1] })
        .collect()
}

fn spline(points: &[DVec2], closed: bool) -> Curve2 {
    Curve2::Spline {
        points: points.to_vec(),
        closed,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    }
}

fn turn(curves: &[Curve2], angle: f64) -> Result<(Solid, Vec<FaceTag>), RevolveError> {
    let regions = regions(&find_loops(curves, 1e-9));
    revolve(&xy(), &regions, DVec2::ZERO, DVec2::Y, angle)
}

/// `∫ r²/2 dh` round the loop: the first moment of its area about the axis.
fn moment(curves: &[Curve2]) -> f64 {
    let loops = find_loops(curves, 1e-9);
    let run = |c: &Curve2, n: usize| -> Vec<DVec2> {
        match c {
            Curve2::Line { a, b } => vec![*a, *b],
            other => {
                let c = other.spline_curve().expect("a spline");
                let [a, b] = c.domain();
                (0..=n)
                    .map(|k| c.eval(a + (b - a) * k as f64 / n as f64))
                    .collect()
            }
        }
    };
    assert_eq!(loops.len(), 1);
    curves
        .iter()
        .flat_map(|c| {
            run(c, 40_000)
                .windows(2)
                .map(|w| {
                    let (p, q) = (w[0], w[1]);
                    (p.x * p.x + p.x * q.x + q.x * q.x) / 6.0 * (q.y - p.y)
                })
                .collect::<Vec<_>>()
        })
        .sum::<f64>()
        .abs()
}

/// Turned by every angle: valid, one face for every curve off the axis, and
/// the volume by Pappus.
fn pappus(name: &str, curves: &[Curve2], sides: usize) {
    let m = moment(curves);
    for angle in ANGLES {
        let (s, tags) = turn(curves, angle).unwrap_or_else(|e| panic!("{name} {angle}: {e}"));
        let caps = if angle == TAU { 0 } else { 2 };
        assert_eq!(tags.len(), sides + caps, "{name} {angle}");
        assert_eq!(check_solid_deep(&s), Ok(()), "{name} {angle}");
        let got = solid_properties(&s).expect("measurable").volume;
        let want = m * angle;
        assert!(
            (got - want).abs() < 1e-6 * want,
            "{name} {angle}: {got}, {want}"
        );
    }
}

/// The hub of a compressor wheel: a flow line of nine points.
fn hub() -> Vec<Curve2> {
    let flow: Vec<DVec2> = (0..9)
        .map(|i| (i as f64 / 8.0 * FRAC_PI_2).sin_cos())
        .map(|(s, c)| v(40.0 - 30.0 * c, 32.0 - 29.0 * s))
        .collect();
    let mut out = vec![spline(&flow, false)];
    out.extend(lines(&[
        flow[8],
        v(40.0, 0.0),
        v(0.0, 0.0),
        v(0.0, 36.0),
        v(10.0, 36.0),
        flow[0],
    ]));
    out
}

#[test]
fn a_hub_with_a_spline_flow_line_is_turned_exactly() {
    pappus("hub", &hub(), 5);
}

#[test]
fn a_spline_that_ends_on_the_axis_makes_a_dome() {
    let mut dome = vec![spline(&[v(20.0, 0.0), v(16.0, 9.0), v(0.0, 14.0)], false)];
    dome.extend(lines(&[v(0.0, 14.0), v(0.0, 0.0), v(20.0, 0.0)]));
    pappus("dome", &dome, 2);
}

/// The first moment about the axis of the area between the arc round
/// `(cx, 0)` of radius `r` from `-half` to `half` and its chord.
fn moment_of_a_segment(cx: f64, r: f64, half: f64) -> f64 {
    let area = 0.5 * r * r * (2.0 * half - (2.0 * half).sin());
    cx * area + 2.0 / 3.0 * r.powi(3) * half.sin().powi(3)
}

#[test]
fn arcs_whose_circle_reaches_the_axis_are_turned() {
    // A barrel's belly and a spindle's, their centres on either side of the
    // axis, and one that runs from the axis to the axis: a lemon.
    for (cx, r, half) in [
        (5.0f64, 10.0, 1.0f64),
        (-6.0, 20.0, 0.9),
        (-6.0, 10.0, 0.6f64.acos()),
    ] {
        let end = v(cx + r * half.cos(), r * half.sin());
        let end = v(if end.x.abs() < 1e-12 { 0.0 } else { end.x }, end.y);
        let start = v(end.x, -end.y);
        let profile = [
            Curve2::Arc {
                center: v(cx, 0.0),
                start,
                end,
            },
            Curve2::Line { a: end, b: start },
        ];
        for angle in ANGLES {
            let (s, tags) = turn(&profile, angle).unwrap_or_else(|e| panic!("{cx} {angle}: {e}"));
            let sides = tags.iter().filter(|t| matches!(t, FaceTag::Side { .. }));
            assert_eq!(sides.count(), if end.x == 0.0 { 1 } else { 2 });
            assert_eq!(check_solid_deep(&s), Ok(()), "{cx} {angle}");
            let got = solid_properties(&s).unwrap().volume;
            let want = moment_of_a_segment(cx, r, half) * angle;
            assert!(
                (got - want).abs() < 1e-6 * want,
                "{cx} {angle}: {got} {want}"
            );
        }
    }
}

#[test]
fn an_arc_that_touches_the_axis_in_its_middle_is_refused() {
    // Half a circle bulging towards the axis, as far as it.
    let profile = [
        Curve2::Arc {
            center: v(4.0, 0.0),
            start: v(4.0, 4.0),
            end: v(4.0, -4.0),
        },
        Curve2::Line {
            a: v(4.0, -4.0),
            b: v(4.0, 4.0),
        },
    ];
    assert!(matches!(
        turn(&profile, TAU),
        Err(RevolveError::SpindleTorus { curve: 0 })
    ));
}

#[test]
fn a_closed_spline_makes_a_ring() {
    let egg = [v(10.0, 0.0), v(16.0, 3.0), v(14.0, 9.0), v(9.0, 6.0)];
    pappus("egg", &[spline(&egg, true)], 1);
}

#[test]
fn a_spline_over_the_axis_is_refused() {
    let mut bent = vec![spline(&[v(5.0, 0.0), v(-1.0, 5.0), v(5.0, 10.0)], false)];
    bent.extend(lines(&[v(5.0, 10.0), v(9.0, 5.0), v(5.0, 0.0)]));
    assert!(matches!(
        turn(&bent, TAU),
        Err(RevolveError::CrossesAxis { curve: 0 })
    ));
}

#[test]
fn a_vase_wall_is_a_sheet_of_one_face() {
    let wall = [spline(&[v(12.0, 0.0), v(20.0, 15.0), v(8.0, 40.0)], false)];
    for angle in ANGLES {
        let paths = find_paths(&wall, 1e-9).expect("a path");
        let (s, src) = revolve_sheet(&xy(), &paths, DVec2::ZERO, DVec2::Y, angle)
            .unwrap_or_else(|e| panic!("{angle}: {e}"));
        assert_eq!((s.faces.len(), src), (1, vec![0]));
    }
}

#[test]
fn a_box_is_cut_from_a_turned_hub() {
    let (s, _) = turn(&hub(), TAU).unwrap();
    let whole = solid_properties(&s).unwrap().volume;
    // Through the flow face, clear of the seam, and across it.
    for lo in [DVec3::new(15.0, 2.0, 5.0), DVec3::new(15.0, 2.0, -5.0)] {
        let tool = make_box(
            &Frame {
                origin: lo,
                x: DVec3::X,
                y: DVec3::Y,
                z: DVec3::Z,
            },
            10.0,
            30.0,
            10.0,
        )
        .unwrap();
        let v = |op| {
            let r = boolean(op, &s, &tool).unwrap_or_else(|e| panic!("{lo}: {e:?}"));
            solid_properties(r.solid().expect("a solid"))
                .unwrap()
                .volume
        };
        let (left, common) = (v(Operation::Subtract), v(Operation::Intersect));
        assert!(common > 100.0, "{lo}: {common}");
        assert!(
            (left + common - whole).abs() < 1e-3,
            "{lo}: {left} + {common}, {whole}"
        );
    }
}

/// A bullet cut open by a quarter: a jacket ring, and a thin pointed cap
/// inside it whose outer and inner splines both end on the axis. They stand
/// apart, but their boxes overlap.
#[test]
fn a_pointed_cap_and_the_ring_round_it_are_put_in_one_body() {
    let ring = [
        v(33.1, -112.0),
        v(37.2, -112.0),
        v(37.2, -113.0),
        v(34.2, -113.2),
        v(27.0, -150.0),
        v(26.0, -150.0),
        v(33.1, -112.0),
    ];
    // Quarter ellipses, from the rim to the tip.
    let side = |r: f64, h: f64| -> Vec<DVec2> {
        (0..=9)
            .map(|k| {
                let a = f64::from(k) * FRAC_PI_2 / 9.0;
                v(if k == 9 { 0.0 } else { r * a.cos() }, -113.0 - h * a.sin())
            })
            .collect()
    };
    let (outer, mut inner) = (side(19.8, 32.0), side(18.8, 31.0));
    inner.reverse();
    let mut cap = vec![spline(&outer, false), spline(&inner, false)];
    cap.extend(lines(&[outer[9], inner[0]]));
    cap.extend(lines(&[inner[9], outer[0]]));
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let of = |s: &Solid| solid_properties(s).unwrap().volume;
    for angle in ANGLES.iter().flat_map(|a| [*a, -a]) {
        let made = [&lines(&ring), &cap].map(|c| {
            let regions = regions(&find_loops(c, 1e-9));
            revolve(&plane, &regions, DVec2::ZERO, DVec2::Y, angle)
                .unwrap()
                .0
        });
        for [a, b] in [[0, 1], [1, 0]] {
            let r = boolean(Operation::Unite, &made[a], &made[b])
                .unwrap_or_else(|e| panic!("{angle}: {e} {e:?}"));
            let s = r.solid().unwrap();
            assert_eq!(check_solid_deep(s), Ok(()), "{angle}");
            assert_eq!(s.lumps.len(), 2, "{angle}");
            let want = of(&made[0]) + of(&made[1]);
            assert!((of(s) - want).abs() <= 1e-6 * want, "{angle}: {}", of(s));
        }
    }
}
