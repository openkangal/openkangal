// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fillet between two faces that go on smoothly into their neighbours
//! (docs/design/fillet-options.md §6).

use super::super::tests::{
    arc, bx, close, corner_area, edge, fillets, integrated, pad, seg, solid_of, v3,
};
use super::super::*;
use super::tests::{housing, taken};
use super::tests_ball_size::has_vertex;
use crate::boolean::unite;
use crate::chamfer::{chamfer, ChamferSpec};
use std::f64::consts::PI;

/// Fits of the round's surfaces leave the volume this near.
const FITTED: f64 = 1e-7;

fn spec(radius: f64) -> FaceFillet {
    FaceFillet {
        radius,
        shape: SectionShape::Circular,
    }
}

/// The volume of `f` once it is known to be sound and every two faces of the
/// round that meet smooth into each other.
fn sound(f: &Filleted) -> f64 {
    sound_within(f, 1e-4)
}

/// [`sound`], the round's faces meeting at an angle whose sine is below
/// `kink`.
fn sound_within(f: &Filleted, kink: f64) -> f64 {
    let s = &f.solid;
    assert_eq!(check_solid(s), Ok(()));
    assert_eq!(crate::check::check_solid_deep(s), Ok(()));
    let round = |g: FaceId| matches!(f.faces[g], FilletFace::Fillet { .. });
    for e in 0..s.edges.len() {
        let [a, b] = s.edge_faces(e)[..] else {
            continue;
        };
        if !(round(a) && round(b)) {
            continue;
        }
        let e = &s.edges[e];
        for k in 0..=6 {
            let p = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 6.0);
            let [n, m] = [a, b].map(|i| general::foot(&s.faces[i], p).1);
            assert!(
                n.dot(m) > 0.0 && n.cross(m).length() < kink,
                "{n} {m} at {p}"
            );
        }
    }
    integrated(s)
}

fn flat(s: &Solid, n: [f64; 3], p: [f64; 3]) -> FaceId {
    let (n, p) = (v3(n), v3(p));
    (0..s.faces.len())
        .find(|&f| {
            s.faces[f].plane().is_some_and(|q| {
                q.normal().dot(n) > 1.0 - 1e-9 && (q.origin - p).dot(n).abs() < 1e-9
            })
        })
        .expect("such a face")
}

/// A plate 40 x 40 x 6 with a wall on it whose front runs through a rounded
/// corner of 8 mm into its side.
fn bent_wall() -> Solid {
    let outline = [
        seg((0.0, 24.0), (22.0, 24.0)),
        arc((22.0, 32.0), (22.0, 24.0), (30.0, 32.0)),
        seg((30.0, 32.0), (30.0, 40.0)),
        seg((30.0, 40.0), (0.0, 40.0)),
        seg((0.0, 40.0), (0.0, 24.0)),
    ];
    let plate = bx([0.0; 3], [40.0, 40.0, 6.0]);
    solid_of(unite(&plate, &pad(&outline, 30.0)))
}

/// The rim of a housing with rounded corners, broken by a small chamfer: two
/// picks round it whole, in every shape of section.
#[test]
fn round_a_housing_over_its_chamfered_rim() {
    let s = housing();
    let rim = edge(&s, [8.0, 0.0, 20.0], [52.0, 0.0, 20.0]);
    let c = chamfer(&s, &[rim], &ChamferSpec::symmetric(0.6))
        .unwrap()
        .solid;
    let faces = [
        flat(&c, [0.0, 0.0, 1.0], [0.0, 0.0, 20.0]),
        flat(&c, [0.0, -1.0, 0.0], [0.0; 3]),
    ];
    for shape in [
        SectionShape::Circular,
        SectionShape::Conic(0.6),
        SectionShape::Curvature(0.6),
    ] {
        let f = fillet_faces(&c, faces, &FaceFillet { shape, ..spec(3.0) }).unwrap();
        let off = 136.0 * taken(shape, 3.0, |_| 1.0) + 2.0 * PI * taken(shape, 3.0, |x| 8.0 - x);
        close(sound(&f), integrated(&s) - off, FITTED);
        assert_eq!(fillets(&f), 8, "one face per wall and corner");
    }
}

/// At the foot of a wall that turns a rounded corner, from one end of the
/// plate to another; with one radius and with two.
#[test]
fn along_a_wall_through_its_rounded_corner() {
    let s = bent_wall();
    let up = flat(&s, [0.0, 0.0, 1.0], [0.0, 0.0, 6.0]);
    let front = flat(&s, [0.0, -1.0, 0.0], [0.0, 24.0, 0.0]);
    let side = flat(&s, [1.0, 0.0, 0.0], [30.0, 0.0, 0.0]);
    let with = |r: f64| {
        let bend = taken(SectionShape::Circular, r, |x| 8.0 + x);
        integrated(&s) + 30.0 * corner_area(r) + 0.5 * PI * bend
    };
    for faces in [[up, front], [side, up]] {
        let f = fillet_faces(&s, faces, &spec(4.0)).unwrap();
        close(sound(&f), with(4.0), FITTED);
        assert_eq!(fillets(&f), 3);
    }
    for law in [LawKind::Linear, LawKind::Cubic] {
        let size = BallSize::To(5.0, law);
        let f = fillet_faces_sized(&s, [up, front], &spec(3.0), &size).unwrap();
        // Where the wall begins to turn, the round rises with the radius over
        // the way at the plate and at the wall in other proportions than
        // before: over 4 mm of 8 and more no more than half its slope, which
        // the cubic law makes 15/8 of the mean at most.
        let mean = 2.0 / (30.0 + 0.5 * PI * 11.0);
        let v = sound_within(&f, 0.5 * 15.0 / 8.0 * mean);
        assert!(v > with(3.0) && v < with(5.0), "{v}");
        assert_eq!(fillets(&f), 3);
        // Where the round meets the plate at its two ends: 3 and 5 mm off.
        let there = |p: [f64; 3]| has_vertex(&f.solid, p);
        let small_first = there([0.0, 21.0, 6.0]) && there([35.0, 40.0, 6.0]);
        let large_first = there([0.0, 19.0, 6.0]) && there([33.0, 40.0, 6.0]);
        assert!(small_first != large_first);
    }
}

/// A block on a larger one, both with rounded corners: the ledge between them
/// filled up to its outer rim, all the way round.
#[test]
fn up_to_the_rim_of_a_ledge_with_rounded_corners() {
    let lower = bx([-5.0, -5.0, -10.0], [70.0, 50.0, 10.0]);
    let upright: Vec<EdgeId> = [[-5.0, -5.0], [65.0, -5.0], [65.0, 45.0], [-5.0, 45.0]]
        .iter()
        .map(|p| edge(&lower, [p[0], p[1], -10.0], [p[0], p[1], 0.0]))
        .collect();
    let lower = fillet(&lower, &upright, 13.0).unwrap().solid;
    let s = solid_of(unite(&lower, &housing()));
    let ledge = flat(&s, [0.0, 0.0, 1.0], [0.0; 3]);
    let front = flat(&s, [0.0, -1.0, 0.0], [0.0; 3]);
    let inner = |e: EdgeId| {
        let e = &s.edges[e];
        let p = e.eval(0.5 * (e.t0 + e.t1));
        p.x > -1.0 && p.x < 61.0 && p.y > -1.0 && p.y < 41.0
    };
    let mut rim: Vec<EdgeId> = s.faces[ledge]
        .loops
        .iter()
        .flatten()
        .map(|ce| ce.edge)
        .filter(|&e| !inner(e))
        .collect();
    rim.sort_unstable();
    assert_eq!(rim.len(), 8);
    let hold = BallSize::Hold(rim);
    let f = fillet_faces_sized(&s, [ledge, front], &spec(1.0), &hold).unwrap();
    let on = 136.0 * corner_area(5.0) + 2.0 * PI * taken(SectionShape::Circular, 5.0, |x| 8.0 + x);
    close(sound(&f), integrated(&s) + on, FITTED);
}
