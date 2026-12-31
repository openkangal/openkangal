// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faults of a skin: a cube of side 100 with its corner at (7, -3, 11), taken
//! apart into its faces, the last of them the lid.

use super::faults::{faults, Fault, FaultKind, Skin};
use super::*;
use crate::body::{extract_faces, planar_sheet};
use crate::geom::Frame;
use crate::primitive::make_box;
use crate::profile::{Loop, Region};
use crate::transform::Transform;
use glam::DVec2;

const CORNER: DVec3 = DVec3::new(7.0, -3.0, 11.0);
const SIDE: f64 = 100.0;

/// The faces as sheets looking outwards; the lid (upwards) last, and raised.
fn cube(raised: f64) -> Vec<Solid> {
    let f = Frame::new(CORNER, DVec3::Z, DVec3::X).unwrap();
    let block = make_box(&f, SIDE, SIDE, SIDE).unwrap();
    let up = |k: usize| {
        let p = block.faces[k].surface.closest(CORNER + 0.5 * SIDE).1;
        (p.z - CORNER.z - SIDE).abs() < 1e-9
    };
    let mut order: Vec<usize> = (0..6).collect();
    order.sort_by_key(|&k| up(k));
    let mut out: Vec<Solid> = (order.iter())
        .map(|&k| extract_faces(&block, &[k]).unwrap().sheet)
        .collect();
    let lift = Transform::translation(DVec3::Z * raised);
    out[5] = out[5].transformed(&lift);
    out
}

fn turned(s: &Solid) -> Solid {
    let mut s = s.clone();
    s.faces[0].invert();
    s
}

fn of(parts: &[Solid], d: f64) -> Skin {
    faults(&parts.iter().collect::<Vec<_>>(), d)
}

fn only(skin: &Skin, kind: FaultKind) -> Vec<&Fault> {
    skin.faults.iter().filter(|f| f.kind == kind).collect()
}

#[test]
fn five_faces_of_a_cube_are_one_open_piece() {
    let skin = of(&cube(0.0)[..5], 1e-3);
    assert_eq!((skin.pairs, skin.free, skin.pieces.len()), (8, 4, 1));
    let piece = &skin.pieces[0];
    assert!(!piece.closed && piece.volume.is_none());
    // The five normals add up to the one of the lid, turned over.
    let away = piece.opening.distance(DVec3::new(0.0, 0.0, -SIDE * SIDE));
    assert!(away < 1e-6, "{:?}", piece.opening);
    let open = only(&skin, FaultKind::Open);
    assert_eq!((skin.faults.len(), open.len()), (1, 1));
    assert!((open[0].size - 4.0 * SIDE).abs() < 1e-9);
    assert!((open[0].at.z - CORNER.z - SIDE).abs() < 1e-9);
}

#[test]
fn a_turned_wall_is_named_and_the_volume_is_right() {
    let mut parts = cube(0.0);
    parts[2] = turned(&parts[2]);
    let skin = of(&parts, 1e-3);
    assert_eq!((skin.pairs, skin.free, skin.pieces.len()), (12, 0, 1));
    let volume = skin.pieces[0].volume.unwrap();
    assert!((volume / 1e6 - 1.0).abs() < 1e-9, "{volume}");
    assert_eq!(skin.faults.len(), 1);
    assert_eq!(skin.faults[0].kind, FaultKind::Turned);
    assert_eq!(skin.faults[0].faces, [(2, 0)]);
}

#[test]
fn a_lid_four_thousandths_too_high_asks_for_its_distance() {
    let parts = cube(0.004);
    let narrow = of(&parts, 1e-3);
    assert_eq!((narrow.pairs, narrow.free, narrow.pieces.len()), (8, 8, 2));
    let gaps = only(&narrow, FaultKind::Gap);
    assert_eq!(gaps.len(), 2, "the rim of the walls and that of the lid");
    assert!(gaps.iter().all(|g| (g.size - 0.004).abs() < 1e-9));
    let offered = narrow.offered.unwrap();
    assert!((offered - 0.006).abs() < 1e-9, "{offered}");
    let wide = of(&parts, 0.01);
    assert_eq!((wide.pairs, wide.free, wide.pieces.len()), (12, 0, 1));
    let volume = wide.pieces[0].volume.unwrap();
    assert!((volume - 1e6).abs() <= 40.0 + 1e-6, "{volume}");
    // And with the distance offered it is sewn.
    let refs: Vec<&Solid> = parts.iter().collect();
    let spec = HealSpec {
        distance: offered,
        ..HealSpec::default()
    };
    let healed = heal_with(&refs, &spec).unwrap();
    assert!(healed.joined.closed);
    assert_eq!(healed.report.closed.len(), 4);
}

#[test]
fn a_doubled_lid_is_named_once_and_can_be_left_out() {
    let mut parts = cube(0.0);
    parts.push(parts[5].clone());
    let skin = of(&parts, 1e-3);
    let twice = only(&skin, FaultKind::Doubled);
    assert_eq!((skin.faults.len(), twice.len()), (1, 1));
    assert_eq!(twice[0].faces, [(6, 0), (5, 0)]);
    assert!((skin.pieces[0].volume.unwrap() / 1e6 - 1.0).abs() < 1e-9);
    let refs: Vec<&Solid> = parts.iter().collect();
    assert!(heal_with(&refs, &HealSpec::default()).is_err());
    let healed = heal_clean(&refs, &HealSpec::default()).unwrap();
    assert!(healed.joined.closed);
    assert_eq!(healed.joined.faces.len(), 6);
    assert!(healed.joined.faces.iter().all(|f| f.0 != 6));
}

fn strip(y: f64, [w, h]: [f64; 2]) -> Solid {
    let plane = Plane {
        origin: DVec3::new(0.0, y, 0.0),
        x: DVec3::X,
        y: DVec3::Y,
    };
    let corners = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]].map(|[x, y]| DVec2::new(x, y));
    let region = Region {
        outer: Loop::polygon(corners.to_vec(), vec![0, 1, 2, 3]),
        holes: Vec::new(),
    };
    planar_sheet(&plane, &[region]).unwrap()
}

#[test]
fn a_sliver_between_two_plates_is_named_and_left_out() {
    let parts = [
        strip(-10.0, [30.0, 10.0]),
        strip(0.0, [30.0, 0.004]),
        strip(0.004, [30.0, 10.0]),
    ];
    let skin = of(&parts, 5e-3);
    let tiny = only(&skin, FaultKind::TinyFace);
    assert_eq!(tiny.len(), 1);
    // 2 A / P = 0.24 / 60.008.
    assert!((tiny[0].size - 0.003_999_466_7).abs() < 1e-9);
    assert!(only(&skin, FaultKind::TinyEdge).is_empty());
    let refs: Vec<&Solid> = parts.iter().collect();
    let spec = HealSpec {
        distance: 5e-3,
        ..HealSpec::default()
    };
    assert_eq!(needless(&refs, 5e-3), [(1, 0)]);
    let healed = heal_clean(&refs, &spec).unwrap();
    let from: Vec<usize> = healed.joined.faces.iter().map(|f| f.0).collect();
    assert_eq!(from, [0, 2]);
}

/// Two short edges against one long one: they meet, and there is no gap.
#[test]
fn a_long_edge_meets_two_short_ones() {
    let mut right = strip(0.0, [15.0, 10.0]);
    right = right.transformed(&Transform::translation(DVec3::X * 15.0));
    let parts = [strip(-10.0, [30.0, 10.0]), strip(0.0, [15.0, 10.0]), right];
    let skin = of(&parts, 1e-3);
    assert_eq!(skin.pieces.len(), 1);
    assert_eq!(skin.faults.len(), 1);
    assert_eq!(skin.faults[0].kind, FaultKind::Open);
}
