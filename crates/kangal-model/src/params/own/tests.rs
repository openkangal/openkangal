// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

const STRESS: [f64; 6] = [100.0, -50.0, 20.0, -10.0, 40.0, 30.0];

fn field(name: &'static str, kind: Kind, dim: Dim, factor: f64) -> FieldName {
    FieldName {
        name,
        kind,
        dim,
        factor,
    }
}

/// A stress in MPa, a temperature in K, a way in mm.
fn fields() -> Vec<FieldName> {
    vec![
        field("S", Kind::Tensor, Dim::PRESSURE, 1e3),
        field("T", Kind::Number, Dim::TEMPERATURE, 1.0),
        field("U", Kind::Vector, Dim::LENGTH, 1.0),
    ]
}

fn read(field: usize, _: usize, out: &mut [f64]) {
    match field {
        0 => out.copy_from_slice(&STRESS),
        1 => out[0] = 350.0,
        _ => out.copy_from_slice(&[3.0, 4.0, 0.0]),
    }
}

fn value(text: &str, unit: &str) -> f64 {
    let own = Own::new(text, unit, &fields()).unwrap_or_else(|e| panic!("{text}: {e:?}"));
    own.values(1, &read)[0]
}

fn refused(text: &str, unit: &str) -> OwnError {
    Own::new(text, unit, &fields()).expect_err(text)
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-12 * b.abs().max(1.0), "{a} is not {b}");
}

/// The sum under the root is 24700 MPa² by hand.
#[test]
fn the_written_out_stress_is_the_built_in_one() {
    let long = "sqrt(((S.xx-S.yy)^2+(S.yy-S.zz)^2+(S.zz-S.xx)^2)/2+3*(S.xy^2+S.yz^2+S.zx^2))";
    close(value(long, "MPa"), 24_700_f64.sqrt());
    assert!((value(long, "MPa") - 157.162_336).abs() < 1e-6);
    close(value("mises(S)", "MPa"), value(long, "MPa"));
    close(value("mean(S)", "MPa"), 70.0 / 3.0);
    let all = "principal(S, 1) + principal(S, 2) + principal(S, 3)";
    close(value(all, "MPa"), 70.0);
    close(
        value("tresca(S)", "MPa"),
        value("principal(S, 1) - principal(S, 3)", "MPa"),
    );
}

#[test]
fn units_go_through_the_formula() {
    close(value("S.xx / 2 MPa", ""), 50.0);
    close(value("S.xx", "Pa"), 1e8);
    close(value("T - 300 K", "K"), 50.0);
    close(value("T", "°C"), 76.85);
    close(value("sqrt(S.xx) / sqrt(1 MPa)", ""), 10.0);
    close(value("sqrt(S.xx) * sqrt(S.xx)", "MPa"), 100.0);
    close(value("length(U)", "mm"), 5.0);
    close(value("dot(U, U)", "mm2"), 25.0);
    close(value("length(cross(U, 2 * U))", "mm2"), 0.0);
    close(value("1 / U.x", "1/mm"), 1.0 / 3.0);
}

#[test]
fn signs_go_in_their_order() {
    close(value("2^3^2", ""), 512.0);
    close(value("-2^2", ""), -4.0);
    close(value("atan2(1, 1) * 4", "rad"), std::f64::consts::PI);
    close(value("ln(exp(2)) + log10(1000)", ""), 5.0);
    close(value("sign(S.yy) + sign(0)", ""), -1.0);
    close(value("if(S.xx > S.yy, 1, 2)", ""), 1.0);
    close(value("if(S.xx < S.yy, 1, 2)", ""), 2.0);
    // Conditions are those of every formula.
    close(
        value("if(S.xx >= 100 MPa and not S.yy > 0 MPa, 1, 2)", ""),
        1.0,
    );
    close(value("if(S.zz == 20 MPa or T < 0 K, 1, 2)", ""), 1.0);
    close(value("if(S.zz <> 20 MPa, 1, 2)", ""), 2.0);
    close(value("max(1, 2, 3) - min(1, 2)", ""), 2.0);
}

#[test]
fn a_point_without_a_value_never_gets_one() {
    for text in [
        "1 MPa / (S.xx - S.xx)",
        "1 MPa / (S.xx - S.xx) * 0",
        "(1 MPa / (S.xx - S.xx))^0",
        "min(1 MPa / (S.xx - S.xx), 1)",
        "1 / (1 MPa / (S.xx - S.xx))",
        "sqrt(S.yy / 1 MPa)",
        "ln(S.yy / 1 MPa)",
        "exp(1000)",
    ] {
        assert!(value(text, "").is_nan(), "{text}");
    }
    // The branch that is not taken does no harm.
    close(value("if(S.yy < 0 MPa, 7, sqrt(S.yy / 1 MPa))", ""), 7.0);
}

#[test]
fn what_does_not_fit_is_refused_before_any_point() {
    use OwnError as E;
    assert!(matches!(
        refused("S.xx + T", "MPa"),
        E::Unlike { op: "+", .. }
    ));
    assert!(matches!(refused("S.xx ^ T", ""), E::Power));
    assert!(matches!(refused("(S.xx)^(0.5^2)", ""), E::Power));
    assert!(matches!(refused("S.xx^0.3", ""), E::Power));
    assert!(matches!(refused("S.xx; S.yy", ""), E::Formula(_)));
    assert_eq!(
        refused("foo", ""),
        E::Formula(FormulaError::UnknownName("foo".into()))
    );
    assert!(matches!(refused("S * S", ""), E::Kinds { op: "*", .. }));
    assert!(matches!(refused("S", "MPa"), E::NotNumber(Kind::Tensor)));
    assert!(matches!(
        refused("sin(S.xx)", ""),
        E::Unit { angle: true, .. }
    ));
    assert!(matches!(
        refused("exp(T)", ""),
        E::Unit { angle: false, .. }
    ));
    assert!(matches!(refused("mises(U)", ""), E::Kind { .. }));
    assert!(matches!(refused("principal(S, T)", "MPa"), E::Which));
    assert!(matches!(refused("20 °C * 2", "K"), E::Scale));
    assert!(matches!(refused("S.xx", ""), E::UnitOff { .. }));
    assert!(matches!(refused("S.xx", "mm"), E::UnitOff { .. }));
    assert!(matches!(refused("S.xx", "foo"), E::BadUnit(_)));
    // The names of its functions stay free for parameters.
    assert!(!crate::params::expr::is_reserved("length"));
}

/// Many points go through in pieces, each with its own value.
#[test]
fn every_point_has_its_own_value() {
    let own = Own::new("2 * T", "K", &fields()).unwrap();
    assert_eq!(own.reads(), [1]);
    let all = own.values(3000, &|_, i, out| out[0] = i as f64);
    assert_eq!(all.len(), 3000);
    assert!(all.iter().enumerate().all(|(i, v)| *v == 2.0 * i as f64));
}

#[test]
fn a_formula_has_an_end() {
    let long = ["1"; 1500].join("+");
    assert!(matches!(
        refused(&long, ""),
        OwnError::Formula(FormulaError::TooDeep)
    ));
    let wide = format!("max({})", ["1"; 1500].join(","));
    assert_eq!(refused(&wide, ""), OwnError::TooMany);
}
