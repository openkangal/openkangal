// SPDX-License-Identifier: AGPL-3.0-or-later
//! The options of the Edge Fillet, driven through the session like a user on
//! a bracket: a base plate with a stiffening rib and a boss
//! (docs/design/fillet-options.md).

use crate::command::FieldValue;
use crate::doc::{EdgeFillet, FeatureId, FeatureKind, FilletSection, FilletSize};
use crate::naming::{Role, SubName, SubRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

pub(super) fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

pub(super) fn pad(s: &mut Session, curves: &[SketchEntity], length: f64) -> FeatureId {
    let sketch = s.cx.active_sketch.expect("a sketch is open");
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

pub(super) fn rectangle(a: [f64; 2], b: [f64; 2]) -> Vec<SketchEntity> {
    let p = [a, [b[0], a[1]], b, [a[0], b[1]]].map(DVec2::from);
    (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect()
}

/// Sketches on the top of the plate.
fn on_top(s: &mut Session, plate: FeatureId) {
    let top = s.cx.build.shapes[0]
        .faces
        .iter()
        .position(|n| n.feature == plate && n.role == Role::EndCap)
        .expect("the plate's top");
    s.click_empty();
    assert!(s.run("sketch"));
    s.click_sub(plate, SubRef::Face(top), false);
}

/// A base plate 80 x 40 x 8, a rib 6 thick and 22 high on it (y 17..23, x
/// 10..50) and a boss of radius 7, 12 high at (65, 20).
pub(super) fn bracket() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let plate = pad(&mut s, &rectangle([0.0, 0.0], [80.0, 40.0]), 8.0);
    on_top(&mut s, plate);
    pad(&mut s, &rectangle([10.0, 17.0], [50.0, 23.0]), 22.0);
    on_top(&mut s, plate);
    let circle = SketchEntity::Circle {
        center: DVec2::new(65.0, 20.0),
        radius: 7.0,
    };
    pad(&mut s, &[circle], 12.0);
    s.click_empty();
    s
}

pub(super) fn exact_volume(s: &Session) -> f64 {
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    kangal_kernel::measure::solid_properties(solid)
        .expect("a closed solid")
        .volume
}

/// Clicks the edge that passes `p`.
pub(super) fn click_edge(s: &mut Session, p: [f64; 3]) {
    let shape = &s.cx.build.shapes[0];
    let p = DVec3::from(p);
    let e = shape
        .solid
        .edges
        .iter()
        .position(|e| e.eval(e.curve.project_in(p, e.t0, e.t1)).distance(p) < 1e-6)
        .expect("an edge there");
    let feature = shape.feature;
    s.click_sub(feature, SubRef::Edge(e), false);
}

pub(super) fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-5 * (1.0 + b.abs()), "{a} != {b}");
}

pub(super) fn data(s: &Session, id: FeatureId) -> EdgeFillet {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::EdgeFillet(f) => f.clone(),
        k => panic!("not an edge fillet: {k:?}"),
    }
}

fn keys(s: &Session) -> Vec<&'static str> {
    let rows = s.dialog().expect("the dialog is open");
    rows.into_iter().map(|f| f.key).collect()
}

pub(super) fn choose(s: &mut Session, key: &str, i: usize) {
    let row = s.dialog().unwrap().into_iter().find(|f| f.key == key);
    let Some(FieldValue::Choice { options, .. }) = row.map(|f| f.value) else {
        panic!("no list {key}");
    };
    s.set_field(
        key,
        FieldValue::Choice {
            options,
            selected: i,
        },
    );
}

/// What a parabola tangent to two square faces at `r` takes off: a third of
/// the triangle, which is half the square.
fn parabola(r: f64) -> f64 {
    r * r / 6.0
}

#[test]
fn a_conic_and_a_curvature_section_on_a_bracket() {
    let mut s = bracket();
    let v0 = exact_volume(&s);
    assert!(s.run("edge_fillet"));
    assert_eq!(
        keys(&s)[..4],
        [
            "f_fillet_radius",
            "f_fillet_objects",
            "f_propagation",
            "f_more"
        ],
        "the simple case; the refinements are folded"
    );
    assert!(!s.more_open());
    // A long edge of the rib's top.
    click_edge(&mut s, [30.0, 17.0, 30.0]);
    s.set_field("f_fillet_radius", FieldValue::Length(4.0));
    choose(&mut s, "f_fillet_section", 1);
    assert!(keys(&s).contains(&"f_fillet_conic"));
    // The preview shows the shape.
    let shown = s.preview.as_ref().expect("a preview").volume();
    // Within what the boss loses to its triangles.
    let short = v0 - 40.0 * parabola(4.0) - shown;
    assert!(short > 0.0 && short < 5.0, "{shown}");
    s.set_field("f_fillet_conic", FieldValue::Number(1.2));
    s.ok();
    assert_eq!(s.error, Some("err_fillet_shape"));
    s.set_field("f_fillet_conic", FieldValue::Number(0.5));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    close(exact_volume(&s), v0 - 40.0 * parabola(4.0));
    assert_eq!(data(&s, id).options.section, FilletSection::Conic);
    // The parameter drives it by name.
    let rows = s.cx.doc.param_rows().into_iter().map(|p| p.name);
    let names: Vec<String> = rows.filter(|n| n.contains("ConicParameter")).collect();
    assert_eq!(names.len(), 1, "{names:?}");

    // Redefined with a curvature continuous section.
    s.activate(id);
    choose(&mut s, "f_fillet_section", 2);
    let rows = keys(&s);
    assert!(rows.contains(&"f_fillet_tension") && !rows.contains(&"f_fillet_conic"));
    s.set_field("f_fillet_tension", FieldValue::Number(0.8));
    s.ok();
    assert_eq!(s.error, None);
    let curved = exact_volume(&s);
    assert!(curved > v0 - 40.0 * parabola(4.0) && curved < v0);
    assert!(s.run("undo"));
    close(exact_volume(&s), v0 - 40.0 * parabola(4.0));
    assert!(s.run("redo"));
    close(exact_volume(&s), curved);

    // Its face keeps its name and takes a later feature: a fillet on the
    // boss does not touch it, and the file holds it all.
    let text = s.cx.doc.to_json();
    let read = crate::doc::Document::from_json(&text).expect("it reads");
    assert_eq!(read.state.features, s.cx.doc.state.features);
    let shape = &s.cx.build.shapes[0];
    let own = shape.faces.iter().filter(|f| f.feature == id).count();
    assert_eq!(own, 1);
    let name = *shape.faces.iter().find(|f| f.feature == id).unwrap();
    assert!(shape.resolve(&SubName::Face(name)).is_ok());
    assert!(s.run("edge_fillet"));
    click_edge(&mut s, [72.0, 20.0, 20.0]);
    s.set_field("f_fillet_radius", FieldValue::Length(1.5));
    s.ok();
    assert_eq!(s.error, None);
    assert!(exact_volume(&s) < curved);
}

#[test]
fn a_width_on_the_rim_and_the_foot_of_a_boss() {
    let mut s = bracket();
    let v0 = exact_volume(&s);
    assert!(s.run("edge_fillet"));
    choose(&mut s, "f_fillet_size", 1);
    let rows = keys(&s);
    assert!(rows.contains(&"f_fillet_width") && !rows.contains(&"f_fillet_radius"));
    click_edge(&mut s, [72.0, 20.0, 8.0]);
    s.set_field("f_fillet_width", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_fillet_width"));
    s.set_field("f_fillet_width", FieldValue::Length(3.0 * 2f64.sqrt()));
    s.ok();
    assert_eq!(s.error, None);
    // Square faces: a ball of radius 3; the ring's area and its centroid.
    let r: f64 = 3.0;
    let area = r * r * (1.0 - PI / 4.0);
    let first = r * r * r / 2.0 - (r * PI * r * r / 4.0 - r * r * r / 3.0);
    let ring = 2.0 * PI * (7.0 * area + first);
    close(exact_volume(&s), v0 + ring);
    let o = data(&s, last(&s)).options;
    assert_eq!(
        (o.size, o.section),
        (FilletSize::Width, FilletSection::Circular)
    );
}

/// The bracket with a conic, a curvature continuous and a width fillet goes
/// through STEP and comes back as large as it was.
#[test]
fn shaped_fillets_come_back_from_step() {
    use kangal_core::command::FileRequest;
    use kangal_core::export::Format;
    let mut s = bracket();
    let edges = [[30.0, 17.0, 30.0], [72.0, 20.0, 8.0], [72.0, 20.0, 20.0]];
    for (section, p) in [1, 2, 0].into_iter().zip(edges) {
        s.click_empty();
        assert!(s.run("edge_fillet"));
        click_edge(&mut s, p);
        choose(&mut s, "f_fillet_section", section);
        s.set_field("f_fillet_radius", FieldValue::Length(2.0));
        if section == 0 {
            choose(&mut s, "f_fillet_size", 1);
            s.set_field("f_fillet_width", FieldValue::Length(2.0));
        }
        s.ok();
        assert_eq!(s.error, None);
    }
    let v = exact_volume(&s);
    s.click_empty();
    assert!(s.run("export"));
    let selected = Format::ALL.iter().position(|f| *f == Format::Step);
    let step = FieldValue::Choice {
        selected: selected.unwrap(),
        options: &[],
    };
    s.set_field("f_format", step);
    s.ok();
    assert_eq!(s.error, None);
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no export request");
    };
    let model = kangal_core::import::step::read(&bytes, "bracket.stp").expect("it reads");
    let back = &model.parts[0].solid;
    assert_eq!(back.faces.len(), s.cx.build.shapes[0].solid.faces.len());
    let v2 = kangal_kernel::measure::solid_properties(back)
        .unwrap()
        .volume;
    assert!((v - v2).abs() < 1e-6 * v, "{v} {v2}");
}

/// What a ball of radius `r` takes off a square corner whose flat side is
/// only `d` wide: it runs through the kept edge there.
fn up_to_edge(r: f64, d: f64) -> f64 {
    // The centre lies `c` below the flat side; above the ball from the wall
    // to the edge.
    let c = (r * r - (r - d) * (r - d)).sqrt();
    let under = |x: f64| 0.5 * (x * (r * r - x * x).max(0.0).sqrt() + r * r * (x / r).asin());
    c * d - (under(r) - under(r - d))
}

pub(super) fn open_box(s: &mut Session, key: &str) {
    let click = FieldValue::Slot {
        filled: None,
        active: true,
    };
    s.set_field(key, click);
}

#[test]
fn a_kept_edge_on_the_rib_of_a_bracket() {
    let mut s = bracket();
    let v0 = exact_volume(&s);
    assert!(s.run("edge_fillet"));
    click_edge(&mut s, [30.0, 17.0, 30.0]);
    s.set_field("f_fillet_radius", FieldValue::Length(8.0));
    // The rib is 6 thick: the ball does not fit on its top.
    assert!(s.preview.is_none());
    open_box(&mut s, "f_fillet_keep");
    click_edge(&mut s, [30.0, 23.0, 30.0]);
    assert!(s.preview.is_some(), "{}", s.field_text("f_fillet_state"));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    let kept = v0 - 40.0 * up_to_edge(8.0, 6.0);
    close(exact_volume(&s), kept);
    assert_eq!(data(&s, id).options.keep.len(), 1);

    // It follows the rib: 24 high, the same fillet higher up.
    let rib = s.cx.doc.state.features.iter().find(|f| f.name == "Pad.2");
    let rib = crate::params::ParamRef::feature(rib.unwrap().id, "FirstLimit\\Length");
    s.set_parameter(&rib, "24").unwrap();
    close(exact_volume(&s), kept + 2.0 * 40.0 * 6.0);
    assert!(s.run("undo"));

    // Clicked again it is no longer kept, and the ball does not fit.
    s.activate(id);
    open_box(&mut s, "f_fillet_keep");
    open_box(&mut s, "f_fillet_keep");
    assert!(data(&s, id).options.keep.len() == 1 && s.preview.is_none());
    s.cancel();
    close(exact_volume(&s), kept);
}

#[test]
fn limits_on_the_long_edge_of_a_bracket() {
    let mut s = bracket();
    let v0 = exact_volume(&s);
    let taken = 2.0 * 2.0 * (1.0 - PI / 4.0);
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    // The plate's front edge, 80 long, between the planes of the rib's ends.
    click_edge(&mut s, [30.0, 0.0, 8.0]);
    open_box(&mut s, "f_fillet_limits");
    for x in [10.0, 50.0] {
        click_plane_face(&mut s, DVec3::new(x, 20.0, 20.0));
    }
    // Each on the side its face looks to: nothing is left of the edge.
    assert!(s.preview.is_none());
    assert!(s.field_text("f_fillet_state").contains("limiting elements"));
    for key in ["f_fillet_limit_1", "f_fillet_limit_2"] {
        assert!(keys(&s).contains(&key));
        s.set_field(key, FieldValue::Bool(true));
    }
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    close(exact_volume(&s), v0 - 40.0 * taken);

    // One limit less, and a point on the edge instead of the other.
    s.activate(id);
    open_box(&mut s, "f_fillet_limits");
    click_plane_face(&mut s, DVec3::new(10.0, 20.0, 20.0));
    s.ok();
    assert_eq!(s.error, None);
    close(exact_volume(&s), v0 - 50.0 * taken);
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    close(exact_volume(&t), v0 - 50.0 * taken);
}

/// Clicks the flat face through `p`.
pub(super) fn click_plane_face(s: &mut Session, p: DVec3) {
    let shape = &s.cx.build.shapes[0];
    let f = shape.solid.faces.iter().position(|f| {
        let on = |q: &kangal_kernel::geom::Plane| (p - q.origin).dot(q.normal()).abs() < 1e-6;
        f.plane()
            .is_some_and(|q| on(&q) && q.normal().x.abs() > 0.9)
    });
    let feature = shape.feature;
    s.click_sub(feature, SubRef::Face(f.expect("a face there")), false);
}

/// A rib and its fillet up to a point on the edge, mirrored: the copy ends
/// at the point's image, on the image of its side, and keeps its edge.
#[test]
fn a_mirrored_fillet_takes_its_limits_and_kept_edges_along() {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let [xy, yz] = [0, 1].map(|i| s.cx.doc.state.features[i].id);
    s.click(xy, false);
    let plate = pad(&mut s, &rectangle([-50.0, 0.0], [50.0, 40.0]), 8.0);
    on_top(&mut s, plate);
    let rib = pad(&mut s, &rectangle([10.0, 17.0], [40.0, 23.0]), 22.0);
    let v0 = exact_volume(&s);
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(8.0));
    click_edge(&mut s, [30.0, 17.0, 30.0]);
    open_box(&mut s, "f_fillet_keep");
    click_edge(&mut s, [30.0, 23.0, 30.0]);
    open_box(&mut s, "f_fillet_limits");
    // The middle of the edge, x = 25.
    click_edge(&mut s, [30.0, 17.0, 30.0]);
    s.ok();
    assert_eq!(s.error, None);
    let fillet = last(&s);
    let off = 15.0 * up_to_edge(8.0, 6.0);
    close(exact_volume(&s), v0 - off);
    s.click_empty();
    s.click(rib, false);
    s.click(fillet, true);
    assert!(s.run("part_mirror"));
    s.click(yz, false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let copy = 30.0 * 6.0 * 22.0;
    close(exact_volume(&s), v0 + copy - 2.0 * off);
}
