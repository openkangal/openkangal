// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the formula language: arithmetic, units, names, printing.

use super::*;
use crate::doc::FeatureId;
use crate::params::ParamId;

fn names(name: &str) -> Option<ParamRef> {
    match name {
        "H" => Some(ParamRef::User(ParamId(1))),
        "A" => Some(ParamRef::User(ParamId(2))),
        "N" => Some(ParamRef::User(ParamId(3))),
        "Pad.1\\FirstLimit\\Length" => Some(ParamRef::Feature {
            feature: FeatureId(5),
            path: "FirstLimit\\Length".into(),
        }),
        "my width" => Some(ParamRef::User(ParamId(4))),
        _ => None,
    }
}

fn values(r: &ParamRef) -> Result<(f64, ParamKind), FormulaError> {
    match r {
        ParamRef::User(ParamId(1)) => Ok((20.0, ParamKind::Length)),
        ParamRef::User(ParamId(2)) => Ok((30f64.to_radians(), ParamKind::Angle)),
        ParamRef::User(ParamId(3)) => Ok((4.0, ParamKind::Integer)),
        ParamRef::User(ParamId(4)) => Ok((7.0, ParamKind::Length)),
        ParamRef::Feature { .. } => Ok((15.0, ParamKind::Length)),
        ParamRef::User(id) => Err(FormulaError::Missing(format!("#{}", id.0))),
    }
}

fn value(text: &str, kind: ParamKind) -> Result<f64, FormulaError> {
    let e = parse(text, &names)?;
    let q = eval(&e, &values, BareUnits::FORMULA)?;
    assign(q, kind, BareUnits::FORMULA)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn arithmetic_precedence_and_power() {
    assert!(close(value("1 + 2 * 3", ParamKind::Real).unwrap(), 7.0));
    assert!(close(value("(1 + 2) * 3", ParamKind::Real).unwrap(), 9.0));
    assert!(close(value("2 ^ 3 ^ 2", ParamKind::Real).unwrap(), 512.0));
    assert!(close(value("-2 ^ 2", ParamKind::Real).unwrap(), -4.0));
    assert!(close(value("2 ^ -1", ParamKind::Real).unwrap(), 0.5));
    assert!(close(value("10 - 4 - 3", ParamKind::Real).unwrap(), 3.0));
    assert!(close(value("12 / 3 / 2", ParamKind::Real).unwrap(), 2.0));
    assert!(close(value("1.5e2 + .5", ParamKind::Real).unwrap(), 150.5));
    assert!(close(value("= +3", ParamKind::Real).unwrap(), 3.0));
}

#[test]
fn units_convert_to_mm_and_radians() {
    assert!(close(value("1in", ParamKind::Length).unwrap(), 25.4));
    assert!(close(
        value("2 cm + 1 m", ParamKind::Length).unwrap(),
        1020.0
    ));
    assert!(close(
        value("90deg", ParamKind::Angle).unwrap(),
        std::f64::consts::FRAC_PI_2
    ));
    assert!(close(value("1rad", ParamKind::Angle).unwrap(), 1.0));
    assert!(close(
        value("45\u{b0}", ParamKind::Angle).unwrap(),
        std::f64::consts::FRAC_PI_4
    ));
    // A bare number is mm in a length, degrees in an angle.
    assert!(close(value("10", ParamKind::Length).unwrap(), 10.0));
    assert!(close(
        value("180", ParamKind::Angle).unwrap(),
        std::f64::consts::PI
    ));
    assert!(close(value("H + 5", ParamKind::Length).unwrap(), 25.0));
    assert!(close(
        value("A + 15", ParamKind::Angle).unwrap(),
        45f64.to_radians()
    ));
    assert_eq!(
        parse("2 furlong", &names),
        Err(FormulaError::UnknownUnit("furlong".into()))
    );
}

#[test]
fn functions_and_pi() {
    assert!(close(value("sin(30)", ParamKind::Real).unwrap(), 0.5));
    assert!(close(value("cos(A * 2)", ParamKind::Real).unwrap(), 0.5));
    assert!(close(
        value("asin(0.5)", ParamKind::Angle).unwrap(),
        30f64.to_radians()
    ));
    assert!(close(
        value("sqrt(H * H)", ParamKind::Length).unwrap(),
        20.0
    ));
    assert!(close(value("abs(-H)", ParamKind::Length).unwrap(), 20.0));
    assert!(close(
        value("min(H, 5, 30)", ParamKind::Length).unwrap(),
        5.0
    ));
    assert!(close(
        value("max(H, 1in)", ParamKind::Length).unwrap(),
        25.4
    ));
    assert!(close(value("round(2.5)", ParamKind::Real).unwrap(), 3.0));
    assert!(close(
        value("floor(H / 3)", ParamKind::Length).unwrap(),
        6.0
    ));
    assert!(close(value("ceil(H / 3)", ParamKind::Length).unwrap(), 7.0));
    assert!(close(
        value("pi * 2", ParamKind::Real).unwrap(),
        std::f64::consts::TAU
    ));
    assert!(close(
        value("PI", ParamKind::Real).unwrap(),
        std::f64::consts::PI
    ));
    assert!(close(
        value("round(A + 0.4deg)", ParamKind::Angle).unwrap(),
        30f64.to_radians()
    ));
    assert!(close(value("tan(45)", ParamKind::Real).unwrap(), 1.0));
    assert!(close(
        value("atan(1)", ParamKind::Angle).unwrap(),
        45f64.to_radians()
    ));
    assert!(close(value("acos(1)", ParamKind::Angle).unwrap(), 0.0));
}

#[test]
fn references_by_name_path_and_quotes() {
    assert!(close(
        value("Pad.1\\FirstLimit\\Length * 2", ParamKind::Length).unwrap(),
        30.0
    ));
    assert!(close(
        value("`my width` + 1", ParamKind::Length).unwrap(),
        8.0
    ));
    assert!(close(value("N * 2", ParamKind::Integer).unwrap(), 8.0));
    assert_eq!(
        parse("W * 2", &names),
        Err(FormulaError::UnknownName("W".into()))
    );
    let e = parse("H*2+`my width`", &names).unwrap();
    assert_eq!(
        e.refs(),
        vec![ParamRef::User(ParamId(1)), ParamRef::User(ParamId(4))]
    );
}

#[test]
fn domain_and_syntax_errors() {
    assert_eq!(
        value("1 / 0", ParamKind::Real),
        Err(FormulaError::Domain("/"))
    );
    assert_eq!(
        value("sqrt(-1)", ParamKind::Real),
        Err(FormulaError::Domain("sqrt"))
    );
    assert_eq!(
        value("asin(2)", ParamKind::Angle),
        Err(FormulaError::Domain("asin"))
    );
    assert_eq!(value("", ParamKind::Real), Err(FormulaError::Empty));
    assert_eq!(value("=", ParamKind::Real), Err(FormulaError::Empty));
    assert_eq!(
        value("1 +", ParamKind::Real),
        Err(FormulaError::UnexpectedEnd)
    );
    assert_eq!(
        value("(1 + 2", ParamKind::Real),
        Err(FormulaError::UnexpectedEnd)
    );
    assert_eq!(
        value("1 + 2)", ParamKind::Real),
        Err(FormulaError::UnexpectedChar { at: 5, c: ')' })
    );
    assert_eq!(
        value("1 $ 2", ParamKind::Real),
        Err(FormulaError::UnexpectedChar { at: 2, c: '$' })
    );
    assert_eq!(
        value("foo(1)", ParamKind::Real),
        Err(FormulaError::UnknownFunction("foo".into()))
    );
    assert_eq!(
        value("sin(1, 2)", ParamKind::Real),
        Err(FormulaError::Arity {
            func: "sin",
            count: 2
        })
    );
    assert!(matches!(
        value("H H", ParamKind::Real),
        Err(FormulaError::Expected { at: 2, .. })
    ));
    assert_eq!(
        value("{u:99} * 2", ParamKind::Length),
        Err(FormulaError::Missing("#99".into()))
    );
    assert!(matches!(
        parse("{x:1}", &names),
        Err(FormulaError::Stored(_))
    ));
}

#[test]
fn printing_round_trips_through_both_forms() {
    for text in [
        "H * 2 + 5mm",
        "(H + 5) * 2",
        "-(H + 1)",
        "2^3^2",
        "(2^3)^2",
        "H - (A - 1)",
        "H / (2 * N)",
        "sin(A) * max(H, 1in, 3)",
        "-H^2",
        "(-2)^2",
        "Pad.1\\FirstLimit\\Length / 2",
        "`my width` * 0.1",
        "pi * 2",
    ] {
        let e = parse(text, &names).unwrap();
        let stored = e.print(&stored_ref);
        let back = parse(&stored, &|_| None).unwrap();
        assert_eq!(back, e, "{text} -> {stored}");
        let display = e.print(&|r| match r {
            ParamRef::User(ParamId(1)) => "H".into(),
            ParamRef::User(ParamId(2)) => "A".into(),
            ParamRef::User(ParamId(3)) => "N".into(),
            ParamRef::User(_) => "`my width`".into(),
            ParamRef::Feature { .. } => "Pad.1\\FirstLimit\\Length".into(),
        });
        assert_eq!(parse(&display, &names).unwrap(), e, "{text} -> {display}");
    }
    let e = parse("H*2+5", &names).unwrap();
    assert_eq!(e.print(&stored_ref), "{u:1} * 2 + 5");
    assert_eq!(number(0.1 + 0.2), "0.30000000000000004");
    assert_eq!(number(1e300), "1e300");
}

#[test]
fn names_that_need_quotes_and_reserved_names() {
    assert!(is_plain_name("Length.1"));
    assert!(is_plain_name("Pad.1\\FirstLimit\\Length"));
    assert!(!is_plain_name("my width"));
    assert!(!is_plain_name("1st"));
    assert!(!is_plain_name("sin"));
    assert!(is_reserved("Pi"));
    assert!(is_reserved("MAX"));
}
