// SPDX-License-Identifier: AGPL-3.0-or-later
//! Text nodes (docs/design/artisan-core.md §17): joining, cutting, filling
//! in and replacing.

use super::{def, item, list};
use crate::node::{Call, Group};
use crate::registry::Registry;
use crate::value::{Value, ValueType as T};

/// The longest text one of these nodes makes.
const MAX_LENGTH: usize = 1_000_000;

fn give(c: &mut Call, text: String) -> Result<(), String> {
    if text.len() > MAX_LENGTH {
        return Err(format!("the text is longer than {MAX_LENGTH} characters"));
    }
    c.set(0, Value::Text(text));
    Ok(())
}

fn join(c: &mut Call) -> Result<(), String> {
    let between = c.text(1)?;
    let parts: Vec<String> = c.list(0).iter().map(Value::to_string).collect();
    give(c, parts.join(&between))
}

fn split(c: &mut Call) -> Result<(), String> {
    let (text, at) = (c.text(0)?, c.text(1)?);
    let parts: Vec<Value> = if at.is_empty() {
        text.chars().map(|x| Value::Text(x.to_string())).collect()
    } else {
        text.split(&at).map(|t| Value::Text(t.to_owned())).collect()
    };
    c.set_list(0, parts);
    Ok(())
}

/// Fills `{0}`, `{1}`, ... with values; `{0:2}` writes a number with two
/// decimals.
fn fill(c: &mut Call) -> Result<(), String> {
    let form = c.text(0)?;
    let values = c.list(1);
    let mut out = String::new();
    let mut rest = form.as_str();
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let (place, tail) = after
            .split_once('}')
            .ok_or_else(|| format!("a }} is missing in '{form}'"))?;
        let (index, decimals) = match place.split_once(':') {
            Some((i, d)) => (i, Some(d)),
            None => (place, None),
        };
        let v = index
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|k| values.get(k))
            .ok_or_else(|| format!("there is no value for {{{place}}}"))?;
        match (decimals.map(|d| d.trim().parse::<usize>()), v.as_number()) {
            (Some(Ok(d)), Some(x)) if d <= 17 => out.push_str(&format!("{x:.d$}")),
            (Some(_), _) => return Err(format!("{{{place}}} does not fit the value {v}")),
            (None, _) => out.push_str(&v.to_string()),
        }
        rest = tail;
    }
    out.push_str(rest);
    give(c, out)
}

fn replace(c: &mut Call) -> Result<(), String> {
    let (text, old, new) = (c.text(0)?, c.text(1)?, c.text(2)?);
    let out = if old.is_empty() {
        text
    } else {
        text.replace(&old, &new)
    };
    give(c, out)
}

fn length(c: &mut Call) -> Result<(), String> {
    let n = c.text(0)?.chars().count();
    c.set(0, Value::Integer(n as i64));
    Ok(())
}

pub(super) fn register(r: &mut Registry) {
    let g = Group::Maths;
    let text =
        |name, v: &str, summary| item(name, T::Text, summary).default(Value::Text(v.to_owned()));
    let out = |summary| vec![item("text", T::Text, summary)];
    r.add(def(
        "text.join@1",
        "Join text",
        g,
        "Writes the values of a list one after the other.",
        vec![
            list("values", T::Any, "The values."),
            text("between", "", "What stands between two of them."),
        ],
        out("The text."),
        join,
    ));
    r.add(def(
        "text.split@1",
        "Split text",
        g,
        "Cuts a text wherever another one stands.",
        vec![
            text("text", "", "The text."),
            text("at", ",", "Where to cut; empty: after every character."),
        ],
        vec![list("parts", T::Text, "The parts.")],
        split,
    ));
    r.add(def(
        "text.fill@1",
        "Fill in text",
        g,
        "Puts values into a text at the places {0}, {1} and so on; {0:2} writes two decimals.",
        vec![
            text("form", "{0}", "The text with its places."),
            list("values", T::Any, "The values, value 0 first."),
        ],
        out("The text filled in."),
        fill,
    ));
    r.add(def(
        "text.replace@1",
        "Replace text",
        g,
        "Puts one text in place of another wherever it stands.",
        vec![
            text("text", "", "The text."),
            text("old", "", "What is replaced."),
            text("new", "", "What comes instead."),
        ],
        out("The changed text."),
        replace,
    ));
    r.add(def(
        "text.length@1",
        "Text length",
        g,
        "Counts the characters of a text.",
        vec![text("text", "", "The text.")],
        vec![item("length", T::Integer, "How many characters.")],
        length,
    ));
}

#[cfg(test)]
mod tests {
    use crate::nodes::testing::*;
    use crate::{Input, Value};

    fn t(s: &str) -> Input {
        Input::Item(Value::Text(s.into()))
    }

    fn text(r: &Ran) -> String {
        r.item(0).to_string()
    }

    #[test]
    fn texts_are_joined_cut_filled_and_replaced() {
        let l = || Input::List(vec![Value::Text("M".into()), Value::Number(12.3456)]);
        assert!(text(&run("text.join@1", vec![l(), t("-")])).starts_with("M-12.34"));
        let filled = run("text.fill@1", vec![t("{0}{1:1} x 40"), l()]);
        assert_eq!(text(&filled), "M12.3 x 40");
        assert!(run_with("text.fill@1", vec![t("{4}"), l()], &[]).is_err());
        assert!(run_with("text.fill@1", vec![t("{0"), l()], &[]).is_err());
        assert_eq!(
            run("text.split@1", vec![t("a,b,c"), t(",")]).list(0).len(),
            3
        );
        let r = run("text.replace@1", vec![t("bolt M8"), t("M8"), t("M10")]);
        assert_eq!(text(&r), "bolt M10");
        assert_eq!(
            run("text.length@1", vec![t("abcd")]).item(0),
            Value::Integer(4)
        );
    }
}
