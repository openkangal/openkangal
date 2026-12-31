// SPDX-License-Identifier: AGPL-3.0-or-later
//! Baselines (docs/design/vault.md, "Baselines"): a named record of a whole
//! configuration, the iteration of a product and of everything below it as
//! the pins say, so that it opens again exactly so whatever is revised later.
//! A baseline is written once and never changed.

use crate::content_hash::content_hash;
use crate::model::{Ctx, Error, Pin};
use crate::store::VaultStore;
use crate::vault::Vault;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;

/// One document of a baseline, at one iteration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaselineEntry {
    pub id: String,
    pub name: String,
    /// `B.2`.
    pub label: String,
    pub hash: String,
}

/// `baselines/<key>.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Baseline {
    pub name: String,
    pub comment: String,
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub date: String,
    /// The top document first, then everything below it, once each.
    pub entries: Vec<BaselineEntry>,
    /// Linked documents that were not in the vault (not part of it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
}

impl Baseline {
    /// The document it was made of.
    pub fn top(&self) -> Option<&BaselineEntry> {
        self.entries.first()
    }

    /// The iteration it holds of item `id`.
    pub fn label_of(&self, id: &str) -> Option<&str> {
        let e = self.entries.iter().find(|e| e.id == id)?;
        Some(&e.label)
    }
}

/// The key of the record called `name` in `folder`: a name may be written in
/// any script and hold any sign, so the file is named by its hash. Names that
/// differ only in case or in the space around them are one name.
pub(crate) fn name_key(folder: &str, name: &str) -> String {
    let hash = content_hash(&Value::String(name.trim().to_lowercase()));
    let hex = hash.rsplit(':').next().unwrap_or(&hash);
    format!("{folder}/{}.json", hex.get(..24).unwrap_or(hex))
}

impl<S: VaultStore> Vault<S> {
    /// Records iteration `label` of `id` (the newest when `None`) and all it
    /// pins, all the way down, as the baseline `name`.
    pub fn make_baseline(
        &mut self,
        ctx: &Ctx,
        name: &str,
        id: &str,
        label: Option<&str>,
        comment: &str,
    ) -> Result<Baseline, Error> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Invalid("a baseline needs a name".into()));
        }
        let item = self
            .item(id)?
            .ok_or_else(|| Error::NotInVault(id.to_owned()))?;
        let label = match label {
            Some(l) if item.iteration(l).is_none() => {
                return Err(Error::NoSuchRevision(l.to_owned()))
            }
            Some(l) => l.to_owned(),
            None => item
                .latest_label()
                .ok_or_else(|| Error::Invalid("the item has no iteration".into()))?,
        };
        let mut b = Baseline {
            name: name.to_owned(),
            comment: comment.to_owned(),
            author: ctx.actor.name.clone(),
            agent: ctx.actor.agent.clone(),
            date: ctx.now.clone(),
            entries: Vec::new(),
            missing: Vec::new(),
        };
        let mut todo = VecDeque::from([Pin {
            id: id.to_owned(),
            name: item.name,
            label: Some(label),
            hash: None,
        }]);
        while let Some(pin) = todo.pop_front() {
            self.record(pin, &mut b, &mut todo)?;
        }
        let text = serde_json::to_string_pretty(&b).map_err(|e| Error::Invalid(e.to_string()))?;
        let key = name_key("baselines", name);
        if !self.store.put_new(&key, &text).map_err(Error::Store)? {
            return Err(Error::NameTaken(name.to_owned()));
        }
        let top = b.top().map(|e| e.label.clone()).unwrap_or_default();
        self.log(ctx, "baseline", id, &top, name)?;
        Ok(b)
    }

    /// Adds the document `pin` names to `b` and what it pins to `todo`.
    fn record(
        &mut self,
        pin: Pin,
        b: &mut Baseline,
        todo: &mut VecDeque<Pin>,
    ) -> Result<(), Error> {
        // One document at two iterations in one product: the one nearest the
        // top counts, as in an open product, where a document is open once.
        if b.label_of(&pin.id).is_some() {
            return Ok(());
        }
        let item = self.item(&pin.id)?;
        let label = pin.label.unwrap_or_default();
        let found = item.as_ref().and_then(|i| i.iteration(&label));
        let Some((_, it)) = found else {
            if !b.missing.contains(&pin.name) {
                b.missing.push(pin.name);
            }
            return Ok(());
        };
        todo.extend(it.links.iter().cloned());
        b.entries.push(BaselineEntry {
            id: pin.id,
            name: it.name.clone(),
            hash: it.hash.clone(),
            label,
        });
        Ok(())
    }

    /// Every baseline, newest first.
    pub fn baselines(&mut self) -> Result<Vec<Baseline>, Error> {
        let mut out: Vec<Baseline> = Vec::new();
        for key in self.store.list("baselines/").map_err(Error::Store)? {
            let text = self.store.get(&key).map_err(Error::Store)?;
            out.extend(text.and_then(|t| serde_json::from_str::<Baseline>(&t).ok()));
        }
        out.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.name.cmp(&b.name)));
        Ok(out)
    }

    pub fn baseline(&mut self, name: &str) -> Result<Option<Baseline>, Error> {
        let key = name_key("baselines", name);
        let text = self.store.get(&key).map_err(Error::Store)?;
        text.map(|t| serde_json::from_str(&t))
            .transpose()
            .map_err(|e| Error::Invalid(format!("baseline {name}: {e}")))
    }
}
