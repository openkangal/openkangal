// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks over Time in the window (docs/design/block-diagrams.md): drawn,
//! computed, undone, kept in the file. What each block does is tested in
//! `kangal-blocks`.

use crate::analysis::FormCell;
use crate::analysis_state::Status;
use crate::artisan::ArtisanEdit;
use crate::artisan_layout_edits::LayoutEdit;
use crate::bars::{analysis_of, Made};
use crate::bladed_wheel_tests::{change, solved};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::diagram::{LOOK, MARK, PACKED};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use kangal_artisan::{NodeId, PortRef, Value};

fn begun() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    assert!(!ws.run("ana_draw_blocks"), "nothing here is drawn");
    assert!(begin_study(&mut ws, "ana_case_blocks"));
    ws.set_field("f_ana_blk_time", FieldValue::Number(5.0));
    ws.ok();
    accepted(&ws);
    ws
}

fn edit(ws: &mut Workspace, change: ArtisanEdit) -> Option<u32> {
    let done = ws.diagram_edit(&change);
    done.unwrap_or_else(|why| panic!("{why}"))
}

fn add(ws: &mut Workspace, ty: &str, options: &[(&str, Value)]) -> NodeId {
    let ty = ty.to_owned();
    let made = edit(ws, ArtisanEdit::AddNode { ty, at: None });
    let node = NodeId(made.expect("a block"));
    for (name, value) in options {
        let (name, value) = ((*name).to_owned(), value.clone());
        edit(ws, ArtisanEdit::SetOption { node, name, value });
    }
    node
}

fn wire(ws: &mut Workspace, from: (NodeId, &str), to: (NodeId, &str)) {
    let [from, to] = [from, to].map(|(n, p)| PortRef::new(n, p));
    edit(ws, ArtisanEdit::Connect { from, to });
}

fn text(t: &str) -> Value {
    Value::Text(t.into())
}

/// `4 / (s + 1)^3` in a loop with 1: closed it comes to 4/5. Its phase is
/// -180 degrees at `sqrt 3`, where the gain is 4/8: a gain margin of 2. The
/// gain is 1 at `sqrt(4^(2/3) - 1)`, where 180 - 3 atan of it is left.
fn third_order(ws: &mut Workspace) -> NodeId {
    let step = add(ws, "time.step@1", &[]);
    let rest = add(ws, "time.difference@1", &[]);
    let cut = add(ws, MARK, &[]);
    let options = [("over", text("4")), ("under", text("1 3 3 1"))];
    let way = add(ws, "time.transfer@1", &options);
    let look = add(ws, LOOK, &[]);
    wire(ws, (step, "value"), (rest, "a"));
    wire(ws, (rest, "value"), (cut, "input"));
    wire(ws, (cut, "value"), (way, "input"));
    wire(ws, (way, "value"), (rest, "b"));
    wire(ws, (way, "value"), (look, "input"));
    let name = "Way".to_owned();
    let change = LayoutEdit::Name { node: look, name };
    edit(ws, ArtisanEdit::Layout { change });
    look
}

#[test]
fn a_loop_is_drawn_and_computed() {
    let mut ws = begun();
    assert_eq!(ws.open_diagram(), None);
    assert!(ws.run("ana_draw_blocks"));
    assert!(ws.open_diagram().is_some());
    third_order(&mut ws);
    let lacks = ws.diagram_report();
    let ok = |n: &crate::artisan_report::NodeReport| n.state == kangal_artisan::NodeState::Ok;
    assert!(lacks.nodes.iter().all(ok));
    assert!(ws.run("ana_leave_blocks") && ws.open_diagram().is_none());

    change(&mut ws, "f_ana_blk_time", FieldValue::Number(80.0));
    let v = solved(&mut ws);
    let near = |id: &str, known: f64, off: f64| {
        let own = v.numbers[id][0];
        assert!((own - known).abs() < off, "{id}: {own} instead of {known}");
    };
    near("last", 0.8, 1e-3);
    near("gain_margin", 2.0, 1e-3);
    let turns = (4.0f64.powf(2.0 / 3.0) - 1.0).sqrt();
    near(
        "phase_margin",
        180.0 - 3.0 * turns.atan().to_degrees(),
        0.05,
    );
    assert_eq!(v.charts["course"][0].0, "Way");
    assert!(matches!(&v.tables["lines"][0][0], FormCell::Text(t) if t == "Way"));
}

#[test]
fn an_edit_is_one_step_and_makes_the_result_old() {
    let mut ws = begun();
    let look = third_order(&mut ws);
    solved(&mut ws);
    // Where a block stands does not count, what it is does.
    let (node, by) = (look, [30.0, 0.0]);
    let moved = ArtisanEdit::Move { node, at: by };
    edit(&mut ws, moved);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let before = ws.diagram().unwrap().1.clone();
    edit(&mut ws, ArtisanEdit::RemoveNode { node });
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
    assert!(ws.run("undo"));
    assert_eq!(*ws.diagram().unwrap().1, before);

    // The first study of the file is the static one it began with.
    let id = ws.current_study().unwrap();
    let kept = ws.cx.doc.to_json();
    let back = crate::doc::Document::from_json(&kept).unwrap();
    let study = back.analysis().unwrap().study(id).unwrap();
    assert_eq!(study.diagram.as_ref(), Some(&before));
}

#[test]
fn a_model_from_elsewhere_does_not_run_unasked() {
    let mut ws = begun();
    let options = [("file", text("nowhere.fmu")), ("outputs", text("x"))];
    add(&mut ws, PACKED, &options);
    add(&mut ws, LOOK, &[]);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
}
