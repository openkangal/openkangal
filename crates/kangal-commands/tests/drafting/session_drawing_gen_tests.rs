// SPDX-License-Identifier: AGPL-3.0-or-later
//! Generate Dimensions (docs/design/drafting.md section 12) through the
//! workspace: a bracket whose sketches carry their dimensions (the plate's
//! length and width, the bore's diameter), padded, pocketed and padded again,
//! drawn in a front, a left and a top view; its dimensions generated into the
//! views that show them true size, once, then step by step.

use crate::command::FieldValue;
use crate::common::products::{id_of, rectangle, top_face};
use crate::drawing::{self, Direction};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::workbench::WorkbenchId;
use crate::workspace::Workspace;
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// The element of the active sketch drawn last that `pick` accepts.
fn element(s: &Session, pick: impl Fn(&SketchEntity) -> bool) -> crate::sketch::ElementId {
    let sk = s.cx.active_sketch.expect("a sketch");
    s.cx.doc
        .sketch(sk)
        .unwrap()
        .elements
        .iter()
        .rev()
        .find(|e| pick(&e.curve))
        .expect("the element")
        .id
}

/// A dimension of one element of the active sketch, placed at `at`.
fn dimension(s: &mut Session, id: crate::sketch::ElementId, at: DVec2) {
    assert!(s.run("constraint"));
    s.click_element(id, false);
    s.hover(at, 0.0);
    s.point(at, 0.0);
    assert_eq!(s.active_id(), None);
}

/// Opens a sketch on the xy plane or the highest face up, lets `draw`
/// draw it, then runs `feature` (pad or pocket) `length` long.
fn feature(
    s: &mut Session,
    on_top: bool,
    draw: impl FnOnce(&mut Session),
    feature: &str,
    length: f64,
) {
    assert!(s.run("sketch"));
    if on_top {
        let (f, face) = top_face(s);
        s.click_sub(f, SubRef::Face(face), false);
    } else {
        s.click(id_of(s, "xy plane"), false);
    }
    assert_eq!(s.cx.workbench, WorkbenchId::Sketcher);
    draw(s);
    assert!(s.run("exit_sketch"));
    assert!(s.run(feature));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert!(s.error.is_none(), "{:?}", s.error);
}

/// A 60 x 40 x 8 plate whose sketch has its length and width, a 10 mm
/// bore through it at (40, 20) with its diameter, and a 8 x 40 upright
/// 30 high at the left end.
fn dimensioned_bracket(s: &mut Session) {
    feature(
        s,
        false,
        |s| {
            rectangle(DVec2::ZERO, v(60.0, 40.0))(s);
            let bottom = element(
                s,
                |c| matches!(c, SketchEntity::Line { a, b } if a.y.abs() < 1e-9 && b.y.abs() < 1e-9),
            );
            let left = element(
                s,
                |c| matches!(c, SketchEntity::Line { a, b } if a.x.abs() < 1e-9 && b.x.abs() < 1e-9),
            );
            dimension(s, bottom, v(30.0, -12.0));
            dimension(s, left, v(-12.0, 20.0));
        },
        "pad",
        8.0,
    );
    feature(
        s,
        true,
        |s| {
            assert!(s.run("circle"));
            s.point(v(40.0, 20.0), 0.0);
            s.point(v(45.0, 20.0), 0.0);
            let bore = element(s, |c| matches!(c, SketchEntity::Circle { .. }));
            dimension(s, bore, v(52.0, 30.0));
        },
        "pocket",
        8.0,
    );
    feature(s, true, rectangle(DVec2::ZERO, v(8.0, 40.0)), "pad", 30.0);
}

/// The workspace with the bracket and a drawing of it: front, left and
/// top views. Returns the three view ids.
fn bracket_views() -> (Workspace, [u64; 3]) {
    bracket_views_after(|_| {})
}

/// The same with `change` made to the part before it is drawn.
fn bracket_views_after(change: impl FnOnce(&mut Session)) -> (Workspace, [u64; 3]) {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    dimensioned_bracket(&mut ws);
    change(&mut ws);
    assert!(ws.run("new_drawing"));
    ws.ok();
    assert!(ws.run("drw_front_view"));
    ws.ok();
    let id = |ws: &Workspace, name: &str| {
        ws.cx
            .doc
            .drawing()
            .unwrap()
            .views()
            .find(|v| v.name == name)
            .unwrap_or_else(|| panic!("no view {name}"))
            .id
    };
    let front = id(&ws, "Front view");
    assert!(ws.run("drw_projection_view"));
    ws.click(drawing::item(front), false);
    ws.ok();
    assert!(ws.run("drw_projection_view"));
    ws.click(drawing::item(front), false);
    ws.set_field(
        "f_drw_direction",
        FieldValue::Choice {
            options: Direction::KEYS,
            selected: 2,
        },
    );
    ws.ok();
    let views = [front, id(&ws, "Left view"), id(&ws, "Top view")];
    (ws, views)
}

/// The dimensions of view `id`: (generated from, what it says).
fn dims_of(ws: &Workspace, id: u64) -> Vec<(String, String)> {
    ws.cx
        .doc
        .drawing()
        .unwrap()
        .view(id)
        .unwrap()
        .1
        .dimensions
        .iter()
        .map(|d| (d.generated.clone().unwrap_or_default(), d.label()))
        .collect()
}

fn says(dims: &[(String, String)], from: &str, text: &str) -> bool {
    dims.iter().any(|(g, t)| g.starts_with(from) && t == text)
}

#[test]
fn generate_dimensions_puts_the_part_dimensions_on_the_views_once() {
    let (mut ws, [front, left, top]) = bracket_views();
    assert!(ws.run("drw_generate_dimensions"));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let (f, l, t) = (dims_of(&ws, front), dims_of(&ws, left), dims_of(&ws, top));
    // The plate's length and the two pad heights in the front view.
    assert!(says(&f, "Sketch.1\\Length.", "60"), "{f:?}");
    assert!(says(&f, "Pad.1\\FirstLimit", "8"), "{f:?}");
    assert!(says(&f, "Pad.2\\FirstLimit", "30"), "{f:?}");
    // And the height over all, which no dimension of the part gives.
    assert!(says(&f, "Overall\\Z", "38"), "{f:?}");
    // The width only in the left view, the bore only from the top.
    assert!(says(&l, "Sketch.1\\Length.", "40"), "{l:?}");
    assert!(
        t.iter()
            .any(|(g, s)| g.starts_with("Sketch.2\\") && (s == "Ø10" || s == "R5")),
        "{t:?}"
    );
    // Each 3D dimension once in the drawing.
    let all: Vec<String> = [&f, &l, &t]
        .iter()
        .flat_map(|d| d.iter().map(|x| x.0.clone()))
        .collect();
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), all.len(), "{all:?}");
    // Every generated length is outside its view's box.
    let d = ws.cx.doc.drawing().unwrap();
    for id in [front, left] {
        let v = d.view(id).unwrap().1;
        let (lo, hi) = crate::drawing_generate::view_box(v).unwrap();
        for x in &v.dimensions {
            let at = x.at();
            let inside = at.x > lo.x && at.x < hi.x && at.y > lo.y && at.y < hi.y;
            assert!(!inside, "{} at {at} inside {lo}..{hi}", x.label());
        }
    }
    // A second run adds nothing; the note says so.
    let count = all.len();
    assert!(ws.run("drw_generate_dimensions"));
    ws.ok();
    let again: usize = [front, left, top]
        .iter()
        .map(|&i| dims_of(&ws, i).len())
        .sum();
    assert_eq!(again, count);
    // One undo step took them all.
    assert!(ws.run("undo"));
    let none: usize = [front, left, top]
        .iter()
        .map(|&i| dims_of(&ws, i).len())
        .sum();
    assert_eq!(none, 0);
    assert!(ws.run("redo"));
    // Only feature lengths, in the front view picked.
    assert!(ws.run("undo"));
    assert!(ws.run("drw_generate_dimensions"));
    ws.click(drawing::item(front), false);
    ws.set_field("f_drw_gen_sketch", FieldValue::Bool(false));
    ws.set_field("f_drw_gen_overall", FieldValue::Bool(false));
    ws.ok();
    let f = dims_of(&ws, front);
    assert_eq!(f.len(), 2, "{f:?}");
    assert!(f.iter().all(|(g, _)| g.starts_with("Pad.")));
    assert!(dims_of(&ws, left).is_empty() && dims_of(&ws, top).is_empty());
    // Saved and read back with where they came from.
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    let v = back.drawing().unwrap().view(front).unwrap().1;
    assert!(v.dimensions.iter().all(|d| d.generated.is_some()));
}

#[test]
fn generate_dimensions_step_by_step_keeps_skips_and_cancels() {
    let (mut ws, views) = bracket_views();
    let total = |ws: &Workspace| -> usize { views.iter().map(|&i| dims_of(ws, i).len()).sum() };
    assert!(ws.run("drw_generate_dimensions_step"));
    // The first one is shown at once, named in the dialog.
    assert_eq!(total(&ws), 1);
    let named = ws.field_text("f_drw_gen_current");
    assert!(named.contains(" = "), "{named}");
    ws.press("f_drw_gen_next");
    assert_eq!(total(&ws), 2);
    ws.press("f_drw_gen_skip");
    assert_eq!(total(&ws), 2, "the one skipped is gone, the next shown");
    ws.ok();
    assert!(ws.active_id().is_none());
    assert_eq!(total(&ws), 2);
    // One undo step.
    assert!(ws.run("undo"));
    assert_eq!(total(&ws), 0);
    // Cancel takes back what was kept.
    assert!(ws.run("drw_generate_dimensions_step"));
    ws.press("f_drw_gen_next");
    ws.press("f_drw_gen_next");
    assert_eq!(total(&ws), 3);
    ws.cancel();
    assert_eq!(total(&ws), 0);
    // Next to the end finishes by itself with all of them.
    assert!(ws.run("drw_generate_dimensions_step"));
    for _ in 0..20 {
        if ws.active_id().is_none() {
            break;
        }
        ws.press("f_drw_gen_next");
    }
    assert!(ws.active_id().is_none());
    assert_eq!(total(&ws), 6);
}

// ---- Editing placed items, Area Fill by area, balloons -------------------------------

/// The sheet point of view-plane point `p` of view `id`.
fn on_sheet(ws: &Workspace, id: u64, p: DVec2) -> DVec2 {
    ws.cx.doc.drawing().unwrap().view(id).unwrap().1.to_sheet(p)
}

/// The annotation `id` of the drawing.
fn annotation(ws: &Workspace, id: u64) -> crate::drawing_annot::AnnotKind {
    let d = ws.cx.doc.drawing().unwrap();
    d.views()
        .flat_map(|v| v.annotations.iter())
        .chain(d.sheets.iter().flat_map(|s| s.annotations.iter()))
        .find(|a| a.id == id)
        .expect("the annotation")
        .kind
        .clone()
}

/// The newest annotation of the drawing: the one a tool just placed.
fn selected(ws: &Workspace) -> u64 {
    let d = ws.cx.doc.drawing().unwrap();
    d.views()
        .flat_map(|v| v.annotations.iter())
        .chain(d.sheets.iter().flat_map(|s| s.annotations.iter()))
        .map(|a| a.id)
        .max()
        .expect("an annotation")
}

#[test]
fn placed_items_are_edited_filled_by_area_and_renumbered() {
    use crate::drawing_annot::AnnotKind;
    let (mut ws, [front, _left, top]) = bracket_views();
    // The bore seen from the top: a circle inside the plate's outline,
    // the upright's edge across the plate's left end.
    let bore = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .view(top)
        .unwrap()
        .1
        .cache
        .edges
        .iter()
        .find_map(|e| match e.prim {
            drawing::CachedPrim::Circle { center, radius } if e.visible => {
                Some((DVec2::from_array(center), radius))
            }
            _ => None,
        })
        .expect("the bore from the top");
    assert!((bore.1 - 5.0).abs() < 1e-6);
    // Area Fill: a click beside the bore fills the plate round it.
    assert!(ws.run("drw_area_fill"));
    assert_eq!(
        ws.prompt(),
        "Click inside a closed area of a view or the sheet"
    );
    let inside = on_sheet(&ws, top, bore.0 + DVec2::new(8.0, 0.0));
    assert!(ws.drawing_point(inside));
    assert_eq!(ws.active_id(), None, "{:?}", ws.error);
    let fill = selected(&ws);
    let AnnotKind::AreaFill {
        points,
        holes,
        pattern,
    } = annotation(&ws, fill)
    else {
        panic!("not an area fill");
    };
    let area = |l: &[[f64; 2]]| {
        (0..l.len())
            .map(|i| DVec2::from_array(l[i]).perp_dot(DVec2::from_array(l[(i + 1) % l.len()])))
            .sum::<f64>()
            / 2.0
    };
    // The plate less the upright's 8 mm, the bore left out.
    assert!(
        (area(&points) - 52.0 * 40.0).abs() < 1e-3,
        "{}",
        area(&points)
    );
    assert_eq!(holes.len(), 1);
    assert!((-area(&holes[0]) - std::f64::consts::PI * 25.0).abs() < 2.0);
    assert_eq!(pattern, Some([45.0, 2.5]));
    // A click where nothing closes fills nothing and waits.
    assert!(ws.run("drw_area_fill"));
    assert!(ws.drawing_point(DVec2::new(2.0, 2.0)));
    assert_eq!(ws.active_id(), Some("drw_area_fill"));
    ws.cancel();

    // A text of two lines, then its text changed by a double-click.
    assert!(ws.run("drw_text"));
    ws.set_field_text("f_drw_text", "Coat this face\nRa 0.8");
    let q = on_sheet(&ws, top, bore.0 + DVec2::new(0.0, 30.0));
    assert!(ws.drawing_point(q));
    let text = selected(&ws);
    assert!(
        matches!(annotation(&ws, text), AnnotKind::Text { text, .. } if text == "Coat this face\nRa 0.8")
    );
    ws.click_empty();
    let index = |ws: &Workspace, name: &str| {
        ws.drawing_views()
            .iter()
            .position(|v| v.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    let i = index(&ws, "Coat this face");
    assert!(ws.drawing_edit(i));
    assert_eq!(ws.active_id(), Some("drw_note_properties"));
    assert!(ws.field_multiline("f_drw_text"));
    assert_eq!(ws.field_text("f_drw_text"), "Coat this face\nRa 0.8");
    ws.set_field_text("f_drw_text", "Coat this face\nRa 0.4\n");
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert!(
        matches!(annotation(&ws, text), AnnotKind::Text { text, .. } if text == "Coat this face\nRa 0.4")
    );
    // An empty text is refused; the dialog stays.
    assert!(ws.run("drw_note_properties"));
    ws.click(drawing::item(text), false);
    ws.set_field_text("f_drw_text", "  ");
    ws.ok();
    assert_eq!(ws.error, Some("err_drw_text_empty"));
    ws.cancel();
    // The fill made solid, then undone.
    assert!(ws.run("drw_note_properties"));
    ws.click(drawing::item(fill), false);
    ws.set_field(
        "f_drw_fill",
        FieldValue::Choice {
            options: &["drw_fill_hatch", "drw_fill_solid"],
            selected: 1,
        },
    );
    ws.ok();
    assert!(matches!(
        annotation(&ws, fill),
        AnnotKind::AreaFill { pattern: None, .. }
    ));
    assert!(ws.run("undo"));
    assert!(matches!(
        annotation(&ws, fill),
        AnnotKind::AreaFill {
            pattern: Some(_),
            ..
        }
    ));

    // Three balloons on the front view numbered 7, 3, 9 from right to
    // left, renumbered by rows.
    let lines: Vec<(DVec2, DVec2)> = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .view(front)
        .unwrap()
        .1
        .cache
        .edges
        .iter()
        .filter(|e| e.visible)
        .filter_map(|e| match e.prim {
            drawing::CachedPrim::Line { a, b } => {
                Some((DVec2::from_array(a), DVec2::from_array(b)))
            }
            _ => None,
        })
        .filter(|(a, b)| (a.y - b.y).abs() < 1e-9 && a.distance(*b) > 20.0)
        .collect();
    let (a, b) = lines[0];
    let mut balloons = Vec::new();
    for (k, n) in [(0.8, "7"), (0.5, "3"), (0.2, "9")] {
        assert!(ws.run("drw_balloon"));
        ws.set_field_text("f_drw_balloon_text", n);
        let p = a + (b - a) * k;
        let q = on_sheet(&ws, front, p);
        assert!(ws.drawing_point(q));
        let q = on_sheet(&ws, front, p + DVec2::new(0.0, 60.0));
        assert!(ws.drawing_point(q));
        balloons.push(selected(&ws));
    }
    let number = |ws: &Workspace, id| match annotation(ws, id) {
        AnnotKind::Balloon { text, .. } => text,
        _ => panic!(),
    };
    assert!(ws.run("drw_renumber_balloons"));
    ws.set_field(
        "f_drw_renumber_order",
        FieldValue::Choice {
            options: crate::commands::drawing_edit::RENUMBER_KEYS,
            selected: 1,
        },
    );
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    // Left to right: the one at 0.2 of the line first, whichever end
    // the line starts at.
    let mut by_x: Vec<(f64, u64)> = balloons
        .iter()
        .map(|id| {
            let d = ws.cx.doc.drawing().unwrap();
            let v = d.annotation_view(*id).unwrap();
            let x = v.annotations.iter().find(|x| x.id == *id).unwrap().at[0];
            (x, *id)
        })
        .collect();
    by_x.sort_by(|p, q| p.0.total_cmp(&q.0));
    let got: Vec<String> = by_x.iter().map(|(_, id)| number(&ws, *id)).collect();
    assert_eq!(got, ["1", "2", "3"]);
    assert_eq!(ws.status_text.as_deref(), Some("3 balloons renumbered"));
    // Undo gives the typed numbers back.
    assert!(ws.run("undo"));
    let mut back: Vec<String> = balloons.iter().map(|id| number(&ws, *id)).collect();
    back.sort();
    assert_eq!(back, ["3", "7", "9"]);
    // The format keeps the islands and the new texts.
    let again = crate::doc::Document::read(&ws.document_text()).unwrap();
    let d = again.drawing().unwrap();
    assert!(d
        .views()
        .flat_map(|v| v.annotations.iter())
        .any(|a| matches!(&a.kind, AnnotKind::AreaFill { holes, .. } if holes.len() == 1)));
}

// ---- Thread dimensions, vertex picks, the placing preview --------------------------

/// A sketch on the xy plane with `curves`, padded `length`.
fn pad_curves(s: &mut Session, curves: &[SketchEntity], length: f64) -> crate::doc::FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    s.cx.doc.state.features.last().unwrap().id
}

#[test]
fn thread_dimensions_vertex_picks_and_the_placing_preview() {
    use crate::naming::{FaceName, Role, SubName};
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    // A 40 x 20 x 10 block with a Ø10 stud 25 high, threaded M10 from
    // its end.
    let p = [v(0.0, 0.0), v(40.0, 0.0), v(40.0, 20.0), v(0.0, 20.0)];
    let block: Vec<SketchEntity> = (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect();
    pad_curves(&mut ws, &block, 10.0);
    let stud = pad_curves(
        &mut ws,
        &[SketchEntity::Circle {
            center: v(20.0, 10.0),
            radius: 5.0,
        }],
        25.0,
    );
    ws.click_empty();
    assert!(ws.run("thread_tap"));
    for role in [Role::Side, Role::EndCap] {
        let name = SubName::Face(FaceName {
            feature: stud,
            role,
            element: crate::sketch::ElementId(1),
            piece: 0,
            instance: None,
            seen: None,
        });
        let shape = &ws.cx.build.shapes[0];
        let sub = shape.resolve(&name).expect("the face");
        let owner = shape.owner(&name);
        ws.click_sub(owner, sub, false);
    }
    ws.ok();
    assert_eq!(ws.error, None);
    assert!(ws.run("new_drawing"));
    ws.ok();
    assert!(ws.run("drw_front_view"));
    ws.ok();
    let front = ws.cx.doc.drawing().unwrap().views().next().unwrap().id;
    // The view draws its threads.
    assert!(ws.run("drw_view_properties"));
    ws.click(drawing::item(front), false);
    ws.set_field("f_drw_threads", FieldValue::Bool(true));
    ws.ok();
    let view = |ws: &Workspace| ws.cx.doc.drawing().unwrap().view(front).unwrap().1.clone();
    let threads: Vec<(DVec2, DVec2)> = view(&ws)
        .cache
        .threads
        .iter()
        .filter(|e| e.source.is_some_and(|[s, _]| s == drawing::THREAD_SOURCE))
        .filter_map(|e| match e.prim {
            drawing::CachedPrim::Line { a, b } => {
                Some((DVec2::from_array(a), DVec2::from_array(b)))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        threads.len(),
        2,
        "the two thin lines of the thread seen from the side"
    );
    // Thread Dimension: a click on one thin line.
    assert!(ws.run("drw_dim_thread"));
    let (a, b) = threads[0];
    let p = on_sheet(&ws, front, (a + b) / 2.0);
    assert!(ws.drawing_point(p));
    assert_eq!(ws.active_id(), None, "{:?}", ws.error);
    let v1 = view(&ws);
    let dim = v1.dimensions.last().expect("the thread dimension");
    assert_eq!(dim.label(), "M10");
    // Across the two lines: the minor diameter is what it measures.
    let measured = dim.measured().unwrap();
    assert!(measured > 7.5 && measured < 10.0, "{measured}");
    // It follows the thread: an Update keeps it found.
    assert!(!dim.lost);
    // Two vertices: the block's bottom corners, previewed while placed.
    let corners: Vec<DVec2> = {
        let mut ends: Vec<DVec2> = v1
            .cache
            .edges
            .iter()
            .filter(|e| e.visible)
            .filter_map(|e| match e.prim {
                drawing::CachedPrim::Line { a, b } => {
                    Some([DVec2::from_array(a), DVec2::from_array(b)])
                }
                _ => None,
            })
            .flatten()
            .collect();
        let low = ends.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        ends.retain(|p| (p.y - low).abs() < 1e-6);
        ends.sort_by(|p, q| p.x.total_cmp(&q.x));
        vec![ends[0], *ends.last().unwrap()]
    };
    let width = corners[0].distance(corners[1]);
    assert!(width > 19.0);
    assert!(ws.run("drw_dimension"));
    // A click a little off the corner still takes the corner.
    let off = DVec2::new(0.3, 0.2) / v1.scale;
    let p = on_sheet(&ws, front, corners[0] + off);
    assert!(ws.drawing_point(p));
    let p = on_sheet(&ws, front, corners[1] - off);
    assert!(ws.drawing_point(p));
    let place = on_sheet(
        &ws,
        front,
        (corners[0] + corners[1]) / 2.0 + DVec2::new(0.0, -15.0),
    );
    let orange = |ws: &Workspace| {
        ws.drawing_sheet()
            .unwrap()
            .strokes
            .iter()
            .filter(|s| s.pen.color == crate::commands::drawing_dims::PREVIEW_COLOR)
            .count()
    };
    assert_eq!(orange(&ws), 0);
    assert!(ws.drawing_hover(place));
    assert!(orange(&ws) > 0, "the dimension follows the cursor");
    assert!(ws.drawing_point(place));
    assert_eq!(ws.active_id(), None, "{:?}", ws.error);
    assert_eq!(orange(&ws), 0);
    let x = view(&ws).dimensions.last().unwrap().clone();
    assert!((x.measured().unwrap() - width).abs() < 1e-6);
    assert!(
        x.refs.iter().all(|r| r.point.is_some()),
        "vertex references"
    );
    // Dragging along its line slides its text; across moves the line.
    let before = x.at;
    ws.click(drawing::item(x.id), false);
    let i = ws
        .drawing_views()
        .iter()
        .position(|s| s.name == x.label())
        .expect("on the sheet");
    ws.drawing_move_view(i, DVec2::new(5.0, 0.0));
    ws.drawing_move_end();
    let moved = view(&ws).dimensions.last().unwrap().clone();
    assert!(moved.text_shift.is_some_and(|s| s.abs() > 1.0));
    assert!((moved.at[1] - before[1]).abs() < 1e-9);
    // Beside a thread nothing is asked for; on one whose part is closed the
    // click says so.
    let part = ws.documents()[0].id;
    ws.close_document(part, true).expect("the part closes");
    ws.sync_products();
    assert!(ws.run("drw_dim_thread"));
    assert!(ws.drawing_point(DVec2::new(30.0, 30.0)));
    assert_eq!(ws.error, None);
    let p = on_sheet(&ws, front, (a + b) / 2.0);
    assert!(ws.drawing_point(p));
    assert_eq!(ws.error, Some("err_drw_source_closed"));
    assert_eq!(ws.active_id(), Some("drw_dim_thread"));
}

// ---- Dimensions on the outlines of a turned part ----------------------------------------

/// A sketch on the zx plane (sketch x = world z, sketch y = world x) with
/// the polygon `pts` and an axis along world z; Shaft or Groove of it.
fn turn(ws: &mut Workspace, pts: &[DVec2], command: &str) -> crate::doc::FeatureId {
    use crate::sketch::ElementRole;
    ws.click_empty();
    assert!(ws.run("sketch"));
    let zx = id_of(ws, "zx plane");
    ws.click(zx, false);
    let sketch = ws.cx.active_sketch.expect("the plane was accepted");
    let sk = ws.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..pts.len() {
        sk.add(SketchEntity::Line {
            a: pts[i],
            b: pts[(i + 1) % pts.len()],
        });
    }
    let axis = sk.add(SketchEntity::Line {
        a: v(0.0, 0.0),
        b: v(100.0, 0.0),
    });
    sk.set_role(axis, ElementRole::Axis);
    assert!(ws.run("exit_sketch"));
    assert!(ws.run(command));
    ws.ok();
    assert_eq!(ws.error, None, "{command}");
    ws.cx.doc.state.features.last().unwrap().id
}

/// The visible outlines of curved faces in view `id`, as lines (view
/// plane) with their sources.
fn outlines(ws: &Workspace, id: u64) -> Vec<((DVec2, DVec2), [usize; 2])> {
    let v = ws.cx.doc.drawing().unwrap().view(id).unwrap().1.clone();
    v.cache
        .edges
        .iter()
        .filter(|e| e.visible && e.kind == drawing::CachedKind::Silhouette)
        .filter_map(|e| match (&e.prim, e.source) {
            (drawing::CachedPrim::Line { a, b }, Some(s)) => {
                Some(((DVec2::from_array(*a), DVec2::from_array(*b)), s))
            }
            _ => None,
        })
        .collect()
}

/// The middle of the visible outline of view `id` at `x` (view plane)
/// that reaches highest.
fn outline_at(ws: &Workspace, id: u64, x: f64) -> DVec2 {
    let (l, _) = outlines(ws, id)
        .into_iter()
        .filter(|((a, b), _)| (a.x - x).abs() < 1e-6 && (b.x - x).abs() < 1e-6)
        .max_by(|p, q| p.0 .0.y.max(p.0 .1.y).total_cmp(&q.0 .0.y.max(q.0 .1.y)))
        .unwrap_or_else(|| panic!("no outline at x = {x}: {:?}", outlines(ws, id)));
    (l.0 + l.1) / 2.0
}

/// Two clicks with `tool` in view `id` at `picks` (view plane), then a
/// click to place it at `place`; the dimension made.
fn dimension_by_clicks(
    ws: &mut Workspace,
    tool: &str,
    id: u64,
    picks: &[DVec2],
    place: DVec2,
) -> crate::drawing_dim::Dimension {
    let before = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .view(id)
        .unwrap()
        .1
        .dimensions
        .len();
    assert!(ws.run(tool));
    for p in picks {
        let q = on_sheet(ws, id, *p);
        assert!(ws.drawing_point(q));
    }
    let q = on_sheet(ws, id, place);
    assert!(ws.drawing_point(q));
    assert_eq!(
        ws.active_id(),
        None,
        "{tool}: {:?} {:?}",
        ws.error,
        ws.prompt()
    );
    let v = ws.cx.doc.drawing().unwrap().view(id).unwrap().1.clone();
    assert_eq!(v.dimensions.len(), before + 1, "{tool} made a dimension");
    v.dimensions.last().unwrap().clone()
}

/// In the front view of a turned part (a Ø40 collar, a Ø24 stem with a groove
/// and a thread), the outlines of its cylinders and its rims seen edge-on can
/// be dimensioned: two outlines of one cylinder give its diameter,
/// Diameter on one outline finds the other, a rim seen edge-on is a line with
/// its edge. The dimensions follow the part when its collar grows; the left
/// view's outlines and a section's rims are dimensioned too.
#[test]
fn diameters_on_the_outlines_of_a_turned_part_follow_it() {
    use crate::naming::SubName;
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let part = ws.active_document().unwrap();
    // Sketch (z, r): a Ø40 collar 30 long, a Ø24 stem to z = 80.
    let profile = [
        v(0.0, 0.0),
        v(0.0, 20.0),
        v(30.0, 20.0),
        v(30.0, 12.0),
        v(80.0, 12.0),
        v(80.0, 0.0),
    ];
    let shaft = turn(&mut ws, &profile, "shaft");
    // A groove 5 wide, 2 deep at z 35..40.
    turn(
        &mut ws,
        &[v(35.0, 10.0), v(40.0, 10.0), v(40.0, 14.0), v(35.0, 14.0)],
        "groove",
    );
    // A thread on the stem from its end.
    ws.click_empty();
    assert!(ws.run("thread_tap"));
    let shape = ws.cx.build.shapes[0].clone();
    let s = &shape.solid;
    let touches_z = |f: usize, z: f64| {
        s.faces[f].loops.iter().flatten().any(|ce| {
            let e = &s.edges[ce.edge];
            (e.curve.eval(e.t0).z - z).abs() < 1e-6
        })
    };
    let stem = (0..s.faces.len())
        .find(|&f| {
            matches!(&s.faces[f].surface, kangal_kernel::surface::Surface::Cylinder(c) if (c.radius - 12.0).abs() < 1e-9)
                && touches_z(f, 80.0)
        })
        .expect("the stem's side");
    let end = (0..s.faces.len())
        .find(|&f| {
            matches!(
                &s.faces[f].surface,
                kangal_kernel::surface::Surface::Plane(_)
            ) && touches_z(f, 80.0)
        })
        .expect("the stem's end");
    for f in [stem, end] {
        let owner = shape.owner(&SubName::Face(shape.faces[f].clone()));
        ws.click_sub(owner, crate::naming::SubRef::Face(f), false);
    }
    ws.ok();
    assert_eq!(ws.error, None, "the thread");

    assert!(ws.run("new_drawing"));
    let dwg = ws.active_document().unwrap();
    ws.ok();
    assert!(ws.run("drw_front_view"));
    ws.ok();
    let front = ws.cx.doc.drawing().unwrap().views().next().unwrap().id;

    // Every outline has a source: the face and which side of it.
    let lines = outlines(&ws, front);
    assert!(lines.len() >= 4, "{lines:?}");
    assert!(lines
        .iter()
        .all(|(_, s)| kangal_kernel::hlr::silhouette_of(s[1]).is_some()));

    // Dimensions: the collar's two outlines -> Ø40.
    let picks = [outline_at(&ws, front, -20.0), outline_at(&ws, front, 20.0)];
    let collar = dimension_by_clicks(&mut ws, "drw_dimension", front, &picks, v(0.0, 15.0));
    assert_eq!(collar.label(), "Ø40");
    assert!((collar.measured().unwrap() - 40.0).abs() < 1e-6);
    // Diameter Dimensions on one outline of the stem -> Ø24.
    let picks = [outline_at(&ws, front, 12.0)];
    let stem_dim = dimension_by_clicks(&mut ws, "drw_dim_diameter", front, &picks, v(0.0, 60.0));
    assert_eq!(stem_dim.label(), "Ø24");
    // The view plane's origin is the part's middle (z = 40). The rim at
    // the stem's end, seen edge-on, is a line with its edge: its length is
    // the stem's diameter.
    let rim = dimension_by_clicks(
        &mut ws,
        "drw_dimension",
        front,
        &[v(5.0, 40.0)],
        v(0.0, 55.0),
    );
    assert!((rim.measured().unwrap() - 24.0).abs() < 1e-6, "{rim:?}");
    assert!(rim.refs[0].edge[1] < kangal_kernel::hlr::SILHOUETTE);
    // The collar's shoulder rim (Ø40 at z = 30) to the stem's end: 50.
    let shoulder = dimension_by_clicks(
        &mut ws,
        "drw_dimension",
        front,
        &[v(17.0, -10.0), v(5.0, 40.0)],
        v(40.0, 15.0),
    );
    assert!((shoulder.measured().unwrap() - 50.0).abs() < 1e-6);

    // The collar grows to Ø50: the dimensions follow it.
    ws.activate_document(part);
    ws.cx.doc.checkpoint();
    let sketch = ws
        .cx
        .doc
        .state
        .features
        .iter()
        .find(|f| f.name == "Sketch.1")
        .unwrap()
        .id;
    for e in &mut ws.cx.doc.sketch_mut(sketch).unwrap().elements {
        if let SketchEntity::Line { a, b } = &mut e.curve {
            for p in [a, b] {
                if (p.y - 20.0).abs() < 1e-9 {
                    p.y = 25.0;
                }
            }
        }
    }
    ws.refresh();
    assert!(ws.cx.build.errors.is_empty(), "{:?}", ws.cx.build.errors);
    let _ = shaft;
    ws.activate_document(dwg);
    ws.sync_products();
    assert!(ws.run("update"));
    let v1 = ws.cx.doc.drawing().unwrap().view(front).unwrap().1.clone();
    let find = |id: u64| v1.dimensions.iter().find(|d| d.id == id).unwrap().clone();
    let collar = find(collar.id);
    assert!(!collar.lost);
    assert_eq!(collar.label(), "Ø50");
    let stem_dim = find(stem_dim.id);
    assert!(!stem_dim.lost);
    assert_eq!(stem_dim.label(), "Ø24");
    assert!(!find(rim.id).lost);
    assert!((find(shoulder.id).measured().unwrap() - 50.0).abs() < 1e-6);

    // The left view sees the part side-on too: Ø on its outlines.
    assert!(ws.run("drw_projection_view"));
    ws.click(drawing::item(front), false);
    ws.ok();
    let left = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .views()
        .find(|v| v.name == "Left view")
        .unwrap()
        .id;
    let lines = outlines(&ws, left);
    let xs: Vec<f64> = lines.iter().map(|(l, _)| l.0.x).collect();
    let lo = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let picks = [outline_at(&ws, left, lo)];
    let side = dimension_by_clicks(&mut ws, "drw_dim_diameter", left, &picks, v(0.0, 15.0));
    assert_eq!(side.label(), "Ø50");

    // A section along the axis (a vertical cut line through it): a
    // collar rim, seen edge-on, is a line from a model edge, 50 long.
    assert!(ws.run("drw_section_view"));
    ws.click(drawing::item(front), false);
    let at = |ws: &Workspace, p: DVec2| on_sheet(ws, front, p);
    let (p0, p1) = (at(&ws, v(0.0, -50.0)), at(&ws, v(0.0, 50.0)));
    assert!(ws.drawing_point(p0));
    assert!(ws.drawing_point(p1));
    let section = ws
        .cx
        .doc
        .drawing()
        .unwrap()
        .views()
        .find(|v| v.name.starts_with("Section view"))
        .unwrap()
        .clone();
    let rims: Vec<DVec2> = section
        .cache
        .edges
        .iter()
        .filter(|e| e.visible && e.source.is_some())
        .filter_map(|e| match e.prim {
            drawing::CachedPrim::Line { a, b } => {
                let (a, b) = (DVec2::from_array(a), DVec2::from_array(b));
                ((a.distance(b) - 50.0).abs() < 1e-6).then_some((a + b) / 2.0)
            }
            _ => None,
        })
        .collect();
    assert!(!rims.is_empty(), "{:?}", section.cache.edges);
}

/// Every new view lands inside the frame, clear of the title block and of the others, lined up with its
/// parent where it can; the title block takes the shown part's number.
#[test]
fn new_views_land_on_the_sheet_and_the_title_block_names_the_part() {
    use crate::drawing_display::{MARGIN, MARGIN_LEFT, TITLE_BLOCK};
    use crate::drawing_view as dv;
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let part_name = ws.cx.doc.state.name.clone();
    // A block 160 x 40, 60 tall.
    let corners = [v(0.0, 0.0), v(160.0, 0.0), v(160.0, 40.0), v(0.0, 40.0)];
    let curves: Vec<SketchEntity> = (0..4)
        .map(|i| SketchEntity::Line {
            a: corners[i],
            b: corners[(i + 1) % 4],
        })
        .collect();
    pad_curves(&mut ws, &curves, 60.0);
    assert!(ws.run("new_drawing"));
    ws.set_field(
        "f_drw_paper",
        FieldValue::Choice {
            options: drawing::Paper::KEYS,
            selected: 3,
        },
    );
    ws.ok();
    assert_eq!(
        ws.cx.doc.drawing().unwrap().active().size(),
        v(420.0, 297.0)
    );
    assert!(ws.run("drw_front_view"));
    ws.ok();
    let front = ws.cx.doc.drawing().unwrap().views().next().unwrap().id;
    assert!(ws.run("drw_isometric_view"));
    ws.click(drawing::item(front), false);
    ws.ok();
    assert!(ws.run("drw_projection_view"));
    ws.click(drawing::item(front), false);
    ws.set_field(
        "f_drw_direction",
        FieldValue::Choice {
            options: Direction::KEYS,
            selected: 2,
        },
    );
    ws.ok();
    // A section across the block, cut by a vertical line in the front view.
    assert!(ws.run("drw_section_view"));
    ws.click(drawing::item(front), false);
    let (p0, p1) = (
        on_sheet(&ws, front, v(0.0, -40.0)),
        on_sheet(&ws, front, v(0.0, 40.0)),
    );
    assert!(ws.drawing_point(p0));
    assert!(ws.drawing_point(p1));
    // Its row is full on this sheet: the next larger one is offered.
    if ws.active_id().is_some() {
        ws.press("f_drw_room_sheet");
    }
    assert_eq!(ws.error, None);
    assert_eq!(ws.active_id(), None);

    let d = ws.cx.doc.drawing().unwrap();
    let sheet = d.active();
    assert_eq!(
        sheet.views.len(),
        4,
        "{:?}",
        sheet.views.iter().map(|v| &v.name).collect::<Vec<_>>()
    );
    let size = sheet.size();
    let rects: Vec<(String, (DVec2, DVec2))> = sheet
        .views
        .iter()
        .map(|v| (v.name.clone(), dv::sheet_rect(v, dv::extent(v, None))))
        .collect();
    let block_lo = DVec2::new(size.x - MARGIN - TITLE_BLOCK.x, MARGIN);
    for (name, (lo, hi)) in &rects {
        assert!(hi.x - lo.x > 10.0, "{name} has its lines");
        assert!(
            lo.x >= MARGIN_LEFT
                && lo.y >= MARGIN
                && hi.x <= size.x - MARGIN
                && hi.y <= size.y - MARGIN,
            "{name} at {lo} .. {hi} is inside the frame"
        );
        assert!(
            !(lo.x < size.x - MARGIN && hi.x > block_lo.x && lo.y < MARGIN + TITLE_BLOCK.y),
            "{name} at {lo} .. {hi} is clear of the title block"
        );
    }
    for (i, (a, ra)) in rects.iter().enumerate() {
        for (b, rb) in &rects[i + 1..] {
            let apart =
                ra.1.x <= rb.0.x || rb.1.x <= ra.0.x || ra.1.y <= rb.0.y || rb.1.y <= ra.0.y;
            assert!(apart, "{a} {ra:?} and {b} {rb:?} do not overlap");
        }
    }
    // The top view stays in the front view's column.
    let x_of = |name: &str| {
        sheet
            .views
            .iter()
            .find(|v| v.name == name)
            .map(|v| v.position()[0])
            .unwrap()
    };
    assert!((x_of("Top view") - x_of("Front view")).abs() < 1e-6);
    // And the section in its row.
    let row = |name: &str| {
        let v = sheet.views.iter().find(|v| v.name.starts_with(name));
        v.unwrap().position().y
    };
    assert!((row("Section view") - row("Front view")).abs() < 1e-6);

    // The title block names the part shown.
    let laid = ws.drawing_sheet().unwrap();
    let texts: Vec<&str> = laid
        .strokes
        .iter()
        .filter_map(|s| match &s.prim {
            kangal_kernel::draw2d::Prim::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        texts.contains(&part_name.as_str()),
        "{part_name} in {texts:?}"
    );
    let drawing_name = ws.cx.doc.state.name.clone();
    assert!(!texts.contains(&drawing_name.as_str()), "{texts:?}");
}

/// The tolerance of a hole and of a sketch dimension comes with them.
#[test]
fn a_generated_dimension_carries_the_tolerance_of_the_part() {
    use crate::doc::HoleTolerance;
    use crate::drawing_dim::StoredTolerance;
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    dimensioned_bracket(&mut ws);
    let sketch = id_of(&ws, "Sketch.1");
    let width = {
        let sk = ws.cx.doc.sketch_mut(sketch).unwrap();
        let long = |c: &&mut crate::sketch::Constraint| c.kind.value() == Some(60.0);
        let c = sk.constraints.iter_mut().find(long).unwrap();
        c.tolerance = Some(crate::sketch::Tolerance {
            upper: 0.2,
            lower: -0.1,
        });
        c.name()
    };
    let (body, face) = top_face(&ws);
    assert!(ws.run("hole"));
    ws.click_sub(body, SubRef::Face(face), false);
    ws.set_field("f_hole_diameter", FieldValue::Length(4.0));
    ws.set_field("f_hole_depth", FieldValue::Length(12.0));
    ws.set_field(
        "f_hole_tolerance",
        FieldValue::Choice {
            options: crate::commands::hole_tolerance::HOLE_TOLERANCES,
            selected: 2,
        },
    );
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let hole = ws.cx.doc.state.features.last().unwrap();
    let crate::doc::FeatureKind::Hole(h) = &hole.kind else {
        panic!("no hole");
    };
    assert_eq!(h.tolerance, Some(HoleTolerance::Class("H7".into())));
    let said = crate::drawing_generate::design_dims(&ws.cx.doc, &ws.cx.build);
    let of = |name: &str| said.iter().find(|d| d.name == name).unwrap();
    assert_eq!(
        of("Hole.1\\Diameter").tolerance,
        StoredTolerance::Class {
            class: "H7".into(),
            values: false,
        }
    );
    assert_eq!(
        of(&format!("Sketch.1\\{width}")).tolerance,
        StoredTolerance::Deviations {
            upper: 0.2,
            lower: -0.1,
        }
    );
}

/// Tolerances given in the sketch are written with the generated dimensions.
#[test]
fn sketch_tolerances_reach_the_drawing() {
    use crate::drawing_dim::StoredTolerance;
    use crate::sketch::{ConstraintKind, Tolerance};
    let (mut ws, _) = bracket_views_after(|s| {
        let ids: Vec<_> = (s.cx.doc.state.features.iter())
            .filter(|f| matches!(f.kind, crate::doc::FeatureKind::Sketch(_)))
            .map(|f| f.id)
            .collect();
        for id in ids {
            for c in &mut s.cx.doc.sketch_mut(id).unwrap().constraints {
                let (upper, lower) = match c.kind {
                    ConstraintKind::Length { .. } => (0.2, -0.2),
                    ConstraintKind::Radius { .. } | ConstraintKind::Diameter { .. } => (0.05, 0.0),
                    _ => continue,
                };
                c.tolerance = Some(Tolerance { upper, lower });
            }
        }
        s.refresh();
    });
    assert!(ws.run("drw_generate_dimensions"));
    ws.ok();
    let d = ws.cx.doc.drawing().unwrap();
    let of = |part: &str| {
        let mut all = d.views().flat_map(|v| &v.dimensions);
        let found = all.find(|x| x.generated.as_deref().is_some_and(|g| g.contains(part)));
        found
            .unwrap_or_else(|| panic!("no {part}"))
            .tolerance
            .clone()
    };
    assert_eq!(of("Length."), StoredTolerance::Symmetric(0.2));
    let hole = StoredTolerance::Deviations {
        upper: 0.05,
        lower: 0.0,
    };
    assert_eq!(of("Diameter."), hole);
    assert_eq!(of("Pad.1\\"), StoredTolerance::None);
}
