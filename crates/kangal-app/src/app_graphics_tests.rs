// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI test of Properties and the graphic properties: the window opened from
//! the tree's context menu, a colour chosen in the picker, a name typed, OK,
//! Cancel and the keyboard shortcut.

use super::chamfer_tests::block;
use super::tests::{harness, press};
use eframe::egui;
use egui_kittest::kittest::Queryable as _;

#[test]
fn properties_from_the_tree_context_menu_colours_and_renames_a_feature() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(30);
    // Nothing selected: greyed out, with a reason.
    {
        let s = &h.state().session;
        assert!(!s.enabled("object_properties"));
        assert!(s.disabled_reason("object_properties").is_some());
    }
    // Right-click the feature in the tree, then Properties.
    h.get_by_label("Pad.1").click_secondary();
    h.run_steps(3);
    press(&mut h, "Properties Alt+Enter");
    h.run_steps(3);
    assert_eq!(
        h.state().session.active_id(),
        Some("object_properties"),
        "{:?}",
        h.state().session.error
    );
    h.get_by_label("Feature Properties");
    h.get_by_label("Graphic");
    // The colour picker: the swatch opens it; pick the standard red.
    press(&mut h, "Fill colour: Pick a colour");
    h.run_steps(3);
    press(&mut h, "#DC2828");
    h.run_steps(4);
    let pad = h.state().session.cx.doc.state.features.last().unwrap().id;
    // Previewed, not stored yet.
    {
        let s = &h.state().session;
        assert!(s.cx.doc.state.graphics.is_empty());
        let shown = s.visible();
        assert!(shown
            .solid_looks
            .iter()
            .flatten()
            .all(|l| l.color == Some([220, 40, 40])));
    }
    // Cancel restores.
    press(&mut h, "Cancel");
    assert!(h.state().session.cx.doc.state.graphics.is_empty());
    // Again, then OK keeps it.
    h.get_by_label("Pad.1").click_secondary();
    h.run_steps(3);
    press(&mut h, "Properties Alt+Enter");
    press(&mut h, "Fill colour: Pick a colour");
    h.run_steps(3);
    press(&mut h, "#DC2828");
    h.run_steps(3);
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    assert_eq!(s.cx.doc.state.graphics.of(pad).fill, Some([220, 40, 40]));
    assert!(s.cx.doc.can_undo());
}

#[test]
fn alt_enter_opens_properties_and_enter_alone_closes_a_dialog() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    let pad = h.state().session.cx.doc.state.features.last().unwrap().id;
    h.state_mut().session.click(pad, false);
    h.run_steps(3);
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("object_properties"));
    // Enter alone is OK.
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None);
}

#[test]
fn a_sketch_goes_out_from_its_menu_and_the_status_bar_changes_the_units() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(30);
    h.get_by_label("Sketch.1").click_secondary();
    h.run_steps(3);
    press(&mut h, "Outline as DXF...");
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("outline_dxf"));
    press(&mut h, "Cancel");
    // A document that keeps its units shows them; the menu takes them away.
    let inch = Some(kangal_core::units::UnitSystem::Inch);
    assert!(h.state_mut().session.choose_units(inch));
    h.run_steps(3);
    let shown = |h: &egui_kittest::Harness<'_, super::App>| {
        let format = h.state().session.number_format();
        format.suffix(kangal_core::units::Quantity::Length)
    };
    assert_eq!(shown(&h), " in");
    let units = {
        let lang = h.state().session.lang;
        let format = h.state().session.number_format();
        let names = [format.length.name(), format.angle.name()].join("  ");
        kangal_core::i18n::tr(lang, "status_units_document").replace("{}", &names)
    };
    press(&mut h, &units);
    h.run_steps(3);
    press(&mut h, "Those of whoever opens it");
    h.run_steps(3);
    assert_eq!(h.state().session.cx.doc.units(), None);
    assert_eq!(shown(&h), " mm");
}
