// SPDX-License-Identifier: AGPL-3.0-or-later
//! List nodes: each works on one branch at a time.

use super::{def, item, list, opt};
use crate::node::{Call, Group};
use crate::registry::Registry;
use crate::value::{Value, ValueType as T};

/// `i` in a list of `len`, wrapped or not. None when outside and not
/// wrapped, or the list is empty.
fn index(i: i64, len: usize, wrap: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let len = len as i64;
    if wrap {
        Some(i.rem_euclid(len) as usize)
    } else {
        (0..len).contains(&i).then_some(i as usize)
    }
}

fn list_item(c: &mut Call) -> Result<(), String> {
    let l = c.list(0);
    let i = c.int(1)?;
    match index(i, l.len(), c.option_bool("wrap")) {
        Some(k) => c.set(0, l[k].clone()),
        None => c.warn(format!("index {i} is outside the list of {}", l.len())),
    }
    Ok(())
}

fn shift(c: &mut Call) -> Result<(), String> {
    let l = c.list(0);
    let by = c.int(1)?;
    let wrap = c.option_bool("wrap");
    let len = l.len() as i64;
    let out = if len == 0 {
        Vec::new()
    } else if wrap {
        let k = by.rem_euclid(len) as usize;
        l[k..].iter().chain(&l[..k]).cloned().collect()
    } else if by >= 0 {
        l.iter().skip(by.min(len) as usize).cloned().collect()
    } else {
        l[..(len + by).max(0) as usize].to_vec()
    };
    c.set_list(0, out);
    Ok(())
}

fn sort(c: &mut Call) -> Result<(), String> {
    let keys = c.list(0);
    let mut order: Vec<(f64, usize)> = Vec::with_capacity(keys.len());
    for (i, k) in keys.iter().enumerate() {
        let Some(x) = k.as_number() else {
            return Err(format!("item {i} ({k}) is not a number"));
        };
        order.push((x, i));
    }
    // total_cmp and a stable sort: the same order every time.
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    c.set_list(0, order.iter().map(|(_, i)| keys[*i].clone()).collect());
    c.set_list(
        1,
        order
            .iter()
            .map(|(_, i)| Value::Integer(*i as i64))
            .collect(),
    );
    Ok(())
}

fn pattern(c: &Call) -> Result<Vec<bool>, String> {
    let p: Vec<bool> = c
        .list(1)
        .iter()
        .map(|v| matches!(crate::value::convert(v, T::Bool), Ok(Value::Bool(true))))
        .collect();
    if p.is_empty() {
        return Err("the pattern is empty".into());
    }
    Ok(p)
}

fn cull(c: &mut Call) -> Result<(), String> {
    let l = c.list(0);
    let p = pattern(c)?;
    let out = l
        .into_iter()
        .enumerate()
        .filter(|(i, _)| p[i % p.len()])
        .map(|(_, v)| v)
        .collect();
    c.set_list(0, out);
    Ok(())
}

fn dispatch(c: &mut Call) -> Result<(), String> {
    let l = c.list(0);
    let p = pattern(c)?;
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for (i, v) in l.into_iter().enumerate() {
        if p[i % p.len()] {
            a.push(v);
        } else {
            b.push(v);
        }
    }
    c.set_list(0, a);
    c.set_list(1, b);
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    let g = Group::Lists;
    let the_list = || list("list", T::Any, "The list.");
    let mut d = def(
        "list.item@1",
        "List item",
        g,
        "Gives the item at an index of a list (0 is the first).",
        vec![
            the_list(),
            item("index", T::Integer, "The index.").default(Value::Integer(0)),
        ],
        vec![item("item", T::Any, "The item.")],
        list_item,
    );
    d.options = vec![opt(
        "wrap",
        Value::Bool(true),
        "An index past either end counts on from the other end.",
    )];
    r.add(d);
    r.add(def(
        "list.length@1",
        "List length",
        g,
        "Counts the items of a list.",
        vec![the_list()],
        vec![item("length", T::Integer, "How many items.")],
        |c| {
            let n = c.list(0).len() as i64;
            c.set(0, Value::Integer(n));
            Ok(())
        },
    ));
    r.add(def(
        "list.reverse@1",
        "Reverse list",
        g,
        "Gives the list in the other order.",
        vec![the_list()],
        vec![list("list", T::Any, "The list reversed.")],
        |c| {
            let mut l = c.list(0);
            l.reverse();
            c.set_list(0, l);
            Ok(())
        },
    ));
    let mut d = def(
        "list.shift@1",
        "Shift list",
        g,
        "Moves the items of a list towards the start by an offset.",
        vec![
            the_list(),
            item(
                "offset",
                T::Integer,
                "How far; negative moves towards the end.",
            )
            .default(Value::Integer(1)),
        ],
        vec![list("list", T::Any, "The shifted list.")],
        shift,
    );
    d.options = vec![opt(
        "wrap",
        Value::Bool(true),
        "Items that fall off one end come back at the other; off, they are dropped.",
    )];
    r.add(d);
    r.add(def(
        "list.sort@1",
        "Sort list",
        g,
        "Sorts numbers from smallest to largest, equal ones keeping their order.",
        vec![list("keys", T::Number, "The numbers to sort.")],
        vec![
            list("keys", T::Number, "The numbers, sorted."),
            list(
                "indices",
                T::Integer,
                "Where each sorted number was in the list.",
            ),
        ],
        sort,
    ));
    let pat = || {
        list(
            "pattern",
            T::Bool,
            "True or false per item; it repeats when shorter.",
        )
    };
    r.add(def(
        "list.cull@1",
        "Cull pattern",
        g,
        "Keeps the items whose pattern value is true.",
        vec![the_list(), pat()],
        vec![list("list", T::Any, "The items kept.")],
        cull,
    ));
    r.add(def(
        "list.dispatch@1",
        "Dispatch",
        g,
        "Sends each item to a when its pattern value is true, else to b.",
        vec![the_list(), pat()],
        vec![
            list("a", T::Any, "The items with true."),
            list("b", T::Any, "The items with false."),
        ],
        dispatch,
    ));
}

#[cfg(test)]
mod tests {
    use crate::nodes::testing::*;
    use crate::value::Value;
    use crate::Input;

    fn l(v: &[f64]) -> Input {
        Input::List(v.iter().map(|x| Value::Number(*x)).collect())
    }

    fn i(k: i64) -> Input {
        Input::Item(Value::Integer(k))
    }

    fn bools(v: &[bool]) -> Input {
        Input::List(v.iter().map(|x| Value::Bool(*x)).collect())
    }

    fn nums(v: Vec<Value>) -> Vec<f64> {
        v.into_iter().map(num).collect()
    }

    #[test]
    fn list_nodes() {
        let abc = || l(&[1.0, 2.0, 3.0]);
        assert_eq!(num(run("list.item@1", vec![abc(), i(-1)]).item(0)), 3.0);
        let out = run_with(
            "list.item@1",
            vec![abc(), i(5)],
            &[("wrap", Value::Bool(false))],
        )
        .unwrap();
        assert!(out.none(0) && !out.warnings.is_empty());
        assert_eq!(run("list.length@1", vec![abc()]).item(0), Value::Integer(3));
        assert_eq!(
            nums(run("list.reverse@1", vec![abc()]).list(0)),
            [3.0, 2.0, 1.0]
        );
        assert_eq!(
            nums(run("list.shift@1", vec![abc(), i(1)]).list(0)),
            [2.0, 3.0, 1.0]
        );
        assert_eq!(
            nums(run("list.shift@1", vec![abc(), i(-1)]).list(0)),
            [3.0, 1.0, 2.0]
        );
        let cut = run_with(
            "list.shift@1",
            vec![abc(), i(-1)],
            &[("wrap", Value::Bool(false))],
        )
        .unwrap();
        assert_eq!(nums(cut.list(0)), [1.0, 2.0]);
        let s = run("list.sort@1", vec![l(&[3.0, 1.0, 2.0, 1.0])]);
        assert_eq!(nums(s.list(0)), [1.0, 1.0, 2.0, 3.0]);
        assert_eq!(s.list(1), [1, 3, 2, 0].map(Value::Integer).to_vec());
        assert_eq!(
            nums(
                run(
                    "list.cull@1",
                    vec![l(&[1.0, 2.0, 3.0, 4.0]), bools(&[true, false])]
                )
                .list(0)
            ),
            [1.0, 3.0]
        );
        let d = run("list.dispatch@1", vec![abc(), bools(&[false, true])]);
        assert_eq!(nums(d.list(0)), [2.0]);
        assert_eq!(nums(d.list(1)), [1.0, 3.0]);
        assert!(run_with("list.cull@1", vec![abc(), bools(&[])], &[]).is_err());
    }
}
