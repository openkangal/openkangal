// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dialogs, selection and clipboard through the window: view buttons pressed
//! while a dialog is open, Ctrl+click in the view, the tree and a dialog's box,
//! Ctrl+C / Ctrl+V as the desktop window system reports them, the command
//! search and the Circular Pattern dialog's footer.

use super::chamfer_tests::block;
use super::tests::{click_at, harness, press};
use super::tree_ops_tests::block_with_two_pockets;
use super::App;
use eframe::egui::{self, Key, Modifiers};
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::{FieldValue, Pick, SelItem};
use kangal_core::doc::{FeatureId, FeatureKind};
use kangal_core::DVec3;

type H = Harness<'static, App>;

fn id_of(h: &H, name: &str) -> FeatureId {
    h.state()
        .session
        .cx
        .doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

fn fillet_objects(h: &H) -> Option<Pick> {
    let rows = h.state().session.dialog().expect("the dialog is open");
    match rows.iter().find(|f| f.key == "f_fillet_objects")?.value {
        FieldValue::Slot { filled, .. } => filled,
        _ => None,
    }
}

/// A click at `pos` with Ctrl held, as a quick hand (or a slow frame)
/// delivers it: the button events carry Ctrl, but Ctrl is up again by the
/// end of the frame, so the frame's own modifier state has no Ctrl.
fn ctrl_click_at(h: &mut H, pos: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::COMMAND,
    };
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    h.event(button(true));
    h.run_steps(1);
    h.event(button(false));
    h.run_steps(2);
}

fn click_model(h: &mut H, p: DVec3, ctrl: bool) {
    // Half a second after the click before: not a double-click.
    h.run_steps(30);
    let pos = h.state().viewport.screen_of(p);
    assert!(
        h.state().viewport.rect().contains(pos),
        "{p} is off the view"
    );
    if ctrl {
        ctrl_click_at(h, pos);
    } else {
        click_at(h, pos);
    }
}

/// Edge Fillet with an edge picked; the Back, Isometric and Fit All In buttons
/// turn the view and the dialog stays with its edge; a second edge picked after
/// them is added; OK fillets both.
#[test]
fn view_buttons_keep_the_edge_fillet_dialog_and_its_edges() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(60);
    press(&mut h, "Edge Fillet");
    click_model(&mut h, DVec3::new(40.0, 10.0, 10.0), false);
    let one = fillet_objects(&h);
    assert!(one.is_some(), "one edge picked");
    for view in ["Back View", "Isometric View", "Fit All In"] {
        press(&mut h, view);
        h.run_steps(30);
        assert_eq!(
            h.state().session.active_id(),
            Some("edge_fillet"),
            "{view} closed the dialog"
        );
        h.get_by_label("Edge Fillet Definition");
        assert_eq!(fillet_objects(&h), one, "{view} lost the edge");
    }
    click_model(&mut h, DVec3::new(20.0, 20.0, 10.0), false);
    assert_eq!(fillet_objects(&h), Some(Pick::Several(2)));
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    let FeatureKind::EdgeFillet(f) = &s.cx.doc.state.features.last().unwrap().kind else {
        panic!("not an edge fillet")
    };
    assert_eq!(f.objects.len(), 2);
}

/// Bottom View found with the command search (Ctrl+K, typed, Enter) while
/// Pocket is open turns the view and keeps Pocket.
#[test]
fn a_view_from_the_command_search_keeps_the_pocket_dialog() {
    let mut h = harness();
    block_with_two_pockets(&mut h.state_mut().session);
    h.run_steps(10);
    press(&mut h, "Pocket");
    assert_eq!(h.state().session.active_id(), Some("pocket"));
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text("Bottom View".into()));
    h.run_steps(3);
    h.state_mut().session.cx.view_requests.clear();
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("pocket"));
    h.get_by_label("Pocket Definition");
}

/// Ctrl+click on a second face in the view adds it to the selection (and a
/// third Ctrl+click on it takes it out again), even when Ctrl is up again by
/// the end of the frame.
#[test]
fn ctrl_click_in_the_view_adds_to_the_selection() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(60);
    // The top face, then the side face at x = 40 with Ctrl.
    click_model(&mut h, DVec3::new(20.0, 10.0, 10.0), false);
    assert_eq!(h.state().session.cx.selection.len(), 1);
    let top = h.state().session.cx.selection[0].clone();
    click_model(&mut h, DVec3::new(40.0, 10.0, 5.0), true);
    let selection = h.state().session.cx.selection.clone();
    assert_eq!(selection.len(), 2, "{selection:?}");
    assert_eq!(selection[0], top);
    assert!(matches!(selection[1], SelItem::Sub { .. }));
    // Ctrl+click on a selected face takes it out.
    click_model(&mut h, DVec3::new(20.0, 10.0, 10.0), true);
    assert_eq!(h.state().session.cx.selection, vec![selection[1].clone()]);
    // A plain click replaces.
    click_model(&mut h, DVec3::new(20.0, 10.0, 10.0), false);
    assert_eq!(h.state().session.cx.selection, vec![top]);
}

/// In the tree, Ctrl+click on a second row adds its feature.
#[test]
fn ctrl_click_in_the_tree_adds_to_the_selection() {
    let mut h = harness();
    block_with_two_pockets(&mut h.state_mut().session);
    h.run_steps(10);
    let row = |h: &H, name: &str| h.get_by_label(name).rect().center();
    let p1 = row(&h, "Pocket.1");
    click_at(&mut h, p1);
    let p2 = row(&h, "Pocket.2");
    ctrl_click_at(&mut h, p2);
    let (a, b) = (id_of(&h, "Pocket.1"), id_of(&h, "Pocket.2"));
    assert_eq!(
        h.state().session.cx.selection,
        vec![SelItem::Feature(a), SelItem::Feature(b)]
    );
    ctrl_click_at(&mut h, p1);
    assert_eq!(h.state().session.cx.selection, vec![SelItem::Feature(b)]);
}

/// In a dialog's box that takes several objects, Ctrl+click on a second edge
/// adds it to Edge Fillet's edges, like a plain click.
#[test]
fn ctrl_click_adds_an_edge_to_the_fillet_box() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(60);
    press(&mut h, "Edge Fillet");
    click_model(&mut h, DVec3::new(40.0, 10.0, 10.0), false);
    click_model(&mut h, DVec3::new(20.0, 20.0, 10.0), true);
    assert_eq!(fillet_objects(&h), Some(Pick::Several(2)));
    click_model(&mut h, DVec3::new(40.0, 20.0, 5.0), true);
    assert_eq!(fillet_objects(&h), Some(Pick::Several(3)));
    // Ctrl+click on a picked edge takes it out, as a plain click does.
    click_model(&mut h, DVec3::new(20.0, 20.0, 10.0), true);
    assert_eq!(fillet_objects(&h), Some(Pick::Several(2)));
}

/// The bodies of the part.
fn bodies(h: &H) -> usize {
    h.state()
        .session
        .cx
        .doc
        .state
        .features
        .iter()
        .filter(|f| matches!(f.kind, FeatureKind::Body))
        .count()
}

/// Ctrl+C on a body selected in the tree and Ctrl+V paste a copy of it. The
/// desktop window system reports these keys as clipboard events, not key
/// presses, and reports Ctrl+V only when the system clipboard holds something:
/// Copy puts the copied names there.
#[test]
fn ctrl_c_and_ctrl_v_copy_and_paste_a_body() {
    let mut h = harness();
    block_with_two_pockets(&mut h.state_mut().session);
    h.run_steps(10);
    let body = h.get_by_label("PartBody").rect().center();
    click_at(&mut h, body);
    assert_eq!(
        h.state().session.cx.selection,
        vec![SelItem::Feature(id_of(&h, "PartBody"))]
    );
    h.event(egui::Event::Copy);
    h.run_steps(1);
    let copied: Vec<String> = h
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(copied.len(), 1, "on the system clipboard");
    // The names first (what other programs show), then the clipboard for
    // another OpenKangal window.
    assert!(
        copied[0].starts_with("PartBody\n"),
        "{}",
        &copied[0][..40.min(copied[0].len())]
    );
    assert!(kangal_core::tree_ops::Clipboard::from_text(&copied[0]).is_some());
    h.run_steps(2);
    assert!(h.state().session.enabled("paste"), "copied");
    let before = bodies(&h);
    h.event(egui::Event::Paste("PartBody".into()));
    h.run_steps(3);
    assert_eq!(bodies(&h), before + 1, "a pasted body");
    assert!(h.state().session.cx.build.errors.is_empty());
}

/// A browser reports Ctrl+V as a key press and as a paste event in the same
/// frame: one Ctrl+V. (The harness delivers one event per frame, so this is
/// checked on a bare context.)
#[test]
fn a_key_and_its_clipboard_event_in_one_frame_are_one_shortcut() {
    let ctx = egui::Context::default();
    let raw = egui::RawInput {
        events: vec![
            egui::Event::Key {
                key: Key::V,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            },
            egui::Event::Paste("PartBody".into()),
            egui::Event::Copy,
        ],
        ..Default::default()
    };
    ctx.begin_pass(raw);
    let got = super::shortcut_keys::pressed(&ctx);
    let ctrl = |key| {
        let key = kangal_core::shortcuts::Stroke::from_key(true, false, false, key);
        (key.unwrap(), false)
    };
    assert_eq!(got, vec![ctrl("V"), ctrl("C")]);
}

/// "Symmetry" typed into the command search in Part Design and Enter starts
/// Part Design's Symmetry, not the Sketcher's.
#[test]
fn enter_in_the_search_starts_the_tool_of_the_workbench() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(10);
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text("Symmetry".into()));
    h.run_steps(3);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("part_symmetry"));
}

/// The Circular Pattern dialog keeps its OK button where it was when a mode
/// with fewer rows (Complete crown) is chosen, and when the mode goes back.
#[test]
fn the_circular_pattern_ok_button_stays_when_the_mode_changes() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(10);
    press(&mut h, "Circular Pattern");
    h.run_steps(5);
    let ok = |h: &H| h.get_by_label("OK").rect();
    let first = ok(&h);
    let mode = |h: &H| {
        h.state()
            .session
            .dialog()
            .unwrap()
            .into_iter()
            .find(|f| f.key == "f_cp_mode")
            .unwrap()
            .value
    };
    let FieldValue::Choice { options, selected } = mode(&h) else {
        panic!("a choice")
    };
    let crown = options
        .iter()
        .position(|o| *o == "cp_mode_complete_crown")
        .unwrap();
    let rows = |h: &H| h.state().session.dialog().unwrap().len();
    let before = rows(&h);
    for to in [crown, selected] {
        h.state_mut().session.set_field(
            "f_cp_mode",
            FieldValue::Choice {
                options,
                selected: to,
            },
        );
        h.run_steps(5);
        assert_eq!(ok(&h), first, "OK moved for mode {}", options[to]);
        if to == crown {
            assert!(rows(&h) < before, "the crown mode has fewer rows");
        }
    }
}
