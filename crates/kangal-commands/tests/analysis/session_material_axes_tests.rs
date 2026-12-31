// SPDX-License-Identifier: AGPL-3.0-or-later
//! Material axes of a body (docs/design/directions.md, "Axes of a body"), in
//! the window: a strip of 120 by 20 by 10 of wood, pulled and warmed at an angle
//! to its grain.

use crate::analysis::{Grain, GrainFrom};
use crate::bars::{analysis_of, choose_row, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::edge_supports_tests::hold;
use crate::static_case_tests::{accepted, choose_material, solve};
use crate::workspace::Workspace;
use glam::DVec3;

const T: f64 = kangal_matdata::ROOM_TEMPERATURE;

/// A strip of `name` with its grain turned from X towards Y by `degrees`.
pub(crate) fn strip(name: &str, degrees: Option<f64>) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.run("ana_material"));
    choose_material(&mut ws, name);
    if let Some(degrees) = degrees {
        assert!(ws.run("ana_bodies"));
        choose_row(&mut ws, "f_ana_bodies", 0);
        choose_row(&mut ws, "f_ana_grain_from", 1);
        ws.set_field("f_ana_grain_angle", FieldValue::Angle(degrees.to_radians()));
        ws.ok();
        accepted(&ws);
    }
    ws
}

/// Pulled by 1000 N, that is 5 MPa, so that it is free to shrink and to shear.
pub(crate) fn pull(ws: &mut Workspace) {
    for (at, n) in [
        (DVec3::new(0.0, 10.0, 5.0), -DVec3::X),
        (DVec3::new(60.0, 10.0, 0.0), -DVec3::Z),
    ] {
        assert!(ws.run("ana_slider"));
        click_at(ws, at, n);
        ws.ok();
        accepted(ws);
    }
    let edge = [DVec3::ZERO, DVec3::Z * 10.0];
    hold(ws, &edge, [false, true, false]);
    assert!(ws.run("ana_force"));
    click_at(ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    ws.set_field("f_ana_force_x", FieldValue::Number(1000.0));
    ws.ok();
    accepted(ws);
}

fn notes(ws: &mut Workspace) -> String {
    assert!(ws.run("ana_compute"));
    let rows = ws.list_rows("f_ana_notes");
    ws.cancel();
    let of = |r: &crate::command::ListRow| r.text.clone().unwrap_or_default();
    rows.iter().map(of).collect::<Vec<_>>().join("; ")
}

/// The strains of a strip pulled at an angle to its grain (R. M. Jones,
/// Mechanics of Composite Materials, chapter 2).
#[test]
fn a_strip_pulled_at_an_angle_to_its_grain() {
    let wood = crate::material::builtin("Douglas fir").unwrap().full_data();
    let d = wood.stiffness_at(T).unwrap();
    let c = compliance_of(&d);
    let along = wood.strength_along_at(T).unwrap();
    for degrees in [0.0f64, 30.0, 90.0] {
        let mut ws = strip("Douglas fir", Some(degrees));
        pull(&mut ws);
        assert!(!notes(&mut ws).contains("along its grain"));
        let v = solve(&mut ws);
        let (s, k) = degrees.to_radians().sin_cos();
        // The strains along the grain, across it and between.
        let own = [5.0 * k * k, 5.0 * s * s, -5.0 * s * k];
        let e1 = c[0][0] * own[0] + c[0][1] * own[1];
        let e2 = c[1][0] * own[0] + c[1][1] * own[1];
        let g12 = c[5][5] * own[2];
        // In the axes of the strip.
        let ex = e1 * k * k + e2 * s * s - g12 * s * k;
        let ey = e1 * s * s + e2 * k * k + g12 * s * k;
        let gxy = 2.0 * (e1 - e2) * s * k + g12 * (k * k - s * s);
        let ez = c[2][0] * own[0] + c[2][1] * own[1];
        let far =
            [0.0, 20.0].map(|y| DVec3::new(ex * LENGTH, gxy * LENGTH + ey * y, ez * 10.0).length());
        let want = far[0].max(far[1]);
        let got = v.max_displacement;
        assert!(
            (got / want - 1.0).abs() < 1e-3,
            "{degrees}: {got} for {want}"
        );
        let parts = [
            own[0] / along.pull[0].unwrap(),
            own[1] / along.pull[1].unwrap(),
            own[2].abs() / along.shear[2].unwrap(),
        ];
        let alone = parts.into_iter().fold(0.0, f64::max);
        // Wood: a pull along the grain and the shear beside it meet; so do
        // they across it, where the weaker direction counts.
        let [least_pull, shear] = [
            along.pull[1].unwrap().min(along.pull[2].unwrap()),
            along.shear[1].unwrap().min(along.shear[2].unwrap()),
        ];
        let known = along
            .push
            .iter()
            .chain(&along.shear[1..])
            .all(Option::is_some);
        let together = match known {
            true => parts[0].hypot(own[2] / shear).max(own[1] / least_pull),
            false => 0.0,
        };
        let reserve = 1.0 / alone.max(together);
        let safety = v.safety.expect("its strengths are known");
        assert!(
            (safety / reserve - 1.0).abs() < 1e-3,
            "{safety} for {reserve}"
        );
    }
}

/// The compliance of a stiffness.
fn compliance_of(d: &[[f64; 6]; 6]) -> [[f64; 6]; 6] {
    let mut a = *d;
    let mut out = [[0.0; 6]; 6];
    (0..6).for_each(|i| out[i][i] = 1.0);
    for i in 0..6 {
        let by = a[i][i];
        for k in 0..6 {
            a[i][k] /= by;
            out[i][k] /= by;
        }
        for r in (0..6).filter(|r| *r != i) {
            let by = a[r][i];
            for k in 0..6 {
                a[r][k] -= by * a[i][k];
                out[r][k] -= by * out[i][k];
            }
        }
    }
    out
}

/// The rows come only with a material that has directions, and the axes are
/// kept in the file; what does not count them says so.
#[test]
fn axes_are_offered_kept_and_told() {
    let mut ws = strip("Douglas fir", None);
    assert!(notes(&mut ws).contains("along its grain"));
    let shown = |ws: &Workspace| {
        let rows = ws.dialog().unwrap();
        rows.iter().any(|f| f.key == "f_ana_grain_from")
    };
    assert!(ws.run("ana_bodies"));
    choose_row(&mut ws, "f_ana_bodies", 0);
    assert!(shown(&ws));
    // Round a line, that can be typed.
    choose_row(&mut ws, "f_ana_grain_from", 2);
    ws.set_field("f_ana_grain_y", FieldValue::Length(10.0));
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap().clone();
    let grain = a.bodies[0].grain.unwrap();
    assert!(
        matches!(grain, Grain { first: 1, from: GrainFrom::Round { through, .. }, .. } if through[1] == 10.0)
    );
    let text = serde_json::to_string(&a).unwrap();
    let back: crate::analysis::Analysis = serde_json::from_str(&text).unwrap();
    assert_eq!(back.bodies[0].grain, Some(grain));
    let mut steel = strip("Steel", None);
    assert!(steel.run("ana_bodies"));
    choose_row(&mut steel, "f_ana_bodies", 0);
    assert!(!shown(&steel));
    steel.cancel();
}

/// Heat along the strip: with its grain, and across it.
#[test]
fn heat_goes_along_the_grain() {
    use crate::heat_tests::{case, compute, put, SECTION};
    let wood = crate::material::builtin("Douglas fir").unwrap().full_data();
    let own = wood.conductivity_at(T).unwrap();
    for (degrees, k) in [(0.0, own[0]), (90.0, own[1])] {
        let mut ws = strip("Douglas fir", Some(degrees));
        case(&mut ws, "ana_case_heat", &[]);
        for (end, warm) in [(0, 333.15), (1, 293.15)] {
            put(
                &mut ws,
                "ana_fixed_temperature",
                end,
                &[("f_ana_degrees", warm)],
            );
        }
        let v = compute(&mut ws);
        // W/(m.K) times m2 times K over m.
        let want = k * SECTION * 40.0 / (LENGTH / 1000.0);
        let through = v.flows[0].heat.abs();
        assert!((through / want - 1.0).abs() < 1e-3, "{through} for {want}");
    }
}
