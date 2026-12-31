// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fillet between two faces with two radii, up to a held line, and past
//! the end of one of the faces (docs/design/fillet-options.md §6).

use super::super::tests::{
    bx, circle, close, corner_area, cyl, edge, integrated, pad, seg, solid_of, v3,
};
use super::super::*;
use super::tests::taken;
use crate::boolean::{subtract, unite};
use crate::brep::Face;
use crate::chamfer::{chamfer, ChamferSpec};
use crate::surface::Surface;
use std::f64::consts::PI;

/// Fits of the round's surface leave the volume this near.
const FITTED: f64 = 1e-7;

fn spec(radius: f64) -> FaceFillet {
    FaceFillet {
        radius,
        shape: SectionShape::Circular,
    }
}

/// The volume of `f` once it is known to be sound, and smooth into the
/// input faces `beside`.
fn sound(f: &Filleted, beside: &[FaceId]) -> f64 {
    let s = &f.solid;
    assert_eq!(check_solid(s), Ok(()));
    assert_eq!(crate::check::check_solid_deep(s), Ok(()));
    let round = (0..s.faces.len())
        .find(|&i| matches!(f.faces[i], FilletFace::Fillet { .. }))
        .expect("the round");
    for &want in beside {
        let mut met = 0;
        for ce in s.faces[round].loops.iter().flatten() {
            let e = &s.edges[ce.edge];
            let other = s
                .edge_faces(ce.edge)
                .into_iter()
                .find(|&g| matches!(f.faces[g], FilletFace::Input { face, .. } if face == want));
            let Some(g) = other else { continue };
            met += 1;
            for k in 0..=6 {
                let p = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 6.0);
                let [a, b] = [round, g].map(|i| general::foot(&s.faces[i], p).1);
                assert!(a.dot(b) > 1.0 - 1e-9, "{a} {b} at {p}");
            }
        }
        assert!(met > 0, "it touches face {want}");
    }
    integrated(s)
}

/// The flat face of `s` that looks along `n` and passes `p`.
fn flat(s: &Solid, n: [f64; 3], p: [f64; 3]) -> FaceId {
    let (n, p) = (v3(n), v3(p));
    let there = |f: &Face| {
        f.plane()
            .is_some_and(|q| q.normal().dot(n) > 1.0 - 1e-9 && (q.origin - p).dot(n).abs() < 1e-9)
    };
    s.faces.iter().position(there).expect("such a face")
}

pub(super) fn has_vertex(s: &Solid, p: [f64; 3]) -> bool {
    let ends = s.edges.iter().flat_map(|e| [e.start, e.end]);
    ends.into_iter()
        .any(|v| s.vertices[v].distance(v3(p)) < 1e-6)
}

/// The integral of the squared radius along `length`.
fn squares(law: LawKind, [a, b]: [f64; 2], length: f64) -> f64 {
    let d = b - a;
    // Of the smooth step and of its square over the unit way: 1/2, 181/462.
    let square = match law {
        LawKind::Linear => 1.0 / 3.0,
        LawKind::Cubic => 181.0 / 462.0,
    };
    length * (a * a + a * d + d * d * square)
}

fn polygon(p: &[[f64; 2]], h: f64) -> Solid {
    let at = |i: usize| (p[i % p.len()][0], p[i % p.len()][1]);
    let sides: Vec<_> = (0..p.len()).map(|i| seg(at(i), at(i + 1))).collect();
    pad(&sides, h)
}

/// Over a small chamfer from one radius to another, by both laws and from
/// either end.
#[test]
fn from_one_radius_to_another_over_a_chamfer() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let c = chamfer(&s, &[e], &ChamferSpec::symmetric(0.8))
        .unwrap()
        .solid;
    let top = flat(&c, [0.0, 0.0, 1.0], [0.0, 0.0, 6.0]);
    let front = flat(&c, [0.0, -1.0, 0.0], [0.0; 3]);
    for law in [LawKind::Linear, LawKind::Cubic] {
        let made = [[top, front], [front, top]].map(|faces| {
            let f = fillet_faces_sized(&c, faces, &spec(2.0), &BallSize::To(3.0, law)).unwrap();
            let v = sound(&f, &faces);
            close(
                v,
                480.0 - corner_area(1.0) * squares(law, [2.0, 3.0], 10.0),
                FITTED,
            );
            f.solid
        });
        // The small end changes with the order of the faces.
        let small_at = |s: &Solid, x: f64| has_vertex(s, [x, 2.0, 6.0]);
        let large_at = |s: &Solid, x: f64| has_vertex(s, [x, 3.0, 6.0]);
        let left = made
            .iter()
            .filter(|s| small_at(s, 0.0) && large_at(s, 10.0));
        let right = made
            .iter()
            .filter(|s| small_at(s, 10.0) && large_at(s, 0.0));
        assert_eq!((left.count(), right.count()), (1, 1));
    }
    // Two equal radii are one.
    let same = BallSize::To(2.0, LawKind::Cubic);
    let f = fillet_faces_sized(&c, [top, front], &spec(2.0), &same).unwrap();
    close(
        sound(&f, &[top, front]),
        480.0 - 10.0 * corner_area(2.0),
        1e-9,
    );
}

/// A bracket whose floor narrows towards one end, with a step at the wall's
/// foot: the round reaches from the floor's slanting front edge up the wall.
#[test]
fn up_to_the_front_edge_of_a_floor_that_narrows() {
    let floor = polygon(&[[0.0, 0.0], [40.0, 8.0], [40.0, 30.0], [0.0, 30.0]], 6.0);
    let wall = bx([0.0, 24.0, 0.0], [40.0, 6.0, 40.0]);
    let angle = solid_of(unite(&floor, &wall));
    let s = solid_of(unite(&angle, &bx([0.0, 22.5, 0.0], [40.0, 7.0, 7.0])));
    let up = flat(&s, [0.0, 0.0, 1.0], [0.0, 0.0, 6.0]);
    let front = flat(&s, [0.0, -1.0, 0.0], [0.0, 24.0, 0.0]);
    let hold = BallSize::Hold(vec![edge(&s, [0.0, 0.0, 6.0], [40.0, 8.0, 6.0])]);
    for faces in [[up, front], [front, up]] {
        let f = fillet_faces_sized(&s, faces, &spec(1.0), &hold).unwrap();
        // The radius is the floor's depth in front of the wall: 24 to 16.
        let round = corner_area(1.0) * squares(LawKind::Linear, [24.0, 16.0], 40.0);
        close(sound(&f, &[front]), integrated(&angle) + round, FITTED);
        let floor_left = f
            .faces
            .iter()
            .any(|x| matches!(x, FilletFace::Input { face, .. } if *face == up));
        assert!(!floor_left, "the floor went up to its edge");
    }
}

/// Round a boss with a groove about its foot, held on the groove's outer
/// rim: the plate stays whole, the groove is filled over.
#[test]
fn up_to_the_rim_of_a_groove_round_a_boss() {
    let plate = bx([-20.0, -20.0, -6.0], [40.0, 40.0, 6.0]);
    let boss = solid_of(unite(&plate, &cyl([0.0, 0.0, -1.0], 8.0, 16.0)));
    let ring = solid_of(subtract(
        &cyl([0.0, 0.0, -2.0], 9.5, 3.0),
        &cyl([0.0, 0.0, -3.0], 8.0, 6.0),
    ));
    let s = solid_of(subtract(&boss, &ring));
    let plate = flat(&s, [0.0, 0.0, 1.0], [0.0; 3]);
    let round = s
        .faces
        .iter()
        .position(|f| matches!(f.surface, Surface::Cylinder(c) if (c.radius - 8.0).abs() < 1e-9))
        .expect("the boss");
    let hold = BallSize::Hold(vec![circle(&s, [0.0; 3], 9.5)]);
    let f = fillet_faces_sized(&s, [plate, round], &spec(1.0), &hold).unwrap();
    let on = 2.0 * PI * taken(SectionShape::Circular, 1.5, |x| 8.0 + x);
    close(sound(&f, &[plate, round]), integrated(&boss) + on, FITTED);
}

/// A wall shorter than the plate it stands on, its ends square or slanting:
/// the round ends with the wall and the plate goes on.
#[test]
fn a_wall_that_ends_before_its_plate() {
    let plate = bx([0.0; 3], [40.0, 30.0, 6.0]);
    // Per millimetre the wall is longer at the back, at each end.
    for lean in [0.0, 0.5] {
        let outline = |front: f64, h: f64| {
            let off = |y: f64| lean * (y - 24.0);
            let p = [
                [5.0 - off(front), front],
                [35.0 + off(front), front],
                [35.0 + off(30.0), 30.0],
                [5.0 - off(30.0), 30.0],
            ];
            polygon(&p, h)
        };
        let whole = solid_of(unite(&plate, &outline(24.0, 40.0)));
        let s = solid_of(unite(&whole, &outline(22.5, 7.0)));
        let up = flat(&s, [0.0, 0.0, 1.0], [0.0, 0.0, 6.0]);
        let front = flat(&s, [0.0, -1.0, 0.0], [0.0, 24.0, 0.0]);
        for faces in [[up, front], [front, up]] {
            let f = fillet_faces(&s, faces, &spec(8.0)).unwrap();
            let long = taken(SectionShape::Circular, 8.0, |x| 30.0 - 2.0 * lean * x);
            close(sound(&f, &[up, front]), integrated(&whole) + long, FITTED);
        }
    }
}

#[test]
fn what_cannot_be_sized_is_said() {
    let said = |r: Result<Filleted, FilletError>, word: &str| {
        let e = r.unwrap_err().to_string();
        assert!(e.contains(word), "{e}");
    };
    let b = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let top = flat(&b, [0.0, 0.0, 1.0], [0.0, 0.0, 6.0]);
    let front = flat(&b, [0.0, -1.0, 0.0], [0.0; 3]);
    let faces = [top, front];
    let with = |size: BallSize| fillet_faces_sized(&b, faces, &spec(2.0), &size);
    let side = edge(&b, [0.0, 0.0, 6.0], [0.0, 8.0, 6.0]);
    let back = edge(&b, [0.0, 8.0, 6.0], [10.0, 8.0, 6.0]);
    let shared = edge(&b, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let below = edge(&b, [0.0, 8.0, 0.0], [10.0, 8.0, 0.0]);
    said(with(BallSize::Hold(vec![])), "same one of the two faces");
    said(
        with(BallSize::Hold(vec![below])),
        "same one of the two faces",
    );
    said(with(BallSize::Hold(vec![shared])), "share");
    said(with(BallSize::Hold(vec![side, back])), "corner");
    assert!(matches!(
        with(BallSize::To(0.0, LawKind::Linear)),
        Err(FilletError::BadRadius)
    ));
    // Round a shaft's end there is no end to go to.
    let shaft = cyl([0.0; 3], 10.0, 8.0);
    let rim = circle(&shaft, [0.0, 0.0, 8.0], 10.0);
    let c = chamfer(&shaft, &[rim], &ChamferSpec::symmetric(0.7))
        .unwrap()
        .solid;
    let end = flat(&c, [0.0, 0.0, 1.0], [0.0, 0.0, 8.0]);
    let round = c
        .faces
        .iter()
        .position(|f| matches!(f.surface, Surface::Cylinder(_)))
        .expect("the shaft");
    let size = BallSize::To(3.0, LawKind::Cubic);
    said(
        fillet_faces_sized(&c, [end, round], &spec(2.0), &size),
        "closes on itself",
    );
}
