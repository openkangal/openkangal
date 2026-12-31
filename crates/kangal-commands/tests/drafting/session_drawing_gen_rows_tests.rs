// SPDX-License-Identifier: AGPL-3.0-or-later
//! Generate Dimensions gives what a workshop needs, once, in rows round the
//! views (docs/design/drafting.md, section 12): a turned pin with a neck and
//! a milled plate with two holes on an A3 sheet, and a plate that leaves no
//! room for them.

use super::drawn_parts::*;
use crate::command::FieldValue;
use crate::drawing::{Paper, View};
use crate::drawing_dim::{dimension_strokes, Dimension};
use crate::drawing_dim_arrange::texts_overlap;
use crate::drawing_dim_box::strokes_box;
use crate::drawing_generate::view_box;
use crate::drawing_view as dv;
use crate::drawing_view_label::label;
use crate::drawing_view_room::meets;
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementRole, Geom, Part, Ref, Sketch, SketchEntity};
use crate::workspace::Workspace;
use glam::DVec2;

/// The distance of `of` to the sketch's vertical or horizontal axis.
fn to_axis(sk: &mut Sketch, of: Ref, geom: Geom) {
    let p = sk.point(&of).unwrap();
    let (value, side) = match geom {
        Geom::VAxis => (p.x, -1),
        _ => (p.y, 1),
    };
    let b = Ref {
        geom,
        part: Part::Curve,
    };
    sk.constrain(ConstraintKind::Distance {
        a: of,
        b,
        value,
        side,
    });
}

/// A pin turned about x: 12 across to x = 20, a neck that comes down in a
/// quarter turn of radius 4 to 4 across, and a head 10 across from 34 to 40.
/// Its sketch is held as a person's often is: every point and centre by its
/// distances from the axes.
fn pin(s: &mut Session) {
    let draw = |sk: &mut Sketch| {
        let line = |sk: &mut Sketch, a: DVec2, b: DVec2| sk.add(SketchEntity::Line { a, b });
        line(sk, v(0.0, 0.0), v(0.0, 6.0));
        let top = line(sk, v(0.0, 6.0), v(20.0, 6.0));
        let neck = sk.add(SketchEntity::Arc {
            center: v(24.0, 6.0),
            start: v(20.0, 6.0),
            end: v(24.0, 2.0),
        });
        let low = line(sk, v(24.0, 2.0), v(34.0, 2.0));
        line(sk, v(34.0, 2.0), v(34.0, 5.0));
        let head = line(sk, v(34.0, 5.0), v(40.0, 5.0));
        line(sk, v(40.0, 5.0), v(40.0, 0.0));
        line(sk, v(40.0, 0.0), v(0.0, 0.0));
        let axis = line(sk, v(0.0, 0.0), v(60.0, 0.0));
        sk.set_role(axis, ElementRole::Axis);
        let center = Ref {
            geom: Geom::Element(neck),
            part: Part::Center,
        };
        let points = [Ref::end(top), center, Ref::end(neck), Ref::end(low)];
        for p in points.into_iter().chain([Ref::end(head)]) {
            to_axis(sk, p, Geom::VAxis);
        }
        for p in [Ref::start(top), center, Ref::start(low), Ref::start(head)] {
            to_axis(sk, p, Geom::HAxis);
        }
        to_axis(sk, Ref::end(axis), Geom::VAxis);
    };
    feature(s, "xy plane", draw, "shaft", &[]);
}

/// A plate `w` x `h`, 10 thick, with its length and width in the sketch.
fn plate(s: &mut Session, w: f64, h: f64) {
    let draw = |sk: &mut Sketch| {
        let p = [v(0.0, 0.0), v(w, 0.0), v(w, h), v(0.0, h)];
        let lines = [0, 1, 2, 3].map(|i| {
            sk.add(SketchEntity::Line {
                a: p[i],
                b: p[(i + 1) % 4],
            })
        });
        for (line, value) in [(lines[0], w), (lines[1], h)] {
            let line = Ref::curve(line);
            sk.constrain(ConstraintKind::Length { line, value });
        }
    };
    let thick = [("f_length", FieldValue::Length(10.0))];
    feature(s, "xy plane", draw, "pad", &thick);
}

/// The plate 80 x 50 with a hole of 9 at (15, 12), given in the sketch, and
/// one of 6 at (60, 35) whose size is only drawn.
fn drilled(s: &mut Session) {
    plate(s, 80.0, 50.0);
    let draw = |sk: &mut Sketch| {
        for (center, d) in [(v(15.0, 12.0), 9.0), (v(60.0, 35.0), 6.0)] {
            let radius = d / 2.0;
            let c = sk.add(SketchEntity::Circle { center, radius });
            let middle = Ref {
                geom: Geom::Element(c),
                part: Part::Center,
            };
            to_axis(sk, middle, Geom::VAxis);
            to_axis(sk, middle, Geom::HAxis);
            if d == 9.0 {
                let circle = Ref::curve(c);
                sk.constrain(ConstraintKind::Diameter { circle, value: d });
            }
        }
    };
    let deep = [
        ("f_length", FieldValue::Length(10.0)),
        ("f_mirrored", FieldValue::Bool(true)),
    ];
    feature(s, "xy plane", draw, "pocket", &deep);
}

fn on_a(ws: &mut Workspace, paper: Paper) {
    ws.cx.doc.drawing_mut().unwrap().active_mut().paper = paper;
}

fn views(ws: &Workspace) -> Vec<View> {
    ws.cx.doc.drawing().unwrap().active().views.clone()
}

/// What the dimensions of all views say, sorted.
fn labels(ws: &Workspace) -> Vec<String> {
    let all = views(ws);
    let dims = all.iter().flat_map(|v| &v.dimensions);
    let mut out: Vec<String> = dims.map(Dimension::label).collect();
    out.sort_unstable();
    out
}

/// Every dimension lies inside the frame, clear of the title block, of the
/// other views and of the names; no two texts lie on each other; the lengths
/// stand 10, 17, 24 ... mm outside their view.
fn tidy(ws: &Workspace) {
    let size = ws.cx.doc.drawing().unwrap().active().size();
    let block = (v(size.x - 190.0, 10.0), v(size.x - 10.0, 46.0));
    let all = views(ws);
    for view in &all {
        let edges = dv::sheet_rect(view, dv::extent(view, None));
        for (i, d) in view.dimensions.iter().enumerate() {
            let what = format!("{} of {}", d.label(), view.name);
            let r = strokes_box(&dimension_strokes(view, d)).unwrap();
            assert!(r.0.x >= 20.0 && r.0.y >= 10.0, "{what}: {r:?}");
            assert!(r.1.x <= size.x - 10.0, "{what}: {r:?}");
            assert!(r.1.y <= size.y - 10.0, "{what}: {r:?}");
            assert!(!meets(r, block, 0.0), "{what} on the title block");
            for o in &all {
                let own = dv::sheet_rect(o, dv::extent(o, None));
                let name = label(o, own).rect;
                assert!(!meets(r, name, 0.0), "{what} on the name of {}", o.name);
                assert!(
                    o.id == view.id || !meets(r, own, 0.0),
                    "{what} on {}",
                    o.name
                );
            }
            for o in &view.dimensions[..i] {
                assert!(!texts_overlap(view, d, o), "{what} on {}", o.label());
            }
            let Some((_, _, dir)) = d.linear_frame() else {
                continue;
            };
            let at = view.to_sheet(d.at());
            let out = if dir.x.abs() > 0.5 {
                (at.y - edges.1.y).max(edges.0.y - at.y)
            } else {
                (at.x - edges.1.x).max(edges.0.x - at.x)
            };
            let row = (out - 10.0) / 7.0;
            assert!(row > -1e-6, "{what} is {out} out");
            assert!((row - row.round()).abs() < 1e-6, "{what} is {out} out");
        }
    }
}

#[test]
fn a_turned_pin_gets_what_is_made_and_measured() {
    let mut ws = drawing_of(pin);
    on_a(&mut ws, Paper::A3);
    let id = front(&mut ws, 2, "2:1");
    run_on(&mut ws, "drw_generate_dimensions", id);
    ok(&mut ws);
    // No 24 (the centre, and where the arc runs into the neck), no 60 (the
    // end of the axis); the radius, which the sketch does not give.
    let wanted = ["20", "34", "40", "R4", "Ø10", "Ø12", "Ø4"];
    assert_eq!(labels(&ws), wanted);
    tidy(&ws);
    // The shorter inside the longer.
    let v = view(&ws, id);
    let mut lengths: Vec<(f64, f64)> = (v.dimensions.iter())
        .filter(|d| !d.label().contains(['Ø', 'R']))
        .map(|d| {
            let across = d.linear_frame().unwrap().2.perp();
            (d.measured().unwrap(), d.at().dot(across))
        })
        .collect();
    lengths.sort_by(|a, b| a.0.total_cmp(&b.0));
    let out = |i: usize| lengths[i].1.abs();
    assert!(out(0) < out(1) && out(1) < out(2), "{lengths:?}");
    // What was left out is told with its number.
    let said = ws.status_text.clone().unwrap();
    assert!(said.starts_with("Dimensions generated: 7 of 7;"), "{said}");
    assert!(said.contains("centres of arcs): 4 ("), "{said}");
    // On request it comes too.
    assert!(ws.run("undo"));
    run_on(&mut ws, "drw_generate_dimensions", id);
    tick(&mut ws, "f_drw_gen_holds");
    ok(&mut ws);
    assert!(!ws.status_text.clone().unwrap().contains("centres of arcs"));
}

#[test]
fn a_milled_plate_gets_its_sizes_and_the_places_of_its_holes() {
    let mut ws = drawing_of(drilled);
    on_a(&mut ws, Paper::A3);
    assert!(ws.run("drw_front_view"));
    choose(&mut ws, "f_drw_plane", 2);
    choose(&mut ws, "f_drw_with", 1);
    ok(&mut ws);
    assert!(ws.run("drw_generate_dimensions"));
    ok(&mut ws);
    let wanted = ["10", "12", "15", "35", "50", "60", "80", "Ø6", "Ø9"];
    assert_eq!(labels(&ws), wanted, "{:?}", ws.status_text);
    tidy(&ws);
    let before = labels(&ws);
    assert!(ws.run("drw_generate_dimensions"));
    ok(&mut ws);
    assert_eq!(labels(&ws), before, "a second run adds nothing");
}

/// A plate that fills the sheet: its two lengths have no place, which is
/// said with their number, and nothing goes over the frame.
#[test]
fn what_finds_no_place_is_told_with_its_number() {
    let mut ws = drawing_of(|s| plate(s, 250.0, 130.0));
    on_a(&mut ws, Paper::A4);
    let id = front(&mut ws, 0, "1:1");
    run_on(&mut ws, "drw_generate_dimensions", id);
    ok(&mut ws);
    assert!(labels(&ws).is_empty(), "{:?}", labels(&ws));
    let said = ws.status_text.clone().unwrap();
    assert!(said.contains("run again: 2 (Sketch.1"), "{said}");
    // On a larger sheet they come, in the free room.
    on_a(&mut ws, Paper::A3);
    run_on(&mut ws, "drw_generate_dimensions", id);
    ok(&mut ws);
    assert_eq!(labels(&ws), ["130", "250"]);
    assert!(view_box(&view(&ws, id)).is_some());
}
