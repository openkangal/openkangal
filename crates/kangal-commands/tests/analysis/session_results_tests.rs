// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is looked at after a computation (docs/design/
//! analysis-results-kept.md), as a user works, on the bracket of
//! session_static_case_tests.rs: the table of modes and their movement,
//! pictures, points and paths that stay in the tree, two cases compared,
//! and the report.

use super::bolted_joint::{bolted_analysis, click_at, hold_and_load};
use super::static_case_tests::{
    accepted, bracket_and_analysis, click_faces, plate_top, set_up, solve, tree_row,
};
use super::studies_tests::choose;
use crate::analysis::{AgainstHow, Course, KeptResult, Shown};
use crate::command::{Field, FieldValue, FileRequest};
use crate::common::studies::begin_study;
use crate::workspace::Workspace;
use glam::DVec3;

fn field(ws: &Workspace, key: &str) -> Field {
    let all = ws.dialog().expect("a dialog");
    let found = all.iter().find(|f| f.key == key);
    *found.unwrap_or_else(|| panic!("no {key}"))
}

/// Chooses `option` (a text key) in row `key`.
pub(super) fn set_choice(ws: &mut Workspace, key: &'static str, option: &str) {
    let FieldValue::Choice { options, .. } = field(ws, key).value else {
        panic!("{key} is no choice");
    };
    let selected = options.iter().position(|o| *o == option);
    let selected = selected.unwrap_or_else(|| panic!("no {option} in {key}"));
    ws.set_field(key, FieldValue::Choice { options, selected });
}

/// The rows of a table as cells.
pub(super) fn cells(ws: &Workspace, key: &str) -> Vec<Vec<String>> {
    let rows = ws.list_rows(key);
    let split = |t: &str| t.split('\t').map(str::to_owned).collect();
    rows.iter()
        .map(|r| split(r.text.as_deref().unwrap_or("")))
        .collect()
}

/// The first number in `text`.
pub(super) fn number(text: &str) -> f64 {
    let mut words = text.split_whitespace();
    let found = words.find_map(|w| w.trim_end_matches('%').parse().ok());
    found.unwrap_or_else(|| panic!("{text:?}"))
}

/// What the open dialog says under its rows.
fn notes(ws: &Workspace) -> Vec<&'static str> {
    let all = ws.dialog().expect("a dialog").into_iter();
    all.filter_map(|f| match f.value {
        FieldValue::Info(note) if f.key == "f_ana_note" => Some(note),
        _ => None,
    })
    .collect()
}

/// The area of the picture that lies on the plane `y`.
fn section(ws: &Workspace, y: f64) -> f64 {
    let on = |t: &[DVec3; 3]| t.iter().all(|p| (p.y - y).abs() < 1e-6);
    let all = ws.overlay().shaded;
    let triangles = all.iter().map(|t| t.0).filter(on);
    triangles
        .map(|[a, b, c]| (b - a).cross(c - a).length() / 2.0)
        .sum()
}

/// The report on all studies.
pub(super) fn report(ws: &mut Workspace) -> String {
    assert!(ws.run("ana_report"));
    ws.ok();
    accepted(ws);
    let Some(FileRequest::Export { bytes, .. }) = ws.take_file_request() else {
        panic!("no report");
    };
    String::from_utf8(bytes).unwrap()
}

fn whole(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 0,
        max: 1000,
    }
}

#[test]
fn the_modes_stand_in_a_table_and_move() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    assert!(begin_study(&mut ws, "ana_case_frequency"));
    ws.set_field("f_ana_modes", whole(6));
    choose(&mut ws, "f_ana_copy", "Static.1");
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.active_id(), Some("ana_results"));
    choose(&mut ws, "f_ana_cases", "Natural Frequencies.1");
    let heads = ws.list_columns("f_ana_mode");
    assert_eq!(heads.len(), 9, "{heads:?}");
    let table = cells(&ws, "f_ana_mode");
    assert_eq!(table.len(), 7, "six modes and their sum");
    let periods = cells(&ws, "f_ana_effective_mass");
    for (row, own) in table[..6].iter().zip(&periods) {
        let (hz, s) = (number(&row[1]), number(&own[1]));
        assert!((hz * s - 1.0).abs() < 0.02, "{row:?} {own:?}");
        assert!(!row[2].is_empty());
    }
    // The sum adds the shares, none of which can pass the whole.
    for c in 3..9 {
        let sum: f64 = table[..6].iter().map(|r| number(&r[c])).sum();
        assert!((sum - number(&table[6][c])).abs() < 0.35, "column {c}");
        assert!(sum <= 100.5, "column {c}: {sum}");
    }

    // Another row shows another shape; Play moves it without new colours.
    let still = |ws: &Workspace| ws.preview.as_ref().unwrap().tris[0].p;
    let first = still(&ws);
    ws.set_field(
        "f_ana_mode",
        FieldValue::List {
            rows: 7,
            selected: Some(2),
        },
    );
    let third = still(&ws);
    assert_ne!(first, third);
    ws.press("f_ana_play");
    ws.tick(0.4);
    let moved = still(&ws);
    assert_ne!(third, moved);
    ws.press("f_ana_pause");
    ws.tick(0.4);
    assert_eq!(still(&ws), moved);
    ws.cancel();
}

#[test]
fn pictures_stay_in_the_tree_and_go_into_the_report() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    solve(&mut ws);
    let stated = {
        let a = ws.cx.doc.analysis().unwrap();
        let s = a.studies[0].solution.as_ref().unwrap();
        s.as_static().unwrap().max_von_mises
    };

    assert!(ws.run("ana_results"));
    let legend = ws.overlay().legend.expect("a scale");
    assert_eq!(legend.labels.len(), 9);
    ws.set_field("f_ana_extremes", FieldValue::Bool(true));
    let labels = ws.overlay().labels;
    assert_eq!(labels.len(), 2);
    let largest = labels.iter().map(|l| number(&l.1)).fold(0.0, f64::max);
    assert!(
        (largest - stated).abs() < 0.01 * stated,
        "{largest} {stated}"
    );
    // Bands, and only what is above half of the largest stress.
    set_choice(&mut ws, "f_ana_colours", "ana_in_bands");
    ws.set_field("f_ana_bands", whole(5));
    let whole_part = ws.overlay().shaded.len();
    set_choice(&mut ws, "f_ana_beyond", "ana_above");
    ws.set_field("f_ana_limit", FieldValue::Number(stated / 2.0));
    let shown = ws.overlay();
    assert_eq!(shown.legend.as_ref().unwrap().bands.len(), 5);
    assert!(!shown.shaded.is_empty() && shown.shaded.len() < whole_part);
    ws.press("f_ana_keep");
    assert_eq!(ws.error, None);
    ws.ok();
    assert_eq!(tree_row(&ws, "Picture.1").icon, "ana_results");

    // Definition opens it as it was; the change is one undo step.
    let item = tree_row(&ws, "Picture.1").item.unwrap();
    ws.click(item, false);
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.field_text("f_ana_picture_name"), "Picture.1");
    assert_eq!(field(&ws, "f_ana_bands").value, {
        let [min, max] = crate::analysis::Colours::BANDS.map(i64::from);
        FieldValue::Integer { value: 5, min, max }
    });
    set_choice(&mut ws, "f_ana_show", "ana_show_safety");
    ws.set_field_text("f_ana_picture_name", "Safety of the wall");
    ws.ok();
    accepted(&ws);
    tree_row(&ws, "Safety of the wall");

    let page = report(&mut ws);
    assert!(page.contains("Safety of the wall"));
    // What holds it, what loads it, and the one kept picture.
    assert_eq!(page.matches("data:image/png;base64,").count(), 3);
    assert!(!page.contains("ana_"), "every text key has a text");

    assert!(ws.run("undo"));
    tree_row(&ws, "Picture.1");
}

#[test]
fn values_at_points_and_along_a_path_are_read_again_after_compute() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    solve(&mut ws);

    assert!(ws.run("ana_points"));
    set_choice(&mut ws, "f_ana_show", "ana_show_displacement");
    let far = [58.0, 25.0, 4.0];
    let xyz = ["f_ana_read_x", "f_ana_read_y", "f_ana_read_z"];
    for (key, v) in xyz.into_iter().zip(far) {
        ws.set_field(key, FieldValue::Length(v));
    }
    ws.press("f_ana_point_add");
    ws.set_field("f_ana_read_z", FieldValue::Length(500.0));
    ws.press("f_ana_point_add");
    let table = cells(&ws, "f_ana_points");
    let before = number(&table[0][1]);
    assert!(before > 0.0);
    assert_eq!(table[1][1], "-", "outside the part");
    ws.press("f_ana_probes_save");
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = ws.take_file_request()
    else {
        panic!("no table");
    };
    assert_eq!(extension, "csv");
    assert_eq!(String::from_utf8(bytes).unwrap().lines().count(), 3);
    ws.ok();
    accepted(&ws);

    // Through the plate, from its bottom to its top.
    assert!(ws.run("ana_path"));
    set_choice(&mut ws, "f_ana_show", "ana_show_xx");
    let ends = [
        ("f_ana_from_x", 30.0),
        ("f_ana_from_y", 25.0),
        ("f_ana_from_z", 0.0),
        ("f_ana_end_x", 30.0),
        ("f_ana_end_y", 25.0),
        ("f_ana_end_z", 8.0),
    ];
    for (key, v) in ends {
        ws.set_field(key, FieldValue::Length(v));
    }
    ws.set_field("f_ana_path_split", FieldValue::Bool(true));
    let parts = cells(&ws, "f_ana_path_parts");
    // The plate is a cantilever under 0.5 MPa: 0.5 (60 - x)^2 / 2 per mm of
    // width over 8^2 / 6 at x = 30, tension on top.
    let beam = 0.5 * 30.0 * 30.0 / 2.0 / (64.0 / 6.0);
    let bending = number(&parts[1][2]);
    assert!((bending - beam).abs() < 0.05 * beam, "{bending} {beam}");
    // Nothing pulls the free end, so the membrane stress adds up to nothing
    // over the width. On one line it need not: the wall hangs on two holes.
    let gauss = [
        (0.046_910, 0.118_463),
        (0.230_765, 0.239_314),
        (0.5, 0.284_444),
        (0.769_235, 0.239_314),
        (0.953_090, 0.118_463),
    ];
    let mut pull = 0.0;
    for (at, weight) in gauss {
        for key in ["f_ana_from_y", "f_ana_end_y"] {
            ws.set_field(key, FieldValue::Length(50.0 * at));
        }
        pull += weight * number(&cells(&ws, "f_ana_path_parts")[0][1]);
    }
    assert!(pull.abs() < 0.02 * beam, "{pull} {beam}");
    let chart = ws.chart("f_ana_path_chart");
    assert_eq!(chart.series.len(), 3);
    assert_eq!(chart.series[0].points.len(), 41);
    ws.ok();
    accepted(&ws);

    let a = ws.cx.doc.analysis().unwrap();
    let kept = &a.studies[0].kept;
    assert!(matches!(&kept[0].what, KeptResult::Points(p) if p.at.len() == 2));
    assert!(matches!(&kept[1].what, KeptResult::Path(p)
        if p.split && p.shown == Shown::Stress(0) && matches!(p.course, Course::Points(_))));

    // Twice the load: the same point moves twice as far. Until Compute no
    // value is shown.
    let load = tree_row(&ws, "Pressure.1").item.unwrap();
    ws.click(load, false);
    assert!(ws.run("ana_edit"));
    ws.set_field("f_ana_pressure", FieldValue::Number(1.0));
    ws.ok();
    accepted(&ws);
    ws.run("ana_points");
    assert_eq!(ws.active_id(), None, "no value that is up to date");
    assert_eq!(ws.notice, Some("err_ana_no_result"));
    let stale = report(&mut ws);
    assert!(!stale.contains("Points.1") && stale.contains("note critical"));
    solve(&mut ws);
    let points = tree_row(&ws, "Points.1").item.unwrap();
    ws.click(points, false);
    assert!(ws.run("ana_edit"));
    let after = number(&cells(&ws, "f_ana_points")[0][1]);
    assert!(
        (after - 2.0 * before).abs() < 0.01 * after,
        "{before} {after}"
    );
    ws.cancel();
    let page = report(&mut ws);
    assert!(page.contains("Points.1") && page.contains("Membrane and bending"));
}

#[test]
fn two_cases_are_compared_in_one_picture() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    assert!(begin_study(&mut ws, "ana_case_static"));
    choose(&mut ws, "f_ana_copy", "Static.1");
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_force"));
    let top = plate_top(&ws);
    click_faces(&mut ws, &[top]);
    ws.set_field("f_ana_force_z", FieldValue::Number(-300.0));
    ws.ok();
    accepted(&ws);
    solve(&mut ws);

    assert!(ws.run("ana_results"));
    choose(&mut ws, "f_ana_cases", "Static.1");
    let size = |ws: &Workspace| {
        let (lo, hi) = ws.preview.as_ref().unwrap().bounds().unwrap();
        hi - lo
    };
    let (one, own) = (size(&ws), ws.overlay().legend.unwrap());
    choose(&mut ws, "f_ana_compare", "Static.2");
    let both: DVec3 = size(&ws);
    assert!(both.max_element() > 1.9 * one.min_element());
    // The other one is loaded more, so the common scale reaches further.
    let common = ws.overlay().legend.unwrap();
    assert!(number(&common.labels[8]) > number(&own.labels[8]));

    set_choice(&mut ws, "f_ana_compare_as", "ana_difference");
    assert!((size(&ws) - one).length() < 0.1 * one.length());
    let less = ws.overlay().legend.unwrap();
    assert!(number(&less.labels[0]) < 0.0, "{less:?}");
    ws.press("f_ana_keep");
    ws.cancel();
    let a = ws.cx.doc.analysis().unwrap();
    let kept = a.studies[0].pictures().next().unwrap().1;
    assert_eq!(kept.against.unwrap().how, AgainstHow::Difference);
}

#[test]
fn the_report_has_the_sections_chosen_and_a_conclusion() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    solve(&mut ws);
    assert!(ws.run("ana_report"));
    ws.set_field_text("f_ana_rep_title", "Bracket <A>");
    ws.set_field_text("f_ana_rep_author", "R. Tester");
    ws.set_field_text("f_ana_rep_notes", "First try.");
    ws.set_field("f_ana_target", FieldValue::Number(1000.0));
    choose(&mut ws, "f_ana_rep_sections", "Mesh");
    ws.press("f_ana_rep_in_out");
    choose(&mut ws, "f_ana_rep_sections", "Forces");
    for _ in 0..6 {
        ws.press("f_ana_rep_up");
    }
    ws.ok();
    accepted(&ws);
    ws.take_file_request();
    // The next one is the same without a word.
    let page = report(&mut ws);
    for text in [
        "Bracket &lt;A&gt;",
        "R. Tester",
        "First try.",
        "is below the 1000",
    ] {
        assert!(page.contains(text), "{text}");
    }
    assert!(!page.contains("id=\"section-mesh\""));
    let at = |id: &str| page.find(&format!("id=\"section-{id}\"")).expect(id);
    assert!(at("forces") < at("materials") && at("materials") < at("loads"));
    assert!(page.contains("The loads and the reactions differ by"));
    assert!(!page.contains("https:") && !page.contains("src=\"http"));
}

#[test]
fn a_bolted_joint_is_read_body_by_body() {
    let mut ws = bolted_analysis();
    hold_and_load(&mut ws);
    let v = solve(&mut ws);
    assert!(ws.run("ana_results"));
    // Two flanges and the bracket, each with its own numbers; the largest of
    // them are those of the study. The bolts are connections.
    let bodies = cells(&ws, "f_ana_result_bodies");
    assert_eq!(bodies.len(), 3, "{bodies:?}");
    let most = |c: usize| bodies.iter().map(|b| number(&b[c])).fold(0.0, f64::max);
    assert!((most(2) - v.max_von_mises).abs() < 0.01 * v.max_von_mises);
    let least = bodies.iter().filter_map(|b| b[3].parse::<f64>().ok());
    let least = least.fold(f64::INFINITY, f64::min);
    let factor = number(&ws.field_text("f_ana_safety"));
    assert!((least - factor).abs() < 0.01 * factor, "{least} {factor}");

    // The four bolts carry what the bracket is pulled with, but for what the
    // bonded faces take: together with them the 1000 N are there.
    assert_eq!(cells(&ws, "f_ana_bolts").len(), 4);
    let faces = cells(&ws, "f_ana_joints");
    let bracket = faces.iter().find(|r| r[0].contains("Bracket"));
    let along = number(&bracket.expect("the bracket on the flange")[3]);
    assert!((along.abs() - 1000.0).abs() < 1.0, "{faces:?}");

    // A click on the bracket's row hides it; the picture gets smaller.
    let whole = ws.overlay().shaded.len();
    choose(&mut ws, "f_ana_result_bodies", "Bracket");
    assert!(ws.overlay().shaded.len() < whole);
    choose(&mut ws, "f_ana_result_bodies", "(Bracket");
    assert_eq!(ws.overlay().shaded.len(), whole);

    // Cut open, the inside of both flanges and of the bracket is there; with
    // the bracket hidden the two sections of 100 by 12 are left.
    ws.set_field("f_ana_auto_scale", FieldValue::Bool(false));
    ws.set_field("f_ana_scale", FieldValue::Number(0.0));
    set_choice(&mut ws, "f_ana_cut", "ana_cut_y");
    ws.set_field("f_ana_cut_at", FieldValue::Length(0.5));
    let all = section(&ws, 0.5);
    choose(&mut ws, "f_ana_result_bodies", "Bracket");
    let flanges = section(&ws, 0.5);
    assert!((flanges - 2400.0).abs() < 1e-3, "{flanges} mm2");
    assert!(all > flanges + 100.0, "{all} mm2");
    ws.cancel();

    // Only one face in colour, although the other bodies have faces of the
    // same number: the back of the bracket, 40 wide and 38 high.
    assert!(ws.run("ana_results"));
    ws.set_field("f_ana_auto_scale", FieldValue::Bool(false));
    ws.set_field("f_ana_scale", FieldValue::Number(0.0));
    let empty = FieldValue::Slot {
        filled: None,
        active: true,
    };
    ws.set_field("f_ana_on_faces", empty);
    click_at(&mut ws, DVec3::new(-30.0, 0.0, 50.0), -DVec3::X);
    assert_eq!(notes(&ws), Vec::<&str>::new());
    let plain = [176, 182, 192];
    let coloured = ws.overlay().shaded;
    let coloured = coloured.iter().filter(|t| t.1 != [plain; 3]);
    let mut area = 0.0;
    for t in coloured {
        assert!(t.0.iter().all(|p| (p.x + 30.0).abs() < 1e-6), "{:?}", t.0);
        area += (t.0[1] - t.0[0]).cross(t.0[2] - t.0[0]).length() / 2.0;
    }
    assert!((area - 1520.0).abs() < 1.0, "{area} mm2");
    ws.cancel();

    let page = report(&mut ws);
    for part in ["Connections", "Bolts", "First side", "Bracket"] {
        assert!(page.contains(part), "{part}");
    }
    assert!(!page.contains("ana_"), "every text key has a text");
}

/// What a plugin computed for the part stands in the report on it.
#[test]
fn a_computation_kept_in_the_part_is_in_the_report() {
    use crate::computation::{Computation, Computed, Head, Shown, ShownChart, ShownLine};
    let (mut ws, part, ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    solve(&mut ws);
    assert!(!report(&mut ws).contains("Computed by plugins"));
    ws.cancel();
    ws.activate_document(part);
    let line = ShownLine {
        name: "this bore".into(),
        points: vec![[0.0, 0.0], [1.0, 2.0]],
    };
    let shown = Shown {
        results: vec![Computed {
            head: Head {
                name: "Loss of pressure".into(),
                quantity: "pressure".into(),
            },
            value: 2.5,
            parameter: None,
        }],
        charts: vec![ShownChart {
            name: "Loss over speed".into(),
            lines: vec![line],
            ..ShownChart::default()
        }],
        ..Shown::default()
    };
    let kept = ws.keep_computation(Computation {
        name: "Feed pipe".into(),
        shown,
        ..Computation::default()
    });
    assert_eq!(kept, Ok(1));
    ws.activate_document(ana);
    let page = report(&mut ws);
    for text in [
        "Computed by plugins",
        "Feed pipe",
        "Loss of pressure",
        "2.5 MPa",
        "Loss over speed",
    ] {
        assert!(page.contains(text), "{text}");
    }
}
