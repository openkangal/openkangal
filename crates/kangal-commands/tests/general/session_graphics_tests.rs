// SPDX-License-Identifier: AGPL-3.0-or-later
//! Graphic properties and the Properties window, driven through the session like
//! a user: inheritance (face over feature over body over default), undo / redo,
//! Apply and Cancel, names, "mixed", save / open, stable face names, the journal
//! (docs/design/graphic-properties.md).

use crate::command::FieldValue;
use crate::doc::{FeatureId, FORMAT_VERSION};
use crate::graphics::{FaceLook, Graphics, LineType, LineWidth, DEFAULT_FILL, STANDARD_COLOURS};
use crate::naming::{FaceName, Role, SubName};
use crate::properties_target::targets as property_targets;
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec2;

const RED: [u8; 3] = [220, 40, 40];
const BLUE: [u8; 3] = [40, 90, 220];

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

/// A rectangle sketch on the xy plane, padded `z0..z1`.
fn block(s: &mut Session, (x0, y0): (f64, f64), (x1, y1): (f64, f64), z0: f64, z1: f64) {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let p = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(z1));
    s.set_field("f_length2", FieldValue::Length(-z0));
    s.ok();
    assert_eq!(s.error, None);
}

/// Pad.1: a 20 x 20 x 5 block; Pad.2: a 6 x 6 boss on top of it.
fn model() -> Session {
    let mut s = Session::new();
    block(&mut s, (0.0, 0.0), (20.0, 20.0), 0.0, 5.0);
    block(&mut s, (5.0, 5.0), (11.0, 11.0), 5.0, 10.0);
    s.click_empty();
    s
}

fn body(s: &Session) -> FeatureId {
    s.cx.doc.main_body().unwrap()
}

fn row(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("a dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

/// The colour rows read as the palette list they replaced: 0 the inherited
/// colour, 1 to 10 a standard colour, 11 another colour, 12 mixed.
const CUSTOM: usize = 11;

fn choice(s: &Session, key: &str) -> usize {
    match row(s, key) {
        FieldValue::Choice { selected, .. } => selected,
        FieldValue::Colour { mixed: true, .. } => 12,
        FieldValue::Colour { default: true, .. } => 0,
        FieldValue::Colour { rgb, .. } => STANDARD_COLOURS
            .iter()
            .position(|(_, c)| *c == rgb)
            .map_or(CUSTOM, |i| i + 1),
        other => panic!("{key} is {other:?}"),
    }
}

/// Picks entry `selected` of a choice row; on a colour row, as the palette
/// list it replaced (0: the inherited colour, 1 to 10: a standard colour).
fn pick_choice(s: &mut Session, key: &str, selected: usize) {
    match row(s, key) {
        FieldValue::Choice { options, .. } => {
            s.set_field(key, FieldValue::Choice { options, selected })
        }
        FieldValue::Colour {
            rgb, can_default, ..
        } => s.set_field(
            key,
            FieldValue::Colour {
                rgb: if selected == 0 {
                    rgb
                } else {
                    STANDARD_COLOURS[selected - 1].1
                },
                default: selected == 0,
                mixed: false,
                can_default,
            },
        ),
        other => panic!("{key} is {other:?}"),
    }
}

/// Sets an integer row; `p_fill_r` and the like change one component of the
/// colour row (the R, G, B fields of the colour picker).
fn int(s: &mut Session, key: &str, value: i64, max: i64) {
    let component = |k: &str| match k.chars().last() {
        Some('r') => 0,
        Some('g') => 1,
        _ => 2,
    };
    let colour_key = match key {
        "p_fill_r" | "p_fill_g" | "p_fill_b" => Some("p_fill"),
        "p_line_r" | "p_line_g" | "p_line_b" => Some("p_line_color"),
        _ => None,
    };
    match colour_key {
        Some(colour) => {
            let FieldValue::Colour {
                mut rgb,
                can_default,
                ..
            } = row(s, colour)
            else {
                panic!("{colour} is not a colour")
            };
            rgb[component(key)] = value as u8;
            s.set_field(
                colour,
                FieldValue::Colour {
                    rgb,
                    default: false,
                    mixed: false,
                    can_default,
                },
            );
        }
        None => s.set_field(key, FieldValue::Integer { value, min: 0, max }),
    }
}

/// The look of every face of the main body, by face name.
fn looks(s: &Session) -> Vec<(FaceName, FaceLook)> {
    let shown = s.visible();
    let body = body(s);
    let at = shown
        .solids
        .iter()
        .position(|sh| sh.feature == body)
        .expect("the body is drawn");
    shown.solids[at]
        .faces
        .iter()
        .copied()
        .zip(shown.solid_looks[at].iter().copied())
        .collect()
}

fn look_of(s: &Session, face: FaceName) -> FaceLook {
    looks(s)
        .into_iter()
        .find(|(f, _)| *f == face)
        .unwrap_or_else(|| panic!("no face {face:?}"))
        .1
}

/// The first face made by `feature` that has `role`.
fn face_of(s: &Session, feature: FeatureId, role: Role) -> FaceName {
    looks(s)
        .into_iter()
        .map(|(f, _)| f)
        .find(|f| f.feature == feature && f.role == role)
        .unwrap_or_else(|| panic!("no {role:?} face of {feature:?}"))
}

/// Opens Properties on `ids` (the features selected in the tree).
fn open_on(s: &mut Session, ids: &[FeatureId]) {
    s.click_empty();
    for (i, id) in ids.iter().enumerate() {
        s.click(*id, i > 0);
    }
    assert!(s.run("object_properties"), "{:?}", s.error);
}

fn select_face(s: &mut Session, face: FaceName) {
    s.click_empty();
    let body = body(s);
    let sub =
        s.cx.build
            .shape(body)
            .unwrap()
            .resolve(&SubName::Face(face));
    s.click_sub(body, sub.unwrap(), false);
}

fn colour(s: &Session, face: FaceName) -> Option<[u8; 3]> {
    look_of(s, face).color
}

#[test]
fn a_face_wins_over_its_feature_over_its_body_over_the_default() {
    let mut s = model();
    let (pad1, pad2) = (id_of(&s, "Pad.1"), id_of(&s, "Pad.2"));
    let (side1, side2) = (face_of(&s, pad1, Role::Side), face_of(&s, pad2, Role::Side));
    assert_eq!(colour(&s, side1), None, "the default material colour");
    assert_eq!(look_of(&s, side1), FaceLook::DEFAULT);

    // The body colour reaches every face.
    let b = body(&s);
    open_on(&mut s, &[b]);
    pick_choice(&mut s, "p_fill", 4);
    s.ok();
    assert_eq!(s.error, None);
    assert!(looks(&s).iter().all(|(_, l)| l.color == Some(RED)));

    // A feature's colour reaches the faces it made, not the others.
    open_on(&mut s, &[pad2]);
    pick_choice(&mut s, "p_fill", 9);
    s.ok();
    assert_eq!(colour(&s, side2), Some(BLUE));
    assert_eq!(colour(&s, side1), Some(RED));

    // A single face wins over its feature.
    select_face(&mut s, side2);
    assert!(s.run("object_properties"));
    int(&mut s, "p_fill_g", 255, 255);
    s.ok();
    assert_eq!(colour(&s, side2), Some([40, 255, 220]));
    let other = looks(&s)
        .into_iter()
        .find(|(f, _)| f.feature == pad2 && *f != side2)
        .unwrap();
    assert_eq!(other.1.color, Some(BLUE), "the feature's other faces");

    // Opacity is inherited on its own: only the body is half transparent.
    let b = body(&s);
    open_on(&mut s, &[b]);
    int(&mut s, "p_transparency", 50, 100);
    s.ok();
    assert_eq!(look_of(&s, side1).opacity, 50);
    assert_eq!(look_of(&s, side2).opacity, 50);
    assert_eq!(look_of(&s, side2).color, Some([40, 255, 220]));
}

#[test]
fn a_dialog_is_one_undo_step_and_undo_redo_restore_the_table() {
    let mut s = model();
    let pad1 = id_of(&s, "Pad.1");
    let before = s.cx.doc.state.graphics.clone();
    assert!(before.is_empty());
    open_on(&mut s, &[pad1]);
    pick_choice(&mut s, "p_fill", 4);
    int(&mut s, "p_transparency", 30, 100);
    s.ok();
    let after = s.cx.doc.state.graphics.clone();
    assert_eq!(
        after.of(pad1),
        Graphics {
            fill: Some(RED),
            opacity: Some(70),
            ..Default::default()
        }
    );
    assert!(s.cx.doc.undo());
    assert_eq!(s.cx.doc.state.graphics, before, "one step undone it all");
    assert!(s.cx.doc.redo());
    assert_eq!(s.cx.doc.state.graphics, after);
}

#[test]
fn the_preview_is_live_and_cancel_restores() {
    let mut s = model();
    let pad1 = id_of(&s, "Pad.1");
    let side = face_of(&s, pad1, Role::Side);
    open_on(&mut s, &[pad1]);
    pick_choice(&mut s, "p_fill", 4);
    assert_eq!(colour(&s, side), Some(RED), "drawn before OK");
    assert!(s.cx.doc.state.graphics.is_empty(), "not stored before OK");
    s.cancel();
    assert_eq!(colour(&s, side), None);
    assert!(s.cx.doc.state.graphics.is_empty());
}

#[test]
fn apply_keeps_the_step_and_a_later_cancel_keeps_only_that() {
    let mut s = model();
    let pad1 = id_of(&s, "Pad.1");
    let side = face_of(&s, pad1, Role::Side);
    open_on(&mut s, &[pad1]);
    pick_choice(&mut s, "p_fill", 4);
    s.press("p_apply");
    assert!(s.active_id().is_some(), "Apply keeps the window open");
    assert_eq!(s.cx.doc.state.graphics.of(pad1).fill, Some(RED));
    pick_choice(&mut s, "p_fill", 9);
    assert_eq!(
        colour(&s, side),
        Some(BLUE),
        "the second choice is previewed"
    );
    s.cancel();
    assert_eq!(colour(&s, side), Some(RED), "Cancel keeps what was applied");
    assert!(s.cx.doc.undo());
    assert!(
        s.cx.doc.state.graphics.is_empty(),
        "Apply was one undo step"
    );
}

#[test]
fn a_name_must_be_unique_and_not_empty() {
    let mut s = model();
    let pad1 = id_of(&s, "Pad.1");
    open_on(&mut s, &[pad1]);
    assert_eq!(s.field_text("p_name"), "Pad.1");
    s.set_field_text("p_name", "Pad.2");
    assert_eq!(s.error, Some("err_name_duplicate"));
    s.set_field_text("p_name", "   ");
    assert_eq!(s.error, Some("err_name_empty"));
    assert_eq!(s.field_text("p_name"), "Pad.1", "the row keeps its value");
    s.set_field_text("p_name", "Base");
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(s.cx.doc.feature(pad1).unwrap().name, "Base");
    let mut names: Vec<_> = s.cx.doc.state.features.iter().map(|f| &f.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), s.cx.doc.state.features.len());
    // A body can be renamed the same way.
    let b = body(&s);
    open_on(&mut s, &[b]);
    s.set_field_text("p_name", "Base");
    assert_eq!(s.error, Some("err_name_duplicate"));
    // A generated name never takes a name the user gave.
    s.cancel();
    let p2 = id_of(&s, "Pad.2");
    open_on(&mut s, &[p2]);
    s.set_field_text("p_name", "Pad.3");
    s.ok();
    block(&mut s, (0.0, 0.0), (2.0, 2.0), 10.0, 11.0);
    let mut names: Vec<_> = s.cx.doc.state.features.iter().map(|f| &f.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), s.cx.doc.state.features.len(), "{names:?}");
}

#[test]
fn several_objects_show_the_common_value_or_mixed() {
    let mut s = model();
    let (pad1, pad2) = (id_of(&s, "Pad.1"), id_of(&s, "Pad.2"));
    open_on(&mut s, &[pad1]);
    pick_choice(&mut s, "p_fill", 4);
    s.ok();
    open_on(&mut s, &[pad1, pad2]);
    assert_eq!(choice(&s, "p_fill"), 12, "Mixed");
    assert!(
        s.dialog().unwrap().iter().all(|f| f.key != "p_name"),
        "no name for several"
    );
    pick_choice(&mut s, "p_fill", 9);
    assert_eq!(choice(&s, "p_fill"), 9, "now they agree");
    s.ok();
    assert_eq!(s.cx.doc.state.graphics.of(pad1).fill, Some(BLUE));
    assert_eq!(s.cx.doc.state.graphics.of(pad2).fill, Some(BLUE));
}

#[test]
fn objects_of_different_kinds_and_nothing_are_refused_with_a_reason() {
    let mut s = model();
    s.click_empty();
    assert!(!s.enabled("object_properties"));
    assert_eq!(
        s.disabled_reason("object_properties"),
        Some("err_properties_nothing")
    );
    assert!(!s.run("object_properties"));
    let (pad1, b) = (id_of(&s, "Pad.1"), body(&s));
    s.click(pad1, false);
    s.click(b, true);
    assert_eq!(
        property_targets(&s.cx).err(),
        Some("err_properties_kinds"),
        "a body and a feature"
    );
    // A reference plane has nothing to set.
    s.click_empty();
    s.click(id_of(&s, "xy plane"), false);
    assert!(!s.enabled("object_properties"));
}

#[test]
fn colours_are_set_by_rgb_rows_and_taken_back_to_default() {
    let mut s = model();
    let pad1 = id_of(&s, "Pad.1");
    open_on(&mut s, &[pad1]);
    assert_eq!(choice(&s, "p_fill"), 0, "inherited");
    assert_eq!(
        row(&s, "p_fill"),
        FieldValue::Colour {
            rgb: DEFAULT_FILL,
            default: true,
            mixed: false,
            can_default: true,
        }
    );
    int(&mut s, "p_fill_r", 10, 255);
    assert_eq!(
        choice(&s, "p_fill"),
        11,
        "a colour off the palette is Custom"
    );
    int(&mut s, "p_fill_g", 20, 255);
    int(&mut s, "p_fill_b", 30, 255);
    int(&mut s, "p_transparency", 25, 100);
    s.ok();
    assert_eq!(s.cx.doc.state.graphics.of(pad1).fill, Some([10, 20, 30]));
    open_on(&mut s, &[pad1]);
    pick_choice(&mut s, "p_fill", 0);
    s.press("p_transparency_default");
    s.ok();
    assert!(
        s.cx.doc.state.graphics.is_empty(),
        "nothing stored for defaults"
    );
}

#[test]
fn sketch_lines_have_colour_thickness_and_type() {
    let mut s = model();
    let sketch = id_of(&s, "Sketch.1");
    s.cx.doc.feature_mut(sketch).unwrap().hidden = false;
    open_on(&mut s, &[sketch]);
    assert!(s.dialog().unwrap().iter().all(|f| f.key != "p_fill"));
    pick_choice(&mut s, "p_line_color", 7);
    pick_choice(&mut s, "p_line_width", 3);
    pick_choice(&mut s, "p_line_type", 2);
    s.ok();
    let g = s.cx.doc.state.graphics.of(sketch);
    assert_eq!(g.line_width, Some(LineWidth::Thick));
    assert_eq!(g.line_type, Some(LineType::Dashed));
    let shown = s.visible();
    let look = shown
        .sketches
        .iter()
        .find(|k| k.id == sketch)
        .expect("the sketch is shown")
        .look;
    assert_eq!(look.line_type, LineType::Dashed);
    assert_eq!(look.width, LineWidth::Thick);
    assert!(look.color.is_some());
}

#[test]
fn the_values_survive_save_and_open() {
    let mut s = model();
    let (pad1, b) = (id_of(&s, "Pad.1"), body(&s));
    let side = face_of(&s, pad1, Role::EndCap);
    open_on(&mut s, &[b]);
    int(&mut s, "p_transparency", 50, 100);
    pick_choice(&mut s, "p_fill", 4);
    s.ok();
    select_face(&mut s, side);
    assert!(s.run("object_properties"));
    pick_choice(&mut s, "p_fill", 9);
    s.ok();
    let text = s.document_text();
    assert!(text.contains(&format!("\"version\": {FORMAT_VERSION}")));
    assert!(text.contains("\"graphics\""));
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.doc.state.graphics, s.cx.doc.state.graphics);
    assert_eq!(colour(&t, side), Some(BLUE));
    assert_eq!(
        look_of(&t, face_of(&t, id_of(&t, "Pad.2"), Role::Side)).opacity,
        50
    );
}

#[test]
fn a_face_override_survives_an_upstream_change_and_a_lost_face_is_ignored() {
    let mut s = model();
    let pad1 = id_of(&s, "Pad.1");
    let side = face_of(&s, pad1, Role::Side);
    select_face(&mut s, side);
    assert!(s.run("object_properties"));
    pick_choice(&mut s, "p_fill", 4);
    s.ok();
    assert_eq!(colour(&s, side), Some(RED));
    // Upstream: the first pad gets taller; the face keeps its name.
    s.click_empty();
    s.activate(pad1);
    s.set_field("f_length", FieldValue::Length(8.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(colour(&s, side), Some(RED), "the override found its face");
    // An override whose face is gone stays in the file and is ignored.
    let gone = FaceName {
        feature: pad1,
        role: Role::Side,
        element: ElementId(999),
        piece: 0,
        instance: None,
        seen: None,
    };
    s.cx.doc.checkpoint();
    s.cx.doc.state.graphics.set_face(
        gone,
        Graphics {
            fill: Some(BLUE),
            ..Default::default()
        },
    );
    s.refresh();
    assert!(looks(&s).iter().all(|(f, _)| *f != gone));
    assert!(s.document_text().contains("999"), "kept in the file");
}

#[test]
fn a_recorded_colour_change_replays_to_the_same_document() {
    let mut a = model();
    let (start, done) = (a.cx.doc.clone(), a.journal().steps.len());
    let pad1 = id_of(&a, "Pad.1");
    let side = face_of(&a, pad1, Role::Side);
    open_on(&mut a, &[pad1]);
    pick_choice(&mut a, "p_fill", 4);
    int(&mut a, "p_transparency", 40, 100);
    a.set_field_text("p_name", "Base");
    a.press("p_apply");
    pick_choice(&mut a, "p_fill", 9);
    a.ok();
    select_face(&mut a, side);
    assert!(a.run("object_properties"));
    int(&mut a, "p_fill_b", 7, 255);
    a.ok();
    let journal = crate::journal::Journal {
        start: None,
        steps: a.journal().steps[done..].to_vec(),
    };
    assert!(
        journal.text().contains("\"type\":\"text\""),
        "the name is in the journal"
    );
    let mut b = Session::new();
    b.cx.doc = start;
    b.refresh();
    let result = b.replay(&journal);
    assert!(result.is_ok(), "{:?}", result.failure);
    assert_eq!(b.cx.doc.state, a.cx.doc.state);
    assert_eq!(b.cx.doc.feature(pad1).unwrap().name, "Base");
}

#[test]
fn a_colour_change_is_not_a_reason_to_rebuild() {
    let mut s = model();
    let before = s.cx.build.shapes.len();
    let pad1 = id_of(&s, "Pad.1");
    let features = s.cx.doc.state.features.clone();
    open_on(&mut s, &[pad1]);
    pick_choice(&mut s, "p_fill", 4);
    s.ok();
    assert_eq!(
        s.cx.doc.state.features, features,
        "the feature list is untouched"
    );
    assert_eq!(s.cx.build.shapes.len(), before);
}

/// Presses the box "Look like".
fn press_look(s: &mut Session) {
    let (filled, active) = (None, true);
    s.set_field("p_look_from", FieldValue::Slot { filled, active });
}

#[test]
fn features_take_the_look_of_another_in_one_step() {
    let mut s = model();
    block(&mut s, (14.0, 14.0), (18.0, 18.0), 5.0, 10.0);
    s.click_empty();
    let [one, two, three] = ["Pad.1", "Pad.2", "Pad.3"].map(|n| id_of(&s, n));
    // The body gives the clearness, the feature the colour.
    let whole = body(&s);
    open_on(&mut s, &[whole]);
    int(&mut s, "p_transparency", 40, 100);
    s.ok();
    open_on(&mut s, &[one]);
    pick_choice(&mut s, "p_fill", 4);
    s.ok();
    let faces = [one, two, three].map(|f| face_of(&s, f, Role::EndCap));
    assert_ne!(look_of(&s, faces[0]), look_of(&s, faces[1]));
    let before = s.cx.doc.state.graphics.clone();

    open_on(&mut s, &[two, three]);
    press_look(&mut s);
    s.click(one, false);
    assert_eq!(s.error, None);
    s.ok();
    for f in &faces[1..] {
        assert_eq!(look_of(&s, *f), look_of(&s, faces[0]));
    }
    // What the body gives all of them is not written again.
    assert_eq!(s.cx.doc.state.graphics.of(two).opacity, None);
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state.graphics, before, "one undo step");
}

#[test]
fn a_sketch_takes_the_lines_of_another_and_no_fill() {
    let mut s = model();
    let [a, b] = ["Sketch.1", "Sketch.2"].map(|n| id_of(&s, n));
    open_on(&mut s, &[a]);
    pick_choice(&mut s, "p_line_color", 9);
    pick_choice(&mut s, "p_line_width", 3);
    pick_choice(&mut s, "p_line_type", 2);
    s.ok();
    open_on(&mut s, &[b]);
    press_look(&mut s);
    let pad = id_of(&s, "Pad.1");
    s.click(pad, false);
    assert_eq!(s.error, Some("err_properties_look"));
    s.click(a, false);
    assert_eq!(s.error, None);
    s.ok();
    let table = &s.cx.doc.state.graphics;
    assert_eq!(table.line_look(b), table.line_look(a));
    assert_eq!(table.line_look(b).line_type, LineType::Dashed);
}
