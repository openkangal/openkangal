// SPDX-License-Identifier: AGPL-3.0-or-later
//! The functions every script has: counting, texts, lists. None of them
//! reaches the program or the machine it runs on. Angles are in degrees.

use crate::operators::{number, position, whole_of};
use crate::value::{Object, Value};

type Made = Result<Value, String>;
/// Gets the values and how objects are named in a text.
type Function = fn(&[Value], &dyn Fn(Object) -> String) -> Made;

/// Name, how many values it takes (least, most), how it is called and what
/// it gives (for the editor and the guide), what it does.
struct Builtin(&'static str, usize, usize, &'static str, Function);

/// The longest text a function makes, in bytes.
pub(crate) const MAX_TEXT: usize = 4_000_000;

static ALL: [Builtin; 40] = [
    Builtin("abs", 1, 1, "abs(x): x without its sign", |a, _| {
        plain(a, "abs", f64::abs)
    }),
    Builtin("sqrt", 1, 1, "sqrt(x): the square root", |a, _| {
        plain(a, "sqrt", f64::sqrt)
    }),
    Builtin("exp", 1, 1, "exp(x): e to the power of x", |a, _| {
        plain(a, "exp", f64::exp)
    }),
    Builtin("ln", 1, 1, "ln(x): the natural logarithm", |a, _| {
        plain(a, "ln", f64::ln)
    }),
    Builtin(
        "log10",
        1,
        1,
        "log10(x): the logarithm to base 10",
        |a, _| plain(a, "log10", f64::log10),
    ),
    Builtin("sin", 1, 1, "sin(a): a in degrees", |a, _| {
        plain(a, "sin", |x| turn(x).0)
    }),
    Builtin("cos", 1, 1, "cos(a): a in degrees", |a, _| {
        plain(a, "cos", |x| turn(x).1)
    }),
    Builtin("tan", 1, 1, "tan(a): a in degrees", |a, _| {
        plain(a, "tan", |x| turn(x).0 / turn(x).1)
    }),
    Builtin("asin", 1, 1, "asin(x): degrees", |a, _| {
        plain(a, "asin", |x| x.asin().to_degrees())
    }),
    Builtin("acos", 1, 1, "acos(x): degrees", |a, _| {
        plain(a, "acos", |x| x.acos().to_degrees())
    }),
    Builtin("atan", 1, 1, "atan(x): degrees", |a, _| {
        plain(a, "atan", |x| x.atan().to_degrees())
    }),
    Builtin(
        "atan2",
        2,
        2,
        "atan2(y, x): the direction of (x, y) in degrees",
        |a, _| number(num(a, 0, "atan2")?.atan2(num(a, 1, "atan2")?).to_degrees()),
    ),
    Builtin("floor", 1, 1, "floor(x): the whole number below", |a, _| {
        plain(a, "floor", f64::floor)
    }),
    Builtin("ceil", 1, 1, "ceil(x): the whole number above", |a, _| {
        plain(a, "ceil", f64::ceil)
    }),
    Builtin("round", 1, 2, "round(x), round(x, places)", |a, _| round(a)),
    Builtin("min", 1, 32, "min(a, b, ...) or min(list)", |a, _| {
        extreme(a, "min", f64::min)
    }),
    Builtin("max", 1, 32, "max(a, b, ...) or max(list)", |a, _| {
        extreme(a, "max", f64::max)
    }),
    Builtin("sum", 1, 1, "sum(list): the numbers added up", |a, _| {
        let mut total = 0.0;
        for v in items(a, 0, "sum")? {
            total += v.as_number().ok_or("sum adds up numbers")?;
        }
        number(total)
    }),
    Builtin(
        "len",
        1,
        1,
        "len(x): how many items or characters",
        |a, _| {
            Ok(Value::Number(match &a[0] {
                Value::Text(t) => t.chars().count() as f64,
                Value::List(l) => l.items().len() as f64,
                Value::Map(m) => m.entries().len() as f64,
                Value::Range(from, to) => (to - from).max(0) as f64,
                v => return Err(format!("{} has no length", v.kind())),
            }))
        },
    ),
    Builtin(
        "type_of",
        1,
        1,
        "type_of(x): \"number\", \"text\", \"list\", ...",
        |a, _| {
            Ok(Value::from(match &a[0] {
                Value::Nil => "nil",
                Value::Bool(_) => "bool",
                Value::Number(_) => "number",
                Value::Text(_) => "text",
                Value::List(_) => "list",
                Value::Map(_) => "map",
                Value::Range(..) => "range",
                Value::Object(o) => o.kind,
            }))
        },
    ),
    Builtin(
        "to_number",
        1,
        1,
        "to_number(text): the number it says, or nil",
        |a, _| {
            Ok(match &a[0] {
                Value::Number(n) => Value::Number(*n),
                Value::Text(t) => {
                    let read = t.trim().parse::<f64>().ok().filter(|n| n.is_finite());
                    read.map_or(Value::Nil, Value::Number)
                }
                _ => Value::Nil,
            })
        },
    ),
    Builtin("keys", 1, 1, "keys(map): its keys, in order", |a, _| {
        let map = a[0].as_map().ok_or("keys are of a map")?;
        Value::list(map.keys().map(|k| Value::Text(k.clone())).collect())
    }),
    Builtin(
        "values",
        1,
        1,
        "values(map): its values, in the order of the keys",
        |a, _| {
            let map = a[0].as_map().ok_or("values are of a map")?;
            Value::list(map.values().cloned().collect())
        },
    ),
    Builtin(
        "contains",
        2,
        2,
        "contains(list, item), (map, key) or (text, part)",
        |a, _| contains(a),
    ),
    Builtin(
        "index_of",
        2,
        2,
        "index_of(list, item) or (text, part); -1 when it is not there",
        |a, _| index_of(a),
    ),
    Builtin(
        "slice",
        2,
        3,
        "slice(x, from), slice(x, from, to): a part, without `to`",
        |a, _| slice(a),
    ),
    Builtin("list", 1, 1, "list(range): its numbers", |a, _| {
        Ok(match &a[0] {
            Value::Range(from, to) => {
                if to.saturating_sub(*from) > crate::value::MAX_SIZE as i64 {
                    return Err("the range is too long for a list".into());
                }
                Value::list((*from..*to).map(|n| Value::Number(n as f64)).collect())?
            }
            Value::List(_) => a[0].clone(),
            v => {
                return Err(format!(
                    "list makes a list of a range, here is {}",
                    v.kind()
                ))
            }
        })
    }),
    Builtin("join", 2, 2, "join(list, between): one text", |a, name| {
        let (list, between) = (items(a, 0, "join")?, text(a, 1, "join")?);
        let mut out = String::new();
        for (i, v) in list.iter().enumerate() {
            if i > 0 {
                out.push_str(between);
            }
            out.push_str(&v.try_written(name)?);
            check_length(out.len())?;
        }
        Ok(Value::text(out))
    }),
    Builtin("split", 2, 2, "split(text, between): the parts", |a, _| {
        let (t, between) = (text(a, 0, "split")?, text(a, 1, "split")?);
        if between.is_empty() {
            return Err("split needs what stands between the parts".into());
        }
        Value::list(t.split(between).map(Value::from).collect())
    }),
    Builtin("replace", 3, 3, "replace(text, part, by)", |a, _| {
        let (t, part) = (text(a, 0, "replace")?, text(a, 1, "replace")?);
        let by = text(a, 2, "replace")?;
        if part.is_empty() {
            return Err("replace needs the part to look for".into());
        }
        let more = t.matches(part).count().saturating_mul(by.len());
        check_length(t.len().saturating_add(more))?;
        Ok(Value::text(t.replace(part, by)))
    }),
    Builtin(
        "trim",
        1,
        1,
        "trim(text): without blanks at its ends",
        |a, _| Ok(Value::from(text(a, 0, "trim")?.trim())),
    ),
    Builtin("upper", 1, 1, "upper(text): in capitals", |a, _| {
        let made = text(a, 0, "upper")?.to_uppercase();
        check_length(made.len())?;
        Ok(Value::text(made))
    }),
    Builtin("lower", 1, 1, "lower(text): in small letters", |a, _| {
        let made = text(a, 0, "lower")?.to_lowercase();
        check_length(made.len())?;
        Ok(Value::text(made))
    }),
    Builtin("starts_with", 2, 2, "starts_with(text, part)", |a, _| {
        Ok(text(a, 0, "starts_with")?
            .starts_with(text(a, 1, "starts_with")?)
            .into())
    }),
    Builtin("ends_with", 2, 2, "ends_with(text, part)", |a, _| {
        Ok(text(a, 0, "ends_with")?
            .ends_with(text(a, 1, "ends_with")?)
            .into())
    }),
    Builtin(
        "pad",
        3,
        3,
        "pad(text, length, with): filled up at the front",
        |a, name| {
            let width = whole_of(num(a, 1, "pad")?, "pad")?;
            let width = usize::try_from(width).unwrap_or(0);
            check_length(width)?;
            let (t, with) = (a[0].try_written(name)?, text(a, 2, "pad")?);
            let mut fill = with.chars();
            let (Some(c), None) = (fill.next(), fill.next()) else {
                return Err("pad fills up with one character".into());
            };
            let missing = width.saturating_sub(t.chars().count());
            check_length(missing.saturating_mul(c.len_utf8()).saturating_add(t.len()))?;
            let front: String = std::iter::repeat_n(c, missing).collect();
            Ok(Value::text(front + &t))
        },
    ),
    Builtin(
        "fixed",
        2,
        2,
        "fixed(x, places): a text with so many decimals",
        |a, _| {
            let places = whole_of(num(a, 1, "fixed")?, "fixed")?.clamp(0, 15);
            Ok(Value::text(format!(
                "{:.*}",
                places as usize,
                num(a, 0, "fixed")?
            )))
        },
    ),
    Builtin(
        "div",
        2,
        2,
        "div(a, b): how many times b goes into a",
        |a, _| number((num(a, 0, "div")? / num(a, 1, "div")?).floor()),
    ),
    Builtin(
        "hypot",
        2,
        2,
        "hypot(x, y): the length of (x, y)",
        |a, _| number(num(a, 0, "hypot")?.hypot(num(a, 1, "hypot")?)),
    ),
    Builtin("sign", 1, 1, "sign(x): -1, 0 or 1", |a, _| {
        plain(a, "sign", |x| if x == 0.0 { 0.0 } else { x.signum() })
    }),
];

/// The function `name`: its number and how many values it takes.
pub(crate) fn find(name: &str) -> Option<(u16, usize, usize)> {
    let at = ALL.iter().position(|b| b.0 == name)?;
    Some((at as u16, ALL[at].1, ALL[at].2))
}

pub(crate) fn call(f: u16, arguments: &[Value], name: &dyn Fn(Object) -> String) -> Made {
    (ALL[usize::from(f)].4)(arguments, name)
}

/// The names of the functions every script has.
pub fn names() -> impl Iterator<Item = &'static str> {
    ALL.iter().map(|b| b.0)
}

/// How function `name` is called and what it gives.
pub fn signature(name: &str) -> Option<&'static str> {
    ALL.iter().find(|b| b.0 == name).map(|b| b.3)
}

/// The sine and cosine of `degrees`, exact at the quarters of a turn: a
/// hole at 90 degrees lies on the axis, not a hair beside it.
fn turn(degrees: f64) -> (f64, f64) {
    let d = degrees.rem_euclid(360.0);
    if d == 0.0 {
        (0.0, 1.0)
    } else if d == 90.0 {
        (1.0, 0.0)
    } else if d == 180.0 {
        (0.0, -1.0)
    } else if d == 270.0 {
        (-1.0, 0.0)
    } else {
        d.to_radians().sin_cos()
    }
}

fn num(a: &[Value], i: usize, name: &str) -> Result<f64, String> {
    a[i].as_number()
        .ok_or_else(|| format!("{name} needs a number, here is {}", a[i].kind()))
}

fn text<'a>(a: &'a [Value], i: usize, name: &str) -> Result<&'a str, String> {
    a[i].as_text()
        .ok_or_else(|| format!("{name} needs a text, here is {}", a[i].kind()))
}

fn items<'a>(a: &'a [Value], i: usize, name: &str) -> Result<&'a [Value], String> {
    a[i].as_list()
        .ok_or_else(|| format!("{name} needs a list, here is {}", a[i].kind()))
}

pub(crate) fn check_length(bytes: usize) -> Result<(), String> {
    if bytes > MAX_TEXT {
        return Err(format!("the text is longer than {MAX_TEXT} characters"));
    }
    Ok(())
}

fn plain(a: &[Value], name: &str, f: impl Fn(f64) -> f64) -> Made {
    number(f(num(a, 0, name)?))
}

fn round(a: &[Value]) -> Made {
    let x = num(a, 0, "round")?;
    if a.len() < 2 {
        return Ok(Value::Number(x.round()));
    }
    let places = whole_of(num(a, 1, "round")?, "round")?.clamp(0, 15);
    // Through the text: 2.675 to two places is what is written, not what
    // is left of it after a multiplication.
    let text = format!("{x:.*}", places as usize);
    Ok(Value::Number(text.parse().unwrap_or(x)))
}

fn extreme(a: &[Value], name: &str, f: fn(f64, f64) -> f64) -> Made {
    let of = match a {
        [Value::List(l)] => l.items(),
        _ => a,
    };
    let mut best: Option<f64> = None;
    for v in of {
        let n = v
            .as_number()
            .ok_or_else(|| format!("{name} compares numbers, here is {}", v.kind()))?;
        best = Some(best.map_or(n, |b| f(b, n)));
    }
    best.map(Value::Number)
        .ok_or_else(|| format!("{name} of an empty list"))
}

fn contains(a: &[Value]) -> Made {
    Ok(Value::Bool(match (&a[0], &a[1]) {
        (Value::List(l), v) => l.items().contains(v),
        (Value::Map(m), Value::Text(k)) => m.entries().contains_key(k),
        (Value::Text(t), Value::Text(part)) => t.contains(&**part),
        (Value::Range(from, to), v) => v.as_whole().is_some_and(|n| (*from..*to).contains(&n)),
        (v, _) => return Err(format!("contains does not look into {}", v.kind())),
    }))
}

fn index_of(a: &[Value]) -> Made {
    let at = match (&a[0], &a[1]) {
        (Value::List(l), v) => l.items().iter().position(|i| i == v),
        (Value::Text(t), Value::Text(part)) => {
            t.find(&**part).map(|byte| t[..byte].chars().count())
        }
        (v, _) => return Err(format!("index_of does not look into {}", v.kind())),
    };
    Ok(Value::Number(at.map_or(-1.0, |i| i as f64)))
}

fn slice(a: &[Value]) -> Made {
    let count = match &a[0] {
        Value::Text(t) => t.chars().count(),
        Value::List(l) => l.items().len(),
        v => {
            return Err(format!(
                "slice takes a part of a list or text, here is {}",
                v.kind()
            ))
        }
    };
    // Up to the end is as good a place as an item.
    let from = position(&a[1], count + 1)?;
    let to = a.get(2).map_or(Ok(count), |v| position(v, count + 1))?;
    let long = to.saturating_sub(from);
    match &a[0] {
        Value::Text(t) => {
            let part: String = t.chars().skip(from).take(long).collect();
            Ok(Value::text(part))
        }
        _ => {
            let list = a[0].as_list().unwrap_or_default();
            Value::list(list.iter().skip(from).take(long).cloned().collect())
        }
    }
}
