// SPDX-License-Identifier: AGPL-3.0-or-later
//! Input nodes: values typed on the canvas, and the slider. Each holds its
//! values as the constant of its `value` input, so a node can hold a list.

use super::{def, item, opt};
use crate::node::{Call, Group};
use crate::registry::Registry;
use crate::value::{Value, ValueType as T};

fn pass(c: &mut Call) -> Result<(), String> {
    let v = c.value(0)?.clone();
    c.set(0, v);
    Ok(())
}

fn slider(c: &mut Call) -> Result<(), String> {
    let (lo, hi) = (c.option_num("min"), c.option_num("max"));
    // A range read from a file may hold anything: NaN would make `clamp`
    // panic, so a range that is not finite is refused.
    if !lo.is_finite() || !hi.is_finite() {
        return Err(format!(
            "the slider range {lo} to {hi} is not made of finite numbers"
        ));
    }
    let (lo, hi) = (lo.min(hi), lo.max(hi));
    let v = c.num(0)?;
    if !v.is_finite() {
        return Err(format!("the slider value {v} is not a finite number"));
    }
    let mut out = v.clamp(lo, hi);
    if out != v {
        c.warn(format!("{v} is outside {lo} to {hi}; {out} is used"));
    }
    if c.option_bool("integer") {
        out = out.round();
    }
    c.set(0, Value::Number(out));
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    for (id, title, ty, default, summary) in [
        (
            "input.number@1",
            "Number",
            T::Number,
            Value::Number(0.0),
            "Gives the numbers typed into it.",
        ),
        (
            "input.integer@1",
            "Integer",
            T::Integer,
            Value::Integer(0),
            "Gives the whole numbers typed into it.",
        ),
        (
            "input.boolean@1",
            "Toggle",
            T::Bool,
            Value::Bool(false),
            "Gives the true or false values typed into it.",
        ),
        (
            "input.text@1",
            "Text",
            T::Text,
            Value::Text(String::new()),
            "Gives the texts typed into it.",
        ),
    ] {
        r.add(def(
            id,
            title,
            Group::Input,
            summary,
            vec![item("value", ty, "The values.").default(default)],
            vec![item("value", ty, "The same values.")],
            pass,
        ));
    }
    let mut d = def(
        "input.slider@1",
        "Slider",
        Group::Input,
        "Gives a number held between a lowest and a highest value.",
        vec![item("value", T::Number, "The number set.").default(Value::Number(0.0))],
        vec![item(
            "value",
            T::Number,
            "The number, held in the hard range.",
        )],
        slider,
    );
    d.options = vec![
        opt("min", Value::Number(0.0), "The lowest value given (hard)."),
        opt(
            "max",
            Value::Number(10.0),
            "The highest value given (hard).",
        ),
        opt(
            "soft_min",
            Value::Number(0.0),
            "The left end of the drag range on the canvas.",
        ),
        opt(
            "soft_max",
            Value::Number(10.0),
            "The right end of the drag range on the canvas.",
        ),
        opt("integer", Value::Bool(false), "Round to whole numbers."),
    ];
    r.add(d);
}

#[cfg(test)]
mod tests {
    use crate::nodes::testing::*;
    use crate::value::Value;

    #[test]
    fn inputs_pass_and_the_slider_holds_its_range() {
        assert_eq!(
            run("input.number@1", vec![n(2.5)]).item(0),
            Value::Number(2.5)
        );
        let t = run(
            "input.text@1",
            vec![crate::Input::Item(Value::Text("a".into()))],
        );
        assert_eq!(t.item(0), Value::Text("a".into()));
        let s = run_with(
            "input.slider@1",
            vec![n(12.4)],
            &[("integer", Value::Bool(true))],
        )
        .unwrap();
        assert_eq!(s.item(0), Value::Number(10.0));
        assert_eq!(s.warnings.len(), 1);
        let s = run_with(
            "input.slider@1",
            vec![n(3.6)],
            &[("integer", Value::Bool(true))],
        )
        .unwrap();
        assert_eq!(s.item(0), Value::Number(4.0));
    }

    // A NaN range is an error of the node: `clamp` panics on one.
    #[test]
    fn a_slider_with_a_range_that_is_not_finite_is_an_error_not_a_panic() {
        let nan = Value::Number(f64::NAN);
        for opts in [
            vec![("min", nan.clone()), ("max", nan.clone())],
            vec![("min", nan.clone())],
            vec![("max", Value::Number(f64::INFINITY))],
        ] {
            let Err(e) = run_with("input.slider@1", vec![n(1.0)], &opts) else {
                panic!("{opts:?} gave a value")
            };
            assert!(e.contains("finite"), "{e}");
        }
        let Err(e) = run_with("input.slider@1", vec![n(f64::NAN)], &[]) else {
            panic!("NaN gave a value")
        };
        assert!(e.contains("finite"), "{e}");
    }
}
