// SPDX-License-Identifier: AGPL-3.0-or-later
//! More number nodes (docs/design/artisan-core.md §17): totals of lists,
//! random numbers, parts of domains, and functions of one number.

use super::{def, item, list};
use crate::node::{Call, Group, RunFn};
use crate::registry::Registry;
use crate::value::{Domain, Value, ValueType as T};

/// The most numbers or domains one of these nodes makes in a run.
const MAX_COUNT: i64 = 1_000_000;

fn numbers(c: &Call, port: usize) -> Result<Vec<f64>, String> {
    let read = |v: &Value| {
        v.as_number()
            .ok_or_else(|| format!("{v} in the list is not a number"))
    };
    c.list(port).iter().map(read).collect()
}

fn total(c: &mut Call) -> Result<(), String> {
    let x = numbers(c, 0)?;
    let mut sum = 0.0;
    let running: Vec<Value> = x
        .iter()
        .map(|v| {
            sum += v;
            Value::Number(sum)
        })
        .collect();
    c.set(0, Value::Number(sum));
    c.set(1, Value::Number(x.iter().product()));
    if !x.is_empty() {
        c.set(2, Value::Number(sum / x.len() as f64));
    }
    c.set_list(3, running);
    Ok(())
}

/// The next number of a fixed sequence that looks random (splitmix64).
fn next_random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn counted(c: &Call, port: usize) -> Result<i64, String> {
    let n = c.int(port)?;
    if !(0..=MAX_COUNT).contains(&n) {
        return Err(format!("the count {n} is not between 0 and {MAX_COUNT}"));
    }
    Ok(n)
}

fn random(c: &mut Call) -> Result<(), String> {
    let d = c.domain(0)?;
    let n = counted(c, 1)?;
    let mut state = c.int(2)? as u64;
    let out = (0..n)
        .map(|_| {
            // 53 random bits: a number from 0 to just below 1.
            let t = (next_random(&mut state) >> 11) as f64 / (1u64 << 53) as f64;
            Value::Number(d.start + (d.end - d.start) * t)
        })
        .collect();
    c.set_list(0, out);
    Ok(())
}

fn split_domain(c: &mut Call) -> Result<(), String> {
    let d = c.domain(0)?;
    let n = counted(c, 1)?;
    if n == 0 {
        return Err("a domain is split into one part or more".into());
    }
    let at = |k: i64| d.start + (d.end - d.start) * k as f64 / n as f64;
    let parts = (0..n).map(|k| {
        Value::Domain(Domain {
            start: at(k),
            end: at(k + 1),
        })
    });
    let parts = parts.collect();
    c.set_list(0, parts);
    Ok(())
}

fn inside(c: &mut Call) -> Result<(), String> {
    let (x, d) = (c.num(0)?, c.domain(1)?);
    let (lo, hi) = (d.start.min(d.end), d.start.max(d.end));
    c.set(0, Value::Bool((lo..=hi).contains(&x)));
    c.set(1, Value::Number(x.clamp(lo, hi)));
    Ok(())
}

fn modulo(c: &mut Call) -> Result<(), String> {
    let (a, b) = (c.num(0)?, c.num(1)?);
    if b == 0.0 {
        c.warn("a remainder of a division by zero is left out");
        return Ok(());
    }
    c.set(0, Value::Number(a.rem_euclid(b)));
    c.set(1, Value::Number(a.div_euclid(b)));
    Ok(())
}

/// Sets `f(x)`, or warns where it has no value.
fn function(c: &mut Call, f: fn(f64) -> f64) -> Result<(), String> {
    let x = c.num(0)?;
    let y = f(x);
    if y.is_finite() {
        c.set(0, Value::Number(y));
    } else {
        c.warn(format!("there is no value at {x}; it is left out"));
    }
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    let unit = || {
        Value::Domain(Domain {
            start: 0.0,
            end: 1.0,
        })
    };
    let result = |name, summary| item(name, T::Number, summary);
    r.add(def(
        "math.total@1",
        "Total",
        Group::Maths,
        "Adds up a list of numbers.",
        vec![list("numbers", T::Number, "The numbers.")],
        vec![
            result("sum", "Their sum."),
            result("product", "Their product."),
            result("mean", "Their mean."),
            list("running", T::Number, "The sum up to each number."),
        ],
        total,
    ));
    r.add(def(
        "seq.random@1",
        "Random",
        Group::Sequences,
        "Gives numbers spread at random over a domain; the same seed gives the same numbers.",
        vec![
            item("domain", T::Domain, "Where they lie.").default(unit()),
            item("count", T::Integer, "How many.").default(Value::Integer(10)),
            item("seed", T::Integer, "Another number gives other numbers.")
                .default(Value::Integer(1)),
        ],
        vec![list("numbers", T::Number, "The numbers.")],
        random,
    ));
    r.add(def(
        "seq.split_domain@1",
        "Split domain",
        Group::Sequences,
        "Cuts a domain into equal parts.",
        vec![
            item("domain", T::Domain, "The domain.").default(unit()),
            item("count", T::Integer, "How many parts.").default(Value::Integer(4)),
        ],
        vec![list("parts", T::Domain, "The parts, in order.")],
        split_domain,
    ));
    r.add(def(
        "seq.inside@1",
        "Inside domain",
        Group::Sequences,
        "Says whether a number lies in a domain, and holds it there.",
        vec![
            item("value", T::Number, "The number.").default(Value::Number(0.0)),
            item("domain", T::Domain, "The domain, ends included.").default(unit()),
        ],
        vec![
            item("inside", T::Bool, "Whether it lies in the domain."),
            result("held", "The number, or the nearer end of the domain."),
        ],
        inside,
    ));
    r.add(def(
        "math.modulo@1",
        "Remainder",
        Group::Maths,
        "Divides with a remainder, which is never below zero.",
        vec![
            item("a", T::Number, "The number divided.").default(Value::Number(0.0)),
            item("b", T::Number, "The divisor.").default(Value::Number(2.0)),
        ],
        vec![
            result("remainder", "What is left."),
            result("quotient", "How often the divisor goes in."),
        ],
        modulo,
    ));
    let functions: [(&'static str, &'static str, &'static str, RunFn); 7] = [
        (
            "math.sqrt@1",
            "Square root",
            "The square root of a number.",
            |c| function(c, f64::sqrt),
        ),
        (
            "math.exp@1",
            "Exponential",
            "e to the power of a number.",
            |c| function(c, f64::exp),
        ),
        (
            "math.ln@1",
            "Logarithm",
            "The natural logarithm of a number.",
            |c| function(c, f64::ln),
        ),
        (
            "math.asin@1",
            "Arc sine",
            "The angle, in radians, that has a sine.",
            |c| function(c, f64::asin),
        ),
        (
            "math.acos@1",
            "Arc cosine",
            "The angle, in radians, that has a cosine.",
            |c| function(c, f64::acos),
        ),
        (
            "math.radians@1",
            "To radians",
            "Turns degrees into radians.",
            |c| function(c, f64::to_radians),
        ),
        (
            "math.degrees@1",
            "To degrees",
            "Turns radians into degrees.",
            |c| function(c, f64::to_degrees),
        ),
    ];
    for (id, title, summary, run) in functions {
        // What goes in and comes out, where that is an angle.
        let (number, value) = match id {
            "math.asin@1" | "math.acos@1" => ("The number.", "The angle, in radians."),
            "math.radians@1" => ("The angle, in degrees.", "The angle, in radians."),
            "math.degrees@1" => ("The angle, in radians.", "The angle, in degrees."),
            _ => ("The number.", "The value."),
        };
        r.add(def(
            id,
            title,
            Group::Maths,
            summary,
            vec![item("value", T::Number, number).default(Value::Number(0.0))],
            vec![result("result", value)],
            run,
        ));
    }
}

#[cfg(test)]
mod tests {
    use crate::nodes::testing::*;
    use crate::{Domain, Input, Value};

    fn numbers(v: &[f64]) -> Input {
        Input::List(v.iter().map(|x| Value::Number(*x)).collect())
    }

    fn i(v: i64) -> Input {
        Input::Item(Value::Integer(v))
    }

    fn domain(start: f64, end: f64) -> Input {
        Input::Item(Value::Domain(Domain { start, end }))
    }

    #[test]
    fn lists_are_totalled() {
        let r = run("math.total@1", vec![numbers(&[1.0, 2.0, 3.0, 4.0])]);
        assert_eq!([0, 1, 2].map(|o| num(r.item(o))), [10.0, 24.0, 2.5]);
        let running: Vec<f64> = r.list(3).into_iter().map(num).collect();
        assert_eq!(running, [1.0, 3.0, 6.0, 10.0]);
    }

    #[test]
    fn random_numbers_stay_in_their_domain_and_follow_the_seed() {
        let of = |seed| -> Vec<f64> {
            let r = run("seq.random@1", vec![domain(5.0, 8.0), i(2000), i(seed)]);
            r.list(0).into_iter().map(num).collect()
        };
        let a = of(1);
        assert!(a.iter().all(|x| (5.0..8.0).contains(x)));
        let mean = a.iter().sum::<f64>() / 2000.0;
        assert!((mean - 6.5).abs() < 0.1, "{mean}");
        assert_eq!(a, of(1));
        assert_ne!(a, of(2));
        assert!(run_with("seq.random@1", vec![domain(0.0, 1.0), i(-1), i(1)], &[]).is_err());
    }

    #[test]
    fn domains_and_functions() {
        let r = run("seq.split_domain@1", vec![domain(0.0, 10.0), i(4)]);
        let last = Value::Domain(Domain {
            start: 7.5,
            end: 10.0,
        });
        assert_eq!(r.list(0)[3], last);
        let r = run("seq.inside@1", vec![n(12.0), domain(0.0, 10.0)]);
        assert_eq!(
            (r.item(0), r.item(1)),
            (Value::Bool(false), Value::Number(10.0))
        );
        let r = run("math.modulo@1", vec![n(-1.0), n(4.0)]);
        assert_eq!((num(r.item(0)), num(r.item(1))), (3.0, -1.0));
        assert_eq!(num(run("math.sqrt@1", vec![n(9.0)]).item(0)), 3.0);
        assert!(run("math.ln@1", vec![n(0.0)]).none(0));
        assert_eq!(
            num(run("math.degrees@1", vec![n(std::f64::consts::PI)]).item(0)),
            180.0
        );
    }
}
