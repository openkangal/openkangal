// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conditions, choices and typed lists (docs/design/artisan-core.md §17):
//! if, choose a stream, the drop-down and the panel.

use super::{def, item, list, opt, tree};
use crate::node::{Call, Group};
use crate::registry::Registry;
use crate::value::{Value, ValueType as T};

/// The drop-down block: `Name = value` pairs and the one chosen.
pub const DROPDOWN: &str = "input.dropdown@1";
/// The panel: lines of text typed on the canvas.
pub const PANEL: &str = "input.panel@1";

fn choose_value(c: &mut Call) -> Result<(), String> {
    let v = c.value(if c.bool(0)? { 1 } else { 2 })?.clone();
    c.set(0, v);
    Ok(())
}

const STREAMS: [&str; 4] = ["s0", "s1", "s2", "s3"];

fn choose_stream(c: &mut Call) -> Result<(), String> {
    let t = c.tree(0);
    let gate = t.values().next().ok_or("no stream is chosen")?;
    let gate = crate::value::convert(gate, T::Integer)?;
    match gate {
        Value::Integer(k) if (0..STREAMS.len() as i64).contains(&k) => {
            let t = c.tree(k as usize + 1);
            c.set_tree(0, t);
            Ok(())
        }
        k => Err(format!("there is no stream {k}: they are 0 to 3")),
    }
}

/// The value a text stands for: a number when it reads as one.
pub fn typed(text: &str) -> Value {
    let t = text.trim();
    match t.parse::<f64>() {
        Ok(x) if x.is_finite() => Value::Number(x),
        _ => Value::Text(t.to_owned()),
    }
}

/// The names and values of a drop-down's `items`: `Small = 10; Large = 20`,
/// or names alone, which stand for themselves.
pub fn dropdown_items(items: &str) -> Vec<(String, Value)> {
    items
        .split([';', '\n'])
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| match t.split_once('=') {
            Some((name, v)) => (name.trim().to_owned(), typed(v)),
            None => (t.to_owned(), typed(t)),
        })
        .collect()
}

fn dropdown(c: &mut Call) -> Result<(), String> {
    let items = dropdown_items(&c.option_text("items"));
    let wanted = c.option_text("selected");
    let wanted = wanted.trim();
    let first = items.first().ok_or("the list has no entry")?;
    let chosen = if wanted.is_empty() {
        first
    } else {
        items
            .iter()
            .find(|(name, _)| name == wanted)
            .ok_or_else(|| format!("'{wanted}' is not in the list"))?
    };
    let (name, value) = chosen.clone();
    c.set(0, value);
    c.set(1, Value::Text(name));
    Ok(())
}

fn panel(c: &mut Call) -> Result<(), String> {
    let text = c.option_text("text");
    let lines = if c.option_bool("lines") {
        text.lines().map(typed).collect()
    } else {
        vec![Value::Text(text)]
    };
    c.set_list(0, lines);
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    r.add(def(
        "logic.if@1",
        "If",
        Group::Maths,
        "Gives one of two values, as a condition says.",
        vec![
            item("condition", T::Bool, "True for the first value.").default(Value::Bool(true)),
            item("yes", T::Any, "The value when it is true."),
            item("no", T::Any, "The value when it is false."),
        ],
        vec![item("value", T::Any, "The value chosen.")],
        choose_value,
    ));
    let mut inputs = vec![tree(
        "choice",
        T::Any,
        "The number of the stream: 0 to 3 (false is 0, true is 1).",
    )
    .default(Value::Integer(0))];
    inputs.extend(
        STREAMS
            .iter()
            .map(|n| tree(n, T::Any, "A stream of data.").optional()),
    );
    r.add(def(
        "logic.stream@1",
        "Choose stream",
        Group::Lists,
        "Passes on one of several streams whole, with its branches.",
        inputs,
        vec![tree("data", T::Any, "The stream chosen.")],
        choose_stream,
    ));
    let mut d = def(
        DROPDOWN,
        "Drop-down",
        Group::Input,
        "Gives the value of the entry chosen in a list of named values.",
        Vec::new(),
        vec![
            item("value", T::Any, "The entry's value: a number or a text."),
            item("name", T::Text, "The entry's name."),
        ],
        dropdown,
    );
    d.options = vec![
        opt(
            "items",
            Value::Text("Small = 10; Medium = 20; Large = 30".into()),
            "The entries, Name = value, with ; between them. A name alone stands for itself.",
        ),
        opt(
            "selected",
            Value::Text(String::new()),
            "The name of the entry chosen; empty: the first.",
        ),
    ];
    r.add(d);
    let mut d = def(
        PANEL,
        "Text panel",
        Group::Input,
        "Holds text typed on the canvas and gives its lines; a line that reads as a number is one.",
        Vec::new(),
        vec![list("lines", T::Any, "The lines, or the whole text.")],
        panel,
    );
    d.options = vec![
        opt("text", Value::Text(String::new()), "The text."),
        opt(
            "lines",
            Value::Bool(true),
            "Give each line as an item; off: the whole text as one.",
        ),
    ];
    r.add(d);
}

#[cfg(test)]
mod tests {
    use crate::nodes::testing::*;
    use crate::{Input, Output, Tree, Value};

    #[test]
    fn a_condition_chooses_a_value_and_a_number_a_stream() {
        let b = |v| Input::Item(Value::Bool(v));
        assert_eq!(
            num(run("logic.if@1", vec![b(true), n(1.0), n(2.0)]).item(0)),
            1.0
        );
        assert_eq!(
            num(run("logic.if@1", vec![b(false), n(1.0), n(2.0)]).item(0)),
            2.0
        );
        let s = |v: f64| Input::Tree(Tree::list(vec![Value::Number(v); 3]));
        let gate = |k| Input::Tree(Tree::item(Value::Integer(k)));
        let r = run(
            "logic.stream@1",
            vec![gate(2), s(0.0), s(1.0), s(2.0), s(3.0)],
        );
        let Output::Tree(t) = &r.outputs[0] else {
            panic!("a tree")
        };
        assert_eq!(t, &Tree::list(vec![Value::Number(2.0); 3]));
        let e = run_with(
            "logic.stream@1",
            vec![gate(7), s(0.0), s(1.0), s(2.0), s(3.0)],
            &[],
        );
        assert!(e.is_err());
    }

    #[test]
    fn a_dropdown_gives_the_chosen_entry_and_a_panel_its_lines() {
        let id = super::DROPDOWN;
        assert_eq!(num(run(id, vec![]).item(0)), 10.0);
        let chosen = |s: &str| [("selected", Value::Text(s.into()))];
        let r = run_with(id, vec![], &chosen("Large")).unwrap();
        assert_eq!(r.item(0), Value::Number(30.0));
        assert_eq!(r.item(1), Value::Text("Large".into()));
        let e = run_with(id, vec![], &chosen("Huge")).err().unwrap();
        assert!(e.contains("Huge"), "{e}");
        let text = [("text", Value::Text("12\nsteel\n3.5".into()))];
        let r = run_with(super::PANEL, vec![], &text).unwrap();
        let want = [
            Value::Number(12.0),
            Value::Text("steel".into()),
            Value::Number(3.5),
        ];
        assert_eq!(r.list(0), want);
    }
}
