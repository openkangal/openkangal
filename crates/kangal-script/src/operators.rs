// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the signs between values do.

use crate::ast::{BinaryOp, UnaryOp};
use crate::value::{whole, Value};
use std::cmp::Ordering;

type Made = Result<Value, String>;

/// A number that can be counted with; an infinite one or none is an error
/// where it arises, not somewhere later.
pub(crate) fn number(n: f64) -> Made {
    if n.is_finite() {
        Ok(Value::Number(n))
    } else {
        Err("the result is no number (a division by zero, a root of a negative number, or too large)".into())
    }
}

pub(crate) fn unary(op: UnaryOp, of: &Value) -> Made {
    match (op, of) {
        (UnaryOp::Negate, Value::Number(n)) => Ok(Value::Number(-n)),
        (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
        (UnaryOp::Negate, v) => Err(format!("`-` needs a number, here is {}", v.kind())),
        (UnaryOp::Not, v) => Err(format!("`!` needs true or false, here is {}", v.kind())),
    }
}

/// `a op b`; texts are joined by the machine, which knows the names of
/// objects.
pub(crate) fn binary(op: BinaryOp, a: &Value, b: &Value) -> Made {
    use BinaryOp as O;
    match op {
        O::Equal => return Ok(Value::Bool(a == b)),
        O::Different => return Ok(Value::Bool(a != b)),
        O::Less | O::LessOrEqual | O::Greater | O::GreaterOrEqual => {
            let order = compare(a, b)?;
            return Ok(Value::Bool(match op {
                O::Less => order.is_lt(),
                O::LessOrEqual => order.is_le(),
                O::Greater => order.is_gt(),
                _ => order.is_ge(),
            }));
        }
        O::Add => {
            if let (Value::List(a), Value::List(b)) = (a, b) {
                let mut items = a.items().to_vec();
                items.extend_from_slice(b.items());
                return Value::list(items);
            }
        }
        _ => {}
    }
    let (Value::Number(x), Value::Number(y)) = (a, b) else {
        let sign = sign(op);
        let (a, b) = (a.kind(), b.kind());
        return Err(format!("`{sign}` needs two numbers, here are {a} and {b}"));
    };
    number(match op {
        O::Add => x + y,
        O::Subtract => x - y,
        O::Multiply => x * y,
        O::Divide => x / y,
        O::Remainder => x % y,
        _ => x.powf(*y),
    })
}

fn sign(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Subtract => "-",
        BinaryOp::Multiply => "*",
        BinaryOp::Divide => "/",
        BinaryOp::Remainder => "%",
        BinaryOp::Power => "**",
        BinaryOp::Equal => "==",
        BinaryOp::Different => "!=",
        BinaryOp::Less => "<",
        BinaryOp::LessOrEqual => "<=",
        BinaryOp::Greater => ">",
        BinaryOp::GreaterOrEqual => ">=",
    }
}

/// The order of two numbers or two texts.
pub(crate) fn compare(a: &Value, b: &Value) -> Result<Ordering, String> {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => Ok(a.total_cmp(b)),
        (Value::Text(a), Value::Text(b)) => Ok(a.cmp(b)),
        _ => {
            let (a, b) = (a.kind(), b.kind());
            Err(format!(
                "{a} and {b} have no order: compare two numbers or two texts"
            ))
        }
    }
}

pub(crate) fn range(from: &Value, to: &Value, with_last: bool) -> Made {
    match (from.as_whole(), to.as_whole()) {
        (Some(a), Some(b)) => Ok(Value::Range(a, if with_last { b + 1 } else { b })),
        _ => Err("a range goes from a whole number to a whole number".into()),
    }
}

/// Which of `count` items `index` names: from 0, or from the end for a
/// negative one.
pub(crate) fn position(index: &Value, count: usize) -> Result<usize, String> {
    let Some(i) = index.as_whole() else {
        return Err(format!(
            "an index is a whole number, here is {}",
            index.kind()
        ));
    };
    let at = if i < 0 { i + count as i64 } else { i };
    match usize::try_from(at).ok().filter(|i| *i < count) {
        Some(i) => Ok(i),
        None if count == 0 => Err(format!("there is no item {i}: the list is empty")),
        None => Err(format!(
            "there is no item {i}: the list has {count}, from 0 to {}",
            count - 1
        )),
    }
}

/// `of[index]`, for everything but objects of the host.
pub(crate) fn index(of: &Value, index: &Value) -> Made {
    match of {
        Value::List(l) => Ok(l.items()[position(index, l.items().len())?].clone()),
        Value::Map(m) => {
            let Some(key) = index.as_text() else {
                return Err(format!(
                    "a map is asked with a text, here is {}",
                    index.kind()
                ));
            };
            match m.entries().get(key) {
                Some(v) => Ok(v.clone()),
                None => Err(format!("the map has no {key}")),
            }
        }
        Value::Text(t) => {
            let count = t.chars().count();
            let c = t.chars().nth(position(index, count)?);
            Ok(Value::text(c.map(String::from).unwrap_or_default()))
        }
        Value::Range(a, b) => {
            let count = usize::try_from(b - a).unwrap_or(0);
            let i = position(index, count)?;
            Ok(Value::Number((a + i as i64) as f64))
        }
        v => Err(format!("{} has no parts", v.kind())),
    }
}

/// Item `i` of what a `for` goes through; `None` after the last.
pub(crate) fn item(of: &Value, i: usize) -> Result<Option<Value>, String> {
    Ok(match of {
        Value::List(l) => l.items().get(i).cloned(),
        Value::Map(m) => m.entries().keys().nth(i).map(|k| Value::Text(k.clone())),
        Value::Range(a, b) => {
            let n = a.saturating_add(i as i64);
            (n < *b).then_some(Value::Number(n as f64))
        }
        v => {
            let kind = v.kind();
            return Err(format!(
                "`for` goes through a list, a map or a range, here is {kind}"
            ));
        }
    })
}

/// The whole number of `v`, for the function `name`.
pub(crate) fn whole_of(v: f64, name: &str) -> Result<i64, String> {
    whole(v).ok_or_else(|| format!("{name} needs a whole number"))
}
