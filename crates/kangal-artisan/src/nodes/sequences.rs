// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sequence nodes: series, range, domain, remap, bounds and the graph
//! mapper.

use super::{def, item, list, opt};
use crate::node::{Call, Group};
use crate::registry::Registry;
use crate::value::{Domain, Value, ValueType as T};

/// The most values a sequence node makes in one run.
pub const MAX_COUNT: i64 = 1_000_000;

fn count(c: &mut Call, i: usize, what: &str) -> Result<Option<usize>, String> {
    let n = c.int(i)?;
    if n < 0 {
        c.warn(format!("{what} {n} is below zero; nothing is made"));
        return Ok(None);
    }
    if n > MAX_COUNT {
        return Err(format!("{what} {n} is above the limit of {MAX_COUNT}"));
    }
    Ok(Some(n as usize))
}

fn series(c: &mut Call) -> Result<(), String> {
    let (start, step) = (c.num(0)?, c.num(1)?);
    let Some(n) = count(c, 2, "count")? else {
        return Ok(());
    };
    let mut v = Vec::with_capacity(n);
    for k in 0..n {
        if k % 4096 == 0 && c.cancelled() {
            return Ok(());
        }
        // start + k*step, not a running sum: no drift.
        v.push(Value::Number(start + step * k as f64));
    }
    c.set_list(0, v);
    Ok(())
}

fn range(c: &mut Call) -> Result<(), String> {
    let d = c.domain(0)?;
    let Some(steps) = count(c, 1, "steps")? else {
        return Ok(());
    };
    if steps == 0 {
        c.set_list(0, vec![Value::Number(d.start)]);
        return Ok(());
    }
    let mut v = Vec::with_capacity(steps + 1);
    for k in 0..=steps {
        if k % 4096 == 0 && c.cancelled() {
            return Ok(());
        }
        let t = k as f64 / steps as f64;
        v.push(Value::Number(if k == steps {
            d.end
        } else {
            d.start + (d.end - d.start) * t
        }));
    }
    c.set_list(0, v);
    Ok(())
}

fn domain(c: &mut Call) -> Result<(), String> {
    let d = Domain {
        start: c.num(0)?,
        end: c.num(1)?,
    };
    c.set(0, Value::Domain(d));
    Ok(())
}

fn remap(c: &mut Call) -> Result<(), String> {
    let x = c.num(0)?;
    let (s, t) = (c.domain(1)?, c.domain(2)?);
    if s.length() == 0.0 {
        c.warn("the source domain has no length; that item is left out");
        return Ok(());
    }
    let u = (x - s.start) / s.length();
    c.set(0, Value::Number(t.start + u * t.length()));
    Ok(())
}

fn bounds(c: &mut Call) -> Result<(), String> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for v in c.list(0) {
        let x = v
            .as_number()
            .ok_or_else(|| format!("bounds of {v}: not a number"))?;
        lo = lo.min(x);
        hi = hi.max(x);
    }
    if lo > hi {
        c.warn("no numbers: no domain");
        return Ok(());
    }
    c.set(0, Value::Domain(Domain { start: lo, end: hi }));
    Ok(())
}

/// The curves of the graph mapper, by name: each maps 0..1 onto 0..1.
pub const GRAPH_CURVES: [&str; 6] = ["linear", "square", "root", "sine", "bell", "smooth"];

fn graph_curve(name: &str, u: f64) -> Option<f64> {
    use std::f64::consts::PI;
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "linear" => u,
        "square" => u * u,
        "root" => u.max(0.0).sqrt(),
        "sine" => (PI * u).sin(),
        "bell" => (-((u - 0.5) / 0.2).powi(2) / 2.0).exp(),
        "smooth" => u * u * (3.0 - 2.0 * u),
        _ => return None,
    })
}

fn graph_map(c: &mut Call) -> Result<(), String> {
    let x = c.num(0)?;
    let (s, t) = (c.domain(1)?, c.domain(2)?);
    if s.length() == 0.0 {
        c.warn("the source domain has no length; that item is left out");
        return Ok(());
    }
    let curve = c.option_text("curve");
    let u = ((x - s.start) / s.length()).clamp(0.0, 1.0);
    let y = graph_curve(&curve, u).ok_or_else(|| {
        format!(
            "unknown curve '{curve}': use one of {}",
            GRAPH_CURVES.join(", ")
        )
    })?;
    c.set(0, Value::Number(t.start + y * t.length()));
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    let g = Group::Sequences;
    let unit = || {
        Value::Domain(Domain {
            start: 0.0,
            end: 1.0,
        })
    };
    r.add(def(
        "seq.series@1",
        "Series",
        g,
        "Makes count numbers from start, each step more than the one before.",
        vec![
            item("start", T::Number, "The first number.").default(Value::Number(0.0)),
            item("step", T::Number, "The difference between neighbours.")
                .default(Value::Number(1.0)),
            item("count", T::Integer, "How many numbers.").default(Value::Integer(10)),
        ],
        vec![list("series", T::Number, "The numbers.")],
        series,
    ));
    r.add(def(
        "seq.range@1",
        "Range",
        g,
        "Divides a domain into equal steps: steps + 1 numbers, both ends included.",
        vec![
            item("domain", T::Domain, "The domain to divide.").default(unit()),
            item("steps", T::Integer, "How many steps.").default(Value::Integer(10)),
        ],
        vec![list("range", T::Number, "The numbers.")],
        range,
    ));
    r.add(def(
        "seq.domain@1",
        "Domain",
        g,
        "Makes a domain from its two ends.",
        vec![
            item("start", T::Number, "The start.").default(Value::Number(0.0)),
            item("end", T::Number, "The end.").default(Value::Number(1.0)),
        ],
        vec![item("domain", T::Domain, "The domain.")],
        domain,
    ));
    r.add(def(
        "seq.remap@1",
        "Remap",
        g,
        "Moves a number from a source domain to the same place in a target domain.",
        vec![
            item("value", T::Number, "The number.").default(Value::Number(0.0)),
            item("source", T::Domain, "The domain it is in.").default(unit()),
            item("target", T::Domain, "The domain it goes to.").default(unit()),
        ],
        vec![item(
            "result",
            T::Number,
            "The number in the target domain.",
        )],
        remap,
    ));
    r.add(def(
        "seq.bounds@1",
        "Bounds",
        g,
        "Gives the domain from the smallest to the largest number of a list.",
        vec![list("numbers", T::Number, "The numbers.")],
        vec![item(
            "domain",
            T::Domain,
            "From the smallest to the largest.",
        )],
        bounds,
    ));
    let mut mapper = def(
        "seq.graph_map@1",
        "Graph mapper",
        g,
        "Shapes numbers by a curve: the value's place in the source domain (0 to 1) goes through the curve, and the result is placed in the target domain.",
        vec![
            item("value", T::Number, "The number.").default(Value::Number(0.0)),
            item("source", T::Domain, "The domain it is in.").default(unit()),
            item("target", T::Domain, "The domain it goes to.").default(unit()),
        ],
        vec![item("result", T::Number, "The shaped number in the target domain.")],
        graph_map,
    );
    mapper.options.push(opt(
        "curve",
        Value::Text("linear".into()),
        "The curve: linear, square, root, sine (0 at both ends, 1 in the middle), bell or smooth (an S curve). Values outside the source domain are held at its ends.",
    ));
    r.add(mapper);
}

#[cfg(test)]
mod tests {
    use crate::nodes::testing::*;
    use crate::value::{Domain, Value};
    use crate::Input;

    fn d(a: f64, b: f64) -> Input {
        Input::Item(Value::Domain(Domain { start: a, end: b }))
    }

    fn i(k: i64) -> Input {
        Input::Item(Value::Integer(k))
    }

    fn nums(v: Vec<Value>) -> Vec<f64> {
        v.into_iter().map(num).collect()
    }

    #[test]
    fn series_range_domain_remap() {
        assert_eq!(
            nums(run("seq.series@1", vec![n(1.0), n(0.5), i(4)]).list(0)),
            [1.0, 1.5, 2.0, 2.5]
        );
        let neg = run("seq.series@1", vec![n(0.0), n(1.0), i(-1)]);
        assert!(neg.none(0) && !neg.warnings.is_empty());
        assert!(run_with("seq.series@1", vec![n(0.0), n(1.0), i(2_000_000)], &[]).is_err());
        assert_eq!(
            nums(run("seq.range@1", vec![d(0.0, 1.0), i(4)]).list(0)),
            [0.0, 0.25, 0.5, 0.75, 1.0]
        );
        assert_eq!(
            run("seq.domain@1", vec![n(2.0), n(5.0)]).item(0),
            Value::Domain(Domain {
                start: 2.0,
                end: 5.0
            })
        );
        assert_eq!(
            num(run("seq.remap@1", vec![n(5.0), d(0.0, 10.0), d(100.0, 200.0)]).item(0)),
            150.0
        );
        assert!(run("seq.remap@1", vec![n(5.0), d(1.0, 1.0), d(0.0, 1.0)]).none(0));
    }
}
