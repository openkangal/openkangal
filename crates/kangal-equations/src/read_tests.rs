// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::tree::{ports, Sign};

#[test]
fn a_model_is_read_with_its_parts_and_equations() {
    let text = "
        connector Pin \"end of a wire\" Real v; flow Real i; end Pin;
        model Coil
          extends Two(v0 = 1);
          parameter Real l(min = 0, start = 1) = 2e-3 \"H\", r[2] = {1, 2};
          input Real u; output Real y;
        protected
          Pin p, n;
        initial equation
          y = 0;
        equation
          connect(p, n);
          l*der(y) = if u > 0 and y < 1 then -u^2 else 2 - 3 - 4;
          when y > 3 then reinit(y, -pre(y)); elsewhen time > 1 then y = 1; end when;
          for i in 1:2 loop r[i] = i; end for;
          annotation(Icon(graphics = {Line(points = {{1, 2}})}));
        end Coil;";
    let all = read(text).unwrap();
    assert!(all[0].is_joint && all[0].parts[1].is_flow);
    let c = &all[1];
    assert_eq!((c.parts.len(), c.equations.len(), c.first.len()), (6, 4, 1));
    assert_eq!(c.parts[0].changes[1].of, ["start"]);
    assert_eq!(*c.takes[0].1[0].value, Said::Number(1.0));
    assert_eq!(ports(&all), [vec!["u".to_owned()], vec!["y".to_owned()]]);
    let Equation::Same(_, value) = &c.equations[1].1 else {
        panic!("{:?}", c.equations[1]);
    };
    let Said::If(_, other) = &**value else {
        panic!("{value:?}");
    };
    // From left to right.
    let Said::Two(Sign::Minus, first, last) = &**other else {
        panic!("{other:?}");
    };
    assert_eq!(**last, Said::Number(4.0));
    assert!(matches!(**first, Said::Two(Sign::Minus, ..)));
}

#[test]
fn what_is_not_read_is_named_with_its_line() {
    let why = |text: &str| read(text).unwrap_err().to_string();
    let own = why("model A\n  Real x\nequation x = 1; end A;");
    assert!(own.starts_with("line 3") && own.contains(';'), "{own}");
    let own = why("model A\nalgorithm x := 1; end A;");
    assert!(own.contains("algorithm"), "{own}");
    assert!(why("function f end f;").contains("function"));
    assert!(why("model A end B;").contains("ends with the name"));
    assert!(!why("model A Real x; equation x = 1;").is_empty());
    assert!(why("").contains("no model"));
    let deep = format!("model A Real x; equation x = {}1; end A;", "(".repeat(500));
    assert!(why(&deep).contains("deep"));
}

/// None of them may take the program with it, also not when they are thrown away.
#[test]
fn a_text_that_is_made_to_be_endless_is_refused() {
    let of = |e: String| read(&format!("model A Real x; equation x = {e}; end A;"));
    let long = |sign: &str, n: usize| vec!["x"; n].join(sign);
    for sign in ["+", "*", " and ", " or "] {
        let why = of(long(sign, 100_000)).unwrap_err().to_string();
        assert!(why.contains("400"), "{sign}: {why}");
        assert!(of(long(sign, 350)).is_ok(), "{sign}");
    }
    // Long ones in brackets of long ones.
    let inner = format!("({}) + {}", long("+", 300), long("+", 300));
    assert!(of(inner).is_err());
    // Each term counts by itself: many products in a sum are no problem.
    let products = vec!["x*x*x"; 300].join("+");
    assert!(of(products).is_ok());
    assert!(read(&format!("model {} end A;", "a".repeat(5000))).is_err());
}
