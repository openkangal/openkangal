// SPDX-License-Identifier: AGPL-3.0-or-later
//! Long operations away from the window (docs/design/long-operations.md):
//! a harness window in worker mode opens a product of plates and a long
//! plate; frames keep coming while the workspace is away, the progress
//! dialog names the feature and its place, Cancel and Esc interrupt the
//! update at a feature boundary, Update finishes it, and a dialog's OK runs
//! the same way.

use super::long_ops::Mode;
use super::tests::{harness_with, menu, press};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::command::{FieldValue, FileRequest};
use kangal_core::doc::FeatureId;
use kangal_core::sketch::{ConstraintKind, Ref, SketchEntity};
use kangal_core::workspace::Workspace;
use kangal_core::DVec2;
use std::time::{Duration, Instant};

type H = Harness<'static, App>;

/// The workspace goes to a worker thread with every long operation, and is
/// never waited for in the frame that starts it.
fn worker(h: &mut H, pace_ms: u64) {
    let jobs = &mut h.state_mut().jobs;
    jobs.mode = Mode::Worker {
        wait: Duration::ZERO,
    };
    jobs.pace = Some(Duration::from_millis(pace_ms));
}

fn id_of(ws: &Workspace, name: &str) -> FeatureId {
    ws.cx
        .doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

/// A sketch on the xy plane: a closed polygon and dimensioned circles.
fn sketch(ws: &mut Workspace, polygon: &[DVec2], circles: &[(DVec2, f64)]) {
    ws.click_empty();
    assert!(ws.run("sketch"));
    let xy = id_of(ws, "xy plane");
    ws.click(xy, false);
    let id = ws.cx.active_sketch.expect("a sketch");
    let sk = ws.cx.doc.sketch_mut(id).unwrap();
    for i in 0..polygon.len() {
        sk.add(SketchEntity::Line {
            a: polygon[i],
            b: polygon[(i + 1) % polygon.len()],
        });
    }
    for &(center, radius) in circles {
        let c = sk.add(SketchEntity::Circle { center, radius });
        sk.constrain(ConstraintKind::Radius {
            circle: Ref::curve(c),
            value: radius,
        });
    }
    assert!(ws.run("exit_sketch"));
}

/// Pads (or pockets) the sketch just made: `first` along +z (a pocket's
/// depth below the sketch), `second` the other way.
fn extrude(ws: &mut Workspace, command: &str, first: f64, second: f64) {
    assert!(ws.run(command));
    ws.set_field("f_length", FieldValue::Length(first));
    ws.set_field("f_length2", FieldValue::Length(second));
    ws.ok();
    assert_eq!(ws.error, None, "{command}");
}

/// A mounting plate 10 thick (below the xy plane) with `holes` blind holes in rows of six, each
/// its own sketch and pocket: 2 + 2 * holes features besides the planes.
fn plate(ws: &mut Workspace, holes: usize) {
    let (w, d) = (12.0 * 6.0 + 8.0, 12.0 * holes.div_ceil(6) as f64 + 8.0);
    sketch(
        ws,
        &[
            DVec2::new(0.0, 0.0),
            DVec2::new(w, 0.0),
            DVec2::new(w, d),
            DVec2::new(0.0, d),
        ],
        &[],
    );
    extrude(ws, "pad", 0.0, 10.0);
    for i in 0..holes {
        let c = DVec2::new(10.0 + 12.0 * (i % 6) as f64, 10.0 + 12.0 * (i / 6) as f64);
        sketch(ws, &[], &[(c, 3.0)]);
        extrude(ws, "pocket", 6.0, 0.0);
    }
    assert!(ws.cx.build.errors.is_empty());
}

/// Saves the active document of `ws` at `at` in `files`.
fn save(ws: &mut Workspace, files: &MemoryFiles, at: &str) {
    assert!(ws.run("save"));
    for _ in 0..8 {
        match ws.take_file_request() {
            Some(FileRequest::Save { .. } | FileRequest::SaveNew { .. }) => {
                let text = ws.file_session().document_text();
                files.files.borrow_mut().insert(at.into(), text);
                ws.saved(at.into());
                return;
            }
            Some(other) => panic!("unexpected {other:?}"),
            None => {}
        }
    }
    panic!("no save request");
}

/// Plates of `holes` holes saved in /work/rig, and a product of them;
/// File > Open reads the product next.
fn product_on_disk(files: &MemoryFiles, plates: &[(&str, usize)]) -> String {
    let mut ws = Workspace::empty();
    let mut texts = Vec::new();
    for (name, holes) in plates {
        ws.new_document();
        plate(&mut ws, *holes);
        let at = format!("/work/rig/{name}.kpart");
        save(&mut ws, files, &at);
        texts.push((files.files.borrow()[&at].clone(), Some(at)));
    }
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    ws.click(kangal_core::product::root_item(), false);
    assert!(ws.run("asm_existing_component"));
    assert_eq!(ws.take_file_request(), Some(FileRequest::OpenComponents));
    assert_eq!(ws.component_files(texts), plates.len());
    let at = "/work/rig/Rig.kproduct";
    save(&mut ws, files, at);
    assert_eq!(ws.components(p).len(), plates.len());
    let text = files.files.borrow()[at].clone();
    *files.stored.borrow_mut() = Some(text);
    *files.open_location.borrow_mut() = Some(at.into());
    at.into()
}

/// What the frames showed while the workspace was away.
#[derive(Default, Debug)]
struct Seen {
    frames: usize,
    /// The longest frame, wall time.
    longest: Duration,
    /// The progress line of each frame that drew one.
    lines: Vec<String>,
}

/// Runs frames until the workspace is back, calling `each` on every frame
/// drawn while it was away. The frame it comes back in asks for nothing: what
/// follows (Open... is a command first, then the file) begins in the next.
fn until_back(h: &mut H, mut each: impl FnMut(&mut H, &Seen)) -> Seen {
    let mut seen = Seen::default();
    let start = Instant::now();
    // The panel at once, however short the work.
    h.state_mut().jobs.quiet = 0.0;
    let mut idle = false;
    loop {
        let t = Instant::now();
        h.step();
        let took = t.elapsed();
        if !h.state().jobs.busy() {
            if idle {
                break;
            }
            idle = true;
            continue;
        }
        idle = false;
        seen.frames += 1;
        seen.longest = seen.longest.max(took);
        // Several documents open side by side under one line of their own.
        let line = h.query_by_label_contains("Updating ");
        if let Some(node) = line.or_else(|| h.query_by_label_contains("Opening ")) {
            // A label's text is its value, or its name when it has one.
            let n = node.accesskit_node();
            let text = n.label().filter(|t| !t.is_empty()).or(n.value());
            seen.lines.push(text.unwrap_or_default().to_string());
        }
        each(h, &seen);
        assert!(
            start.elapsed() < Duration::from_secs(300),
            "never came back"
        );
    }
    h.run_steps(5);
    seen
}

/// The longest frame allowed while busy: the dialog only, with room for a
/// slow debug build (a frozen window takes as long as the whole update).
const FRAME: Duration = Duration::from_millis(500);

#[test]
fn a_product_of_three_plates_opens_with_frames_and_progress() {
    let files = MemoryFiles::default();
    product_on_disk(&files, &[("Base", 12), ("Cover", 6), ("Bracket", 6)]);
    let mut h = harness_with(files);
    worker(&mut h, 15);
    menu(&mut h, "File", "Open...");
    // The product, then its three plates side by side: the window comes
    // back in between.
    let mut seen = Seen::default();
    for _ in 0..12 {
        let s = until_back(&mut h, |_, _| {});
        seen.frames += s.frames;
        seen.longest = seen.longest.max(s.longest);
        seen.lines.extend(s.lines);
        if h.state().session.documents().len() == 4 && !h.state().jobs.busy() {
            break;
        }
    }
    let ws = &h.state().session;
    assert_eq!(ws.documents().len(), 4, "{:?}", ws.documents());
    for d in ws.documents() {
        let s = ws.document(d.id).unwrap();
        assert!(s.cx.build.errors.is_empty(), "{}", d.name);
        assert!(!s.update_interrupted(), "{}", d.name);
    }
    // 28 + 16 + 16 features paced 15 ms: frames all along, each short.
    assert!(seen.frames >= 20, "{seen:?}");
    assert!(seen.longest < FRAME, "{seen:?}");
    // The dialog counted the plates.
    assert!(
        seen.lines
            .iter()
            .any(|l| l.starts_with("Opening ") && l.contains(" of 3")),
        "{:?}",
        seen.lines
    );
}

/// The window of the desktop shows a product at once and computes its plates
/// beside itself: they come one by one, also when nobody does anything.
#[test]
fn a_product_opens_at_once_and_its_plates_come_as_they_are_computed() {
    let files = MemoryFiles::default();
    product_on_disk(&files, &[("Base", 12), ("Cover", 6), ("Bracket", 6)]);
    let mut h = harness_with(files);
    worker(&mut h, 0);
    let ctx = h.ctx.clone();
    h.state_mut().compute_beside(&ctx);
    menu(&mut h, "File", "Open...");
    let start = Instant::now();
    loop {
        h.step();
        let app = h.state();
        let open = app.session.documents().len() == 4;
        if open && !app.jobs.busy() && !app.session.fills() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
        assert!(start.elapsed() < Duration::from_secs(300), "never whole");
    }
    h.run_steps(3);
    let ws = &h.state().session;
    for d in ws.documents() {
        let s = ws.document(d.id).unwrap();
        assert!(s.cx.build.errors.is_empty(), "{}", d.name);
        assert!(!s.needs_update() && !d.modified, "{}", d.name);
    }
    assert_eq!(ws.cx.build.shapes.len(), 3);
    assert!(h.query_by_label_contains("Computing").is_none());
}

#[test]
fn cancel_interrupts_the_open_of_a_long_plate_and_update_finishes_it() {
    let files = MemoryFiles::default();
    let mut ws = Workspace::empty();
    ws.new_document();
    plate(&mut ws, 18);
    save(&mut ws, &files, "/work/Plate.kpart");
    let text = files.files.borrow()["/work/Plate.kpart"].clone();
    *files.stored.borrow_mut() = Some(text);
    *files.open_location.borrow_mut() = Some("/work/Plate.kpart".into());
    let mut h = harness_with(files);
    worker(&mut h, 25);
    menu(&mut h, "File", "Open...");
    // Cancel once the update is a few features in.
    let mut pressed = false;
    let seen = until_back(&mut h, |h, seen| {
        let far = h.state().jobs.status().is_some_and(|s| s.index >= 6);
        if far && !pressed && !seen.lines.is_empty() {
            h.get_by_label("Stop").click();
            pressed = true;
        }
    });
    assert!(pressed, "{seen:?}");
    assert!(seen.longest < FRAME, "{seen:?}");
    let s = &h.state().session;
    assert_eq!(s.cx.doc.state.name, "Plate");
    assert!(s.update_interrupted());
    assert!(s.cx.build.errors.is_empty(), "no failure");
    assert!(!s.cx.doc.is_modified());
    let waiting = s.not_updated_features();
    assert!(waiting.len() >= 10, "{waiting:?}");
    // The plate itself updated before the stop: a body to show.
    assert!(!s.cx.build.shapes.is_empty());
    // Update finishes it, away from the window as well.
    press(&mut h, "Update");
    until_back(&mut h, |_, _| {});
    let s = &h.state().session;
    assert!(!s.update_interrupted());
    assert!(s.not_updated_features().is_empty());
    assert!(s.cx.build.errors.is_empty());
}

#[test]
fn esc_while_a_product_opens_leaves_every_plate_to_update() {
    let files = MemoryFiles::default();
    product_on_disk(&files, &[("Base", 12), ("Cover", 6)]);
    let mut h = harness_with(files);
    worker(&mut h, 25);
    menu(&mut h, "File", "Open...");
    let mut escaped = false;
    for _ in 0..12 {
        until_back(&mut h, |h, seen| {
            let far = h.state().jobs.status().is_some_and(|s| s.total == 2) && seen.frames >= 3;
            if far && !escaped {
                h.key_press(egui::Key::Escape);
                escaped = true;
            }
        });
        if h.state().session.documents().len() == 3 && !h.state().jobs.busy() {
            break;
        }
    }
    assert!(escaped);
    let ws = &h.state().session;
    assert_eq!(ws.documents().len(), 3, "{:?}", ws.documents());
    // Both plates opened; neither was updated to the end (the second not
    // at all: one Esc ends the wait).
    let parts: Vec<_> = ws
        .documents()
        .into_iter()
        .filter(|d| d.kind == kangal_core::workspace::DocumentKind::Part)
        .collect();
    assert_eq!(parts.len(), 2);
    for d in parts {
        let s = ws.document(d.id).unwrap();
        assert!(s.update_interrupted(), "{}", d.name);
        assert!(s.cx.build.errors.is_empty(), "{}", d.name);
    }
}

#[test]
fn a_dialog_ok_runs_away_from_the_window() {
    let mut h = harness_with(MemoryFiles::default());
    plate(&mut h.state_mut().session, 6);
    worker(&mut h, 20);
    // Redefine the pad thicker: every pocket after it updates again.
    let pad = id_of(&h.state().session, "Pad.1");
    h.state_mut().session.activate(pad);
    h.run_steps(3);
    h.state_mut()
        .session
        .set_field("f_length2", FieldValue::Length(14.0));
    h.run_steps(3);
    press(&mut h, "OK");
    let seen = until_back(&mut h, |_, _| {});
    assert!(seen.frames >= 3, "{seen:?}");
    assert!(seen.longest < FRAME, "{seen:?}");
    let s = &h.state().session;
    assert!(s.active_id().is_none(), "the dialog closed");
    assert!(s.cx.build.errors.is_empty());
    let bottom = s.cx.build.shapes[0].mesh.bounds().unwrap().0.z;
    assert!((bottom + 14.0).abs() < 1e-9, "{bottom}");
}

#[test]
fn cancel_of_a_dialog_ok_comes_back_to_the_dialog_and_the_part_stays() {
    let mut h = harness_with(MemoryFiles::default());
    plate(&mut h.state_mut().session, 6);
    worker(&mut h, 40);
    let pad = id_of(&h.state().session, "Pad.1");
    h.state_mut().session.activate(pad);
    h.run_steps(3);
    h.state_mut()
        .session
        .set_field("f_length2", FieldValue::Length(14.0));
    let features = h.state().session.cx.doc.state.features.clone();
    press(&mut h, "OK");
    let mut pressed = false;
    until_back(&mut h, |h, _| {
        let far = h.state().jobs.status().is_some_and(|s| s.index >= 4);
        if far && !pressed && h.query_by_label("Stop").is_some() {
            h.get_by_label("Stop").click();
            pressed = true;
        }
    });
    assert!(pressed, "the update ended first");
    let s = &h.state().session;
    assert_eq!(s.active_id(), Some("pad"), "the dialog is open again");
    let rows = s.dialog().unwrap();
    assert!(rows.iter().any(|f| f.value == FieldValue::Length(14.0)));
    assert!(s.cx.doc.state.features == features);
    assert!(!s.update_interrupted());
    assert!(s.not_updated_features().is_empty());
    let bottom = s.cx.build.shapes[0].mesh.bounds().unwrap().0.z;
    assert!((bottom + 10.0).abs() < 1e-9, "{bottom}");
}

/// A step with the events a user's keys make, taken as the window does.
pub(super) fn typed(h: &mut H, mut events: Vec<egui::Event>) {
    let ctx = h.ctx.clone();
    h.state_mut().take_input(&ctx, &mut events);
    for e in events {
        h.event(e);
    }
    h.step();
}

pub(super) fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn a_preview_keeps_the_window_and_what_is_typed_meanwhile() {
    let mut h = harness_with(MemoryFiles::default());
    plate(&mut h.state_mut().session, 1);
    let pad = id_of(&h.state().session, "Pad.1");
    h.state_mut().session.activate(pad);
    h.run_steps(5);
    worker(&mut h, 400);
    let thickness = |h: &H| {
        let bounds = h.state().session.preview.as_ref().unwrap().bounds();
        let (lo, hi) = bounds.unwrap();
        hi.z - lo.z
    };
    let before = thickness(&h);
    // A click puts the keyboard into the first value row, its text selected.
    let mut spins: Vec<_> = h
        .get_all_by_role(egui::accesskit::Role::SpinButton)
        .map(|n| n.rect())
        .collect();
    spins.sort_by(|a, b| a.top().total_cmp(&b.top()));
    super::tests::click_at(&mut h, spins[0].center());
    let focus = h.ctx.memory(|m| m.focused());
    assert!(focus.is_some(), "a field has the keyboard");
    // Tabs to the next value row: rows without a number take the keyboard too.
    let mut tabs = 0;
    loop {
        typed(&mut h, vec![key(egui::Key::Tab)]);
        typed(&mut h, vec![]);
        tabs += 1;
        assert!(tabs < 30, "no second value row");
        let at_value = h
            .query_all_by_role(egui::accesskit::Role::TextInput)
            .chain(h.query_all_by_role(egui::accesskit::Role::SpinButton))
            .any(|n| n.accesskit_node().is_focused());
        if at_value {
            break;
        }
    }
    super::tests::click_at(&mut h, spins[0].center());
    assert_eq!(h.ctx.memory(|m| m.focused()), focus);
    let t = Instant::now();
    typed(
        &mut h,
        vec![egui::Event::Text("4".into()), key(egui::Key::Tab)],
    );
    typed(&mut h, vec![]);
    while !h.state().jobs.previewing() {
        typed(&mut h, vec![]);
        assert!(t.elapsed() < Duration::from_secs(20), "no preview asked");
    }
    // The preview is away: the window stays as it was, no progress dialog.
    typed(&mut h, vec![]);
    assert!(h.state().jobs.busy_frames > 0);
    let shapes = h.output().shapes.len();
    assert!(shapes > 100, "an empty window: {shapes} shapes");
    assert!(h.query_by_label("Stop").is_none(), "a panel");
    // Typed meanwhile: a value for the row the Tab went to.
    let there = h.ctx.memory(|m| m.focused());
    assert!(there.is_some() && there != focus);
    typed(&mut h, vec![key(egui::Key::Tab); tabs - 1]);
    typed(&mut h, vec![egui::Event::Text("7".into())]);
    typed(&mut h, vec![key(egui::Key::Tab)]);
    while h.state().jobs.busy() || h.state().session.preview_due() {
        typed(&mut h, vec![]);
        assert!(t.elapsed() < Duration::from_secs(20));
    }
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(5));
        typed(&mut h, vec![]);
    }
    let now = thickness(&h);
    let rows = h.state().session.dialog().unwrap();
    for typed in [4.0, 7.0] {
        assert!(
            rows.iter().any(|f| f.value == FieldValue::Length(typed)),
            "{typed} was lost: {rows:?}"
        );
    }
    assert_ne!(now, before);
}

fn button(at: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Runs frames, a few milliseconds apart, until `done` says so.
fn until(h: &mut H, what: &str, done: impl Fn(&H) -> bool) {
    let t = Instant::now();
    while !done(h) {
        assert!(t.elapsed() < Duration::from_secs(10), "waited for {what}");
        std::thread::sleep(Duration::from_millis(4));
        typed(h, vec![]);
    }
}

/// The dialog of Pad.1 with a preview under way that takes a minute.
fn slow_preview() -> (H, Vec<egui::Pos2>) {
    let mut h = harness_with(MemoryFiles::default());
    plate(&mut h.state_mut().session, 1);
    let pad = id_of(&h.state().session, "Pad.1");
    h.state_mut().session.activate(pad);
    h.run_steps(5);
    let mut spins: Vec<_> = h
        .get_all_by_role(egui::accesskit::Role::SpinButton)
        .map(|n| n.rect().center())
        .collect();
    spins.sort_by(|a, b| a.y.total_cmp(&b.y));
    worker(&mut h, 60_000);
    super::tests::click_at(&mut h, spins[0]);
    typed(
        &mut h,
        vec![egui::Event::Text("4".into()), key(egui::Key::Tab)],
    );
    until(&mut h, "a preview", |h| h.state().jobs.previewing());
    (h, spins)
}

fn holds(h: &H, value: f64) -> bool {
    let app = h.state();
    !app.jobs.busy()
        && (app.session.dialog())
            .is_some_and(|rows| rows.iter().any(|f| f.value == FieldValue::Length(value)))
}

#[test]
fn a_click_and_a_value_stop_the_preview_and_are_not_lost() {
    let (mut h, spins) = slow_preview();
    // A click into the second value, and what is typed there, all at once.
    typed(
        &mut h,
        vec![
            egui::Event::PointerMoved(spins[1]),
            button(spins[1], true),
            button(spins[1], false),
        ],
    );
    typed(
        &mut h,
        vec![egui::Event::Text("6".into()), key(egui::Key::Tab)],
    );
    until(&mut h, "both values", |h| holds(h, 4.0) && holds(h, 6.0));
    // The preview of the new values starts by itself.
    assert!(h.state().session.preview_due());
    until(&mut h, "the next preview", |h| h.state().jobs.previewing());
    // Cancel works at once too.
    let at = h.state().dialog_rect;
    assert!(at.is_positive());
    typed(&mut h, vec![key(egui::Key::Escape)]);
    until(&mut h, "the end of the dialog", |h| {
        !h.state().jobs.busy() && h.state().session.active_id().is_none()
    });
}

#[test]
fn ok_stops_the_preview_and_makes_the_feature() {
    let (mut h, _) = slow_preview();
    // Only the preview is slow from here on.
    h.state_mut().jobs.pace = None;
    typed(&mut h, vec![key(egui::Key::Enter)]);
    until(&mut h, "the feature", |h| {
        !h.state().jobs.busy() && h.state().session.active_id().is_none()
    });
    let s = &h.state().session;
    assert_eq!(s.error, None);
    let bounds = s.cx.build.shapes[0].mesh.bounds().unwrap();
    let thick = bounds.1.z - bounds.0.z;
    assert!((thick - 14.0).abs() < 1e-6, "{thick}");
}
