// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet metal corners, several edges per Wall On Edge, height types and
//! non-rectangular walls, driven through the session like a user
//! (docs/design/sheetmetal-corners.md): an enclosure tray bent up on all
//! four edges by one Wall On Edge with tear-drop corner reliefs, and a
//! bracket on a chamfered base with round reliefs, both unfolded with
//! their bend lines and face names.

use crate::command::{FieldValue, SelFilter};
use crate::doc::{FeatureId, SmCornerRelief, SmHeightType};
use crate::naming::{FaceName, Role, SubRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::sheet::KFactor;
use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_2;

const T: f64 = 1.5;
const R: f64 = 2.0;
/// The setback of a 90 degree bend.
const S: f64 = R + T;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} vs {b}");
}

/// The bend allowance of a 90 degree bend.
fn allowance() -> f64 {
    FRAC_PI_2 * (R + KFactor::din(R, T) * T)
}

/// Sheet Metal Parameters with T, R and the corner relief `corner`
/// (option index of the dialog's list), through the dialog.
fn parameters(s: &mut Session, corner: usize) {
    s.click_empty();
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_thickness", FieldValue::Length(T));
    s.set_field("f_sm_bend_radius", FieldValue::Length(R));
    let rows = s.dialog().expect("the dialog is open");
    let options = match rows.iter().find(|f| f.key == "f_sm_corner_relief") {
        Some(crate::command::Field {
            value: FieldValue::Choice { options, .. },
            ..
        }) => *options,
        _ => panic!("the dialog has a corner relief list"),
    };
    // The size rows wait for a relief.
    assert!(!s.field_enabled("f_sm_corner_default"));
    s.set_field(
        "f_sm_corner_relief",
        FieldValue::Choice {
            options,
            selected: corner,
        },
    );
    s.ok();
    assert_eq!(s.error, None);
}

/// A closed polygon sketch on the xy plane.
fn polygon(s: &mut Session, p: &[DVec2]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..p.len() {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % p.len()],
        });
    }
    assert!(s.run("exit_sketch"));
    sketch
}

fn wall(s: &mut Session, sketch: FeatureId) -> FeatureId {
    s.click_empty();
    assert!(s.run("sm_wall"));
    s.click(sketch, false);
    s.ok();
    assert_eq!(s.error, None);
    s.cx.committed.expect("the wall was made")
}

/// Clicks the edge of the displayed body running from `a` to `b`.
pub(super) fn click_edge(s: &mut Session, a: DVec3, b: DVec3) {
    let shape = &s.cx.build.shapes[0];
    let edge = (0..shape.solid.edges.len())
        .find(|&i| {
            let e = &shape.solid.edges[i];
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            (p.distance(a) < 1e-6 && q.distance(b) < 1e-6)
                || (p.distance(b) < 1e-6 && q.distance(a) < 1e-6)
        })
        .unwrap_or_else(|| panic!("no edge from {a} to {b}"));
    let owner = shape.owner(&shape.edge_name(edge));
    s.click_sub(owner, SubRef::Edge(edge), false);
}

/// One Wall On Edge of height `h` at 90 degrees on the top edges `edges`
/// of the base (corners of the sketch, the plate's top at z = T).
fn walls_on_edges(s: &mut Session, edges: &[(DVec2, DVec2)], h: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("sm_wall_on_edge"));
    assert_eq!(s.request().pick, Some(SelFilter::Edge));
    for &(a, b) in edges {
        click_edge(s, a.extend(T), b.extend(T));
    }
    s.set_field("f_sm_wall_on_edge_height", FieldValue::Length(h));
    s.ok();
    assert_eq!(s.error, None);
    s.cx.committed.expect("the wall on edge was made")
}

pub(super) fn bounds(s: &Session) -> (DVec3, DVec3) {
    let v = &s.cx.build.shapes[0].solid.vertices;
    let lo = v.iter().fold(DVec3::splat(f64::MAX), |a, &p| a.min(p));
    let hi = v.iter().fold(DVec3::splat(f64::MIN), |a, &p| a.max(p));
    (lo, hi)
}

fn corners(w: f64, h: f64) -> [DVec2; 4] {
    [
        DVec2::new(0.0, 0.0),
        DVec2::new(w, 0.0),
        DVec2::new(w, h),
        DVec2::new(0.0, h),
    ]
}

/// The flat view (Fold/Unfold on): every face named after a record (none
/// left to the fallback), the bend lines drawn as edges of the flat solid.
fn check_flat_view(s: &mut Session, base: FeatureId) -> Vec<FaceName> {
    let body = s.cx.build.shapes[0].feature;
    let flat = s.flat_pattern(body).expect("a flat pattern");
    assert!(s.run("sm_fold_unfold"));
    assert!(s.unfolded());
    let shape = &s.cx.build.shapes[0];
    let faces = shape.faces.clone();
    assert!(
        !faces
            .iter()
            .any(|f| f.feature == base && f.role == Role::Side && f.element.0 == 0),
        "a flat face without a name: {faces:?}"
    );
    let lines = flat.bend_lines();
    assert_eq!(lines.len(), 2 * flat.part.bends.len());
    for [a, b] in lines {
        let found = shape.solid.edges.iter().any(|e| {
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            [0.0, T].iter().any(|&z| {
                let (pa, pb) = (flat.plane.point(a, z), flat.plane.point(b, z));
                (p.distance(pa) < 1e-6 && q.distance(pb) < 1e-6)
                    || (p.distance(pb) < 1e-6 && q.distance(pa) < 1e-6)
            })
        });
        assert!(found, "the bend line {a} - {b} is no edge of the flat view");
    }
    assert!(s.run("sm_fold_unfold"));
    assert!(!s.unfolded());
    faces
}

/// The enclosure tray: a 120 x 80 base, one Wall On Edge on its four top
/// edges (30 mm, 90 degrees), tear-drop corner reliefs of the default size
/// T + R. Each bend stops at the corners, the base is notched there, the
/// flat pattern is the cross of the four walls.
#[test]
fn an_enclosure_with_tear_drop_corners_from_one_wall_on_edge() {
    let mut s = Session::new();
    parameters(&mut s, 3);
    let (_, p) = s.cx.doc.sheet_parameters().unwrap();
    assert_eq!(p.corner_relief, SmCornerRelief::TearDrop);
    close(p.corner_size(), T + R);
    let c = corners(120.0, 80.0);
    let sketch = polygon(&mut s, &c);
    let base = wall(&mut s, sketch);
    let edges: Vec<(DVec2, DVec2)> = (0..4).map(|i| (c[i], c[(i + 1) % 4])).collect();
    let tray = walls_on_edges(&mut s, &edges, 30.0);
    assert_eq!(s.cx.build.errors, vec![]);
    let (lo, hi) = bounds(&s);
    assert!(lo.distance(DVec3::ZERO) < 1e-6, "{lo}");
    assert!(hi.distance(DVec3::new(120.0, 80.0, 30.0)) < 1e-6, "{hi}");
    // Four walls and four bends of the one feature, numbered by edge.
    let faces = &s.cx.build.shapes[0].faces;
    for n in 0..4u32 {
        for (role, e) in [(Role::StartCap, 1), (Role::Bend, 1), (Role::Bend, 2)] {
            assert!(
                faces
                    .iter()
                    .any(|f| f.feature == tray && f.role == role && f.element.0 == 10 * n + e),
                "no {role:?}.{} of the tray",
                10 * n + e
            );
        }
    }
    // The notches: one tear drop per corner, named after the later bend
    // and the end of its edge.
    let notches: BTreeSet<u32> = faces
        .iter()
        .filter(|f| f.feature == tray && f.role == Role::Bend && f.element.0 % 10 >= 5)
        .map(|f| f.element.0)
        .collect();
    assert_eq!(notches, BTreeSet::from([15, 25, 35, 37]));
    // The flat pattern: each direction a strip of wall, base and wall.
    let body = s.cx.build.shapes[0].feature;
    let flat = s.flat_pattern(body).unwrap();
    let strip = |base: f64| base - 2.0 * S + 2.0 * (allowance() + 30.0 - S);
    close(flat.extent().x, strip(120.0));
    close(flat.extent().y, strip(80.0));
    let names = check_flat_view(&mut s, base);
    for e in [1, 2, 11, 12] {
        assert!(
            names
                .iter()
                .any(|f| f.feature == tray && f.role == Role::Bend && f.element.0 == e),
            "the flat strips keep the bend faces' names: no Bend.{e}"
        );
    }
    // Undo takes the whole tray back in one step.
    assert!(s.run("undo"));
    let (_, hi) = bounds(&s);
    close(hi.z, T);
}

/// A corner relief larger than the edges it notches is refused in words.
#[test]
fn a_corner_relief_too_large_for_its_edges_is_refused() {
    let mut s = Session::new();
    parameters(&mut s, 1);
    let c = corners(40.0, 30.0);
    let sketch = polygon(&mut s, &c);
    wall(&mut s, sketch);
    let params = s.cx.doc.sheet_parameters().unwrap().0;
    s.click_empty();
    s.activate(params);
    s.set_field("f_sm_corner_default", FieldValue::Bool(false));
    assert!(s.field_enabled("f_sm_corner_radius"));
    // Longer than the right edge (30): the notch cannot fit.
    s.set_field("f_sm_corner_radius", FieldValue::Length(35.0));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    assert!(s.run("sm_wall_on_edge"));
    click_edge(&mut s, c[0].extend(T), c[1].extend(T));
    click_edge(&mut s, c[1].extend(T), c[2].extend(T));
    s.ok();
    assert_eq!(s.error, Some("err_sm_kernel"));
    s.cancel();
}

/// The height types: the same 30 mm measured from the outer mould line
/// (the top at 30), the inner mould line (at 30 + T) or the tangent line
/// (at R + T + 30).
#[test]
fn height_types_measure_the_wall_from_their_lines() {
    let mut s = Session::new();
    parameters(&mut s, 0);
    let c = corners(80.0, 40.0);
    let sketch = polygon(&mut s, &c);
    wall(&mut s, sketch);
    let woe = walls_on_edges(&mut s, &[(c[1], c[2])], 30.0);
    close(bounds(&s).1.z, 30.0);
    for (selected, kind, top) in [
        (1, SmHeightType::InnerMould, 30.0 + T),
        (2, SmHeightType::Straight, 30.0 + S),
        (0, SmHeightType::OuterMould, 30.0),
    ] {
        s.click_empty();
        s.activate(woe);
        s.set_field(
            "f_sm_wall_on_edge_height_type",
            FieldValue::Choice {
                options: &[],
                selected,
            },
        );
        s.ok();
        assert_eq!(s.error, None);
        assert_eq!(s.cx.build.errors, vec![]);
        match &s.cx.doc.feature(woe).unwrap().kind {
            crate::doc::FeatureKind::SmWallOnEdge(x) => assert_eq!(x.height_type, kind),
            k => panic!("{k:?}"),
        }
        close(bounds(&s).1.z, top);
    }
}

/// A bracket on a base with a chamfered corner: flanges on the front and
/// right edges (one Wall On Edge, a round relief where they meet) and one
/// on the chamfer. It unfolds, the chamfer's flange laid out square to its
/// edge, and every flat face keeps its folded name.
#[test]
fn a_bracket_with_a_chamfered_base_unfolds_with_its_names() {
    let mut s = Session::new();
    parameters(&mut s, 2);
    let p = [
        DVec2::new(0.0, 0.0),
        DVec2::new(100.0, 0.0),
        DVec2::new(100.0, 60.0),
        DVec2::new(15.0, 60.0),
        DVec2::new(0.0, 45.0),
    ];
    let sketch = polygon(&mut s, &p);
    let base = wall(&mut s, sketch);
    let sides = walls_on_edges(&mut s, &[(p[0], p[1]), (p[1], p[2])], 20.0);
    let chamfer = walls_on_edges(&mut s, &[(p[3], p[4])], 15.0);
    assert_eq!(s.cx.build.errors, vec![]);
    let (lo, hi) = bounds(&s);
    close(lo.z, 0.0);
    close(hi.z, 20.0);
    close(hi.x, 100.0);
    // The round relief at the corner of the two flanges.
    let faces = &s.cx.build.shapes[0].faces;
    assert!(faces
        .iter()
        .any(|f| f.feature == sides && f.role == Role::Bend && f.element.0 == 15));
    assert!(faces
        .iter()
        .any(|f| f.feature == chamfer && f.role == Role::StartCap));
    // Flat: the chamfer's flange lies outside the chamfer, square to it.
    let body = s.cx.build.shapes[0].feature;
    let flat = s.flat_pattern(body).unwrap();
    let out = DVec2::new(-1.0, 1.0).normalize();
    let reach = allowance() + 15.0 - 2.0 * S;
    let tip = flat
        .region
        .outer
        .outline()
        .iter()
        .map(|q| (*q - p[3]).dot(out))
        .fold(f64::MIN, f64::max);
    close(tip, reach);
    let names = check_flat_view(&mut s, base);
    assert!(names
        .iter()
        .any(|f| f.feature == chamfer && f.role == Role::EndCap));
}
