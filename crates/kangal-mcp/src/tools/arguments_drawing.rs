// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a call names in a drawing (docs/design/drafting.md, "17. A drawing by
//! its things"): a sheet, view, dimension, note, table or block.

use super::*;
use crate::state::{drawing_things, Thing};

/// How a message writes a thing: `dimension 40 (#12)`.
fn written(t: &Thing) -> String {
    format!("{} {} (#{})", t.what, t.name, t.id)
}

/// The thing of the drawing with this name or id. Of several with one name
/// those on the sheet in front count first.
pub(super) fn item(s: &Session, value: Option<&Value>) -> Result<FeatureId, String> {
    use kangal_core::drawing;
    let d = s.cx.doc.drawing().ok_or("the document is no drawing")?;
    let things = drawing_things(d);
    let by_id = |id: u64| {
        let found = things.iter().find(|t| t.id == id);
        found
            .map(|t| drawing::item(t.id))
            .ok_or_else(|| format!("the drawing has nothing with id {id}"))
    };
    let name = match value {
        Some(Value::Number(n)) => {
            return by_id(n.as_u64().ok_or("'feature' id must be an integer")?)
        }
        Some(Value::String(name)) => name,
        _ => return Err("'feature' must be a name or id".into()),
    };
    if *name == s.cx.doc.state.name {
        return Ok(drawing::root_item());
    }
    let mut named: Vec<&Thing> = things.iter().filter(|t| t.name == *name).collect();
    if named.is_empty() {
        let alike = |t: &&Thing| t.name.eq_ignore_ascii_case(name);
        named = things.iter().filter(alike).collect();
    }
    if named.iter().any(|t| t.sheet == d.active_sheet) {
        named.retain(|t| t.sheet == d.active_sheet);
    }
    match named[..] {
        [one] => Ok(drawing::item(one.id)),
        [] => match id_text(name) {
            Some(id) => by_id(id),
            None => {
                let large = things.iter().filter(|t| matches!(t.what, "sheet" | "view"));
                let large: Vec<String> = large.map(written).collect();
                Err(format!(
                    "nothing in the drawing is called '{name}'; it has: {}; dimensions, notes and \
                     tables are in get_state's drawing",
                    large.join(", ")
                ))
            }
        },
        _ => {
            let all: Vec<String> = named.iter().map(|t| written(t)).collect();
            Err(format!(
                "several things are called '{name}': {}; give the id",
                all.join(", ")
            ))
        }
    }
}
