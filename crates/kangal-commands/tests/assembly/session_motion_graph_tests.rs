// SPDX-License-Identifier: AGPL-3.0-or-later
//! Graph of a Mechanism (docs/design/kinematics.md "Graph"): the curves of a
//! slider-crank against its closed formulas.

use super::constraint_tests::{face, plane};
use super::kinematics_tests::{bar, drive, edge, hinge, join};
use super::kinematics_tests::{origin, p, product, row, slider_crank, Make};
use crate::command::{FieldValue, FileRequest};
use crate::common::products::{circle, pad, rectangle};
use crate::kinematics::Motion;
use crate::product::constraint_item;
use crate::session::Session;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

const CRANK: f64 = 30.0;
const ROD: f64 = 100.0;

fn choose(ws: &mut Workspace, key: &'static str, i: usize) {
    let rows = ws.list_rows(key).len();
    let selected = Some(i);
    ws.set_field(key, FieldValue::List { rows, selected });
    assert!(ws.error.is_none(), "{key}: {:?}", ws.error);
}

fn curve(ws: &Workspace, key: &str) -> Vec<[f64; 2]> {
    ws.chart(key).series[0].points.clone()
}

/// The way, speed and acceleration of the slide at `t`, one turn a second.
fn formula(t: f64) -> [f64; 3] {
    let at = |t: f64| {
        let phi = TAU * t;
        CRANK * phi.cos() + (ROD * ROD - (CRANK * phi.sin()).powi(2)).sqrt()
    };
    let (phi, leg) = (
        TAU * t,
        (ROD * ROD - (CRANK * (TAU * t).sin()).powi(2)).sqrt(),
    );
    let speed = -CRANK * TAU * phi.sin() * (1.0 + CRANK * phi.cos() / leg);
    let e = 1e-4;
    let bend = (at(t + e) - 2.0 * at(t) + at(t - e)) / (e * e);
    [at(t) - at(0.0), speed, bend]
}

#[test]
fn the_piston_goes_as_fast_as_its_formula() {
    let (mut ws, c) = slider_crank();
    ws.click_empty();
    let before = ws.cx.doc.undo_depth();
    assert!(ws.run("kin_graph"), "{:?}", ws.error);
    // The slide is shown at once; two turns in two seconds.
    let rows = ws.list_rows("f_kin_graph_of");
    let names: Vec<_> = rows.iter().map(|r| r.text.clone().unwrap()).collect();
    assert_eq!(names[0], "Revolute.1, angle");
    assert_eq!(names[3], "Prismatic.1, length");
    assert_eq!(
        ws.chart("f_kin_graph_way").series[0].name,
        "Prismatic.1, length"
    );
    ws.set_field("f_kin_graph_time", FieldValue::Number(2.0));
    let steps = FieldValue::Integer {
        value: 144,
        min: 1,
        max: 5000,
    };
    ws.set_field("f_kin_graph_steps", steps);
    assert_eq!(ws.chart("f_kin_graph_speed").y.title, "Speed (mm/s)");
    let curves = [
        "f_kin_graph_way",
        "f_kin_graph_speed",
        "f_kin_graph_acceleration",
    ]
    .map(|k| curve(&ws, k));
    // The slide may count either way along its line.
    let sign = (curves[1][18][1] * formula(0.25)[1]).signum();
    let mut most = 0.0_f64;
    for k in 0..=144 {
        let t = k as f64 / 72.0;
        let want = formula(t);
        assert!((curves[0][k][0] - t).abs() < 1e-9);
        for (i, (scale, off)) in [(1.0, 1e-6), (1.0, 1e-5), (1e-3, 1e-4)].iter().enumerate() {
            let is = sign * curves[i][k][1];
            assert!(
                (is - want[i] * scale).abs() < *off,
                "{i} at {t}: {is} {want:?}"
            );
        }
        most = most.max(want[1].abs());
    }
    assert!((most - 196.9).abs() < 0.5, "{most}");
    let said = ws.field_text("f_kin_graph_most_speed");
    // The slide may count either way: the number is told with its sign.
    let number = said.trim_start_matches('-').split(' ').next().unwrap();
    let number: f64 = number.parse().unwrap();
    assert!((number - 196.9).abs() < 0.06, "{said}");
    assert!(row(&ws, "f_kin_graph_gaps").is_none());
    assert!(row(&ws, "f_kin_graph_note").is_none());

    // Over the angle of the crank.
    choose(&mut ws, "f_kin_graph_over", 1);
    let over = curve(&ws, "f_kin_graph_speed");
    assert!((over[0][0] + 360.0).abs() < 1e-6 && (over[144][0] - 360.0).abs() < 1e-6);
    assert_eq!(over[30][1], curves[1][30][1]);

    // The hole of the rod in the piston goes as the piston does, along x.
    let hole = super::constraint_tests::cylinder(4.0, 130.0, 0.0);
    let rim = {
        use crate::asm_constraint::element_of_sub;
        use crate::naming::SubRef;
        use crate::product::component_of;
        let shapes = &ws.cx.build.shapes;
        let s = shapes
            .iter()
            .find(|s| component_of(s.feature) == c[3])
            .unwrap();
        let round = |i: &usize| element_of_sub(s, SubRef::Edge(*i)).is_some_and(|e| hole(&e));
        let circle = |i: &usize| {
            matches!(
                s.solid.edges[*i].curve,
                kangal_kernel::curve::Curve::Circle(_)
            )
        };
        let edges = 0..s.solid.edges.len();
        let at = edges.clone().find(round).or(edges.clone().find(circle));
        (s.feature, SubRef::Edge(at.unwrap()))
    };
    ws.click_sub(rim.0, rim.1, false);
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let point = curve(&ws, "f_kin_graph_speed");
    for (a, b) in point.iter().zip(&curves[1]) {
        assert!(
            (a[1] - b[1].abs()).abs() < 1e-6,
            "along the path: {a:?} {b:?}"
        );
    }

    ws.press("f_kin_graph_export");
    let Some(FileRequest::Export { bytes, .. }) = ws.take_file_request() else {
        panic!("a table");
    };
    let table = String::from_utf8(bytes).unwrap();
    assert_eq!(table.lines().count(), 146);
    assert!(table.starts_with("Time (s),"), "{table}");

    // A time that is none is refused and changes nothing.
    ws.set_field("f_kin_graph_time", FieldValue::Number(0.0));
    assert_eq!(row(&ws, "f_kin_graph_time"), Some(FieldValue::Number(2.0)));
    ws.ok();
    assert_eq!(ws.cx.doc.undo_depth(), before);
    assert!((origin(&ws, c[3]).x - 130.0).abs() < 1e-9);
}

#[test]
fn a_law_drives_the_curves() {
    let (mut ws, _) = slider_crank();
    let joint = p(&ws).mechanisms[0].joints[0].id;
    ws.click_empty();
    ws.click(constraint_item(joint), false);
    assert!(ws.run("kin_joint_edit"));
    // From rest, evenly faster: 90 deg/s2.
    ws.set_field_text("f_kin_law", "45deg * t * t");
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
    ws.click_empty();
    assert!(ws.run("kin_graph"));
    choose(&mut ws, "f_kin_graph_of", 0);
    assert_eq!(
        p(&ws).mechanisms[0].joints[0].kind.motions(),
        [Motion::Angle]
    );
    let speed = curve(&ws, "f_kin_graph_speed");
    let bend = curve(&ws, "f_kin_graph_acceleration");
    // At one second 90 deg/s, 15 turns a minute.
    assert!((speed.last().unwrap()[1] - 15.0).abs() < 1e-6, "{speed:?}");
    for at in &bend[1..] {
        assert!((at[1] - TAU / 4.0).abs() < 1e-5, "{at:?}");
    }
    ws.ok();
}

/// A crank of 45 with a rod of 160 whose slide runs 12 above its axis, drawn
/// with the rod level: the crank then stands at asin(12 / 45).
fn beside() -> Workspace {
    let out = (45.0_f64.powi(2) - 12.0_f64.powi(2)).sqrt();
    let crank: Make = Box::new(move |s: &mut Session| {
        let outline = move |s: &mut Session| {
            rectangle(DVec2::new(-10.0, -10.0), DVec2::new(out + 10.0, 22.0))(s);
            circle(DVec2::ZERO, 5.0)(s);
            circle(DVec2::new(out, 12.0), 4.0)(s);
        };
        pad(s, false, outline, 5.0);
    });
    let parts = vec![
        (
            "Frame",
            DVec3::ZERO,
            bar(-60.0, 260.0, 20.0, vec![(0.0, 5.0)]),
        ),
        ("Crank", DVec3::new(0.0, 0.0, 5.0), crank),
        (
            "Rod",
            DVec3::new(out, 12.0, 10.0),
            bar(-10.0, 170.0, 8.0, vec![(0.0, 4.0), (160.0, 4.0)]),
        ),
        // Its lower side is in line with that of the frame.
        (
            "Piston",
            DVec3::new(out + 160.0, 12.0, 5.0),
            bar(-20.0, 20.0, 32.0, vec![(0.0, 4.0)]),
        ),
    ];
    let (mut ws, c) = product(parts);
    let s = &mut ws;
    hinge(s, (c[0], 5.0), (c[1], 5.0), (5.0, 0.0), &[drive(1)]);
    for (a, x) in [(c[1], out), (c[3], out + 160.0)] {
        let hole = super::constraint_tests::cylinder(4.0, x, 12.0);
        let picks = [
            face(s, a, &hole),
            face(s, c[2], &hole),
            face(s, a, plane(DVec3::Z, 10.0)),
            face(s, c[2], plane(-DVec3::Z, 10.0)),
        ];
        join(s, "kin_revolute", &picks, &[]);
    }
    let picks = [
        edge(s, c[0], -20.0, 5.0),
        edge(s, c[3], -20.0, 5.0),
        face(s, c[0], plane(DVec3::Z, 5.0)),
        face(s, c[3], plane(-DVec3::Z, 5.0)),
    ];
    join(s, "kin_prismatic", &picks, &[]);
    ws
}

/// The number a text begins with.
fn leading(text: &str) -> f64 {
    let first = text.split_whitespace().next().unwrap_or_default();
    let first = first.trim_start_matches(['-', '−']);
    first.parse().unwrap_or_else(|_| panic!("{text}"))
}

/// Read at twelve places a turn the greatest speed would be 730.9 mm/s, 2.8 %
/// too low: it is looked for between them. The numbers: methods, Q18. (The
/// window shows four digits.)
#[test]
fn the_greatest_values_do_not_depend_on_the_steps() {
    let mut ws = beside();
    ws.click_empty();
    assert!(ws.run("kin_graph"), "{:?}", ws.error);
    // Two turns, 0.4 s each.
    ws.set_field("f_kin_graph_time", FieldValue::Number(0.8));
    for steps in [24, 72] {
        let value = FieldValue::Integer {
            value: steps,
            min: 1,
            max: 5000,
        };
        ws.set_field("f_kin_graph_steps", value);
        let speed = leading(&ws.field_text("f_kin_graph_most_speed"));
        let bend = leading(&ws.field_text("f_kin_graph_most_acceleration"));
        assert!((speed - 751.894281).abs() < 0.051, "{steps}: {speed}");
        assert!((bend - 14.261434).abs() < 0.0051, "{steps}: {bend}");
        let read = curve(&ws, "f_kin_graph_speed");
        assert!(read.iter().all(|at| at[1].abs() <= speed + 0.051));
    }
    ws.ok();
}
