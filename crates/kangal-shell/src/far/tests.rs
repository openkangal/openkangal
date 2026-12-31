// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars and walls bent far, against closed forms, numbers of finer solutions and
//! published ones (docs/design/shells-and-beams.md, "Bent far").

use super::*;
use crate::grid::{grid, Cells};
use crate::*;
use glam::DVec3;
use kangal_fe::nonlinear::point::{BuiltIn, OwnLaw};
use kangal_fe::nonlinear::{Hardening, Law};
use std::f64::consts::PI;

const YOUNG: f64 = 210_000.0;

fn near(got: f64, want: f64, off: f64) {
    println!("{got} for {want}");
    assert!(
        (got - want).abs() <= off * want.abs(),
        "{got} is not {want}"
    );
}

fn bent(m: &Model, loads: &[Load], far: &Far) -> Bent {
    m.bend_far(loads, far, &mut |_| true, &|| false).unwrap()
}

fn moved(b: &Bent, p: u32) -> DVec3 {
    b.last().rest.at(Place::Point(p)).unwrap()[0]
}

/// A flat bar of `count` beams from the origin along x, clamped there.
fn strip(count: usize, length: f64, width: f64, height: f64, young: f64) -> Model {
    let section = Profile::Bar { height, width };
    let ply = Ply::even(young, 0.0, 0.0);
    let mut m = Model {
        points: (0..=count)
            .map(|k| DVec3::X * (length * k as f64 / count as f64))
            .collect(),
        bars: vec![Bar::new(section.section().unwrap(), &ply)],
        beams: (0..count as u32)
            .map(|k| Beam {
                ends: [k, k + 1],
                bar: 0,
                up: DVec3::Z,
                offset: [0.0; 2],
                warp: [Warp::Free; 2],
            })
            .collect(),
        ..Model::default()
    };
    m.hold(0, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
    m
}

fn on_point(p: u32, force: DVec3, moment: DVec3) -> Load {
    Load::Force {
        place: Place::Point(p),
        force,
        moment,
    }
}

/// `2 pi E I / L` at its end rolls a strip to a ring.
#[test]
fn a_strip_is_rolled_to_a_ring() {
    let m = strip(10, 100.0, 10.0, 1.0, YOUNG);
    let moment = 2.0 * PI * YOUNG * (10.0 / 12.0) / 100.0;
    let load = on_point(10, DVec3::ZERO, DVec3::Y * -moment);
    let out = bent(&m, &[load], &Far::default());
    assert_eq!((out.early.clone(), out.reached()), (None, 1.0));
    let end = moved(&out, 10) + m.points[10];
    assert!(end.length() < 1e-3, "{end}");
    // Half way round it stands a diameter above the start.
    near(moved(&out, 5).z, 100.0 / PI, 0.02);
}

/// Force across the end of a cantilever, `P L² / (E I)` from 1 to 10: way across
/// and along over the length, of ten beams.
#[test]
fn a_cantilever_bends_far() {
    let m = strip(10, 100.0, 10.0, 1.0, YOUNG);
    let unit = YOUNG * (10.0 / 12.0) / 1e4;
    for (by, across, short) in [
        (1.0, 0.3018, 0.0563),
        (4.0, 0.6707, 0.3288),
        (10.0, 0.8118, 0.5550),
    ] {
        let load = on_point(10, DVec3::Z * (by * unit), DVec3::ZERO);
        let out = bent(&m, &[load], &Far::default());
        let end = moved(&out, 10) / 100.0;
        near(end.z, across, 3e-3);
        near(-end.x, short, 5e-3);
        let last = &out.last().rest;
        near(-last.support.z, by * unit, 1e-5);
        assert!(last.unbalanced < 1e-5);
    }
}

/// A flat arch with hinged ends. Kept from swaying it gives way at 0.3176 (32 beams;
/// 0.3160 of many); free to sway it leaves to one side before, at 0.2835.
#[test]
fn an_arch_snaps() {
    let (radius, half, count) = (2540.0, 0.1f64, 32usize);
    let mut m = strip(count, 1.0, 1.0, 4.0, 3102.75);
    for (k, p) in m.points.iter_mut().enumerate() {
        let a = half * (2.0 * k as f64 / count as f64 - 1.0);
        *p = DVec3::new(radius * a.sin(), 0.0, radius * a.cos());
    }
    m.holds.clear();
    for end in [0, count as u32] {
        m.hold(end, &[X, Z]);
    }
    // It is narrow and would fall over.
    m.hold_where(|_| true, &[Y, TURN_X, TURN_Z]);
    let top = count as u32 / 2;
    let most = 0.6;
    let far = Far {
        first: 0.03,
        largest: 0.03,
        ..Far::default()
    };
    let load = [on_point(top, DVec3::Z * -most, DVec3::ZERO)];
    for (sways, limit) in [(false, 0.3176), (true, 0.2835)] {
        let mut m = m.clone();
        if !sways {
            m.hold(top, &[X, TURN_Y]);
        }
        let out = bent(&m, &load, &far);
        near(out.peak.expect("it snaps") * most, limit, 0.01);
        // Its way back turns below no load at all, where it is not followed.
        assert!(matches!(out.early, None | Some(Early::GivesWay)));
    }
}

/// A straight strip pushed along its line, at 1.152 times the load at which it leaves
/// it: the curve of the bent bar has turned by 60 degrees at its end.
#[test]
fn a_straight_strip_leaves_its_line() {
    let m = strip(20, 100.0, 10.0, 1.0, YOUNG);
    let limit = 0.25 * PI * PI * YOUNG * (10.0 / 12.0) / 1e4;
    let push = |by: f64| on_point(20, DVec3::X * (-by * limit), DVec3::ZERO);
    let out = bent(&m, &[push(0.98)], &Far::default());
    assert!(moved(&out, 20).z.abs() < 1e-6, "{}", moved(&out, 20));
    let out = bent(&m, &[push(1.152)], &Far::default());
    assert_eq!((out.early.clone(), out.peak), (None, None));
    near(out.reached(), 1.0, 1e-9);
    let end = moved(&out, 20) / 100.0;
    near(end.z.abs(), 0.593, 0.02);
    near(1.0 + end.x, 0.741, 0.02);
}

/// The quarter of a cylindrical roof, 508 by 508 on a radius of 2540 and 12.7 thick,
/// with hinged straight edges: way of the middle under 1000, 1500 and 2000 N.
#[test]
fn a_roof_under_a_point_load() {
    for cells in [Cells::Quads, Cells::Triangles] {
        let mut m = Model {
            layers: vec![Layers::even(12.7, Ply::even(3102.75, 0.3, 0.0))],
            ..Model::default()
        };
        let at = |s: f64, t: f64| {
            let a = 0.1 * s;
            DVec3::new(2540.0 * a.sin(), 254.0 * t, 2540.0 * a.cos())
        };
        let points = grid(&mut m, [8, 8], cells, 0, |_| DVec3::Y, at).unwrap();
        let edge = 2540.0 * 0.1f64.sin();
        m.hold_where(|p| p.x.abs() < 1e-6, &[X, TURN_Y, TURN_Z]);
        m.hold_where(|p| p.y.abs() < 1e-6, &[Y, TURN_X, TURN_Z]);
        m.hold_where(|p| (p.x - edge).abs() < 1e-6, &[X, Z]);
        m.hold_where(|p| (p.x - edge).abs() < 1e-6 && p.y > 1e-6, &[Y]);
        for (force, way) in [(1000.0, 2.90), (1500.0, 4.80), (2000.0, 7.66)] {
            let load = on_point(points[0], DVec3::Z * (-0.25 * force), DVec3::ZERO);
            let out = bent(&m, &[load], &Far::default());
            assert_eq!(out.early, None);
            near(-moved(&out, points[0]).z, way, 0.04);
        }
    }
}

/// A quarter of a round cloth held at its rim under pressure (Hencky): way of the
/// middle and stress there. An elastic foil does the same, with triangles whose sides
/// bow.
#[test]
fn a_round_cloth_is_blown_up() {
    let (radius, thick, rings, slices) = (100.0, 0.1, 14usize, 8usize);
    let mut m = Model {
        points: vec![DVec3::ZERO],
        layers: vec![Layers::even(thick, Ply::even(YOUNG, 0.3, 0.0))],
        ..Model::default()
    };
    let id = |ring: usize, k: usize| (1 + (ring - 1) * (slices + 1) + k) as u32;
    for ring in 1..=rings {
        for k in 0..=slices {
            let (s, c) = (0.5 * PI * k as f64 / slices as f64).sin_cos();
            m.points
                .push(DVec3::new(c, s, 0.0) * (radius * ring as f64 / rings as f64));
        }
    }
    for k in 0..slices {
        let first = [0, id(1, k), id(1, k + 1)];
        m.shells.push(Shell::new(&first, 0, DVec3::X).unwrap());
        for ring in 1..rings {
            let four = [
                id(ring, k),
                id(ring + 1, k),
                id(ring + 1, k + 1),
                id(ring, k + 1),
            ];
            m.shells.push(Shell::new(&four, 0, DVec3::X).unwrap());
        }
    }
    m.hold_where(
        |p| p.x.abs() < 1e-6 && p.y < radius - 1e-6,
        &[X, TURN_Y, TURN_Z],
    );
    m.hold_where(
        |p| p.y.abs() < 1e-6 && p.x > 1e-6 && p.x < radius - 1e-6,
        &[Y, TURN_X, TURN_Z],
    );
    m.hold(0, &[Y, TURN_X]);
    m.hold_where(|p| p.length() > radius - 1e-6, &[X, Y, Z]);
    let q = 0.75;
    let loads: Vec<Load> = (0..m.shells.len())
        .map(|shell| Load::Pressure { shell, pressure: q })
        .collect();
    for walls in [Walls::Cloth, Walls::Elastic] {
        let far = Far {
            walls: vec![walls],
            ..Far::default()
        };
        let out = bent(&m, &loads, &far);
        assert_eq!(out.early, None);
        let way = 0.653443 * radius * (q * radius / (YOUNG * thick)).cbrt();
        near(moved(&out, 0).z, way, 0.02);
        let stress = 0.431101 * (YOUNG * (q * radius / thick).powi(2)).cbrt();
        near(out.last().most(0)[0], stress, 0.03);
    }
}

/// A strip bent to twice the curvature at which it yields: a third of the square of
/// a half is missing of the whole plastic moment.
#[test]
fn a_strip_yields_through_its_thickness() {
    let (length, width, thick, limit) = (40.0, 10.0, 1.0, 200.0);
    let mut m = Model {
        layers: vec![Layers::even(thick, Ply::even(YOUNG, 0.0, 0.0))],
        ..Model::default()
    };
    let at = |s: f64, t: f64| DVec3::new(length * s, width * (t - 0.5), 0.0);
    grid(&mut m, [4, 2], Cells::Quads, 0, |_| DVec3::X, at).unwrap();
    m.hold_where(|p| p.x.abs() < 1e-6, &[X, TURN_Y]);
    m.hold(5, &[Y, Z, TURN_X, TURN_Z]);
    let turn = 2.0 * (2.0 * limit / (YOUNG * thick)) * length;
    let ends: Vec<u32> = (0..m.points.len() as u32)
        .filter(|p| m.points[*p as usize].x > length - 1e-6)
        .collect();
    for p in &ends {
        m.holds.push(Hold {
            place: Place::Point(*p),
            unknown: TURN_Y,
            value: turn,
        });
    }
    let law = BuiltIn::new(Law::Plastic {
        young: YOUNG,
        poisson: 0.0,
        hardening: Hardening::ideal(limit),
    });
    let (law, points) = (OwnLaw::new(law.unwrap()), 9);
    // A law for each place through the thickness, all alike, is one law.
    let laws = vec![law.clone(); Walls::places(points).len()];
    for walls in [
        Walls::Yielding { law, points },
        Walls::Hardened { laws, points },
    ] {
        let far = Far {
            walls: vec![walls],
            ..Far::default()
        };
        let out = bent(&m, &[], &far);
        assert_eq!(out.early, None);
        let last = out.last();
        let moment: f64 = (ends.iter())
            .map(|p| last.rest.support_at(Place::Point(*p)).unwrap()[1].y)
            .sum();
        let whole = limit * width * thick * thick / 4.0;
        near(moment.abs(), whole * (1.0 - 1.0 / 12.0), 0.03);
        let [stress, flowed] = last.most(0);
        near(stress, limit, 0.01);
        near(flowed, limit / YOUNG, 0.05);
    }
}

/// Two ropes hang from one point to the next as one rope would.
#[test]
fn ropes_hang_from_point_to_point() {
    const WEIGHT: f64 = 7.70085e-3;
    let mut m = strip(2, 10_000.0, 10.0, 10.0, 1e7);
    m.bars[0].density = WEIGHT / 100.0;
    m.hold(2, &[X, Y, Z]);
    let rope = Rope {
        length: 5050.0,
        stiffness: 1e9,
    };
    let far = Far {
        ropes: vec![Some(rope); 2],
        ..Far::default()
    };
    let out = bent(&m, &[Load::Gravity(DVec3::Z * -1.0)], &far);
    assert_eq!(out.early, None);
    near(-moved(&out, 1).z, 614.51162, 1e-3);
    let last = out.last();
    let ([high, low], _) = last.rope(0).expect("a rope");
    near(high, 162.16045, 1e-3);
    near(low, 157.42819, 1e-3);
    near(last.rest.support.z, WEIGHT * 10_100.0, 1e-5);
    assert!(last.rest.unbalanced < 1e-5, "{}", last.rest.unbalanced);
    let skin = last.beam_skin(&m, 8).unwrap();
    assert_eq!(skin.points.len(), skin.moved.len());
}

/// One that follows another by an arm goes round with it.
#[test]
fn an_arm_goes_round() {
    let mut m = strip(10, 100.0, 10.0, 1.0, YOUNG);
    m.points.push(DVec3::new(100.0, 0.0, 20.0));
    m.links.push(Link::Follow {
        place: Place::Point(11),
        of: vec![(10, 1.0)],
    });
    let moment = 0.5 * PI * YOUNG * (10.0 / 12.0) / 100.0;
    let load = on_point(11, DVec3::ZERO, DVec3::Y * -moment);
    let out = bent(&m, &[load], &Far::default());
    // A quarter of a circle, with the arm pointing back.
    let round = 200.0 / PI;
    let arm = moved(&out, 11) + m.points[11];
    assert!(
        (arm - DVec3::new(round - 20.0, 0.0, round)).length() < 0.2,
        "{arm}"
    );
}
