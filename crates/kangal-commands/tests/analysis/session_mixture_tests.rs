// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fibres in Resin and what Cell Constants gained with it, in the window
//! (docs/design/mixtures.md, docs/design/even-cell.md).

use crate::analysis::{FormCell, FormValues};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, Made};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::fatigue_tests::{edit, material};
use crate::results_tests::set_choice;
use crate::rings::{number, solved};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

fn of(v: &FormValues, id: &str) -> f64 {
    v.numbers[id][0]
}

/// A Fibres in Resin case of a bar of `resin`, 20 % of glass in it.
fn mixture(resin: &str) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    material(&mut ws, resin);
    assert!(begin_study(&mut ws, "ana_case_mixture"));
    ws.ok();
    accepted(&ws);
    ws
}

/// Compute is refused: the case has no result.
fn refused(ws: &mut Workspace) {
    assert!(ws.run("ana_compute"));
    ws.ok();
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
}

#[test]
fn a_filled_plastic_is_stiffer_along_its_fibres() {
    let mut ws = mixture("PA6");
    let own = ws.cx.library.find("PA6").unwrap().young_modulus;
    let v = solved(&mut ws);
    let [x, y, z] = ["young_x", "young_y", "young_z"].map(|id| of(&v, id));
    assert!(
        x > 2.0 * y && (y / z - 1.0).abs() < 1e-9 && y > own,
        "{x} {y}"
    );
    assert!(of(&v, "growth_x") < 0.5 * of(&v, "growth_y"));
    edit(&mut ws);
    set_choice(&mut ws, "f_ana_mixture_lie", "ana_mixture_every_way");
    set_choice(&mut ws, "f_ana_mixture_share_by", "ana_mixture_by_mass");
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    assert!(of(&v, "share") < 12.0, "by volume it is less");
    assert!((of(&v, "young_x") / of(&v, "young_z") - 1.0).abs() < 1e-9);

    assert!(ws.run("ana_cell_material"));
    ws.set_field_text("f_ana_cell_name", "Filled");
    ws.ok();
    accepted(&ws);
    let made = ws.cx.library.find("Filled").unwrap();
    assert!((made.young_modulus / of(&v, "young_x") - 1.0).abs() < 1e-9);
    let grows = 1e6 * made.thermal_expansion;
    assert!((grows / of(&v, "growth_x") - 1.0).abs() < 1e-6, "{grows}");
}

/// Two crossed layers bow like a bimetal, three alike on both sides do not.
#[test]
fn unlike_layers_bow() {
    let mut ws = mixture("PA6");
    assert!(ws.run("ana_mixture_layers"));
    ws.set_field_text("f_ana_mixture_layers_rows", "1 100 0; 1 0 100");
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let [x, y] = ["bow_x", "bow_y"].map(|id| of(&v, id));
    assert!(x > 1.0 && (x / y - 1.0).abs() < 1e-6, "{x} {y}");
    let shrinks = of(&v, "shrinks_x");
    assert!(shrinks > 0.0 && (shrinks / of(&v, "shrinks_y") - 1.0).abs() < 1e-6);

    // Cloth takes no such table.
    edit(&mut ws);
    set_choice(&mut ws, "f_ana_mixture_what", "ana_mixture_cloth");
    ws.ok();
    accepted(&ws);
    refused(&mut ws);
}

#[test]
fn cloth_is_softer_when_its_threads_wave() {
    let mut ws = mixture("PA6");
    edit(&mut ws);
    set_choice(&mut ws, "f_ana_mixture_what", "ana_mixture_cloth");
    set_choice(&mut ws, "f_ana_mixture_fibre", "ana_mixture_carbon");
    number(&mut ws, "f_ana_mixture_share", 50.0);
    number(&mut ws, "f_ana_mixture_wave", 0.05);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let rows = &v.tables["constants"];
    let young = |n: usize| match rows[n][2] {
        FormCell::Number(e) => e,
        _ => panic!("a modulus"),
    };
    assert_eq!(rows.len(), 2);
    assert!(young(0) < 0.9 * young(1), "{} {}", young(0), young(1));
    assert!(
        !v.numbers.contains_key("growth_x"),
        "that of carbon is not known"
    );
    // More fibre than the bundles hold.
    edit(&mut ws);
    number(&mut ws, "f_ana_mixture_share", 80.0);
    ws.ok();
    refused(&mut ws);
}

/// A steel without directions has no crystal to turn round.
#[test]
fn grains_need_a_crystal() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_mixture"));
    set_choice(&mut ws, "f_ana_mixture_what", "ana_mixture_grains");
    ws.ok();
    accepted(&ws);
    refused(&mut ws);
}

/// Balls of the steel of the part in a resin, and the waves of a grid.
#[test]
fn a_cell_by_chance_and_its_waves() {
    let whole = |value| FieldValue::Integer {
        value,
        min: 0,
        max: 100_000,
    };
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_cell"));
    set_choice(&mut ws, "f_ana_cell_kind", "ana_cell_balls");
    ws.set_field("f_ana_cell_pieces", whole(6));
    ws.set_field("f_ana_cell_voxels", whole(16));
    ws.ok();
    accepted(&ws);
    // Nothing holds the balls.
    refused(&mut ws);
    edit(&mut ws);
    ws.set_field("f_ana_cell_filler", FieldValue::Number(3000.0));
    number(&mut ws, "f_ana_cell_filler_poisson", 0.35);
    number(&mut ws, "f_ana_cell_filler_growth", 80.0);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    assert!((of(&v, "share") - 20.0).abs() < 2.0);
    assert!(of(&v, "young_x") > 3500.0 && v.numbers.contains_key("doubt"));
    let grows = of(&v, "growth_x");
    assert!(grows > 40.0 && grows < 75.0, "{grows}");

    edit(&mut ws);
    set_choice(&mut ws, "f_ana_cell_kind", "ana_fill_cubic");
    ws.set_field("f_ana_cell_filler", FieldValue::Number(0.0));
    ws.set_field("f_ana_cell_range", FieldValue::Bool(false));
    ws.set_field("f_ana_cell_bands", FieldValue::Bool(true));
    ws.set_field("f_ana_cell_curves", whole(3));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let curves = &v.charts["waves"];
    assert_eq!(curves.len(), 3);
    // It begins with a block that moves as a whole.
    assert!(curves
        .iter()
        .all(|c| c.1[0][1] < 100.0 && c.1[3][1] > 1000.0));
}
