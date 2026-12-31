// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steel bars of 20 by 10 for the tests of several bodies: a cantilever of
//! 120 mm in one piece, of two bodies in one part, or of two components.

use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{pad, product_of, rectangle};
use crate::common::studies::begin_with_static_case;
use crate::product::ComponentId;
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

pub(super) const LENGTH: f64 = 120.0;

fn bar(s: &mut Session, from: f64, to: f64) {
    let corners = [DVec2::new(from, 0.0), DVec2::new(to, 20.0)];
    pad(s, false, rectangle(corners[0], corners[1]), 10.0);
}

pub(super) fn half(s: &mut Session) {
    bar(s, 0.0, LENGTH / 2.0);
    steel(s);
}

/// A part with the bar as one body, or as two that touch.
pub(super) fn part(bodies: usize) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let step = LENGTH / bodies as f64;
    for i in 0..bodies {
        if i > 0 {
            ws.click_empty();
            assert!(ws.run("insert_body"));
        }
        bar(&mut ws, step * i as f64, step * (i + 1) as f64);
    }
    steel(&mut ws);
    ws
}

/// A product of two halves.
pub(super) fn product() -> (Workspace, Vec<ComponentId>) {
    let half_file = "/work/parts/Half.kpart";
    product_of(
        &[("Half", half)],
        &[half_file, half_file],
        &[DVec3::ZERO, DVec3::X * (LENGTH / 2.0)],
    )
}

#[derive(Clone, Copy)]
pub(super) enum Made {
    OneBody,
    TwoBodies,
    TwoComponents,
}

/// An analysis of the bar, elements of 8 mm.
pub(super) fn analysis_of(made: Made) -> Workspace {
    let mut ws = match made {
        Made::OneBody => part(1),
        Made::TwoBodies => part(2),
        Made::TwoComponents => product().0,
    };
    analyse(&mut ws);
    ws
}

/// New Analysis of the active document, elements of 8 mm.
pub(super) fn analyse(ws: &mut Workspace) {
    analyse_joined(ws, true);
}

/// The same; `join`: are bodies that touch connected?
pub(super) fn analyse_joined(ws: &mut Workspace, join: bool) {
    assert!(ws.run("new_analysis"));
    if !join {
        ws.set_field("f_ana_join", FieldValue::Bool(false));
    }
    begin_with_static_case(ws);
    accepted(ws);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(8.0));
    ws.ok();
    accepted(ws);
}

/// Clamps the end at x = 0.
pub(super) fn clamp(ws: &mut Workspace) {
    assert!(ws.run("ana_clamp"));
    click_at(ws, DVec3::new(0.0, 10.0, 5.0), -DVec3::X);
    ws.ok();
    accepted(ws);
}

/// `force` N against the free end, along the bar.
pub(super) fn press(ws: &mut Workspace, force: f64) {
    assert!(ws.run("ana_force"));
    click_at(ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    ws.set_field("f_ana_force_x", FieldValue::Number(-force));
    ws.ok();
    accepted(ws);
}

/// `force` N down at the free end.
pub(super) fn push_down(ws: &mut Workspace, force: f64) {
    assert!(ws.run("ana_force"));
    click_at(ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    ws.set_field("f_ana_force_z", FieldValue::Number(-force));
    ws.ok();
    accepted(ws);
}

/// A click on row `row` of the list `key` of the dialog.
pub(super) fn choose_row(ws: &mut Workspace, key: &'static str, row: usize) {
    let rows = ws.list_rows(key).len();
    assert!(row < rows, "{key} has {rows} rows");
    ws.set_field(
        key,
        FieldValue::List {
            rows,
            selected: Some(row),
        },
    );
}

/// Gives the first body, for all studies, its material with `change`.
pub(super) fn change_material(ws: &mut Workspace, change: impl Fn(&mut kangal_matdata::Material)) {
    use crate::analysis_bodies::{is_structure, material_of_body};
    if !is_structure(ws.cx.doc.analysis().unwrap()) {
        assert!(ws.run("ana_bodies"));
        ws.ok();
        accepted(ws);
    }
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let own = material_of_body(a, &a.studies[0], source, &a.bodies[0]).unwrap();
    let mut data = own.full_data();
    change(&mut data);
    let material = crate::material::Material::from_data(&data);
    let a = ws.cx.doc.analysis_mut().unwrap();
    let id = a.new_id();
    a.materials
        .push(crate::analysis::OwnMaterial { id, material });
    a.bodies[0].material = Some(id);
}
