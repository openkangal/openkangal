// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nodes that treat lists as sets (docs/design/artisan-core.md §17): the
//! distinct values, what two lists share, where a value is.

use super::{def, list};
use crate::hash::Fnv;
use crate::node::{Call, Group};
use crate::registry::Registry;
use crate::value::{Value, ValueType as T};
use std::collections::HashMap;

/// What makes two values the same: their content.
fn key(v: &Value) -> u64 {
    let mut h = Fnv::new();
    // A whole number is the same whichever way it is written.
    match v {
        Value::Integer(i) => Value::Number(*i as f64).hash(&mut h),
        v => v.hash(&mut h),
    }
    h.finish()
}

fn distinct(c: &mut Call) -> Result<(), String> {
    let mut place: HashMap<u64, usize> = HashMap::new();
    let mut out: Vec<Value> = Vec::new();
    let mut map: Vec<Value> = Vec::new();
    for v in c.list(0) {
        let k = *place.entry(key(&v)).or_insert(out.len());
        if k == out.len() {
            out.push(v);
        }
        map.push(Value::Integer(k as i64));
    }
    c.set_list(0, out);
    c.set_list(1, map);
    Ok(())
}

fn combine(c: &mut Call) -> Result<(), String> {
    let (a, b) = (c.list(0), c.list(1));
    let of = |l: &[Value]| l.iter().map(key).collect::<std::collections::HashSet<_>>();
    let (in_a, in_b) = (of(&a), of(&b));
    let once = |l: Vec<Value>, keep: &dyn Fn(u64) -> bool| -> Vec<Value> {
        let mut seen = std::collections::HashSet::new();
        l.into_iter()
            .filter(|v| {
                let k = key(v);
                keep(k) && seen.insert(k)
            })
            .collect()
    };
    let union = once(a.iter().chain(&b).cloned().collect(), &|_| true);
    let shared = once(a.clone(), &|k| in_b.contains(&k));
    let only_a = once(a, &|k| !in_b.contains(&k));
    let only_b = once(b, &|k| !in_a.contains(&k));
    for (o, l) in [union, shared, only_a, only_b].into_iter().enumerate() {
        c.set_list(o, l);
    }
    Ok(())
}

fn find(c: &mut Call) -> Result<(), String> {
    let wanted = key(c.value(1)?);
    let at: Vec<Value> = c
        .list(0)
        .iter()
        .enumerate()
        .filter(|(_, v)| key(v) == wanted)
        .map(|(i, _)| Value::Integer(i as i64))
        .collect();
    c.set(1, Value::Integer(at.len() as i64));
    c.set_list(0, at);
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    let g = Group::Lists;
    r.add(def(
        "set.distinct@1",
        "Distinct values",
        g,
        "Gives every value of a list once, in the order they first come.",
        vec![list("list", T::Any, "The values.")],
        vec![
            list("values", T::Any, "The distinct values."),
            list(
                "indices",
                T::Integer,
                "For each item of the list, which distinct value it is.",
            ),
        ],
        distinct,
    ));
    r.add(def(
        "set.combine@1",
        "Compare lists",
        g,
        "Compares two lists as sets: all their values, those in both, and those in one only.",
        vec![
            list("a", T::Any, "The first list."),
            list("b", T::Any, "The second list."),
        ],
        vec![
            list("union", T::Any, "The values of either list, once."),
            list("shared", T::Any, "The values in both."),
            list("only_a", T::Any, "The values only the first list has."),
            list("only_b", T::Any, "The values only the second list has."),
        ],
        combine,
    ));
    r.add(def(
        "set.find@1",
        "Find in list",
        g,
        "Finds where a value stands in a list.",
        vec![
            list("list", T::Any, "The list."),
            super::item("value", T::Any, "The value looked for."),
        ],
        vec![
            list("indices", T::Integer, "Every place it stands at."),
            super::item("count", T::Integer, "How often it is there."),
        ],
        find,
    ));
}

#[cfg(test)]
mod tests {
    use crate::nodes::testing::*;
    use crate::{Input, Value};

    fn numbers(v: &[f64]) -> Input {
        Input::List(v.iter().map(|x| Value::Number(*x)).collect())
    }

    fn list(r: &Ran, o: usize) -> Vec<f64> {
        r.list(o).into_iter().map(num).collect()
    }

    #[test]
    fn values_are_compared_by_content() {
        let r = run("set.distinct@1", vec![numbers(&[3.0, 1.0, 3.0, 2.0, 1.0])]);
        assert_eq!(list(&r, 0), [3.0, 1.0, 2.0]);
        assert_eq!(list(&r, 1), [0.0, 1.0, 0.0, 2.0, 1.0]);
        let r = run(
            "set.combine@1",
            vec![numbers(&[1.0, 2.0, 2.0, 3.0]), numbers(&[3.0, 4.0])],
        );
        assert_eq!(list(&r, 0), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(list(&r, 1), [3.0]);
        assert_eq!(list(&r, 2), [1.0, 2.0]);
        assert_eq!(list(&r, 3), [4.0]);
        let five = Input::Item(Value::Integer(5));
        let r = run("set.find@1", vec![numbers(&[5.0, 1.0, 5.0]), five]);
        assert_eq!(list(&r, 0), [0.0, 2.0]);
        assert_eq!(r.item(1), Value::Integer(2));
    }
}
