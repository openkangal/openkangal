// SPDX-License-Identifier: AGPL-3.0-or-later
//! Remove Face / Replace Face tests: volumes against hand values.

use super::*;
use crate::boolean::{subtract, unite};
use crate::brep::EdgeId;
use crate::curve::Curve;
use crate::fillet::fillet;
use crate::geom::{Frame, Plane};
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cylinder};
use crate::profile::{Loop, Region};
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::WORLD
    }
}

fn bx(o: [f64; 3], d: [f64; 3]) -> Solid {
    make_box(&at(o[0], o[1], o[2]), d[0], d[1], d[2]).unwrap()
}

fn cyl(o: [f64; 3], r: f64, h: f64) -> Solid {
    make_cylinder(&at(o[0], o[1], o[2]), r, h).unwrap()
}

fn solid(r: crate::boolean::BooleanResult) -> Solid {
    r.solid().expect("not empty").clone()
}

/// The planar face with outward normal `n` through `p`.
fn plane_face(s: &Solid, p: [f64; 3], n: [f64; 3]) -> FaceId {
    let (p, n) = (DVec3::from(p), DVec3::from(n));
    (0..s.faces.len())
        .find(|&f| {
            let face = &s.faces[f];
            match face.plane() {
                // `plane()` already looks outward (a reversed face's axes
                // are swapped).
                Some(pl) => {
                    let normal = pl.normal();
                    normal.dot(n) > 1.0 - 1e-9
                        && pl.normal().dot(p - pl.origin).abs() < 1e-9
                        && on_face(s, f, p)
                }
                None => false,
            }
        })
        .expect("no such face")
}

/// Whether `p` lies on face `f` (not only on its surface).
fn on_face(s: &Solid, f: FaceId, p: DVec3) -> bool {
    use crate::measure::{closest, Target};
    closest(&Target::Point(p), &Target::Face { solid: s, face: f })
        .is_some_and(|c| c.distance < 1e-6)
}

/// The faces not on a plane.
fn curved(s: &Solid) -> Vec<FaceId> {
    (0..s.faces.len())
        .filter(|&f| s.faces[f].plane().is_none())
        .collect()
}

/// The straight edge from `a` to `b` (either direction).
fn edge(s: &Solid, a: [f64; 3], b: [f64; 3]) -> EdgeId {
    let (a, b) = (DVec3::from(a), DVec3::from(b));
    let near = |p: DVec3, q: DVec3| (p - q).length() < 1e-6;
    (0..s.edges.len())
        .find(|&e| {
            let (p, q) = (s.vertices[s.edges[e].start], s.vertices[s.edges[e].end]);
            matches!(s.edges[e].curve, Curve::Line(_))
                && ((near(p, a) && near(q, b)) || (near(p, b) && near(q, a)))
        })
        .unwrap_or_else(|| panic!("no edge {a} – {b}"))
}

/// Every property a healed solid must have; returns its volume.
fn valid(r: &Healed) -> f64 {
    let s = &r.solid;
    assert_eq!(check_solid(s), Ok(()));
    assert_eq!(r.faces.len(), s.faces.len());
    assert!(s.is_closed());
    assert_watertight(&tessellate_with(s, 64));
    solid_properties(s).expect("measurable").volume
}

fn close(a: f64, b: f64) {
    assert!(
        (a - b).abs() <= 1e-6 * b.abs().max(1.0),
        "{a} != {b} (rel {})",
        (a - b).abs() / b.abs()
    );
}

/// A cast plate 60 × 40 × 10 with a round boss Ø16 × 12 on top.
fn plate_with_boss() -> Solid {
    let plate = bx([0.0, 0.0, 0.0], [60.0, 40.0, 10.0]);
    let boss = cyl([20.0, 20.0, 10.0], 8.0, 12.0);
    solid(unite(&plate, &boss).unwrap())
}

#[test]
fn a_boss_is_removed_with_its_side_and_top() {
    let s = plate_with_boss();
    let side = curved(&s);
    let top = plane_face(&s, [20.0, 20.0, 22.0], [0.0, 0.0, 1.0]);
    let faces = [side[0], top];
    let r = remove_faces(&s, &faces).unwrap();
    close(valid(&r), 60.0 * 40.0 * 10.0);
    assert_eq!(r.solid.faces.len(), 6);
    // The plate's top is the input top, its hole closed.
    let plate_top = plane_face(&s, [0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
    assert!(r.faces.contains(&HealedFace::Input {
        face: plate_top,
        modified: true
    }));
    assert!(r.also_removed.is_empty());
}

#[test]
fn a_through_hole_is_filled() {
    let plate = bx([0.0, 0.0, 0.0], [60.0, 40.0, 10.0]);
    let s = solid(subtract(&plate, &cyl([30.0, 20.0, -1.0], 6.0, 12.0)).unwrap());
    let wall = curved(&s);
    assert_eq!(wall.len(), 1);
    let r = remove_faces(&s, &wall).unwrap();
    close(valid(&r), 60.0 * 40.0 * 10.0);
    assert_eq!(r.solid.faces.len(), 6);
}

#[test]
fn a_blind_pocket_is_filled() {
    let plate = bx([0.0, 0.0, 0.0], [60.0, 40.0, 10.0]);
    let s = solid(subtract(&plate, &bx([10.0, 10.0, 4.0], [20.0, 15.0, 10.0])).unwrap());
    let floor = plane_face(&s, [10.0, 10.0, 4.0], [0.0, 0.0, 1.0]);
    let walls = [
        plane_face(&s, [10.0, 10.0, 4.0], [1.0, 0.0, 0.0]),
        plane_face(&s, [30.0, 10.0, 4.0], [-1.0, 0.0, 0.0]),
        plane_face(&s, [10.0, 10.0, 4.0], [0.0, 1.0, 0.0]),
        plane_face(&s, [10.0, 25.0, 4.0], [0.0, -1.0, 0.0]),
    ];
    let mut faces = walls.to_vec();
    faces.push(floor);
    let r = remove_faces(&s, &faces).unwrap();
    close(valid(&r), 60.0 * 40.0 * 10.0);
    assert_eq!(r.solid.faces.len(), 6);
}

#[test]
fn a_round_on_an_edge_is_removed_back_to_the_sharp_edge() {
    let b = bx([0.0, 0.0, 0.0], [40.0, 20.0, 10.0]);
    let e = edge(&b, [0.0, 20.0, 10.0], [40.0, 20.0, 10.0]);
    let f = fillet(&b, &[e], 3.0).unwrap().solid;
    let round = curved(&f);
    assert_eq!(round.len(), 1);
    let r = remove_faces(&f, &round).unwrap();
    close(valid(&r), 40.0 * 20.0 * 10.0);
    assert_eq!(r.solid.faces.len(), 6);
}

#[test]
fn a_corner_of_three_rounds_is_removed_back_to_the_box() {
    let b = bx([0.0, 0.0, 0.0], [40.0, 20.0, 10.0]);
    let edges = [
        edge(&b, [0.0, 20.0, 10.0], [40.0, 20.0, 10.0]),
        edge(&b, [40.0, 0.0, 10.0], [40.0, 20.0, 10.0]),
        edge(&b, [40.0, 20.0, 0.0], [40.0, 20.0, 10.0]),
    ];
    let f = fillet(&b, &edges, 2.0).unwrap().solid;
    let rounds = curved(&f);
    assert!(rounds.len() >= 4, "{}", rounds.len());
    let r = remove_faces(&f, &rounds).unwrap();
    close(valid(&r), 40.0 * 20.0 * 10.0);
    assert_eq!(r.solid.faces.len(), 6);
}

#[test]
fn a_boss_with_its_root_round_goes_in_one_step() {
    let s = plate_with_boss();
    let root = edge_circle(&s, 10.0);
    let f = fillet(&s, &[root], 2.0).unwrap().solid;
    let top = plane_face(&f, [20.0, 20.0, 22.0], [0.0, 0.0, 1.0]);
    let mut faces = curved(&f);
    faces.push(top);
    let r = remove_faces(&f, &faces).unwrap();
    close(valid(&r), 60.0 * 40.0 * 10.0);
}

#[test]
fn the_root_round_of_a_boss_alone_is_removed() {
    let s = plate_with_boss();
    let root = edge_circle(&s, 10.0);
    let f = fillet(&s, &[root], 2.0).unwrap().solid;
    let round: Vec<FaceId> = curved(&f)
        .into_iter()
        .filter(|&g| !matches!(f.faces[g].surface, Surface::Cylinder(_)))
        .collect();
    assert_eq!(round.len(), 1);
    let r = remove_faces(&f, &round).unwrap();
    close(valid(&r), 60.0 * 40.0 * 10.0 + PI * 64.0 * 12.0);
}

/// The circular edge at height `z`.
fn edge_circle(s: &Solid, z: f64) -> EdgeId {
    (0..s.edges.len())
        .find(|&e| {
            matches!(s.edges[e].curve, Curve::Circle(_))
                && (s.vertices[s.edges[e].start].z - z).abs() < 1e-9
        })
        .expect("no circle")
}

#[test]
fn a_face_whose_neighbours_never_meet_is_refused() {
    // The top of a straight rib: its sides are parallel.
    let s = solid(
        unite(
            &bx([0.0, 0.0, 0.0], [60.0, 40.0, 10.0]),
            &bx([0.0, 18.0, 10.0], [60.0, 4.0, 8.0]),
        )
        .unwrap(),
    );
    let top = plane_face(&s, [0.0, 18.0, 18.0], [0.0, 0.0, 1.0]);
    let e = remove_faces(&s, &[top]).unwrap_err();
    assert!(matches!(e, DefeatureError::DoesNotClose { .. }), "{e:?}");
}

#[test]
fn empty_and_unknown_faces_are_refused() {
    let s = plate_with_boss();
    assert_eq!(remove_faces(&s, &[]), Err(DefeatureError::NoFaces));
    assert_eq!(
        remove_faces(&s, &[999]),
        Err(DefeatureError::UnknownFace(999))
    );
}

/// A square planar sheet at height `z`, normal up, tilted about the x axis
/// by `tilt` radians, around the 60 × 40 plate.
fn sheet_at(z: f64, tilt: f64) -> Solid {
    let (s, c) = tilt.sin_cos();
    let plane = Plane {
        origin: DVec3::new(30.0, 20.0, z),
        x: DVec3::X,
        y: DVec3::new(0.0, c, s),
    };
    let square = vec![
        DVec2::new(-80.0, -80.0),
        DVec2::new(80.0, -80.0),
        DVec2::new(80.0, 80.0),
        DVec2::new(-80.0, 80.0),
    ];
    let region = Region {
        outer: Loop::polygon(square, vec![0, 1, 2, 3]),
        holes: Vec::new(),
    };
    crate::body::planar_sheet(&plane, &[region]).unwrap()
}

#[test]
fn a_top_replaced_by_a_higher_surface_raises_the_part() {
    let b = bx([0.0, 0.0, 0.0], [60.0, 40.0, 10.0]);
    let top = plane_face(&b, [0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
    let r = replace_faces(&b, &[top], &sheet_at(15.0, 0.0), false).unwrap();
    close(valid(&r), 60.0 * 40.0 * 15.0);
    assert_eq!(r.solid.faces.len(), 6);
    assert!(r
        .faces
        .iter()
        .any(|f| matches!(f, HealedFace::Replacing { .. })));
}

#[test]
fn a_top_replaced_by_a_lower_surface_trims_the_part() {
    let b = bx([0.0, 0.0, 0.0], [60.0, 40.0, 10.0]);
    let top = plane_face(&b, [0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
    let r = replace_faces(&b, &[top], &sheet_at(6.0, 0.0), false).unwrap();
    close(valid(&r), 60.0 * 40.0 * 6.0);
}

#[test]
fn a_top_replaced_by_a_tilted_surface_crossing_it_fills_and_trims() {
    let b = bx([0.0, 0.0, 0.0], [60.0, 40.0, 10.0]);
    let top = plane_face(&b, [0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
    // Through (y = 20, z = 10), rising 0.1 per mm of y: z = 10 + 0.1 (y - 20).
    let tilt = 0.1f64.atan();
    let r = replace_faces(&b, &[top], &sheet_at(10.0, tilt), false).unwrap();
    // The mean height stays 10.
    close(valid(&r), 60.0 * 40.0 * 10.0);
    assert_eq!(r.solid.faces.len(), 6);
}

#[test]
fn a_sheet_that_misses_the_face_is_refused() {
    let b = bx([0.0, 0.0, 0.0], [60.0, 40.0, 10.0]);
    let top = plane_face(&b, [0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
    let small = {
        let plane = Plane {
            origin: DVec3::new(30.0, 20.0, 15.0),
            x: DVec3::X,
            y: DVec3::Y,
        };
        let square = vec![
            DVec2::new(-5.0, -5.0),
            DVec2::new(5.0, -5.0),
            DVec2::new(5.0, 5.0),
            DVec2::new(-5.0, 5.0),
        ];
        let region = Region {
            outer: Loop::polygon(square, vec![0, 1, 2, 3]),
            holes: Vec::new(),
        };
        crate::body::planar_sheet(&plane, &[region]).unwrap()
    };
    let e = replace_faces(&b, &[top], &small, false).unwrap_err();
    assert!(matches!(e, DefeatureError::NotCovered { .. }), "{e:?}");
    // Run on it covers: the corner is 25 and 15 past the corner of the sheet.
    let (r, by) = replace_faces_run_on(&b, &[top], &small, false).unwrap();
    close(valid(&r), 60.0 * 40.0 * 15.0);
    let short = 25.0_f64.hypot(15.0);
    assert!((by - (1.2 * short + 1.0)).abs() < 1e-6, "{by}");
    assert_eq!(r.solid.faces.len(), 6);
}

#[test]
fn remove_lump_drops_the_lump_of_a_face_and_keep_keeps_one() {
    // Three separate blocks in one solid.
    let ab = solid(unite(&bx([0.0; 3], [10.0; 3]), &bx([20.0, 0.0, 0.0], [10.0; 3])).unwrap());
    let s = solid(unite(&ab, &bx([40.0, 0.0, 0.0], [10.0, 10.0, 20.0])).unwrap());
    assert_eq!(s.lumps.len(), 3);
    let middle_top = plane_face(&s, [25.0, 5.0, 10.0], [0.0, 0.0, 1.0]);
    let tall_top = plane_face(&s, [45.0, 5.0, 20.0], [0.0, 0.0, 1.0]);
    let first_top = plane_face(&s, [5.0, 5.0, 10.0], [0.0, 0.0, 1.0]);
    let r = remove_lumps(&s, &[middle_top], &[]).unwrap();
    assert_eq!(r.solid.lumps.len(), 2);
    let v = solid_properties(&r.solid).unwrap().volume;
    assert!((v - 3000.0).abs() < 1e-6, "{v}");
    assert_eq!(r.faces.len(), r.solid.faces.len());
    // Keep one: the others go.
    let r = remove_lumps(&s, &[], &[tall_top]).unwrap();
    let v = solid_properties(&r.solid).unwrap().volume;
    assert!((v - 2000.0).abs() < 1e-6, "{v}");
    // A lump to remove and keep at once, and all lumps, are refused.
    let ds = remove_lumps(&s, &[first_top], &[first_top]);
    assert!(matches!(ds, Err(DefeatureError::Kept { .. })), "{ds:?}");
    let all = remove_lumps(&s, &[first_top, middle_top, tall_top], &[]);
    assert!(matches!(all, Err(DefeatureError::AllFaces)), "{all:?}");
    assert!(matches!(
        remove_lumps(&s, &[], &[]),
        Err(DefeatureError::NoFaces)
    ));
}
