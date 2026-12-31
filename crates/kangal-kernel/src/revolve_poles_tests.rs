// SPDX-License-Identifier: AGPL-3.0-or-later
//! Spheroids turned about axes that point anywhere: their poles are found,
//! and their volumes, whatever way they lie.

use crate::brep::{EdgeId, Solid};
use crate::bspline::BsplineCurve2;
use crate::check::check_solid_deep;
use crate::fillet::fillet;
use crate::geom::{Frame, Plane};
use crate::measure::solid_properties;
use crate::primitive::make_box;
use crate::profile::{Loop, LoopKind, Region, Seg};
use crate::revolve::revolve;
use crate::testing::{random_frame, Lcg};
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_1_SQRT_2, PI, TAU};
use std::sync::Arc;

/// The profile through `points`, joined by lines (`None`) and conics (the
/// corner of the tangents and its weight).
fn turned(frame: &Frame, corners: &[(DVec2, Option<(DVec2, f64)>)]) -> Solid {
    let n = corners.len();
    let segs = (0..n)
        .map(|k| match corners[k].1 {
            None => Seg::Line,
            Some((apex, w)) => {
                let points = vec![corners[k].0, apex, corners[(k + 1) % n].0];
                let curve = BsplineCurve2::bezier(points, Some(vec![1.0, w, 1.0])).unwrap();
                Seg::Spline {
                    curve: Arc::new(curve),
                    reversed: false,
                }
            }
        })
        .collect();
    let outer = Loop {
        points: corners.iter().map(|c| c.0).collect(),
        kind: LoopKind::Chain,
        src: (0..n).collect(),
        segs,
    };
    let plane = Plane {
        origin: frame.origin,
        x: frame.x,
        y: frame.z,
    };
    let area = [Region {
        outer,
        holes: Vec::new(),
    }];
    revolve(&plane, &area, DVec2::ZERO, DVec2::Y, TAU)
        .unwrap()
        .0
}

/// The spheroid with the semi-axes `a` across the axis and `b` along it.
fn spheroid(frame: &Frame, a: f64, b: f64) -> Solid {
    let v = DVec2::new;
    let arc = |x: f64, y: f64| Some((v(x, y), FRAC_1_SQRT_2));
    turned(
        frame,
        &[
            (v(0.0, -b), arc(a, -b)),
            (v(a, 0.0), arc(a, b)),
            (v(0.0, b), None),
        ],
    )
}

fn volume(s: &Solid) -> f64 {
    assert_eq!(check_solid_deep(s), Ok(()));
    solid_properties(s).expect("measurable").volume
}

fn close(got: f64, expected: f64, rel: f64) {
    assert!((got - expected).abs() <= rel * expected, "{got} {expected}");
}

fn frame(origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> Frame {
    let (x, y) = (DVec3::from(x), DVec3::from(y));
    Frame {
        origin: DVec3::from(origin),
        x,
        y,
        z: x.cross(y),
    }
}

#[test]
fn a_spheroid_is_measured_whatever_way_it_lies() {
    let one = frame(
        [-3.4050516231259875, -3.284387965776673, 11.457289755018042],
        [
            -0.9913010766325929,
            -0.11384945818427677,
            0.06603390294545057,
        ],
        [
            0.11364033407422114,
            -0.9934978079172612,
            -0.006926769456013374,
        ],
    );
    let mut rng = Lcg(7);
    let more = (0..12).map(|_| random_frame(&mut rng));
    let mut wrong = Vec::new();
    for (k, f) in std::iter::once(one).chain(more).enumerate() {
        for (a, b) in [(3.0, 6.0), (6.0, 3.0)] {
            let volume = 4.0 / 3.0 * PI * a * a * b;
            let p = solid_properties(&spheroid(&f, a, b));
            let right = p.is_some_and(|p| {
                (p.volume - volume).abs() <= 1e-9 * volume && p.centroid.distance(f.origin) < 1e-7
            });
            if !right {
                wrong.push((k, a, p.map(|p| p.volume)));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// A box over a ball of radius 4: it loses a cap of the ball.
#[test]
fn a_box_loses_the_cap_of_a_turned_ball() {
    let f = frame(
        [-1.3491220691055905, 4.670039072490855, -1.233535316765698],
        [0.5773269570327837, -0.3371182190225351, -0.7436698804485364],
        [
            -0.583809072613642,
            -0.8071822685173664,
            -0.08731410037993975,
        ],
    );
    let ball = spheroid(&f, 4.0, 4.0);
    let corner = DVec3::new(-2.4519133098461365, 12.504982011957791, 2.4267270528798406);
    let block = make_box(
        &Frame {
            origin: corner,
            ..f
        },
        12.0,
        12.0,
        4.0,
    )
    .unwrap();
    let r = crate::boolean::subtract(&block, &ball).unwrap();
    // The box stands with its sides clear of the ball, from `low` upwards.
    let low = (corner - f.origin).dot(f.z);
    let top = low + 4.0;
    let part = |z: f64| {
        let z = z.clamp(-4.0, 4.0);
        PI * (16.0 * z - z * z * z / 3.0)
    };
    let common = part(top) - part(low);
    close(volume(r.solid().unwrap()), 576.0 - common, 1e-9);
}

/// The rim of a cap turned about its axis: the same as unturned.
#[test]
fn a_filleted_cap_is_measured_turned_too() {
    let v = DVec2::new;
    let cap = |f: &Frame| {
        let s = turned(
            f,
            &[
                (v(0.0, 1.5), None),
                (
                    v(1.7320508075688772, 1.5),
                    Some((v(1.1547005383792512, 3.0), 0.75f64.sqrt())),
                ),
                (v(0.0, 3.0), None),
            ],
        );
        let rim: EdgeId = (0..s.edges.len())
            .find(|&e| {
                let g = &s.edges[e];
                let p = g.eval(0.5 * (g.t0 + g.t1)) - f.origin;
                (p.dot(f.z) - 1.5).abs() < 1e-9 && p.reject_from(f.z).length() > 1.7
            })
            .unwrap();
        fillet(&s, &[rim], 0.21825809198462204).unwrap().solid
    };
    let straight = volume(&cap(&Frame::WORLD));
    close(straight, 7.580988398, 1e-9);
    let mut rng = Lcg(11);
    for _ in 0..6 {
        close(volume(&cap(&random_frame(&mut rng))), straight, 1e-9);
    }
}
