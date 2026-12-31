// SPDX-License-Identifier: AGPL-3.0-or-later
//! Change requests and orders (docs/design/vault.md, "Changes"): what is to
//! be changed and why, the decision, and the revisions made for it. One
//! record goes the whole way: Draft, Submitted, then Approved (now an order)
//! or Rejected; an approved one is Implemented when the new revisions of all
//! its items are Released, together, and Closed at the end.

use crate::baseline::name_key;
use crate::model::{Ctx, Error, State};
use crate::revision;
use crate::store::VaultStore;
use crate::vault::Vault;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeState {
    Draft,
    Submitted,
    Approved,
    Rejected,
    Implemented,
    Closed,
}

impl ChangeState {
    pub const KEYS: [&'static str; 6] = [
        "draft",
        "submitted",
        "approved",
        "rejected",
        "implemented",
        "closed",
    ];

    pub fn key(self) -> &'static str {
        Self::KEYS[self as usize]
    }

    /// The state one step on; the decision of a submitted one is `Approved`.
    pub fn next(self) -> Option<ChangeState> {
        match self {
            ChangeState::Draft => Some(ChangeState::Submitted),
            ChangeState::Submitted => Some(ChangeState::Approved),
            ChangeState::Approved => Some(ChangeState::Implemented),
            ChangeState::Implemented => Some(ChangeState::Closed),
            ChangeState::Rejected | ChangeState::Closed => None,
        }
    }
}

/// An item a change is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Affected {
    pub id: String,
    pub name: String,
    /// The newest Released revision when it was put on the list (empty: it
    /// had none); the change releases a newer one.
    pub from: String,
}

/// One step of a change: who moved it where.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub state: ChangeState,
    pub user: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub date: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
}

/// `changes/<key>.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeOrder {
    pub name: String,
    /// What is wrong or wanted.
    pub problem: String,
    pub items: Vec<Affected>,
    /// The way so far, the first step being the draft.
    pub steps: Vec<Step>,
}

impl ChangeOrder {
    pub fn state(&self) -> ChangeState {
        self.steps.last().map_or(ChangeState::Draft, |s| s.state)
    }
}

fn step(ctx: &Ctx, state: ChangeState, comment: &str) -> Step {
    Step {
        state,
        user: ctx.actor.name.clone(),
        agent: ctx.actor.agent.clone(),
        date: ctx.now.clone(),
        comment: comment.to_owned(),
    }
}

fn change_text(change: &ChangeOrder) -> Result<String, Error> {
    serde_json::to_string_pretty(change).map_err(|e| Error::Invalid(e.to_string()))
}

impl<S: VaultStore> Vault<S> {
    /// A new change request in Draft about the items `ids`.
    pub fn request_change(
        &mut self,
        ctx: &Ctx,
        name: &str,
        problem: &str,
        ids: &[String],
    ) -> Result<ChangeOrder, Error> {
        let name = name.trim();
        if name.is_empty() || ids.is_empty() {
            return Err(Error::Invalid(
                "a change request needs a name and an item to change".into(),
            ));
        }
        let mut items = Vec::new();
        for id in ids {
            let item = self
                .item(id)?
                .ok_or_else(|| Error::NotInVault(id.clone()))?;
            let released = |s: State| matches!(s, State::Released | State::Obsolete);
            let from = item.revisions.iter().rev().find(|r| released(r.state));
            items.push(Affected {
                from: from.map(|r| r.letter.clone()).unwrap_or_default(),
                id: item.id,
                name: item.name,
            });
        }
        let change = ChangeOrder {
            name: name.to_owned(),
            problem: problem.to_owned(),
            items,
            steps: vec![step(ctx, ChangeState::Draft, "")],
        };
        let text = change_text(&change)?;
        let key = name_key("changes", name);
        if !self.store.put_new(&key, &text).map_err(Error::Store)? {
            return Err(Error::NameTaken(name.to_owned()));
        }
        self.log(ctx, "change_request", "", "", name)?;
        Ok(change)
    }

    /// Every change, the ones moved last first.
    pub fn changes(&mut self) -> Result<Vec<ChangeOrder>, Error> {
        let mut out: Vec<ChangeOrder> = Vec::new();
        for key in self.store.list("changes/").map_err(Error::Store)? {
            let text = self.store.get(&key).map_err(Error::Store)?;
            out.extend(text.and_then(|t| serde_json::from_str::<ChangeOrder>(&t).ok()));
        }
        let date = |c: &ChangeOrder| c.steps.last().map(|s| s.date.clone());
        out.sort_by(|a, b| date(b).cmp(&date(a)).then_with(|| a.name.cmp(&b.name)));
        Ok(out)
    }

    pub fn change(&mut self, name: &str) -> Result<Option<ChangeOrder>, Error> {
        let key = name_key("changes", name);
        let text = self.store.get(&key).map_err(Error::Store)?;
        text.map(|t| serde_json::from_str(&t))
            .transpose()
            .map_err(|e| Error::Invalid(format!("change {name}: {e}")))
    }

    /// Moves a change one step on; `reject` turns a submitted one down.
    /// The decision needs a person unless `agents_may_release`. The step to
    /// Implemented releases the new revisions of its items first; it is
    /// refused, with nothing released, while an item has none.
    pub fn move_change(
        &mut self,
        ctx: &Ctx,
        name: &str,
        reject: bool,
        comment: &str,
    ) -> Result<ChangeOrder, Error> {
        let before = self
            .change(name)?
            .ok_or_else(|| Error::Invalid(format!("there is no change request {name}")))?;
        let from = before.state();
        let to = match (reject, from) {
            (true, ChangeState::Submitted) => ChangeState::Rejected,
            (true, _) => return Err(Error::BadChange(from, "rejected")),
            (false, _) => from.next().ok_or(Error::BadChange(from, "moved on"))?,
        };
        let decision = matches!(to, ChangeState::Approved | ChangeState::Rejected);
        if decision && ctx.actor.agent.is_some() && !self.settings().agents_may_release {
            return Err(Error::Invalid(
                "only a person may approve or reject a change".into(),
            ));
        }
        if to == ChangeState::Implemented {
            self.release_change(ctx, &before)?;
        }
        let mut after = before.clone();
        after.steps.push(step(ctx, to, comment));
        // Read once more: what someone else wrote meanwhile is not lost.
        if self.change(name)?.as_ref() != Some(&before) {
            return Err(Error::Changed(before.name));
        }
        let text = change_text(&after)?;
        self.put(&name_key("changes", name), &text)?;
        let detail = format!("{}: {} -> {}", after.name, from.key(), to.key());
        self.log(ctx, "change", "", "", &detail)?;
        Ok(after)
    }

    /// Releases the newest revision of every item of `change`, once each of
    /// them has one after the revision the change started from.
    fn release_change(&mut self, ctx: &Ctx, change: &ChangeOrder) -> Result<(), Error> {
        let mut open = Vec::new();
        let mut without = Vec::new();
        for a in &change.items {
            let status = self
                .status(&a.id)?
                .ok_or_else(|| Error::NotInVault(a.name.clone()))?;
            let newest = status.item.latest().map(|r| revision::number(&r.letter));
            if newest.flatten() <= revision::number(&a.from) {
                without.push(a.name.as_str());
            } else if matches!(status.state, State::InWork | State::Frozen) {
                if let Some(l) = status.lock {
                    return Err(Error::StillCheckedOut(l.user));
                }
                open.push(a.id.as_str());
            }
        }
        if !without.is_empty() {
            return Err(Error::Invalid(format!(
                "no new revision yet of: {}",
                without.join(", ")
            )));
        }
        for id in open {
            // The Release of one may have taken another along.
            while let Some(state) = self.status(id)?.map(|s| s.state) {
                if !matches!(state, State::InWork | State::Frozen) {
                    break;
                }
                self.promote(ctx, id, None, true)?;
            }
        }
        Ok(())
    }
}
