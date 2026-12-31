// SPDX-License-Identifier: AGPL-3.0-or-later
//! Verify Vault (docs/design/vault.md, "Verify"): is everything the items
//! name there, and is it still what was put in? An object is named by the
//! hash of its content, so a damaged one shows itself.

use crate::content_hash::file_content_hash;
use crate::model::Error;
use crate::revision;
use crate::store::VaultStore;
use crate::vault::{object_key, Vault};
use serde_json::Value;

/// Something wrong in a vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// An item file that cannot be read: its key.
    Item(String),
    /// The document of an iteration is not there: item name, label.
    Missing(String, String),
    /// It is not what was put in.
    Damaged(String, String),
    /// The paper of a released drawing is gone, damaged or not made from what
    /// the revision holds: item name, label.
    Paper(String, String),
    /// A lock of an item that does not exist.
    LooseLock(String),
}

impl Fault {
    /// The text key that says what it is, and what it is about.
    pub fn text(&self) -> (&'static str, String) {
        match self {
            Fault::Item(key) => ("vault_fault_item", key.clone()),
            Fault::Missing(name, label) => ("vault_fault_missing", format!("{name} {label}")),
            Fault::Damaged(name, label) => ("vault_fault_damaged", format!("{name} {label}")),
            Fault::Paper(name, label) => ("vault_fault_paper", format!("{name} {label}")),
            Fault::LooseLock(id) => ("vault_fault_lock", id.clone()),
        }
    }
}

/// The id in a key like `items/<id>.json`.
fn id_in<'a>(key: &'a str, folder: &str, end: &str) -> Option<&'a str> {
    key.strip_prefix(folder)?.strip_suffix(end)
}

impl<S: VaultStore> Vault<S> {
    /// Reads the whole vault: how many iterations were looked at, and what
    /// is wrong. Nothing is changed.
    pub fn verify(&mut self) -> Result<(usize, Vec<Fault>), Error> {
        let mut faults = Vec::new();
        for key in self.store.list("items/").map_err(Error::Store)? {
            let id = id_in(&key, "items/", ".json").unwrap_or_default();
            if !matches!(self.item(id), Ok(Some(_))) {
                faults.push(Fault::Item(key));
            }
        }
        let mut looked = 0;
        for item in self.items()? {
            for rev in &item.revisions {
                for it in &rev.iterations {
                    looked += 1;
                    let label = revision::label(&rev.letter, it.number);
                    match self.sound(&it.hash)? {
                        Some(true) => {}
                        Some(false) => faults.push(Fault::Damaged(it.name.clone(), label)),
                        None => faults.push(Fault::Missing(it.name.clone(), label)),
                    }
                }
                let paper = match self.paper(&item.id, &rev.letter) {
                    Ok(None) => continue,
                    Ok(Some(paper)) => Some(paper),
                    Err(_) => None,
                };
                let good = paper.as_ref().is_some_and(|p| {
                    self.paper_file(p).is_ok() && self.paper_fits(&item.id, p) == Ok(true)
                });
                if !good {
                    let label = paper.map_or_else(|| rev.letter.clone(), |p| p.label);
                    faults.push(Fault::Paper(item.name.clone(), label));
                }
            }
        }
        for key in self.store.list("locks/").map_err(Error::Store)? {
            let id = id_in(&key, "locks/", ".lock").unwrap_or_default();
            if matches!(self.item(id), Ok(None)) {
                faults.push(Fault::LooseLock(id.to_owned()));
            }
        }
        Ok((looked, faults))
    }

    /// Is the object `hash` what its name says? `None`: it is not there.
    fn sound(&mut self, hash: &str) -> Result<Option<bool>, Error> {
        let Ok(key) = object_key(hash) else {
            return Ok(Some(false));
        };
        let Some(text) = self.store.get(&key).map_err(Error::Store)? else {
            return Ok(None);
        };
        let file: Option<Value> = serde_json::from_str(&text).ok();
        let now = file.as_ref().and_then(file_content_hash);
        Ok(Some(now.as_deref() == Some(hash)))
    }
}
