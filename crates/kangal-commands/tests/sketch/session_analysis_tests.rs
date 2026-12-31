// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch Analysis: the tool, its repairs, the Pad explanation and the
//! agreement with Pad.

use crate::build::pad_solid;
use crate::command::{FieldValue, ListRow, Pick, SelItem, ViewRequest};
use crate::doc::{FeatureId, Pad};
use crate::session::Session;
use crate::sketch::{ElementId, ElementRole, Ref, Sketch, SketchEntity};
use crate::sketch_analysis::{analyse, ProblemKind};
use crate::workbench::WorkbenchId;
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(a: (f64, f64), b: (f64, f64)) -> SketchEntity {
    SketchEntity::Line {
        a: v(a.0, a.1),
        b: v(b.0, b.1),
    }
}

fn square(x: f64, y: f64, size: f64) -> Vec<SketchEntity> {
    let c = [(x, y), (x + size, y), (x + size, y + size), (x, y + size)];
    (0..4).map(|i| line(c[i], c[(i + 1) % 4])).collect()
}

/// A session in the Sketcher on a new sketch holding `curves`, with no
/// constraints (the sketch is "as drawn").
fn with(curves: Vec<SketchEntity>) -> (Session, FeatureId, Vec<ElementId>) {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("in the Sketcher");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let ids = curves.into_iter().map(|c| sk.add(c)).collect();
    s.refresh();
    (s, id, ids)
}

fn sketch_of(s: &Session, id: FeatureId) -> &Sketch {
    s.cx.doc.sketch(id).unwrap()
}

fn field(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog()?
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.value)
}

fn rows(s: &Session, key: &str) -> Vec<ListRow> {
    match field(s, key) {
        Some(FieldValue::List { rows, .. }) => {
            let list = s.list_rows(key);
            assert_eq!(list.len(), rows);
            list
        }
        None => Vec::new(),
        other => panic!("{key} is no list: {other:?}"),
    }
}

fn row_keys(s: &Session, key: &str) -> Vec<&'static str> {
    rows(s, key).iter().map(|r| r.key).collect()
}

fn chosen(s: &Session, key: &str) -> Option<usize> {
    match field(s, key) {
        Some(FieldValue::List { selected, .. }) => selected,
        _ => None,
    }
}

fn enabled(s: &Session, key: &str) -> bool {
    matches!(field(s, key), Some(FieldValue::Button { enabled: true }))
}

fn choose(s: &mut Session, list: &str, i: usize) {
    s.set_field(
        list,
        FieldValue::List {
            rows: 0,
            selected: Some(i),
        },
    );
}

fn press(s: &mut Session, key: &str) {
    s.set_field(key, FieldValue::Button { enabled: true });
}

fn selected_elements(s: &Session, id: FeatureId) -> Vec<ElementId> {
    let mut v = s.cx.selected_elements(id);
    v.sort();
    v
}

/// An open profile (three sides of a square), a lone line far away, and a
/// stem standing on the middle of the bottom of a closed square: the sketch
/// of the snapshot.
fn mixed() -> Vec<SketchEntity> {
    let mut c = vec![
        line((0.0, 0.0), (20.0, 0.0)),
        line((20.0, 0.0), (20.0, 20.0)),
        line((20.0, 20.0), (0.0, 22.0)),
    ];
    c.push(line((40.0, 5.0), (55.0, 5.0)));
    c.extend(square(70.0, 0.0, 20.0));
    c.push(line((80.0, 0.0), (80.0, -12.0)));
    c
}

#[test]
fn the_tool_on_an_empty_sketch_opens_and_says_so() {
    let (mut s, _, _) = with(vec![]);
    assert!(s.run("sketch_analysis"));
    assert_eq!(s.active_id(), Some("sketch_analysis"));
    assert_eq!(s.notice, None);
    assert_eq!(s.error, None);
    assert_eq!(
        field(&s, "f_result"),
        Some(FieldValue::Info("analysis_empty"))
    );
    assert!(rows(&s, "f_profiles").is_empty() && rows(&s, "f_problems").is_empty());
    for b in ["f_to_construction", "f_delete", "f_close", "f_next_problem"] {
        assert!(!enabled(&s, b), "{b}");
    }
    // Pressing a disabled repair reports, never panics.
    press(&mut s, "f_close");
    assert_eq!(s.error, Some("err_no_repair"));
    s.ok();
    assert_eq!(s.active_id(), None);
}

#[test]
fn only_the_sketcher_has_the_tool() {
    let mut s = Session::new();
    assert!(!s.run("sketch_analysis"));
}

/// Selected or picked, the sketch opens with its analysis; a repair and
/// Finish Sketch bring the part back with it.
#[test]
fn a_sketch_is_analysed_from_part_design() {
    // The left side stands past the corner.
    let (mut s, id, _) = with(vec![
        line((0.0, 0.0), (30.0, 0.0)),
        line((30.0, 0.0), (30.0, 20.0)),
        line((30.0, 20.0), (0.0, 20.0)),
        line((0.0, 26.0), (0.0, 0.0)),
    ]);
    s.run("exit_sketch");
    for picked_first in [true, false] {
        s.click_empty();
        if picked_first {
            s.click(id, false);
        }
        assert!(s.run("analyse_sketch"), "{:?}", s.error);
        if !picked_first {
            assert_eq!(s.cx.active_sketch, None);
            s.click(id, false);
        }
        assert_eq!(s.cx.active_sketch, Some(id));
        assert_eq!(
            field(&s, "f_result"),
            Some(FieldValue::Info("analysis_problems"))
        );
        if picked_first {
            s.cancel();
            s.run("exit_sketch");
        }
    }
    let at = row_keys(&s, "f_problems")
        .iter()
        .position(|k| *k == "problem_t_junction")
        .expect("the end on the side");
    choose(&mut s, "f_problems", at);
    press(&mut s, "f_trim_loose");
    assert_eq!(s.error, None);
    assert_eq!(
        field(&s, "f_result"),
        Some(FieldValue::Info("analysis_clean"))
    );
    s.ok();
    assert_eq!(analyse(sketch_of(&s, id)).closed_profiles(), 1);
}

#[test]
fn a_good_sketch_lists_its_profile_and_no_problem() {
    let mut curves = square(0.0, 0.0, 40.0);
    curves.push(SketchEntity::Circle {
        center: v(20.0, 20.0),
        radius: 5.0,
    });
    let (mut s, id, ids) = with(curves);
    let modified = s.cx.doc.is_modified();
    assert!(s.run("sketch_analysis"));
    assert_eq!(
        field(&s, "f_result"),
        Some(FieldValue::Info("analysis_clean"))
    );
    assert_eq!(row_keys(&s, "f_problems"), Vec::<&str>::new());
    let mut keys = row_keys(&s, "f_profiles");
    keys.sort();
    assert_eq!(keys, vec!["profile_closed", "profile_hole"]);
    assert!(!enabled(&s, "f_next_problem"));
    // Choosing the hole selects the circle only, and asks the view to show it.
    let hole = row_keys(&s, "f_profiles")
        .iter()
        .position(|k| *k == "profile_hole")
        .unwrap();
    s.cx.view_requests.clear();
    choose(&mut s, "f_profiles", hole);
    assert_eq!(selected_elements(&s, id), vec![ids[4]]);
    assert_eq!(chosen(&s, "f_profiles"), Some(hole));
    assert!(matches!(
        s.cx.last_view_request(),
        Some(ViewRequest::ReframeSketch { .. })
    ));
    assert!(!enabled(&s, "f_delete"), "a profile row is not repaired");
    assert_eq!(s.cx.doc.is_modified(), modified, "read-only so far");
}

#[test]
fn every_kind_of_problem_is_listed_and_found_in_the_view() {
    let (mut s, id, ids) = with(mixed());
    assert!(s.run("sketch_analysis"));
    assert_eq!(
        field(&s, "f_result"),
        Some(FieldValue::Info("analysis_problems"))
    );
    let keys = row_keys(&s, "f_problems");
    assert!(keys.contains(&"problem_open_profile"), "{keys:?}");
    assert!(keys.contains(&"problem_isolated"), "{keys:?}");
    assert!(keys.contains(&"problem_t_junction"), "{keys:?}");
    // The profiles: the open chain, the lone line, the square, the stem.
    assert_eq!(rows(&s, "f_profiles").len(), 4);
    // Row text names the elements.
    let first = &rows(&s, "f_problems")[0];
    let text = s.list_row_text(first);
    assert!(text.starts_with("Profile does not close: Line."), "{text}");

    // The open profile: its three sides and its two open ends are selected.
    let open = keys
        .iter()
        .position(|k| *k == "problem_open_profile")
        .unwrap();
    s.cx.view_requests.clear();
    choose(&mut s, "f_problems", open);
    assert_eq!(selected_elements(&s, id), ids[0..3].to_vec());
    let points: Vec<&SelItem> =
        s.cx.selection
            .iter()
            .filter(|i| matches!(i, SelItem::Point { .. }))
            .collect();
    assert_eq!(points.len(), 2);
    let Some(ViewRequest::ReframeSketch { min, max }) = s.cx.last_view_request() else {
        panic!("the view is asked to show it");
    };
    assert!(min.x < 0.0 && min.y < 0.0 && max.x > 20.0 && max.y > 22.0);
    assert!(max.x < 40.0, "it does not drift to the other geometry");
}

#[test]
fn next_and_previous_problem_cycle_and_select() {
    let (mut s, id, _) = with(mixed());
    assert!(s.run("sketch_analysis"));
    let n = rows(&s, "f_problems").len();
    assert!(n >= 3);
    press(&mut s, "f_next_problem");
    assert_eq!(chosen(&s, "f_problems"), Some(0));
    assert!(!s.cx.selected_elements(id).is_empty());
    press(&mut s, "f_prev_problem");
    assert_eq!(chosen(&s, "f_problems"), Some(n - 1));
    press(&mut s, "f_next_problem");
    assert_eq!(chosen(&s, "f_problems"), Some(0));
    // Choosing nothing clears the selection.
    s.set_field(
        "f_problems",
        FieldValue::List {
            rows: 0,
            selected: None,
        },
    );
    assert!(s.cx.selection.is_empty());
}

fn open_chain() -> Vec<SketchEntity> {
    vec![
        line((0.0, 0.0), (10.0, 0.0)),
        line((10.0, 0.0), (10.0, 10.0)),
        line((10.0, 10.0), (0.0, 10.0)),
    ]
}

#[test]
fn close_repairs_an_open_profile_in_one_undo_step() {
    let (mut s, id, _) = with(open_chain());
    s.cx.doc.mark_saved();
    assert!(s.run("sketch_analysis"));
    choose(&mut s, "f_problems", 0);
    assert!(enabled(&s, "f_close"));
    let (elements, constraints) = (
        sketch_of(&s, id).elements.len(),
        sketch_of(&s, id).constraints.len(),
    );
    press(&mut s, "f_close");
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), Some("sketch_analysis"), "the tool stays");
    // A line and two coincidences were added; the list is refreshed.
    assert_eq!(sketch_of(&s, id).elements.len(), elements + 1);
    assert_eq!(sketch_of(&s, id).constraints.len(), constraints + 2);
    assert_eq!(
        field(&s, "f_result"),
        Some(FieldValue::Info("analysis_clean"))
    );
    assert_eq!(row_keys(&s, "f_profiles"), vec!["profile_closed"]);
    assert!(row_keys(&s, "f_problems").is_empty());
    assert_eq!(chosen(&s, "f_problems"), None);
    assert!(s.cx.selection.is_empty());
    assert!(analyse(sketch_of(&s, id)).usable());
    // One undo step brings the open profile back.
    s.run("undo");
    assert_eq!(sketch_of(&s, id).elements.len(), elements);
    assert!(!analyse(sketch_of(&s, id)).usable());
}

#[test]
fn delete_and_set_to_construction_repair_an_isolated_element() {
    let mut curves = square(0.0, 0.0, 10.0);
    curves.push(line((30.0, 0.0), (40.0, 0.0)));
    curves.push(SketchEntity::Point { p: v(50.0, 50.0) });
    let (mut s, id, ids) = with(curves);
    assert!(s.run("sketch_analysis"));
    assert_eq!(row_keys(&s, "f_problems"), vec!["problem_isolated"; 2]);
    // Delete the lone line.
    let row_of = |s: &Session, e: ElementId| {
        rows(s, "f_problems")
            .iter()
            .position(|r| r.items == vec![Pick::Sketch(Ref::curve(e))])
            .expect("a row for the element")
    };
    let at = row_of(&s, ids[4]);
    choose(&mut s, "f_problems", at);
    assert!(enabled(&s, "f_delete") && enabled(&s, "f_to_construction"));
    assert!(
        !enabled(&s, "f_close"),
        "nothing to join an isolated line to"
    );
    press(&mut s, "f_delete");
    assert!(sketch_of(&s, id).element(ids[4]).is_none());
    assert_eq!(row_keys(&s, "f_problems"), vec!["problem_isolated"]);
    // Make the point construction: it is no longer in the profile.
    choose(&mut s, "f_problems", 0);
    press(&mut s, "f_to_construction");
    assert_eq!(
        sketch_of(&s, id).element(ids[5]).unwrap().role,
        ElementRole::Construction
    );
    assert!(row_keys(&s, "f_problems").is_empty());
    assert_eq!(
        field(&s, "f_result"),
        Some(FieldValue::Info("analysis_clean"))
    );
    // Two repairs, two undo steps (the tool ends with the first undo).
    assert!(s.run("undo"));
    assert_eq!(
        sketch_of(&s, id).element(ids[5]).unwrap().role,
        ElementRole::Standard
    );
    assert!(sketch_of(&s, id).element(ids[4]).is_none());
    assert!(s.run("undo"));
    assert!(sketch_of(&s, id).element(ids[4]).is_some());
}

#[test]
fn a_near_gap_is_joined_by_a_coincidence() {
    let curves = vec![
        line((0.0, 0.0), (10.0, 0.0)),
        line((10.005, 0.0), (10.0, 10.0)),
        line((10.0, 10.0), (0.0, 10.0)),
        line((0.0, 10.0), (0.0, 0.0)),
    ];
    let (mut s, id, _) = with(curves);
    assert!(!analyse(sketch_of(&s, id)).usable());
    assert!(s.run("sketch_analysis"));
    let gap = row_keys(&s, "f_problems")
        .iter()
        .position(|k| *k == "problem_near_gap")
        .expect("a near gap is listed");
    choose(&mut s, "f_problems", gap);
    assert!(enabled(&s, "f_close"));
    press(&mut s, "f_close");
    assert_eq!(s.error, None);
    let a = analyse(sketch_of(&s, id));
    assert!(a.problems.is_empty(), "{:?}", a.problems);
    assert!(a.usable());
}

#[test]
fn a_gap_that_constraints_hold_open_is_refused_and_nothing_changes() {
    use crate::sketch::ConstraintKind;
    let curves = vec![
        line((0.0, 0.0), (10.0, 0.0)),
        line((10.005, 0.0), (10.0, 10.0)),
        line((10.0, 10.0), (0.0, 10.0)),
        line((0.0, 10.0), (0.0, 0.0)),
    ];
    let (mut s, id, ids) = with(curves);
    // Fix both ends where they are: they cannot move together.
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for r in [Ref::end(ids[0]), Ref::start(ids[1])] {
        let at = sk.point(&r).unwrap();
        sk.constrain(ConstraintKind::Fix {
            geom: r,
            values: vec![at.x, at.y],
        });
    }
    s.refresh();
    assert!(s.run("sketch_analysis"));
    let gap = row_keys(&s, "f_problems")
        .iter()
        .position(|k| *k == "problem_near_gap")
        .unwrap();
    choose(&mut s, "f_problems", gap);
    let before = sketch_of(&s, id).clone();
    let undo = s.cx.doc.can_undo();
    press(&mut s, "f_close");
    assert_eq!(s.error, Some("err_cannot_close"));
    assert_eq!(sketch_of(&s, id), &before);
    assert_eq!(s.cx.doc.can_undo(), undo, "no undo step was added");
}

#[test]
fn pad_on_a_sketch_without_a_closed_profile_says_what_is_wrong() {
    let (mut s, id, _) = with(mixed()[0..4].to_vec());
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.click(id, false);
    assert_eq!(s.active_id(), Some("pad"));
    assert_eq!(
        field(&s, "f_sketch_state"),
        Some(FieldValue::Info("sketch_unusable"))
    );
    assert_eq!(
        field(&s, "problem_open_profile"),
        Some(FieldValue::Count(1))
    );
    assert_eq!(field(&s, "problem_isolated"), Some(FieldValue::Count(1)));
    assert!(enabled(&s, "f_analyse_sketch"));
    s.ok();
    assert_eq!(s.error, Some("err_open_profile"));

    // The button leads into the Sketcher on that sketch, with the tool open.
    press(&mut s, "f_analyse_sketch");
    assert_eq!(s.cx.workbench, WorkbenchId::Sketcher);
    assert_eq!(s.cx.active_sketch, Some(id));
    assert_eq!(s.active_id(), Some("sketch_analysis"));
    assert_eq!(row_keys(&s, "f_problems").len(), 2);
    assert!(s.cx.doc.state.features.iter().all(|f| f.name != "Pad.1"));
}

#[test]
fn pocket_on_a_sketch_without_a_closed_profile_says_what_is_wrong_too() {
    let (mut s, id, _) = with(mixed()[0..4].to_vec());
    s.run("exit_sketch");
    assert!(s.run("pocket"));
    s.click(id, false);
    assert_eq!(s.active_id(), Some("pocket"));
    assert_eq!(
        field(&s, "f_sketch_state"),
        Some(FieldValue::Info("sketch_unusable"))
    );
    assert!(enabled(&s, "f_analyse_sketch"));
    s.ok();
    assert_eq!(s.error, Some("err_open_profile"));
    press(&mut s, "f_analyse_sketch");
    assert_eq!(s.cx.active_sketch, Some(id));
    assert_eq!(s.active_id(), Some("sketch_analysis"));
    assert!(s.cx.doc.state.features.iter().all(|f| f.name != "Pocket.1"));
}

#[test]
fn pad_on_a_good_sketch_shows_nothing_extra() {
    let (mut s, id, _) = with(square(0.0, 0.0, 10.0));
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.click(id, false);
    assert!(field(&s, "f_sketch_state").is_none());
    assert!(field(&s, "f_analyse_sketch").is_none());
    // A sub-set of valid closed profiles is still padded.
    let mut curves = square(0.0, 0.0, 10.0);
    curves.push(line((30.0, 0.0), (40.0, 0.0)));
    let (mut s, id, _) = with(curves);
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.click(id, false);
    assert!(field(&s, "f_analyse_sketch").is_none());
    s.ok();
    assert_eq!(s.error, None);
    assert!(!s.cx.build.shapes.is_empty());
}

#[test]
fn leaving_the_sketcher_with_problems_leaves_a_note_not_a_question() {
    // A square with a tail: three ends meet at a corner.
    let mut with_tail = square(0.0, 0.0, 10.0);
    with_tail.push(line((0.0, 0.0), (-5.0, -5.0)));
    let (mut s, _, _) = with(with_tail);
    assert!(s.run("exit_sketch"));
    assert_eq!(s.status_note, Some("note_sketch_problems"));
    assert_eq!(s.notice, None);
    assert_eq!(s.confirm, None);
    // A view command is transparent and keeps it; the next command clears it.
    s.run("fit_all");
    assert_eq!(s.status_note, Some("note_sketch_problems"));
    s.run("about");
    assert_eq!(s.status_note, None);

    let (mut s, _, _) = with(square(0.0, 0.0, 10.0));
    assert!(s.run("exit_sketch"));
    assert_eq!(s.status_note, None);
}

/// A sketch that is one open chain (a stiffener's line, a rib's center curve)
/// is not a sketch with problems; an open line beside a closed profile, two
/// chains, or a lone point still are.
#[test]
fn one_open_chain_is_not_a_problem_when_leaving_the_sketcher() {
    let note = |curves: Vec<SketchEntity>| {
        let (mut s, _, _) = with(curves);
        assert!(s.run("exit_sketch"));
        s.status_note
    };
    assert_eq!(note(vec![line((0.0, 0.0), (10.0, 0.0))]), None, "one line");
    assert_eq!(note(open_chain()), None, "one polyline");
    let mut beside = square(0.0, 0.0, 10.0);
    beside.push(line((30.0, 0.0), (40.0, 0.0)));
    assert_eq!(note(beside), Some("note_sketch_problems"), "a stray line");
    let two = vec![line((0.0, 0.0), (10.0, 0.0)), line((0.0, 5.0), (10.0, 5.0))];
    assert_eq!(note(two), Some("note_sketch_problems"), "two chains");
    // Self-crossing: still a problem in a lone chain.
    let crossing = vec![
        line((0.0, 0.0), (10.0, 10.0)),
        line((10.0, 10.0), (10.0, 0.0)),
        line((10.0, 0.0), (0.0, 10.0)),
    ];
    assert_eq!(note(crossing), Some("note_sketch_problems"), "crossing");
}

#[test]
fn the_solving_status_takes_its_profile_numbers_from_the_analysis() {
    for curves in [open_chain(), mixed(), square(0.0, 0.0, 10.0)] {
        let (s, id, _) = with(curves);
        let a = analyse(sketch_of(&s, id));
        let sum = crate::commands::summarize(sketch_of(&s, id));
        assert_eq!(sum.closed_profiles, a.closed_profiles());
        assert_eq!(sum.open_ends, a.open_ends);
    }
}

/// The table of sketches the agreement test runs over.
fn table() -> Vec<(&'static str, Vec<SketchEntity>)> {
    let c = v(0.0, 0.0);
    let mut two_squares = square(0.0, 0.0, 10.0);
    two_squares.extend(square(5.0, 5.0, 10.0));
    let mut with_tail = square(0.0, 0.0, 10.0);
    with_tail.push(line((0.0, 0.0), (-5.0, -5.0)));
    let mut with_t = square(0.0, 0.0, 10.0);
    with_t.push(line((5.0, 0.0), (5.0, -8.0)));
    let mut duplicate = square(0.0, 0.0, 10.0);
    duplicate.push(line((0.0, 0.0), (10.0, 0.0)));
    let mut tiny_gap = square(0.0, 0.0, 10.0);
    tiny_gap[3] = line((0.0, 10.0), (0.0, 0.003));
    let mut sub_square = square(0.0, 0.0, 10.0);
    sub_square[3] = line((0.0, 10.0), (0.0, 1.0));
    vec![
        ("empty", vec![]),
        ("square", square(0.0, 0.0, 10.0)),
        ("open chain", open_chain()),
        ("lone line", vec![line((0.0, 0.0), (5.0, 0.0))]),
        ("lone point", vec![SketchEntity::Point { p: c }]),
        (
            "circle",
            vec![SketchEntity::Circle {
                center: c,
                radius: 4.0,
            }],
        ),
        (
            "zero circle",
            vec![SketchEntity::Circle {
                center: c,
                radius: 0.0,
            }],
        ),
        ("zero line", vec![line((1.0, 1.0), (1.0, 1.0))]),
        (
            "half circle and chord",
            vec![
                SketchEntity::Arc {
                    center: c,
                    start: v(5.0, 0.0),
                    end: v(-5.0, 0.0),
                },
                line((-5.0, 0.0), (5.0, 0.0)),
            ],
        ),
        (
            "arc alone",
            vec![SketchEntity::Arc {
                center: c,
                start: v(5.0, 0.0),
                end: v(0.0, 5.0),
            }],
        ),
        ("two crossing squares", two_squares),
        ("square with a tail", with_tail),
        ("square with a T stem", with_t),
        ("square with a duplicate side", duplicate),
        ("square with a 3 micron gap", tiny_gap),
        ("square missing most of a side", sub_square),
        ("mixed", mixed()),
        (
            "bow tie",
            vec![
                line((0.0, 0.0), (10.0, 10.0)),
                line((10.0, 10.0), (10.0, 0.0)),
                line((10.0, 0.0), (0.0, 10.0)),
                line((0.0, 10.0), (0.0, 0.0)),
            ],
        ),
    ]
}

#[test]
fn the_analysis_says_usable_exactly_when_pad_succeeds() {
    for (name, curves) in table() {
        let (mut s, id, _) = with(curves);
        s.run("exit_sketch");
        let pad = Pad::new(id, 10.0);
        let pads = pad_solid(&s.cx.doc, &s.cx.build, &pad).is_ok();
        let usable = analyse(sketch_of(&s, id)).usable();
        assert_eq!(usable, pads, "{name}");
    }
}

#[test]
fn problem_kinds_are_exercised_through_the_session_table() {
    // Every kind of the table shows up as a row somewhere.
    let mut seen: Vec<ProblemKind> = Vec::new();
    for (_, curves) in table() {
        let (s, id, _) = with(curves);
        for p in analyse(sketch_of(&s, id)).problems {
            if !seen.contains(&p.kind) {
                seen.push(p.kind);
            }
        }
    }
    for kind in [
        ProblemKind::OpenProfile,
        ProblemKind::Isolated,
        ProblemKind::TJunction,
        ProblemKind::Overlap,
        ProblemKind::NearGap,
        ProblemKind::Degenerate,
        ProblemKind::CrossingProfiles,
        ProblemKind::SelfIntersection,
        ProblemKind::Branching,
    ] {
        assert!(seen.contains(&kind), "{kind:?} never appeared");
    }
}
