// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `params::expr` that need the built-in modules (a command or a
//! text); the others are with the code.

use crate::doc::FeatureId;
use crate::i18n::Lang;
use crate::params::expr::*;
use crate::params::ParamId;
use crate::params::{ParamKind, ParamRef};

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

/// Formulas nested beyond `MAX_DEPTH` (brackets, signs, powers,
/// function calls, or a long chain of operations, which is as deep a
/// tree) or longer than `MAX_LENGTH` are refused, not parsed into a tree
/// whose evaluation, printing or dropping would overflow the stack; a
/// crafted file holding one reads with the formula broken.
#[test]
fn formulas_nested_too_deep_or_too_long_are_refused() {
    let deep = |open: &str, inner: &str, close: &str, n: usize| {
        format!("{}{inner}{}", open.repeat(n), close.repeat(n))
    };
    let refused = |text: &str| parse(text, &names).err();
    // Far beyond the limit: refused without overflowing the parser.
    assert_eq!(
        refused(&deep("(", "1", ")", 100_000)),
        Some(FormulaError::TooLong)
    );
    assert_eq!(
        refused(&deep("(", "1", ")", 4_000)),
        Some(FormulaError::TooDeep)
    );
    assert_eq!(
        refused(&("-".repeat(9_000) + "1")),
        Some(FormulaError::TooDeep)
    );
    assert_eq!(
        refused(&deep("2^", "2", "", 3_000)),
        Some(FormulaError::TooDeep)
    );
    assert_eq!(
        refused(&deep("abs(", "1", ")", 1_000)),
        Some(FormulaError::TooDeep)
    );
    assert_eq!(
        refused(&vec!["1"; 2_000].join("+")),
        Some(FormulaError::TooDeep)
    );
    assert_eq!(
        refused(&vec!["H"; 2_000].join("*")),
        Some(FormulaError::TooDeep)
    );
    assert_eq!(
        refused(&"1".repeat(MAX_LENGTH + 1)),
        Some(FormulaError::TooLong)
    );
    assert_eq!(
        refused(&("-".repeat(1_000_000) + "1")),
        Some(FormulaError::TooLong)
    );
    // Within it, every walk over the tree works.
    let ok = deep("(", "1", ")", MAX_DEPTH - 2);
    assert!(close(value(&ok, ParamKind::Real).unwrap(), 1.0));
    let chain = vec!["1"; MAX_DEPTH - 1].join("+");
    assert!(close(
        value(&chain, ParamKind::Real).unwrap(),
        (MAX_DEPTH - 1) as f64
    ));
    let e = parse(&chain, &names).unwrap();
    let printed = e.print(&|_| String::new());
    assert_eq!(parse(&printed, &names).unwrap(), e);
    assert_eq!(e.map_refs(&|r| r.clone()), e);
    // The parser's counter is back to zero after each formula: a
    // second deep but allowed one parses too.
    assert!(parse(&ok, &names).is_ok());
    // A tree made in code, not parsed, deeper than the evaluator's own limit:
    // refused, not walked.
    let mut made = Expr::Num(1.0, None);
    for _ in 0..MAX_EVAL_DEPTH + 1 {
        made = Expr::Neg(Box::new(made));
    }
    let none: ValueOf<'_> = &|_| Err(FormulaError::Empty);
    assert_eq!(
        eval(&made, none, BareUnits::FORMULA),
        Err(FormulaError::TooDeep)
    );
    // The messages say the limit.
    assert!(FormulaError::TooDeep
        .text(Lang::En)
        .contains(&MAX_DEPTH.to_string()));
    assert!(FormulaError::TooLong
        .text(Lang::En)
        .contains(&MAX_LENGTH.to_string()));
}

#[test]
fn dimension_errors_are_clear() {
    assert_eq!(
        value("H + A", ParamKind::Length),
        Err(FormulaError::Mismatch {
            op: "+",
            a: Dim::LENGTH,
            b: Dim::ANGLE
        })
    );
    assert_eq!(
        value("H * 2", ParamKind::Angle),
        Err(FormulaError::Result {
            expected: Dim::ANGLE,
            found: Dim::LENGTH
        })
    );
    assert_eq!(
        value("H * H", ParamKind::Length),
        Err(FormulaError::Result {
            expected: Dim::LENGTH,
            found: Dim::AREA
        })
    );
    assert!(matches!(
        value("sin(H)", ParamKind::Real),
        Err(FormulaError::Argument { func: "sin", .. })
    ));
    assert!(matches!(
        value("sqrt(H)", ParamKind::Real),
        Err(FormulaError::Argument { func: "sqrt", .. })
    ));
    assert_eq!(value("H ^ 0.5", ParamKind::Real), Err(FormulaError::Power));
    assert_eq!(value("2 ^ H", ParamKind::Real), Err(FormulaError::Power));
    assert_eq!(
        value("7 / 2", ParamKind::Integer),
        Err(FormulaError::NotInteger(3.5))
    );
    assert!(close(value("0.3 * 10", ParamKind::Integer).unwrap(), 3.0));
    let text = value("H + A", ParamKind::Length)
        .unwrap_err()
        .text(Lang::En);
    assert!(text.contains("length") && text.contains("angle"), "{text}");
}
