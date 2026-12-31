// SPDX-License-Identifier: AGPL-3.0-or-later
//! Picks on the pieces of a face that was cut (docs/design/naming.md, "Picks
//! that rest on a number"): the underside of a plate, 80 by 20 by 10, with
//! slots across it. The plate is imported, or a pad.

use super::bars::analyse;
use super::bolted_joint::steel;
use super::static_case_tests::accepted;
use super::sure_picks_tests::{change, followed, lacks};
use crate::analysis_state::face_of;
use crate::command::FieldValue;
use crate::common::products::{id_of, pad, rectangle};
use crate::doc::{Extrusion, FeatureId, FeatureKind};
use crate::graphics::Graphics;
use crate::naming::{FaceName, SubName, SubRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{Solid, Surface};

fn imported(s: &mut Session) {
    let frame = kangal_kernel::geom::Frame::WORLD;
    let plate = kangal_kernel::primitive::make_box(&frame, 80.0, 20.0, 10.0).unwrap();
    let style = crate::export::iges::Style::Trimmed;
    let bytes = crate::export::iges::write(&[("Plate".into(), plate)], style, "plate.igs", 1e-3);
    assert!(s.import_file("plate.igs", &bytes.unwrap()));
    accepted(s);
}

fn padded(s: &mut Session) {
    let corner = DVec2::new(80.0, 20.0);
    pad(s, false, rectangle(DVec2::ZERO, corner), 10.0);
}

/// Slots 5 deep into the underside, each from one x to another: the outlines
/// in `sketch`.
fn outline(s: &mut Session, sketch: FeatureId, slots: &[[f64; 2]]) {
    let k = s.cx.doc.sketch_mut(sketch).unwrap();
    k.constraints.clear();
    k.elements.clear();
    more_slots(s, sketch, slots);
}

/// Beside those there are.
fn more_slots(s: &mut Session, sketch: FeatureId, slots: &[[f64; 2]]) {
    let k = s.cx.doc.sketch_mut(sketch).unwrap();
    for &[from, to] in slots {
        let corners = [(from, -5.0), (to, -5.0), (to, 25.0), (from, 25.0)].map(DVec2::from);
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            k.add(SketchEntity::Line { a, b });
        }
    }
    s.refresh();
}

fn slotted(s: &mut Session, slots: &[[f64; 2]]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(id_of(s, "xy plane"), false);
    let corner = DVec2::new(35.0, 25.0);
    rectangle(DVec2::new(30.0, -5.0), corner)(s);
    assert!(s.run("exit_sketch"));
    let sketches = s.cx.doc.state.features.iter();
    let sketches = sketches.filter(|f| matches!(f.kind, FeatureKind::Sketch(_)));
    let sketch = sketches.map(|f| f.id).max().unwrap();
    // To both sides of the underside: whichever way a pocket goes.
    let mut cut = Extrusion::new(sketch, 5.0);
    cut.mirrored = true;
    s.cx.doc.add("Pocket", FeatureKind::Pocket(cut));
    outline(s, sketch, slots);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    sketch
}

/// The ends of the edges round face `f`.
fn corners(solid: &Solid, f: usize) -> impl Iterator<Item = DVec3> + '_ {
    let edges = solid.faces[f].loops.iter().flatten();
    edges.flat_map(move |ce| {
        let e = &solid.edges[ce.edge];
        [solid.vertices[e.start], solid.vertices[e.end]]
    })
}

/// From where to where along X face `f` goes.
fn along(solid: &Solid, f: usize) -> [f64; 2] {
    corners(solid, f).fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], p| {
        [lo.min(p.x), hi.max(p.x)]
    })
}

/// The pieces of the underside, by face. By their corners: the faces of an
/// imported plate are flat, but free-form surfaces.
fn pieces(solid: &Solid) -> Vec<(usize, [f64; 2])> {
    let is_under = |f: &usize| corners(solid, *f).all(|p| p.z.abs() < 1e-6);
    let under = (0..solid.faces.len()).filter(is_under);
    under.map(|f| (f, along(solid, f))).collect()
}

struct Held {
    ws: Workspace,
    docs: [DocumentId; 2],
    sketch: FeatureId,
}

/// The plate with `slots`, clamped on the piece of its underside that holds
/// x = `at`.
fn held(plate: fn(&mut Session), slots: &[[f64; 2]], at: f64) -> Held {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    plate(&mut ws);
    let sketch = slotted(&mut ws, slots);
    steel(&mut ws);
    let part = ws.active_document().unwrap();
    analyse(&mut ws);
    assert!(ws.run("ana_clamp"));
    let shape = ws.cx.build.shapes[0].clone();
    let all = pieces(&shape.solid);
    assert_eq!(all.len(), slots.len() + 1);
    let holds = |p: &&(usize, [f64; 2])| p.1[0] < at && at < p.1[1];
    let face = all.iter().find(holds).unwrap().0;
    ws.click_sub(shape.feature, SubRef::Face(face), false);
    ws.ok();
    accepted(&ws);
    let docs = [part, ws.active_document().unwrap()];
    Held { ws, docs, sketch }
}

impl Held {
    fn cut(&mut self, slots: &[[f64; 2]]) {
        let sketch = self.sketch;
        change(&mut self.ws, self.docs, |s| outline(s, sketch, slots));
    }

    /// The piece the clamp stands on now.
    fn stands(&self) -> Option<[f64; 2]> {
        let clamp = &self.ws.cx.doc.analysis().unwrap().studies[0].restraints[0];
        let source = self.ws.cx.analysis.source.as_ref().unwrap();
        let on = &clamp.supports[0];
        let solid = source.solid(Some(on.shown()))?;
        let face = face_of(solid, on)?;
        let all = pieces(&solid.solid);
        Some(all.iter().find(|p| p.0 == face)?.1)
    }
}

/// One slot more before it: the second piece is the third.
fn follows(plate: fn(&mut Session)) {
    let mut held = held(plate, &[[30.0, 40.0]], 60.0);
    assert_eq!(held.stands(), Some([40.0, 80.0]));
    held.cut(&[[30.0, 40.0], [10.0, 15.0]]);
    assert_eq!(held.stands(), Some([40.0, 80.0]));
    assert_eq!(lacks(&held.ws), "");
    assert_eq!(followed(&held.ws), ["Clamp.1"]);
    // A slot that moves changes no number, and the piece keeps to it.
    held.cut(&[[32.0, 42.0], [10.0, 15.0]]);
    assert_eq!(held.stands(), Some([42.0, 80.0]));
}

#[test]
fn a_piece_of_an_imported_body_is_followed() {
    follows(imported);
}

#[test]
fn a_piece_of_a_pad_is_followed() {
    follows(padded);
}

/// The middle of three pieces goes, and the two that are left lie as near on
/// both sides: neither is taken.
#[test]
fn of_two_pieces_as_near_none_is_taken() {
    for plate in [imported, padded] {
        let mut held = held(plate, &[[30.0, 35.0], [45.0, 50.0]], 40.0);
        assert_eq!(held.stands(), Some([35.0, 45.0]));
        held.cut(&[[35.0, 45.0]]);
        assert_eq!(held.stands(), None);
        let told = lacks(&held.ws);
        assert!(
            told.contains("Clamp.1") && told.contains("(40, 10, 0 mm)"),
            "{told}"
        );
        // With the middle piece the clamp is back.
        held.cut(&[[30.0, 35.0], [45.0, 50.0]]);
        assert_eq!(held.stands(), Some([35.0, 45.0]));
        assert_eq!(lacks(&held.ws), "");
    }
}

const RED: [u8; 3] = [220, 40, 40];
const BLUE: [u8; 3] = [40, 90, 220];

fn paint(s: &mut Session, face: usize, fill: [u8; 3]) -> FaceName {
    let shape = s.cx.build.shapes[0].clone();
    let SubName::Face(name) = shape.name_of(SubRef::Face(face)) else {
        unreachable!("a face has the name of one");
    };
    let own = Graphics {
        fill: Some(fill),
        ..Graphics::default()
    };
    s.cx.doc.state.graphics.set_face(name, own);
    name
}

/// The pieces of the underside from left to right, with their colours.
fn painted(s: &Session) -> Vec<([f64; 2], Option<[u8; 3]>)> {
    let shape = &s.cx.build.shapes[0];
    let looks = s.cx.doc.state.graphics.looks(shape.feature, &shape.named());
    let all = pieces(&shape.solid).into_iter();
    let mut all: Vec<_> = all.map(|(f, at)| (at, looks[f].color)).collect();
    all.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    all
}

#[test]
fn a_face_that_is_cut_keeps_its_colour_and_its_features() {
    for plate in [imported, padded] {
        let mut s = Session::new();
        plate(&mut s);
        let under = pieces(&s.cx.build.shapes[0].solid)[0].0;
        let whole = paint(&mut s, under, RED);
        let sketch = slotted(&mut s, &[[30.0, 40.0]]);
        let (left, right) = ([0.0, 30.0], [40.0, 80.0]);
        assert_eq!(painted(&s), [(left, Some(RED)), (right, Some(RED))]);
        // What works on the face works on both pieces.
        let body = s.cx.build.shapes[0].feature;
        let body = s.cx.build.body(body).unwrap();
        assert_eq!(body.resolve_faces(&whole).unwrap().len(), 2);

        // One piece painted otherwise, and followed under its new number.
        let all = pieces(&s.cx.build.shapes[0].solid);
        let one = all.iter().find(|p| p.1 == right).unwrap().0;
        paint(&mut s, one, BLUE);
        outline(&mut s, sketch, &[[30.0, 40.0], [10.0, 15.0]]);
        let colours: Vec<_> = painted(&s).into_iter().map(|p| p.1).collect();
        assert_eq!(colours, [Some(RED), Some(RED), Some(BLUE)]);
    }
}

/// Rounds the lower edge of the front whose middle lies at x = `at`.
fn round(s: &mut Session, at: f64) {
    let shape = s.cx.build.shapes[0].clone();
    let is_it = |e: &usize| {
        let e = &shape.solid.edges[*e];
        let middle = e.eval(0.5 * (e.t0 + e.t1));
        middle.distance(DVec3::X * at) < 1e-6
    };
    let edge = (0..shape.solid.edges.len()).find(is_it).unwrap();
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.click_sub(shape.feature, SubRef::Edge(edge), false);
    s.set_field("f_fillet_radius", FieldValue::Length(3.0));
    s.ok();
    accepted(s);
}

/// From where to where the rounds of radius 3 go.
fn rounds(s: &Session) -> Vec<[f64; 2]> {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let solid = &s.cx.build.shapes[0].solid;
    let is_round = |f: &usize| match &solid.faces[*f].surface {
        Surface::Cylinder(c) => (c.radius - 3.0).abs() < 1e-6,
        _ => false,
    };
    let all = (0..solid.faces.len()).filter(is_round);
    all.map(|f| along(solid, f)).collect()
}

/// One slot more before it gives its edge another number.
#[test]
fn a_fillet_follows_its_edge() {
    let mut s = Session::new();
    padded(&mut s);
    let sketch = slotted(&mut s, &[[30.0, 40.0]]);
    round(&mut s, 60.0);
    assert_eq!(rounds(&s), [[40.0, 80.0]]);
    more_slots(&mut s, sketch, &[[10.0, 15.0]]);
    assert_eq!(rounds(&s), [[40.0, 80.0]]);
}
