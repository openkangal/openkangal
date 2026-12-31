// SPDX-License-Identifier: AGPL-3.0-or-later
//! The catalogue a block keeps: as text in one of its settings, so that it
//! is saved, copied and undone with the graph like every other setting.

use super::Catalogue;
use crate::kept::{Kept, Read};
use kangal_artisan::{Node, Value};

/// The setting that keeps the catalogue.
pub const CATALOGUE: &str = "catalogue";

static LAST: Kept<Catalogue> = Kept::new(16);

fn read(text: &str) -> Result<Catalogue, String> {
    if text.trim().is_empty() {
        return Ok(Catalogue::default());
    }
    let damaged = |e: serde_json::Error| format!("the catalogue cannot be read: {e}");
    let found: Catalogue = serde_json::from_str(text).map_err(damaged)?;
    found.check()?;
    Ok(found)
}

/// The catalogue `text` stands for; an empty one for no text.
pub fn kept(text: &str) -> Read<Catalogue> {
    LAST.get(text, read)
}

/// The catalogue in the settings of `node`.
pub fn of_node(node: &Node) -> Read<Catalogue> {
    match node.options.get(CATALOGUE) {
        Some(Value::Text(t)) => kept(t),
        _ => kept(""),
    }
}

/// `catalogue` as the setting holds it.
pub fn written(catalogue: &Catalogue) -> Value {
    let text = serde_json::to_string(catalogue);
    Value::Text(text.expect("a catalogue is plain data"))
}
