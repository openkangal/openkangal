// SPDX-License-Identifier: AGPL-3.0-or-later
//! Features out of solids without a history: counts, sizes and volumes by hand.

use super::*;
use crate::naming::Role;
use crate::sketch::ElementId;
use glam::DVec3;
use kangal_kernel::boolean::{subtract, unite};
use kangal_kernel::brep::EdgeId;
use kangal_kernel::fillet::fillet;
use kangal_kernel::geom::Frame;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::primitive::{make_box, make_cylinder};
use std::f64::consts::PI;

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::WORLD
    }
}

fn less(a: &Solid, b: &Solid) -> Solid {
    subtract(a, b).unwrap().solid().unwrap().clone()
}

fn more(a: &Solid, b: &Solid) -> Solid {
    unite(a, b).unwrap().solid().unwrap().clone()
}

fn upright(s: &Solid) -> Vec<EdgeId> {
    let up = |e: &kangal_kernel::brep::Edge| {
        let d = s.vertices[e.end] - s.vertices[e.start];
        d.z.abs() > 1.0 && d.truncate().length() < 1e-9
    };
    (0..s.edges.len()).filter(|k| up(&s.edges[*k])).collect()
}

fn body(solid: Solid) -> Body {
    let name = |k: usize| FaceName::new(FeatureId(1), Role::Imported, ElementId(k as u32 + 1), 0);
    let names = (0..solid.faces.len()).map(name).collect();
    Body::new(solid, names)
}

fn volume(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-8 * b.abs().max(1.0), "{a} != {b}");
}

/// A block of 100 × 60 × 20 with its corners rounded by 8, a boss Ø24 × 15, a
/// pocket 30 × 20 × 8 with corners of 4, and four holes Ø11 with heads Ø18 × 11.
fn plate() -> Body {
    let block = make_box(&Frame::WORLD, 100.0, 60.0, 20.0).unwrap();
    let mut s = fillet(&block, &upright(&block), 8.0).unwrap().solid;
    s = more(
        &s,
        &make_cylinder(&at(30.0, 30.0, 20.0), 12.0, 15.0).unwrap(),
    );
    let tool = make_box(&at(52.0, 20.0, 12.0), 30.0, 20.0, 10.0).unwrap();
    s = less(&s, &fillet(&tool, &upright(&tool), 4.0).unwrap().solid);
    for (x, y) in [(12.0, 12.0), (88.0, 12.0), (12.0, 48.0), (88.0, 48.0)] {
        s = less(&s, &make_cylinder(&at(x, y, -1.0), 5.5, 22.0).unwrap());
        s = less(&s, &make_cylinder(&at(x, y, 9.0), 9.0, 12.0).unwrap());
    }
    body(s)
}

fn all(body: &Body) -> Found {
    find(body, largest_round(body), None, &mut || true).unwrap()
}

fn size(one: &One, key: &str) -> f64 {
    one.sizes.iter().find(|s| s.key == key).unwrap().value
}

/// 120000 + 6785.840132 - 4690.123860 - 14617.830617 - 1098.761403.
const PLATE: f64 = 106379.124252;

#[test]
fn a_plate_comes_apart_into_its_features() {
    let plate = plate();
    near(volume(&plate.solid), PLATE);
    let found = all(&plate);
    let rows: Vec<_> = (found.list.iter())
        .map(|o| (o.what, o.count, o.stays))
        .collect();
    assert_eq!(rows.len(), 4, "{rows:?}");
    for row in [
        ("found_counterbored", 4, None),
        ("found_boss", 1, None),
        ("found_pocket", 1, None),
        ("found_round", 4, None),
    ] {
        assert!(rows.contains(&row), "{row:?} in {rows:?}");
    }
    let holes = found.list.iter().find(|o| o.count == 4).unwrap();
    near(size(holes, "found_diameter"), 11.0);
    near(size(holes, "found_head"), 18.0);
    near(volume(found.rest()), 120000.0);
    assert_eq!(found.rest().faces.len(), 6);
}

/// A head of 20 instead of 18: 4 · π (10² - 9²) · 11 less.
#[test]
fn the_features_give_the_solid_again_and_can_be_changed() {
    let plate = plate();
    let mut doc = Document::new();
    let home = make(&mut doc, &all(&plate), &plate.solid, String::new()).unwrap();
    let solid = |doc: &Document| crate::build::build(doc).body(home).unwrap().solid.clone();
    near(volume(&solid(&doc)), PLATE);
    let members = doc.members(home);
    let hole = members.into_iter().find(|id| {
        let kind = doc.feature(*id).map(|f| &f.kind);
        matches!(kind, Some(FeatureKind::Hole(_)))
    });
    let Some(FeatureKind::Hole(hole)) = doc.feature_mut(hole.unwrap()).map(|f| &mut f.kind) else {
        panic!("no hole");
    };
    hole.head_diameter = 20.0;
    near(volume(&solid(&doc)), PLATE - 2626.371458);
}

#[test]
fn only_what_is_wanted_is_taken() {
    let plate = plate();
    let found = all(&plate);
    let boss = found.list.iter().find(|o| o.what == "found_boss").unwrap();
    let only = [boss.faces.clone()];
    let one = find(&plate, 8.0, Some(&only), &mut || true).unwrap();
    assert_eq!(one.proved(), 1);
    near(volume(one.rest()), PLATE - PI * 144.0 * 15.0);
    assert!(find(&plate, 8.0, None, &mut || false).is_none());
}

/// A hole that leans by 20 degrees stays, with the reason.
#[test]
fn a_leaning_hole_is_told_and_stays() {
    let block = make_box(&Frame::WORLD, 60.0, 40.0, 20.0).unwrap();
    let z = DVec3::new(20f64.to_radians().sin(), 0.0, 20f64.to_radians().cos());
    let frame = Frame::new(DVec3::new(30.0, 20.0, 10.0) - z * 40.0, z, DVec3::Y).unwrap();
    let s = less(&block, &make_cylinder(&frame, 4.0, 80.0).unwrap());
    let found = all(&body(s.clone()));
    assert_eq!(found.proved(), 0);
    assert_eq!(found.list[0].stays, Some("found_leans"));
    near(volume(found.rest()), volume(&s));
}

/// A boss with a foot round and a hole in its top: the hole and the round go
/// before it.
#[test]
fn what_stands_on_a_boss_goes_before_it() {
    let block = make_box(&Frame::WORLD, 60.0, 60.0, 10.0).unwrap();
    let s = more(
        &block,
        &make_cylinder(&at(30.0, 30.0, 10.0), 10.0, 20.0).unwrap(),
    );
    let foot = s.edges.iter().position(|e| {
        let p = e.eval(0.5 * (e.t0 + e.t1));
        !e.seam && (p.z - 10.0).abs() < 1e-9 && (p - DVec3::new(30.0, 30.0, 10.0)).length() < 11.0
    });
    let s = fillet(&s, &[foot.unwrap()], 2.0).unwrap().solid;
    let s = less(
        &s,
        &make_cylinder(&at(30.0, 30.0, 18.0), 3.0, 13.0).unwrap(),
    );
    let found = all(&body(s));
    let what: Vec<_> = found.list.iter().map(|o| (o.what, o.stays)).collect();
    assert_eq!(what.len(), 3, "{what:?}");
    assert_eq!(what[2], ("found_boss", None), "{what:?}");
    near(volume(found.rest()), 36000.0);
}
