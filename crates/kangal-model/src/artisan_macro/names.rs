// SPDX-License-Identifier: AGPL-3.0-or-later
//! The inputs and outputs of a macro, as they are typed:
//! `width = 20, sizes: list` and `area, places: point`.

use kangal_artisan::Value;

/// So many on a side at most.
const MOST: usize = 100;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Input {
    pub name: String,
    pub is_list: bool,
    /// Without a wire.
    pub usual: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Output {
    pub name: String,
    pub is_point: bool,
}

/// `name` where it can be a variable of a macro.
fn variable(name: &str) -> Result<String, String> {
    let mut letters = name.chars();
    let first = letters
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_');
    match first && letters.all(|c| c.is_alphanumeric() || c == '_') {
        true => Ok(name.to_owned()),
        false => Err(format!(
            "'{name}' is no name: letters, digits and _, a letter first"
        )),
    }
}

fn value(text: &str) -> Value {
    let text = text.trim();
    match (text.parse::<f64>(), text) {
        (Ok(v), _) if v.is_finite() => Value::Number(v),
        (_, "true") => Value::Bool(true),
        (_, "false") => Value::Bool(false),
        _ => Value::Text(text.trim_matches('"').to_owned()),
    }
}

/// The pieces of a list with their names, none of them twice.
fn pieces(text: &str) -> Result<Vec<(String, &str)>, String> {
    let mut out: Vec<(String, &str)> = Vec::new();
    for piece in text.split([',', '\n']).map(str::trim) {
        if piece.is_empty() {
            continue;
        }
        let end = piece.find([':', '=']).unwrap_or(piece.len());
        let name = variable(piece[..end].trim())?;
        if out.iter().any(|(own, _)| *own == name) {
            return Err(format!("'{name}' is there twice"));
        }
        out.push((name, piece[end..].trim()));
    }
    match out.len() > MOST {
        true => Err(format!("more than {MOST} names")),
        false => Ok(out),
    }
}

pub(super) fn inputs(text: &str) -> Result<Vec<Input>, String> {
    let read = |(name, rest): (String, &str)| {
        let (is_list, usual) = match rest.strip_prefix('=') {
            Some(v) => (false, Some(value(v))),
            None if rest.is_empty() => (false, None),
            None if rest[1..].trim() == "list" => (true, None),
            None => return Err(format!("'{name}{rest}': an input can be ': list'")),
        };
        Ok(Input {
            name,
            is_list,
            usual,
        })
    };
    pieces(text)?.into_iter().map(read).collect()
}

pub(super) fn outputs(text: &str) -> Result<Vec<Output>, String> {
    let read = |(name, rest): (String, &str)| match rest {
        "" => Ok(Output {
            name,
            is_point: false,
        }),
        _ if rest.strip_prefix(':').map(str::trim) == Some("point") => Ok(Output {
            name,
            is_point: true,
        }),
        _ => Err(format!("'{name}{rest}': an output can be ': point'")),
    };
    pieces(text)?.into_iter().map(read).collect()
}
