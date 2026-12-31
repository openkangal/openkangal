// SPDX-License-Identifier: AGPL-3.0-or-later
//! Maths nodes. Angles are radians. Add, subtract, multiply, divide,
//! negate and abs also take points and vectors where that has a meaning.

use super::{def, item, opt};
use crate::node::{Call, Group};
use crate::registry::Registry;
use crate::value::{Value, ValueType as T};
use glam::DVec3;

/// A number or a point/vector with whether it is a point.
enum Num {
    N(f64),
    V(DVec3, bool),
}

fn num_or_vec(c: &Call, i: usize) -> Result<Num, String> {
    Ok(match c.value(i)? {
        Value::Point(p) => Num::V(*p, true),
        Value::Vector(v) => Num::V(*v, false),
        _ => Num::N(c.num(i)?),
    })
}

fn out(c: &mut Call, v: Num) {
    c.set(
        0,
        match v {
            Num::N(x) => Value::Number(x),
            Num::V(p, true) => Value::Point(p),
            Num::V(v, false) => Value::Vector(v),
        },
    );
}

fn finite(c: &mut Call, what: &str, x: f64) -> bool {
    if x.is_finite() {
        return true;
    }
    c.warn(format!(
        "{what} is not a finite number here; that item is left out"
    ));
    false
}

fn add(c: &mut Call) -> Result<(), String> {
    let r = match (num_or_vec(c, 0)?, num_or_vec(c, 1)?) {
        (Num::N(a), Num::N(b)) => Num::N(a + b),
        (Num::V(a, pa), Num::V(b, pb)) => Num::V(a + b, pa || pb),
        _ => return Err("a number and a point or vector cannot be added".into()),
    };
    out(c, r);
    Ok(())
}

fn subtract(c: &mut Call) -> Result<(), String> {
    let r = match (num_or_vec(c, 0)?, num_or_vec(c, 1)?) {
        (Num::N(a), Num::N(b)) => Num::N(a - b),
        // Point minus point is the vector between them.
        (Num::V(a, pa), Num::V(b, pb)) => Num::V(a - b, pa && !pb),
        _ => return Err("a number and a point or vector cannot be subtracted".into()),
    };
    out(c, r);
    Ok(())
}

fn multiply(c: &mut Call) -> Result<(), String> {
    let r = match (num_or_vec(c, 0)?, num_or_vec(c, 1)?) {
        (Num::N(a), Num::N(b)) => Num::N(a * b),
        (Num::V(v, p), Num::N(k)) | (Num::N(k), Num::V(v, p)) => Num::V(v * k, p),
        (Num::V(..), Num::V(..)) => {
            return Err("two vectors multiply with Dot or Cross".into());
        }
    };
    out(c, r);
    Ok(())
}

fn divide(c: &mut Call) -> Result<(), String> {
    let b = c.num(1)?;
    if b == 0.0 {
        c.warn("division by zero; that item is left out");
        return Ok(());
    }
    let r = match num_or_vec(c, 0)? {
        Num::N(a) => Num::N(a / b),
        Num::V(v, p) => Num::V(v / b, p),
    };
    out(c, r);
    Ok(())
}

fn negate(c: &mut Call) -> Result<(), String> {
    let r = match num_or_vec(c, 0)? {
        Num::N(a) => Num::N(-a),
        Num::V(v, p) => Num::V(-v, p),
    };
    out(c, r);
    Ok(())
}

fn abs(c: &mut Call) -> Result<(), String> {
    let r = match num_or_vec(c, 0)? {
        Num::N(a) => Num::N(a.abs()),
        Num::V(v, p) => Num::V(v.abs(), p),
    };
    out(c, r);
    Ok(())
}

fn unary(c: &mut Call, what: &str, f: fn(f64) -> f64) -> Result<(), String> {
    let r = f(c.num(0)?);
    if finite(c, what, r) {
        c.set(0, Value::Number(r));
    }
    Ok(())
}

fn binary(c: &mut Call, what: &str, f: fn(f64, f64) -> f64) -> Result<(), String> {
    let r = f(c.num(0)?, c.num(1)?);
    if finite(c, what, r) {
        c.set(0, Value::Number(r));
    }
    Ok(())
}

fn round(c: &mut Call) -> Result<(), String> {
    let x = c.num(0)?;
    let digits = c.int(1)?.clamp(-15, 15) as i32;
    let k = 10f64.powi(digits);
    // A number so large that scaling it overflows has no decimals to
    // round: it is given back as it is.
    let r = (x * k).round() / k;
    c.set(0, Value::Number(if r.is_finite() { r } else { x }));
    Ok(())
}

fn compare(c: &mut Call) -> Result<(), String> {
    let (a, b) = (c.num(0)?, c.num(1)?);
    let tol = c.option_num("tolerance").abs();
    let op = c.option_text("operator");
    let eq = (a - b).abs() <= tol;
    let r = match op.trim() {
        "<" => a < b && !eq,
        "<=" => a < b || eq,
        "=" | "==" => eq,
        "!=" | "<>" => !eq,
        ">" => a > b && !eq,
        ">=" => a > b || eq,
        other => {
            return Err(format!(
                "operator '{other}' is not one of <, <=, =, !=, >, >="
            ))
        }
    };
    c.set(0, Value::Bool(r));
    Ok(())
}

fn logic(c: &mut Call, f: fn(bool, bool) -> bool) -> Result<(), String> {
    let r = f(c.bool(0)?, c.bool(1)?);
    c.set(0, Value::Bool(r));
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    let n0 = || Value::Number(0.0);
    let n1 = || Value::Number(1.0);
    let ab = |ta: T, tb: T, da: Value, db: Value| {
        vec![
            item("a", ta, "The first value.").default(da),
            item("b", tb, "The second value.").default(db),
        ]
    };
    let result = |t: T| vec![item("result", t, "The result.")];
    let g = Group::Maths;
    r.add(def(
        "math.add@1",
        "Add",
        g,
        "Adds two numbers, or two points or vectors (a point and a vector give a point).",
        ab(T::Any, T::Any, n0(), n0()),
        result(T::Any),
        add,
    ));
    r.add(def(
        "math.subtract@1",
        "Subtract",
        g,
        "Takes b from a; point minus point is the vector between them.",
        ab(T::Any, T::Any, n0(), n0()),
        result(T::Any),
        subtract,
    ));
    r.add(def(
        "math.multiply@1",
        "Multiply",
        g,
        "Multiplies two numbers, or a point or vector by a number.",
        ab(T::Any, T::Any, n1(), n1()),
        result(T::Any),
        multiply,
    ));
    r.add(def(
        "math.divide@1",
        "Divide",
        g,
        "Divides a (a number, point or vector) by the number b; division by zero leaves the item out.",
        ab(T::Any, T::Number, n1(), n1()),
        result(T::Any),
        divide,
    ));
    r.add(def(
        "math.power@1",
        "Power",
        g,
        "Raises a to the power b.",
        ab(T::Number, T::Number, n1(), n1()),
        result(T::Number),
        |c| binary(c, "the power", f64::powf),
    ));
    r.add(def(
        "math.negate@1",
        "Negate",
        g,
        "Changes the sign of a number, point or vector.",
        vec![item("value", T::Any, "The value.").default(n0())],
        result(T::Any),
        negate,
    ));
    r.add(def(
        "math.abs@1",
        "Absolute",
        g,
        "Drops the sign of a number, or of each coordinate.",
        vec![item("value", T::Any, "The value.").default(n0())],
        result(T::Any),
        abs,
    ));
    r.add(def(
        "math.min@1",
        "Smaller",
        g,
        "Gives the smaller of two numbers.",
        ab(T::Number, T::Number, n0(), n0()),
        result(T::Number),
        |c| binary(c, "the smaller", f64::min),
    ));
    r.add(def(
        "math.max@1",
        "Larger",
        g,
        "Gives the larger of two numbers.",
        ab(T::Number, T::Number, n0(), n0()),
        result(T::Number),
        |c| binary(c, "the larger", f64::max),
    ));
    r.add(def(
        "math.round@1",
        "Round",
        g,
        "Rounds a number to a count of decimal places (half away from zero).",
        vec![
            item("value", T::Number, "The number.").default(n0()),
            item(
                "digits",
                T::Integer,
                "Decimal places; negative rounds to tens, hundreds.",
            )
            .default(Value::Integer(0)),
        ],
        result(T::Number),
        round,
    ));
    let trig: [(&str, &str, &str, crate::node::RunFn); 3] = [
        (
            "math.sin@1",
            "Sine",
            "The sine of an angle in radians.",
            |c| unary(c, "the sine", f64::sin),
        ),
        (
            "math.cos@1",
            "Cosine",
            "The cosine of an angle in radians.",
            |c| unary(c, "the cosine", f64::cos),
        ),
        (
            "math.tan@1",
            "Tangent",
            "The tangent of an angle in radians.",
            |c| unary(c, "the tangent", f64::tan),
        ),
    ];
    for (id, title, summary, run) in trig {
        r.add(def(
            id,
            title,
            g,
            summary,
            vec![item("angle", T::Number, "The angle, in radians.").default(n0())],
            result(T::Number),
            run,
        ));
    }
    r.add(def(
        "math.atan2@1",
        "Angle of y over x",
        g,
        "The angle in radians, from -pi to pi, of the direction (x, y).",
        vec![
            item("y", T::Number, "The y part.").default(n0()),
            item("x", T::Number, "The x part.").default(n1()),
        ],
        vec![item("result", T::Number, "The angle, in radians.")],
        |c| binary(c, "the angle", f64::atan2),
    ));
    let mut d = def(
        "math.compare@1",
        "Compare",
        g,
        "Compares a with b by the operator: <, <=, =, !=, > or >=.",
        ab(T::Number, T::Number, n0(), n0()),
        result(T::Bool),
        compare,
    );
    d.options = vec![
        opt(
            "operator",
            Value::Text("<".into()),
            "One of <, <=, =, !=, >, >=.",
        ),
        opt(
            "tolerance",
            Value::Number(1e-9),
            "How close counts as equal.",
        ),
    ];
    r.add(d);
    let f = || Value::Bool(false);
    r.add(def(
        "math.and@1",
        "And",
        g,
        "True when both are true.",
        ab(T::Bool, T::Bool, f(), f()),
        result(T::Bool),
        |c| logic(c, |a, b| a && b),
    ));
    r.add(def(
        "math.or@1",
        "Or",
        g,
        "True when either is true.",
        ab(T::Bool, T::Bool, f(), f()),
        result(T::Bool),
        |c| logic(c, |a, b| a || b),
    ));
    r.add(def(
        "math.not@1",
        "Not",
        g,
        "True when the value is false.",
        vec![item("value", T::Bool, "The value.").default(f())],
        result(T::Bool),
        |c| {
            let v = !c.bool(0)?;
            c.set(0, Value::Bool(v));
            Ok(())
        },
    ));
}

#[cfg(test)]
mod tests {
    use crate::nodes::testing::*;
    use crate::value::Value;
    use crate::Input;
    use glam::DVec3;

    fn p(x: f64, y: f64, z: f64) -> Input {
        Input::Item(Value::Point(DVec3::new(x, y, z)))
    }

    fn v(x: f64, y: f64, z: f64) -> Input {
        Input::Item(Value::Vector(DVec3::new(x, y, z)))
    }

    fn b(x: bool) -> Input {
        Input::Item(Value::Bool(x))
    }

    #[test]
    fn arithmetic_on_numbers_points_and_vectors() {
        let one = |id: &str, a: f64, b: f64| num(run(id, vec![n(a), n(b)]).item(0));
        assert_eq!(one("math.add@1", 2.0, 3.0), 5.0);
        assert_eq!(one("math.subtract@1", 2.0, 3.0), -1.0);
        assert_eq!(one("math.multiply@1", 2.0, 3.0), 6.0);
        assert_eq!(one("math.divide@1", 3.0, 2.0), 1.5);
        assert_eq!(one("math.power@1", 2.0, 10.0), 1024.0);
        assert_eq!(one("math.min@1", 2.0, 3.0), 2.0);
        assert_eq!(one("math.max@1", 2.0, 3.0), 3.0);
        assert_eq!(one("math.atan2@1", 1.0, 0.0), std::f64::consts::FRAC_PI_2);
        assert_eq!(
            run("math.add@1", vec![p(1.0, 0.0, 0.0), v(0.0, 2.0, 0.0)]).item(0),
            Value::Point(DVec3::new(1.0, 2.0, 0.0))
        );
        assert_eq!(
            run("math.subtract@1", vec![p(1.0, 1.0, 0.0), p(0.0, 1.0, 0.0)]).item(0),
            Value::Vector(DVec3::X)
        );
        assert_eq!(
            run("math.multiply@1", vec![n(2.0), v(1.0, 0.0, 0.0)]).item(0),
            Value::Vector(DVec3::new(2.0, 0.0, 0.0))
        );
        assert!(
            crate::nodes::testing::run_with("math.add@1", vec![n(1.0), v(1.0, 0.0, 0.0)], &[])
                .is_err()
        );
        let z = run("math.divide@1", vec![n(1.0), n(0.0)]);
        assert!(z.none(0) && z.warnings[0].contains("zero"));
        let nan = run("math.power@1", vec![n(-8.0), n(0.5)]);
        assert!(nan.none(0) && !nan.warnings.is_empty());
        assert_eq!(num(run("math.negate@1", vec![n(2.0)]).item(0)), -2.0);
        assert_eq!(num(run("math.abs@1", vec![n(-2.0)]).item(0)), 2.0);
        assert_eq!(
            num(run(
                "math.round@1",
                vec![n(2.346), Input::Item(Value::Integer(2))]
            )
            .item(0)),
            2.35
        );
        assert_eq!(
            num(run(
                "math.round@1",
                vec![n(1250.0), Input::Item(Value::Integer(-2))]
            )
            .item(0)),
            1300.0
        );
        assert_eq!(num(run("math.sin@1", vec![n(0.0)]).item(0)), 0.0);
        assert_eq!(num(run("math.cos@1", vec![n(0.0)]).item(0)), 1.0);
        assert!(
            (num(run("math.tan@1", vec![n(std::f64::consts::FRAC_PI_4)]).item(0)) - 1.0).abs()
                < 1e-12
        );
    }

    #[test]
    fn comparisons_and_logic() {
        let cmp = |op: &str, a: f64, bb: f64| {
            run_with(
                "math.compare@1",
                vec![n(a), n(bb)],
                &[("operator", Value::Text(op.into()))],
            )
            .unwrap()
            .item(0)
        };
        assert_eq!(cmp("<", 1.0, 2.0), Value::Bool(true));
        assert_eq!(cmp(">=", 2.0, 2.0), Value::Bool(true));
        assert_eq!(cmp("=", 1.0, 1.0 + 1e-12), Value::Bool(true));
        assert_eq!(cmp("!=", 1.0, 2.0), Value::Bool(true));
        assert!(run_with(
            "math.compare@1",
            vec![n(1.0), n(2.0)],
            &[("operator", Value::Text("~".into()))]
        )
        .is_err());
        assert_eq!(
            run("math.and@1", vec![b(true), b(false)]).item(0),
            Value::Bool(false)
        );
        assert_eq!(
            run("math.or@1", vec![b(true), b(false)]).item(0),
            Value::Bool(true)
        );
        assert_eq!(run("math.not@1", vec![b(true)]).item(0), Value::Bool(false));
    }
}
