// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts the drawing tests draw: a stepped shaft with a keyway and a
//! tapered end, and a flanged housing with a bolt circle; and how a user
//! clicks in their views.

use crate::command::FieldValue;
use crate::common::products::id_of;
use crate::drawing::{self, View};
use crate::session::Session;
use crate::sketch::{ElementRole, Sketch, SketchEntity};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

pub(crate) fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A sketch on `plane` drawn by `draw`, then `command` with `set`.
pub(crate) fn feature(
    s: &mut Session,
    plane: &str,
    draw: impl FnOnce(&mut Sketch),
    command: &str,
    set: &[(&'static str, FieldValue)],
) {
    s.click_empty();
    assert!(s.run("sketch"));
    let plane = id_of(s, plane);
    s.click(plane, false);
    let sketch = s.cx.active_sketch.expect("a sketch");
    draw(s.cx.doc.sketch_mut(sketch).unwrap());
    assert!(s.run("exit_sketch"));
    assert!(s.run(command));
    for (key, value) in set {
        s.set_field(key, value.clone());
    }
    s.ok();
    assert_eq!(s.error, None, "{command}");
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
}

fn polygon(sk: &mut Sketch, pts: &[DVec2]) {
    for (i, a) in pts.iter().enumerate() {
        let b = pts[(i + 1) % pts.len()];
        sk.add(SketchEntity::Line { a: *a, b });
    }
}

/// A shaft along x, 400 long: Ø40 to x = 60, Ø30 to x = 340, then a taper
/// 1:10 to Ø24 at its end. A keyway 40 long, 8 wide and 4 deep on top.
pub(crate) fn stepped_shaft(s: &mut Session) {
    let profile = [
        v(0.0, 0.0),
        v(0.0, 20.0),
        v(60.0, 20.0),
        v(60.0, 15.0),
        v(340.0, 15.0),
        v(400.0, 12.0),
        v(400.0, 0.0),
    ];
    let draw = |sk: &mut Sketch| {
        polygon(sk, &profile);
        let axis = sk.add(SketchEntity::Line {
            a: v(0.0, 0.0),
            b: v(100.0, 0.0),
        });
        sk.set_role(axis, ElementRole::Axis);
    };
    feature(s, "xy plane", draw, "shaft", &[]);
    // On the zx plane the sketch's x is z.
    let key = [v(11.0, 80.0), v(25.0, 80.0), v(25.0, 120.0), v(11.0, 120.0)];
    let set = [
        ("f_length", FieldValue::Length(4.0)),
        ("f_mirrored", FieldValue::Bool(true)),
    ];
    feature(s, "zx plane", |sk| polygon(sk, &key), "pocket", &set);
}

/// A block `w` wide, `d` deep and `h` tall, a corner at the origin.
pub(crate) fn block(s: &mut Session, w: f64, d: f64, h: f64) {
    let outline = [v(0.0, 0.0), v(w, 0.0), v(w, d), v(0.0, d)];
    let set = [("f_length", FieldValue::Length(h))];
    feature(s, "xy plane", |sk| polygon(sk, &outline), "pad", &set);
}

/// Makes a block of [`block`] 10 longer in x.
pub(crate) fn lengthen_block(s: &mut Session) {
    let sketch = id_of(s, "Sketch.1");
    for e in &mut s.cx.doc.sketch_mut(sketch).unwrap().elements {
        if let SketchEntity::Line { a, b } = &mut e.curve {
            for p in [a, b] {
                if p.x > 1.0 {
                    p.x += 10.0;
                }
            }
        }
    }
    s.refresh();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
}

/// The point `along` a strut that lies at 30 degrees and `across` it.
pub(crate) fn on_strut(along: f64, across: f64) -> DVec2 {
    DVec2::from_angle(30f64.to_radians()).rotate(v(along, across))
}

/// A strut of 300 x 20 x 8 at 30 degrees to x.
pub(crate) fn slanted_strut(s: &mut Session) {
    let corners = [(0.0, -10.0), (300.0, -10.0), (300.0, 10.0), (0.0, 10.0)];
    let outline = corners.map(|(x, y)| on_strut(x, y));
    let set = [("f_length", FieldValue::Length(8.0))];
    feature(s, "xy plane", |sk| polygon(sk, &outline), "pad", &set);
}

/// Makes the shaft 100 longer: its end and its last shoulder move.
pub(crate) fn lengthen_shaft(s: &mut Session) {
    s.cx.doc.checkpoint();
    let sketch = id_of(s, "Sketch.1");
    for e in &mut s.cx.doc.sketch_mut(sketch).unwrap().elements {
        if let SketchEntity::Line { a, b } = &mut e.curve {
            for p in [a, b] {
                if p.x > 339.0 {
                    p.x += 100.0;
                }
            }
        }
    }
    s.refresh();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
}

/// The centres of the housing's bolt holes, the first at `turn` degrees.
pub(crate) fn bolt_holes(turn: f64) -> [DVec2; 6] {
    std::array::from_fn(|i| 48.0 * DVec2::from_angle((turn + 60.0 * i as f64).to_radians()))
}

fn ring(sk: &mut Sketch, circles: &[(DVec2, f64)]) {
    for (center, radius) in circles {
        sk.add(SketchEntity::Circle {
            center: *center,
            radius: *radius,
        });
    }
}

/// A housing on the xy plane: a flange Ø120, 12 thick, with six holes Ø9 on
/// a bolt circle Ø96, a hub Ø70 to z = 52, and a bore Ø40 through both.
pub(crate) fn housing(s: &mut Session) {
    let o = DVec2::ZERO;
    let flange = |sk: &mut Sketch| {
        ring(sk, &[(o, 60.0), (o, 20.0)]);
        ring(sk, &bolt_holes(0.0).map(|c| (c, 4.5)));
    };
    let pad = |l: f64| [("f_length", FieldValue::Length(l))];
    feature(s, "xy plane", flange, "pad", &pad(12.0));
    let hub = |sk: &mut Sketch| ring(sk, &[(o, 35.0), (o, 20.0)]);
    feature(s, "xy plane", hub, "pad", &pad(52.0));
}

/// The housing's volume, mm³.
pub(crate) fn housing_volume() -> f64 {
    let flange = (3600.0 - 400.0 - 6.0 * 20.25) * 12.0;
    std::f64::consts::PI * (flange + (1225.0 - 400.0) * 40.0)
}

/// Turns the housing's bolt circle to `turn` degrees.
pub(crate) fn turn_bolt_circle(s: &mut Session, turn: f64) {
    s.cx.doc.checkpoint();
    let sketch = id_of(s, "Sketch.1");
    let mut holes = bolt_holes(turn).into_iter();
    for e in &mut s.cx.doc.sketch_mut(sketch).unwrap().elements {
        if let SketchEntity::Circle { center, radius } = &mut e.curve {
            if *radius < 5.0 {
                *center = holes.next().unwrap();
            }
        }
    }
    s.refresh();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
}

/// A new part made by `make`, and a drawing of it, empty and active.
pub(crate) fn drawing_of(make: fn(&mut Session)) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    make(&mut ws);
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    ws
}

pub(crate) fn ok(ws: &mut Workspace) {
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert!(ws.active_id().is_none(), "{:?}", ws.active_id());
}

pub(crate) fn choose(ws: &mut Workspace, key: &'static str, selected: usize) {
    let options: &[&str] = &[];
    ws.set_field(key, FieldValue::Choice { options, selected });
}

pub(crate) fn tick(ws: &mut Workspace, key: &'static str) {
    ws.set_field(key, FieldValue::Bool(true));
}

/// The view made last.
pub(crate) fn last_view(ws: &Workspace) -> View {
    let d = ws.cx.doc.drawing().unwrap();
    d.views().max_by_key(|v| v.id).unwrap().clone()
}

pub(crate) fn view(ws: &Workspace, id: u64) -> View {
    ws.cx.doc.drawing().unwrap().view(id).unwrap().1.clone()
}

/// A front view on plane `plane` (0 xy, 2 zx) at `scale`; its id.
pub(crate) fn front(ws: &mut Workspace, plane: usize, scale: &str) -> u64 {
    assert!(ws.run("drw_front_view"));
    choose(ws, "f_drw_plane", plane);
    ws.set_field_text("f_drw_scale", scale);
    ok(ws);
    last_view(ws).id
}

/// Runs `command` on view `id`.
pub(crate) fn run_on(ws: &mut Workspace, command: &str, id: u64) {
    ws.click_empty();
    assert!(ws.run(command));
    ws.click(drawing::item(id), false);
}

/// Clicks where view `id` shows point `p` of the model.
pub(crate) fn click(ws: &mut Workspace, id: u64, p: DVec3) {
    let v = view(ws, id);
    let at = v.to_sheet(v.frame.view_frame().to_plane(p));
    assert!(ws.drawing_point(at), "{:?} takes no click", ws.active_id());
}

/// The texts on the active sheet.
pub(crate) fn texts(ws: &Workspace) -> Vec<String> {
    let sheet = ws.drawing_sheet().unwrap();
    let of = |s: &kangal_kernel::draw2d::Stroke| match &s.prim {
        kangal_kernel::draw2d::Prim::Text { text, .. } => Some(text.clone()),
        _ => None,
    };
    sheet.strokes.iter().filter_map(of).collect()
}

/// Reads the drawing back as it is written.
pub(crate) fn round_trip(ws: &Workspace) {
    let doc = &ws.cx.doc;
    let back = crate::doc::Document::read(&doc.to_json_at(None)).unwrap();
    assert_eq!(back.state.drawing, doc.state.drawing);
}
