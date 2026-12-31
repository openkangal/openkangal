// SPDX-License-Identifier: AGPL-3.0-or-later
//! Standard Parts in the window (docs/design/standard-parts.md section 6):
//! the search with its pictures, and a screw set put into a hole.

use super::super::assembly_tests;
use super::backgrounds::on_background;
use super::documents::harness_on;
use super::engineering::{click, face, ok, round, run};
use super::*;
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::options::Background;
use kangal_core::DVec2;

/// A plate of 60 by 40 with holes of 9 mm at `holes`, up from the plane
/// z = 0 or down from it.
fn drilled_plate(name: &str, thickness: f64, down: bool, holes: &[DVec2]) -> String {
    let v = DVec2::new;
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy: FeatureId = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let circles = holes.iter().map(|c| ("circle", *c, *c + v(4.5, 0.0)));
    let outline = ("rectangle", v(0.0, 0.0), v(60.0, 40.0));
    for (tool, a, b) in std::iter::once(outline).chain(circles) {
        assert!(s.run(tool));
        s.point(a, 0.0);
        s.point(b, 0.0);
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(thickness));
    s.set_field("f_reversed", FieldValue::Bool(down));
    s.ok();
    assert_eq!(s.error, None);
    s.saved(format!("/work/{name}.kpart"));
    s.document_text()
}

/// Two plates one on the other, the dialog of Standard Parts open.
fn plates_and_dialog() -> Harness<'static, App> {
    plates_with(&[DVec2::new(30.0, 20.0)])
}

pub(super) fn plates_with(holes: &[DVec2]) -> Harness<'static, App> {
    let files = MemoryFiles::default();
    for (name, thickness, down) in [("Cover", 10.0, false), ("Base", 12.0, true)] {
        let text = drilled_plate(name, thickness, down, holes);
        let path = format!("/work/{name}.kpart");
        files.files.borrow_mut().insert(path, text);
    }
    let mut h = harness_on(files.clone());
    assembly_tests::product_by_clicks(&mut h, &files, &["Cover", "Base"]);
    h.state_mut().session.click_empty();
    run(&mut h, "asm_standard_parts");
    h
}

pub(super) fn cover(h: &Harness<'static, App>) -> u64 {
    let s = &h.state().session;
    let product = s.active_document().expect("a product");
    s.components(product)[0].id
}

/// The search found the screws, dark and light.
#[test]
fn standard_parts_window() {
    let _gpu = gpu();
    let mut h = plates_and_dialog();
    let s = &mut h.state_mut().session;
    s.set_field_text("f_std_search", "M8x30 screw");
    snap(&mut h, "standard_parts_window");
    let interface = h.state_mut().session.interface_mut();
    assert!(interface.set("theme", &serde_json::json!("light")));
    on_background(&mut h, Background::Light);
    snap(&mut h, "standard_parts_window_light");
}

/// The kinds without a standard in the list, each with its picture, and the
/// values of one to change.
#[test]
fn standard_parts_without_a_standard() {
    let _gpu = gpu();
    let mut h = plates_and_dialog();
    for (search, picture) in [
        ("spacer", "standard_parts_spacers"),
        ("rivet", "standard_parts_rivets"),
        ("heat-set M3", "standard_parts_insert"),
        ("grommet", "standard_parts_grommet"),
    ] {
        let s = &mut h.state_mut().session;
        s.set_field_text("f_std_search", search);
        s.run("fit_all");
        snap(&mut h, picture);
    }
}

/// The preview of the set in the picked hole, then the parts themselves from
/// above and from below, where the nut is.
#[test]
fn a_screw_set_in_a_hole() {
    let _gpu = gpu();
    let mut h = plates_and_dialog();
    for key in ["f_stdp_washer", "f_stdp_nut"] {
        let s = &mut h.state_mut().session;
        s.set_field(key, FieldValue::Bool(true));
    }
    let hole = face(&h.state().session, cover(&h), round(4.5));
    click(&mut h, hole);
    h.state_mut().session.run("view_iso");
    h.state_mut().session.run("fit_all");
    snap(&mut h, "standard_parts_set_preview");
    ok(&mut h);
    h.state_mut().session.sync_products();
    h.state_mut().session.click_empty();
    let product = h.state().session.active_document().expect("a product");
    assert_eq!(h.state().session.components(product).len(), 2 + 4);
    h.state_mut().session.run("fit_all");
    snap(&mut h, "standard_parts_set_in_a_hole");
    let state = h.state_mut();
    let (right, up) = (
        kangal_core::DVec3::new(1.0, -1.0, 0.0),
        kangal_core::DVec3::new(-1.0, -1.0, 2.0),
    );
    state.viewport.look_for_tests(&state.session, right, up);
    snap(&mut h, "standard_parts_set_from_below");
}
