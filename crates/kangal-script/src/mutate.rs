// SPDX-License-Identifier: AGPL-3.0-or-later
//! What changes a list or a map in its variable: `a[i] = v`, `a.push(v)`.

use crate::ast::BinaryOp;
use crate::operators::{binary, compare, position};
use crate::value::{key_size, Value};
use std::sync::Arc;

type Made = Result<Value, String>;
type Change = fn(&mut Value, &[Value]) -> Made;

/// Name, how many values it takes (least, most), what it does.
const CHANGES: [(&str, usize, usize, Change); 7] = [
    ("push", 1, 1, push),
    ("pop", 0, 0, pop),
    ("insert", 2, 2, insert),
    ("remove", 1, 1, remove),
    ("clear", 0, 0, clear),
    ("sort", 0, 0, sort),
    ("reverse", 0, 0, reverse),
];

/// The changing function `name`: its number and how many values it takes.
pub(crate) fn find(name: &str) -> Option<(u16, usize, usize)> {
    let at = CHANGES.iter().position(|c| c.0 == name)?;
    Some((at as u16, CHANGES[at].1, CHANGES[at].2))
}

/// What change `f` of `of` costs beyond a copy: a sort looks at every value
/// many times, others move what lies behind.
pub(crate) fn cost(f: u16, of: &Value) -> u64 {
    let Value::List(list) = of else {
        return 0;
    };
    let size = of.size() as u64;
    let moved = list.items().len() as u64 / 64;
    match CHANGES[usize::from(f)].0 {
        "sort" => size.saturating_mul(u64::from(size.max(2).ilog2()) + 1) / 8,
        "insert" | "remove" | "reverse" => moved,
        _ => 0,
    }
}

pub(crate) fn apply(f: u16, of: &mut Value, arguments: &[Value]) -> Made {
    (CHANGES[usize::from(f)].3)(of, arguments)
}

/// Runs `f` on the part of `root` that `path` leads to. What is shared with
/// another variable is copied on the way; `cost` grows by its size.
pub(crate) fn with_part(
    root: &mut Value,
    path: &[Value],
    cost: &mut u64,
    f: &mut dyn FnMut(&mut Value) -> Made,
) -> Made {
    let Some((first, rest)) = path.split_first() else {
        // What `f` changes is copied first when another variable holds it.
        *cost += match root {
            Value::List(l) => copied(Arc::strong_count(l), l.items().len()),
            Value::Map(m) => copied(Arc::strong_count(m), m.entries().len()),
            _ => 0,
        };
        return f(root);
    };
    match root {
        Value::List(shared) => {
            *cost += copied(Arc::strong_count(shared), shared.items().len());
            let list = Arc::make_mut(shared);
            let at = position(first, list.items().len())?;
            let before = list.items()[at].size();
            let Some(item) = list.item_mut(at) else {
                return Err("there is no such item".into());
            };
            let made = with_part(item, rest, cost, f)?;
            list.resized(at, before)?;
            Ok(made)
        }
        Value::Map(shared) => {
            *cost += copied(Arc::strong_count(shared), shared.entries().len());
            let Some(key) = first.as_text() else {
                return Err(format!(
                    "a map is asked with a text, here is {}",
                    first.kind()
                ));
            };
            let map = Arc::make_mut(shared);
            let Some(before) = map.entries().get(key).map(Value::size) else {
                return Err(format!("the map has no {key}"));
            };
            let Some(entry) = map.entry_mut(key) else {
                return Err(format!("the map has no {key}"));
            };
            let made = with_part(entry, rest, cost, f)?;
            map.resized(key, before)?;
            Ok(made)
        }
        v => Err(format!("{} has no parts", v.kind())),
    }
}

/// What copying `count` items costs, when another variable holds them too.
fn copied(holders: usize, count: usize) -> u64 {
    if holders > 1 {
        count as u64 / 4
    } else {
        0
    }
}

/// `of[index] = value`, or `of[index] op= value`.
pub(crate) fn set(of: &mut Value, index: &Value, op: Option<BinaryOp>, value: &Value) -> Made {
    let new = |old: Option<&Value>| match (op, old) {
        (None, _) => Ok(value.clone()),
        (Some(op), Some(old)) => binary(op, old, value),
        (Some(_), None) => Err("there is nothing yet to change; give it a value first".to_owned()),
    };
    match of {
        Value::List(shared) => {
            let list = Arc::make_mut(shared);
            let at = position(index, list.items().len())?;
            let old = &list.items()[at];
            let (size, new) = (old.size(), new(Some(old))?);
            let put = new.clone();
            list.change(size, Some(&put), |items| items[at] = new)?;
        }
        Value::Map(shared) => {
            let Some(key) = index.as_text() else {
                return Err(format!(
                    "a map is asked with a text, here is {}",
                    index.kind()
                ));
            };
            let map = Arc::make_mut(shared);
            let old = map.entries().get(key);
            let added = if old.is_none() { key_size(key) } else { 0 };
            let (size, new) = (old.map_or(0, Value::size), new(old)?);
            let put = new.clone();
            map.change(size, added, Some(&put), |entries| {
                entries.insert(key.into(), new)
            })?;
        }
        v => return Err(format!("{} has no parts to change", v.kind())),
    }
    Ok(Value::Nil)
}

/// The list to change with function `name`.
fn list<'v>(of: &'v mut Value, name: &str) -> Result<&'v mut crate::value::List, String> {
    match of {
        Value::List(shared) => Ok(Arc::make_mut(shared)),
        v => Err(format!("{name} changes a list, here is {}", v.kind())),
    }
}

fn push(of: &mut Value, arguments: &[Value]) -> Made {
    let new = &arguments[0];
    list(of, "push")?.change(0, Some(new), |items| items.push(new.clone()))?;
    Ok(Value::Nil)
}

fn pop(of: &mut Value, _: &[Value]) -> Made {
    let list = list(of, "pop")?;
    let Some(size) = list.items().last().map(Value::size) else {
        return Err("the list is empty".into());
    };
    Ok(list.change(size, None, Vec::pop)?.unwrap_or_default())
}

fn insert(of: &mut Value, arguments: &[Value]) -> Made {
    let (index, new) = (&arguments[0], &arguments[1]);
    let list = list(of, "insert")?;
    // One place more than there are items: behind the last.
    let at = position(index, list.items().len() + 1)?;
    list.change(0, Some(new), |items| items.insert(at, new.clone()))?;
    Ok(Value::Nil)
}

/// Takes an item out of a list by its index, or out of a map by its key.
fn remove(of: &mut Value, arguments: &[Value]) -> Made {
    if let Value::Map(shared) = of {
        let map = Arc::make_mut(shared);
        let key = arguments[0].as_text().unwrap_or_default();
        let Some(size) = map.entries().get(key).map(Value::size) else {
            return Err(format!("the map has no {key}"));
        };
        let gone = map.change(size + key_size(key), 0, None, |entries| entries.remove(key))?;
        return Ok(gone.unwrap_or_default());
    }
    let list = list(of, "remove")?;
    let at = position(&arguments[0], list.items().len())?;
    let size = list.items()[at].size();
    list.change(size, None, |items| items.remove(at))
}

fn clear(of: &mut Value, _: &[Value]) -> Made {
    *of = match of {
        Value::Map(_) => Value::map(Default::default())?,
        Value::List(_) => Value::list(Vec::new())?,
        v => return Err(format!("clear empties a list or map, here is {}", v.kind())),
    };
    Ok(Value::Nil)
}

fn sort(of: &mut Value, _: &[Value]) -> Made {
    let list = list(of, "sort")?;
    let mut wrong = None;
    list.change(0, None, |items| {
        items.sort_by(|a, b| {
            compare(a, b).unwrap_or_else(|e| {
                wrong.get_or_insert(e);
                std::cmp::Ordering::Equal
            })
        });
    })?;
    match wrong {
        Some(e) => Err(e),
        None => Ok(Value::Nil),
    }
}

fn reverse(of: &mut Value, _: &[Value]) -> Made {
    list(of, "reverse")?.change(0, None, |items| items.reverse())?;
    Ok(Value::Nil)
}
