// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reading what a vault needs out of a document file, at the JSON level: no
//! modelling code runs here. The file is `{format, id, document: {...}}`
//! (docs/format/kpart.md); a product or drawing lists the documents it links
//! to in `document.documents`.

use crate::content_hash::file_content_hash;
use crate::model::{Item, Pin};
use serde_json::{json, Value};

/// What the vault records about a document file.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// The permanent id.
    pub id: String,
    /// `kpart`, `kproduct` or `kdraw`.
    pub kind: String,
    pub name: String,
    pub part_number: Option<String>,
    /// The content hash of the `document` member.
    pub hash: String,
    /// The links it holds: one `Pin` each, with the revision it carries.
    pub links: Vec<Pin>,
}

/// Reads `text` as a document file.
pub fn summarize(text: &str) -> Result<(Value, Summary), String> {
    let file: Value = serde_json::from_str(text).map_err(|e| format!("not a document: {e}"))?;
    let kind = file
        .get("format")
        .and_then(Value::as_str)
        .filter(|f| kangal_name::ending::DOCUMENTS.contains(f))
        .ok_or(concat!("not an ", kangal_name::shown!(), " document"))?
        .to_owned();
    let id = file
        .get("id")
        .and_then(Value::as_str)
        .filter(|i| !i.is_empty())
        .ok_or("the document has no permanent id: save it once first")?
        .to_owned();
    // The id names files in the vault: nothing that could leave its folder.
    if !is_plain_id(&id) {
        return Err("the document id has characters a vault does not accept".into());
    }
    let doc = file.get("document").ok_or("the document has no content")?;
    let name = doc
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Document")
        .to_owned();
    let part_number = doc
        .get("part_number")
        .or_else(|| doc.get("properties").and_then(|p| p.get("part_number")))
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(str::to_owned);
    let hash = file_content_hash(&file).ok_or("the document has no content")?;
    let links = doc
        .get("documents")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(link_pin).collect())
        .unwrap_or_default();
    Ok((
        file.clone(),
        Summary {
            id,
            kind,
            name,
            part_number,
            hash,
            links,
        },
    ))
}

/// An id a vault may use in a file name: letters, digits, `-`, `_` and `.`
/// (not at the start).
pub fn is_plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn link_pin(link: &Value) -> Option<Pin> {
    let rev = link.get("revision");
    Some(Pin {
        id: link.get("id")?.as_str()?.to_owned(),
        name: link
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        label: rev
            .and_then(|r| r.get("label"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        hash: rev
            .and_then(|r| r.get("content_hash"))
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

/// Pins the links of `file` against the vault: a link to a vaulted item
/// keeps its pin when it names an iteration the item has, else it gets the
/// newest iteration (every link does when `repin`); its path hint is removed (it is a working-folder detail,
/// and part of the hash). Returns the names of the links to documents that
/// are not in the vault.
pub(crate) fn stamp_links(
    file: &mut Value,
    repin: bool,
    lookup: &mut dyn FnMut(&str) -> Option<Item>,
) -> Vec<String> {
    let mut unvaulted = Vec::new();
    let Some(links) = file
        .get_mut("document")
        .and_then(|d| d.get_mut("documents"))
        .and_then(Value::as_array_mut)
    else {
        return unvaulted;
    };
    for link in links {
        let Some(id) = link.get("id").and_then(Value::as_str).map(str::to_owned) else {
            continue;
        };
        let Some(item) = lookup(&id) else {
            let name = link.get("name").and_then(Value::as_str).unwrap_or("?");
            unvaulted.push(name.to_owned());
            continue;
        };
        let pinned = link_pin(link).filter(|_| !repin).and_then(|p| {
            let (r, i) = item.iteration(p.label.as_deref()?)?;
            (Some(i.hash.as_str()) == p.hash.as_deref())
                .then(|| (crate::revision::label(&r.letter, i.number), i.hash.clone()))
        });
        let (label, hash) = pinned
            .or_else(|| {
                let r = item.latest()?;
                let i = r.iterations.last()?;
                Some((crate::revision::label(&r.letter, i.number), i.hash.clone()))
            })
            .unwrap_or_default();
        if let Some(o) = link.as_object_mut() {
            o.remove("path");
            o.insert(
                "revision".into(),
                json!({"label": label, "content_hash": hash}),
            );
        }
    }
    unvaulted
}

/// The envelope `revision` a vault writes into the file it hands out
/// (docs/format/kpart.md, Revision).
pub(crate) fn stamp_envelope(file: &mut Value, label: &str, it: &crate::model::Iteration) {
    if let Some(o) = file.as_object_mut() {
        o.insert(
            "revision".into(),
            json!({
                "label": label,
                "author": it.author,
                "date": it.date,
                "comment": it.comment,
                "content_hash": it.hash,
            }),
        );
    }
}
