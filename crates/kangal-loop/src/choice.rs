// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values that are chosen, not changed bit by bit (docs/design/design-loop.md,
//! "Choices"): the sizes one can buy. The block Design Choice holds a typed
//! list; blocks with the role [`Role::Choice`](crate::Role::Choice) that a
//! program adds, such as a catalogue, are searched in the same way.

use crate::blocks::option;
use kangal_artisan::{Access, Call, Group, Node, NodeDef, PortSpec, Value, ValueType};

pub const CHOICE: &str = "loop.choice@1";

/// What every block with this role has: an input and an output with the name
/// of the one chosen, an output with the names of all, the best first, and
/// the setting that leaves the choice to Goal Search.
pub const ITEM: &str = "item";
pub const ALL: &str = "fits";
pub const TRIED: &str = "search";

/// Is the choice of `node` left to the search?
pub(crate) fn is_searched(node: &Node) -> bool {
    let usual = node.ty == CHOICE;
    let own = node.options.get(TRIED);
    own.map_or(usual, |v| *v == Value::Bool(true))
}

/// The parts of a typed list, separated by `;`, or by commas where there is
/// none.
fn entries(text: &str) -> Vec<&str> {
    let separator = if text.contains(';') { ';' } else { ',' };
    let all = text.split(separator).map(str::trim);
    all.filter(|t| !t.is_empty()).collect()
}

/// `1,5` and `1.5`.
fn number(text: &str) -> Option<f64> {
    let v: f64 = text.replace(',', ".").parse().ok()?;
    v.is_finite().then_some(v)
}

/// The only values a variable may have; empty: any in its range.
pub(crate) fn allowed(node: &Value) -> Result<Vec<f64>, String> {
    if let Some(v) = node.as_number() {
        return Ok(vec![v]);
    }
    let text = node.to_string();
    let read = |t: &str| number(t).ok_or_else(|| format!("'{t}' in the list is no number"));
    let mut out = entries(&text)
        .into_iter()
        .map(read)
        .collect::<Result<Vec<f64>, String>>()?;
    out.sort_by(f64::total_cmp);
    out.dedup();
    Ok(out)
}

/// The one of `allowed` next to `v`.
pub(crate) fn nearest(v: f64, allowed: &[f64]) -> Option<f64> {
    let gap = |x: &f64| (x - v).abs();
    let best = allowed.iter().min_by(|a, b| gap(a).total_cmp(&gap(b)));
    best.copied()
}

/// The numbers in a name: 25 and 1.5 of `25x1.5`.
fn numbers(name: &str) -> Vec<f64> {
    let parts = name.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','));
    parts.filter_map(number).collect()
}

/// Which of `all` is `wanted`: a name, or a number from 1. A name goes
/// first: sizes are often numbers.
fn found(all: &[&str], wanted: &Value) -> Result<usize, String> {
    let name = wanted.to_string();
    let name = name.trim();
    let own = all.iter().position(|a| a.eq_ignore_ascii_case(name));
    let same = |v: f64| all.iter().position(|a| number(a) == Some(v));
    let v = wanted.as_number();
    let own = own.or_else(|| same(v?));
    let by_number = || {
        let v = v.filter(|v| v.fract() == 0.0 && *v >= 1.0)?;
        Some(v as usize - 1).filter(|i| *i < all.len())
    };
    own.or_else(by_number)
        .ok_or_else(|| format!("'{name}' is not in the list"))
}

pub(crate) fn block() -> NodeDef {
    let text = |name, access, summary| PortSpec::new(name, ValueType::Text, access, summary);
    NodeDef {
        id: CHOICE,
        title: "Design Choice",
        summary: "One of a typed list, such as the sizes a stock is sold in. Goal Search tries them as they are and nothing between them",
        group: Group::Input,
        inputs: vec![PortSpec::new(
            ITEM,
            ValueType::Any,
            Access::Item,
            "The one to use: its name, or its number from 1. Without it the one chosen in the block",
        )
        .default(Value::Text(String::new()))],
        outputs: vec![
            text(ITEM, Access::Item, "The one chosen, as it is typed"),
            PortSpec::new(
                "numbers",
                ValueType::Number,
                Access::List,
                "The numbers in it: 25 and 1.5 of 25x1.5",
            ),
            text(ALL, Access::List, "The whole list"),
        ],
        options: vec![
            option(
                "choices",
                Value::Text(String::new()),
                "What can be chosen, separated by semicolons: 25x1.5; 25x2; 30x1.5",
            ),
            option(
                "chosen",
                Value::Text(String::new()),
                "The one to use where nothing else chooses. Empty: the first",
            ),
            option(
                TRIED,
                Value::Bool(true),
                "Goal Search tries all of the list, unless the input has one",
            ),
        ],
        run,
    }
}

fn run(c: &mut Call) -> Result<(), String> {
    let list = c.option_text("choices");
    let all = entries(&list);
    if all.is_empty() {
        return Err("type what can be chosen: 25x1.5; 25x2; 30x1.5".into());
    }
    let own = Value::Text(c.option_text("chosen"));
    let given = c.value(0)?.clone();
    let mut wanted = [given, own].into_iter();
    let wanted = wanted.find(|v| !v.to_string().trim().is_empty());
    let at = wanted.map_or(Ok(0), |v| found(&all, &v))?;
    c.set(0, Value::Text(all[at].to_owned()));
    let numbers = numbers(all[at]).into_iter().map(Value::Number);
    c.set_list(1, numbers.collect());
    let names = all.iter().map(|t| Value::Text((*t).to_owned()));
    c.set_list(2, names.collect());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Value {
        Value::Text(t.into())
    }

    #[test]
    fn a_list_is_read_with_both_decimal_signs() {
        assert_eq!(allowed(&text("2; 1,5; 1; 2")), Ok(vec![1.0, 1.5, 2.0]));
        assert_eq!(allowed(&text("3, 4.5")), Ok(vec![3.0, 4.5]));
        assert_eq!(allowed(&text("")), Ok(vec![]));
        assert!(allowed(&text("1; much")).is_err());
        assert_eq!(nearest(1.7, &[1.0, 1.5, 2.0]), Some(1.5));
    }

    #[test]
    fn a_size_is_found_by_name_and_its_numbers_read() {
        let all = entries("25x1.5; 25x2; 30x2");
        assert_eq!(found(&all, &text("25X2")), Ok(1));
        assert_eq!(found(&all, &Value::Integer(3)), Ok(2));
        assert!(found(&all, &Value::Integer(4)).is_err());
        assert_eq!(numbers("M6x20"), [6.0, 20.0]);
        assert_eq!(numbers("25x1,5"), [25.0, 1.5]);
        // A size that is a number itself is meant before its place.
        assert_eq!(found(&["3", "2"], &Value::Integer(2)), Ok(1));
    }
}
