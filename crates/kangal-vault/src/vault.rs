// SPDX-License-Identifier: AGPL-3.0-or-later
//! The vault: check-in and check-out, lifecycle, revise, where-used and
//! impact, history (docs/design/vault.md).

use crate::content_hash::file_content_hash;
use crate::layout::{settings_in, SETTINGS};
use crate::model::*;
use crate::revision;
use crate::store::VaultStore;
use crate::text::{is_plain_id, stamp_envelope, stamp_links, summarize};
use serde_json::Value;

fn item_key(id: &str) -> String {
    format!("items/{id}.json")
}

fn lock_key(id: &str) -> String {
    format!("locks/{id}.lock")
}

/// The key of the object `hash` names. A hash read from a damaged or foreign
/// item file may be any text; only hex digits become a key.
pub(crate) fn object_key(hash: &str) -> Result<String, Error> {
    let hex = hash.strip_prefix("sha256:").unwrap_or(hash);
    if hex.len() <= 2 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Invalid(format!("{hash:?} is not a content hash")));
    }
    let (a, b) = hex.split_at(2);
    Ok(format!("objects/{a}/{b}.json"))
}

/// The key of the computed geometry of the object `hash` names.
fn geometry_key(hash: &str) -> Result<String, Error> {
    let object = object_key(hash)?;
    let name = object
        .trim_start_matches("objects/")
        .trim_end_matches("json");
    Ok(format!("geometry/{name}{}", kangal_name::ending::GEOMETRY))
}

/// The month an event is logged under: `2026-12` of an RFC 3339 time, else
/// `0000-00`.
fn log_month(now: &str) -> &str {
    let month = now.get(..7).unwrap_or("");
    let fits = month.bytes().enumerate().all(|(i, b)| match i {
        4 => b == b'-',
        _ => b.is_ascii_digit(),
    });
    if fits && !month.is_empty() {
        month
    } else {
        "0000-00"
    }
}

/// The item in `text`, stored under `id`. A file that names another item is
/// damaged: written back, it would replace that one.
fn read_item(id: &str, text: &str) -> Result<Item, Error> {
    let item: Item =
        serde_json::from_str(text).map_err(|e| Error::Invalid(format!("item {id}: {e}")))?;
    if item.id != id {
        return Err(Error::Invalid(format!(
            "item {id}: the file is that of {:?}",
            item.id
        )));
    }
    Ok(item)
}

/// The number of the iteration after the newest one of `rev`.
fn next_number(rev: &Revision) -> Result<u32, Error> {
    rev.iterations
        .last()
        .map_or(0, |i| i.number)
        .checked_add(1)
        .ok_or_else(|| Error::Invalid("no next iteration number".into()))
}

fn store_err(e: String) -> Error {
    Error::Store(e)
}

/// A document saved into the vault as a new item.
#[derive(Clone, Debug)]
pub struct Stored {
    pub id: String,
    pub label: String,
    /// The file text to keep working with (the envelope names the revision).
    pub text: String,
    pub unvaulted: Vec<String>,
}

/// An item checked out: the text to write to the work folder.
#[derive(Clone, Debug)]
pub struct CheckOut {
    pub label: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct CheckIn {
    pub label: String,
    /// False: the document was unchanged, no iteration was made.
    pub changed: bool,
    pub text: String,
    /// Linked documents that are not in the vault (not pinned).
    pub unvaulted: Vec<String>,
}

/// A Promote or Demote: what moved.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub from: State,
    pub to: State,
    pub letter: String,
    /// Linked revisions that were promoted too (name, letter, new state).
    pub also: Vec<(String, String, State)>,
}

#[derive(Clone, Debug)]
pub struct Revised {
    pub label: String,
    pub text: String,
}

/// Where an item stands.
#[derive(Clone, Debug)]
pub struct Status {
    pub item: Item,
    /// The newest iteration, `B.3`.
    pub label: String,
    /// The state of the newest revision.
    pub state: State,
    pub lock: Option<Lock>,
}

/// A linked document that stops a Release.
#[derive(Clone, Debug, PartialEq)]
pub struct Blocker {
    pub id: String,
    pub name: String,
    /// The pinned iteration; `None`: not pinned, the document is not in the
    /// vault.
    pub label: Option<String>,
    pub state: Option<State>,
}

/// An iteration of another item whose pinned links name an item.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub item: String,
    pub name: String,
    pub part_number: Option<String>,
    /// The newest iteration of that revision that names it.
    pub label: String,
    pub state: State,
    /// The label it pins.
    pub pinned: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImpactRow {
    pub depth: usize,
    pub usage: Use,
}

pub struct Vault<S> {
    pub(crate) store: S,
    settings: Settings,
}

impl<S: VaultStore> Vault<S> {
    /// Makes a vault in an empty store.
    pub fn create(mut store: S, name: &str, now: &str) -> Result<Self, Error> {
        if store.get(SETTINGS).map_err(store_err)?.is_some() {
            return Err(Error::VaultExists);
        }
        let settings = Settings {
            version: LAYOUT_VERSION,
            name: name.to_owned(),
            created: now.to_owned(),
            revision_scheme: "letters".into(),
            agents_may_release: false,
        };
        let text =
            serde_json::to_string_pretty(&settings).map_err(|e| Error::Invalid(e.to_string()))?;
        store.put(SETTINGS, &text).map_err(store_err)?;
        Ok(Vault { store, settings })
    }

    /// Opens the vault in `store`.
    pub fn open(mut store: S) -> Result<Self, Error> {
        let settings = settings_in(&mut store)?;
        Ok(Vault { store, settings })
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The store, cloned: tests open the same vault a second time.
    #[cfg(test)]
    pub(crate) fn store_for_tests(&self) -> S
    where
        S: Clone,
    {
        self.store.clone()
    }

    /// Lets agents Release and make Obsolete, or stops them (a person only).
    pub fn set_agents_may_release(&mut self, ctx: &Ctx, on: bool) -> Result<(), Error> {
        if ctx.actor.agent.is_some() {
            return Err(Error::HumanOnly(State::Released));
        }
        let mut settings = self.settings.clone();
        settings.agents_may_release = on;
        let text =
            serde_json::to_string_pretty(&settings).map_err(|e| Error::Invalid(e.to_string()))?;
        self.put(SETTINGS, &text)?;
        self.settings = settings;
        self.log(ctx, "setting", "", "", &format!("agents_may_release={on}"))
    }

    // ---- reading ---------------------------------------------------------------

    /// The item `id`. An id no document of a vault can have (a link in a
    /// foreign file may hold any text) names none, and is never made a key.
    pub fn item(&mut self, id: &str) -> Result<Option<Item>, Error> {
        if !is_plain_id(id) {
            return Ok(None);
        }
        match self.store.get(&item_key(id)).map_err(store_err)? {
            None => Ok(None),
            Some(t) => read_item(id, &t).map(Some),
        }
    }

    pub fn items(&mut self) -> Result<Vec<Item>, Error> {
        let keys = self.store.list("items/").map_err(store_err)?;
        let mut out = Vec::new();
        for k in keys {
            let id = k
                .strip_prefix("items/")
                .and_then(|k| k.strip_suffix(".json"))
                .filter(|id| is_plain_id(id));
            let Some(id) = id else { continue };
            if let Some(t) = self.store.get(&k).map_err(store_err)? {
                if let Ok(i) = read_item(id, &t) {
                    out.push(i);
                }
            }
        }
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(out)
    }

    pub fn lock(&mut self, id: &str) -> Result<Option<Lock>, Error> {
        if !is_plain_id(id) {
            return Ok(None);
        }
        match self.store.get(&lock_key(id)).map_err(store_err)? {
            None => Ok(None),
            Some(t) => serde_json::from_str(&t)
                .map(Some)
                .map_err(|e| Error::Invalid(format!("lock {id}: {e}"))),
        }
    }

    pub fn status(&mut self, id: &str) -> Result<Option<Status>, Error> {
        let Some(item) = self.item(id)? else {
            return Ok(None);
        };
        let lock = self.lock(id)?;
        let (Some(label), Some(state)) = (item.latest_label(), item.latest().map(|r| r.state))
        else {
            return Ok(None);
        };
        Ok(Some(Status {
            item,
            label,
            state,
            lock,
        }))
    }

    /// The stored text of iteration `label` (`B.2`) with the envelope
    /// `revision` of that iteration.
    pub fn read(&mut self, id: &str, label: &str) -> Result<String, Error> {
        let item = self
            .item(id)?
            .ok_or_else(|| Error::NotInVault(id.to_owned()))?;
        let (_, it) = item
            .iteration(label)
            .ok_or_else(|| Error::NoSuchRevision(label.to_owned()))?;
        self.materialize(&item, label, it.clone())
    }

    /// The file with the computed geometry of the object `hash` names, for
    /// `writing` it when it is not there yet, else for reading it.
    pub fn geometry_file(&mut self, hash: &str, writing: bool) -> Result<Option<String>, Error> {
        let key = geometry_key(hash)?;
        let file = match writing {
            true => self.store.file_to_write(&key),
            false => self.store.file_to_read(&key),
        };
        file.map_err(store_err)
    }

    fn materialize(&mut self, _item: &Item, label: &str, it: Iteration) -> Result<String, Error> {
        let text = self
            .store
            .get(&object_key(&it.hash)?)
            .map_err(store_err)?
            .ok_or_else(|| Error::Invalid(format!("the object {} is missing", it.hash)))?;
        let mut file: Value =
            serde_json::from_str(&text).map_err(|e| Error::Invalid(e.to_string()))?;
        stamp_envelope(&mut file, label, &it);
        serde_json::to_string_pretty(&file).map_err(|e| Error::Invalid(e.to_string()))
    }

    /// The label of the iteration `rule` opens for `id`; `pinned` is the
    /// label a parent pinned (As saved). `None` when the item has none.
    pub fn resolve(
        &mut self,
        id: &str,
        rule: Rule,
        pinned: Option<&str>,
    ) -> Result<Option<String>, Error> {
        let Some(item) = self.item(id)? else {
            return Ok(None);
        };
        Ok(match rule {
            Rule::AsSaved => pinned
                .filter(|p| item.iteration(p).is_some())
                .map(str::to_owned)
                .or_else(|| item.latest_label()),
            Rule::Latest => item.latest_label(),
            Rule::LatestReleased => item
                .revisions
                .iter()
                .rev()
                .find(|r| r.state == State::Released)
                .and_then(|r| Some(revision::label(&r.letter, r.iterations.last()?.number))),
        })
    }

    /// Is there an iteration newer than `pinned` (`A.2`) of `id`? Its label.
    pub fn newer_than(&mut self, id: &str, pinned: &str) -> Result<Option<String>, Error> {
        let Some(item) = self.item(id)? else {
            return Ok(None);
        };
        let latest = item.latest_label();
        Ok(latest.filter(|l| l != pinned && item.iteration(pinned).is_some()))
    }

    /// The links of iteration `label` of `id` that pin an older iteration
    /// than the newest one now: the pin and the newest label (the marker on
    /// a component row, "Replace by latest").
    pub fn newer_links(&mut self, id: &str, label: &str) -> Result<Vec<(Pin, String)>, Error> {
        let Some(item) = self.item(id)? else {
            return Ok(Vec::new());
        };
        let links = item
            .iteration(label)
            .map(|(_, i)| i.links.clone())
            .unwrap_or_default();
        let mut out = Vec::new();
        for p in links {
            if let Some(l) = p.label.clone() {
                if let Some(n) = self.newer_than(&p.id, &l)? {
                    out.push((p, n));
                }
            }
        }
        Ok(out)
    }

    /// The event log, oldest first; of one item when `item` is given.
    pub fn events(&mut self, item: Option<&str>) -> Result<Vec<Event>, Error> {
        let mut out = Vec::new();
        for k in self.store.list("log/").map_err(store_err)? {
            let Some(t) = self.store.get(&k).map_err(store_err)? else {
                continue;
            };
            for line in t.lines() {
                if let Ok(e) = serde_json::from_str::<Event>(line) {
                    if item.is_none_or(|i| e.item == i) {
                        out.push(e);
                    }
                }
            }
        }
        Ok(out)
    }

    // ---- check-in and check-out -----------------------------------------------

    /// Saves a document into the vault as a new item at `A.1`, In Work,
    /// checked in. Documents it links to are pinned when they are items.
    pub fn save_new(&mut self, ctx: &Ctx, text: &str, comment: &str) -> Result<Stored, Error> {
        let (mut file, sum) = summarize(text).map_err(Error::Invalid)?;
        if self.item(&sum.id)?.is_some() {
            return Err(Error::AlreadyInVault(sum.name));
        }
        let (hash, links, unvaulted) = self.prepare(&mut file, false)?;
        self.put_object(&hash, &file)?;
        let it = self.iteration(
            ctx,
            1,
            &hash,
            &sum.name,
            sum.part_number.clone(),
            comment,
            links,
        );
        let item = Item {
            id: sum.id.clone(),
            kind: sum.kind,
            name: sum.name,
            part_number: sum.part_number,
            created: ctx.now.clone(),
            revisions: vec![Revision {
                letter: "A".into(),
                state: State::InWork,
                iterations: vec![it.clone()],
            }],
        };
        self.write_item(&item)?;
        self.log(ctx, "save_to_vault", &item.id, "A.1", &item.name)?;
        let text = self.materialize(&item, "A.1", it)?;
        Ok(Stored {
            id: item.id,
            label: "A.1".into(),
            text,
            unvaulted,
        })
    }

    /// Strips the envelope revision, pins the links and hashes the document.
    fn prepare(
        &mut self,
        file: &mut Value,
        repin: bool,
    ) -> Result<(String, Vec<Pin>, Vec<String>), Error> {
        if let Some(o) = file.as_object_mut() {
            o.remove("revision");
        }
        let mut lookup = |id: &str| self.item(id).ok().flatten();
        let unvaulted = stamp_links(file, repin, &mut lookup);
        let hash = file_content_hash(file).ok_or_else(|| Error::Invalid("no content".into()))?;
        let links = summarize(&file.to_string())
            .map_err(Error::Invalid)?
            .1
            .links;
        Ok((hash, links, unvaulted))
    }

    fn put_object(&mut self, hash: &str, file: &Value) -> Result<(), Error> {
        let text = serde_json::to_string(file).map_err(|e| Error::Invalid(e.to_string()))?;
        // Written once, never replaced: the same hash is the same content.
        self.store
            .put_new(&object_key(hash)?, &text)
            .map_err(store_err)?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn iteration(
        &self,
        ctx: &Ctx,
        number: u32,
        hash: &str,
        name: &str,
        part_number: Option<String>,
        comment: &str,
        links: Vec<Pin>,
    ) -> Iteration {
        Iteration {
            number,
            hash: hash.to_owned(),
            name: name.to_owned(),
            part_number,
            author: ctx.actor.name.clone(),
            agent: ctx.actor.agent.clone(),
            date: ctx.now.clone(),
            comment: comment.to_owned(),
            links,
        }
    }

    /// Writes `item`, changed from `before`. The store has no locked
    /// read-change-write, so the item is read once more: what someone else
    /// wrote since `before` was read is not lost but reported.
    fn change_item(&mut self, before: &Item, item: &Item) -> Result<(), Error> {
        if self.item(&item.id)?.as_ref() != Some(before) {
            return Err(Error::Changed(item.name.clone()));
        }
        self.write_item(item)
    }

    fn write_item(&mut self, item: &Item) -> Result<(), Error> {
        let text = serde_json::to_string_pretty(item).map_err(|e| Error::Invalid(e.to_string()))?;
        self.put(&item_key(&item.id), &text)
    }

    pub(crate) fn log(
        &mut self,
        ctx: &Ctx,
        action: &str,
        item: &str,
        label: &str,
        detail: &str,
    ) -> Result<(), Error> {
        let e = Event {
            date: ctx.now.clone(),
            user: ctx.actor.name.clone(),
            agent: ctx.actor.agent.clone(),
            action: action.to_owned(),
            item: item.to_owned(),
            label: label.to_owned(),
            detail: detail.to_owned(),
        };
        let month = log_month(&ctx.now);
        let line = serde_json::to_string(&e).map_err(|e| Error::Invalid(e.to_string()))?;
        self.store
            .append(&format!("log/{month}.jsonl"), &line)
            .map_err(store_err)
    }

    fn take_lock(
        &mut self,
        ctx: &Ctx,
        item: &Item,
        label: &str,
        work_path: &str,
    ) -> Result<(), Error> {
        let lock = Lock {
            item: item.id.clone(),
            user: ctx.actor.name.clone(),
            agent: ctx.actor.agent.clone(),
            date: ctx.now.clone(),
            work_path: work_path.to_owned(),
            label: label.to_owned(),
        };
        let text =
            serde_json::to_string_pretty(&lock).map_err(|e| Error::Invalid(e.to_string()))?;
        if self
            .store
            .put_new(&lock_key(&item.id), &text)
            .map_err(store_err)?
        {
            return Ok(());
        }
        let held = self.lock(&item.id)?;
        Err(match held {
            Some(l) => Error::CheckedOutBy(l.user, l.date),
            None => Error::Store("the lock cannot be taken".into()),
        })
    }

    /// Check Out: takes the lock and hands out the newest iteration of the
    /// newest revision to work on. Refused when the revision is not In Work
    /// or someone has it.
    pub fn check_out(&mut self, ctx: &Ctx, id: &str, work_path: &str) -> Result<CheckOut, Error> {
        let item = self
            .item(id)?
            .ok_or_else(|| Error::NotInVault(id.to_owned()))?;
        let rev = item
            .latest()
            .ok_or_else(|| Error::Invalid("the item has no revision".into()))?;
        if rev.state != State::InWork {
            return Err(Error::NotInWork(rev.state));
        }
        let label = item.latest_label().unwrap_or_default();
        self.take_lock(ctx, &item, &label, work_path)?;
        let it = rev
            .iterations
            .last()
            .cloned()
            .ok_or_else(|| Error::Invalid("no iteration".into()))?;
        let text = match self.materialize(&item, &label, it) {
            Ok(t) => t,
            Err(e) => {
                let _ = self.store.delete(&lock_key(id));
                return Err(e);
            }
        };
        self.log(ctx, "check_out", id, &label, work_path)?;
        Ok(CheckOut { label, text })
    }

    fn require_own_lock(&mut self, ctx: &Ctx, id: &str) -> Result<Lock, Error> {
        match self.lock(id)? {
            None => Err(Error::NotCheckedOut),
            Some(l) if l.user != ctx.actor.name => Err(Error::NotCheckedOutByYou(l.user)),
            Some(l) => Ok(l),
        }
    }

    /// Check In: a new iteration of the checked out revision (none when the
    /// document did not change), the links pinned, the lock released.
    pub fn check_in(
        &mut self,
        ctx: &Ctx,
        id: &str,
        text: &str,
        comment: &str,
        repin: bool,
    ) -> Result<CheckIn, Error> {
        self.require_own_lock(ctx, id)?;
        let mut item = self
            .item(id)?
            .ok_or_else(|| Error::NotInVault(id.to_owned()))?;
        let (mut file, sum) = summarize(text).map_err(Error::Invalid)?;
        if sum.id != id {
            return Err(Error::WrongDocument);
        }
        let (hash, links, unvaulted) = self.prepare(&mut file, repin)?;
        let before = item.clone();
        let rev = item
            .revisions
            .last_mut()
            .ok_or_else(|| Error::Invalid("the item has no revision".into()))?;
        if rev.state != State::InWork {
            return Err(Error::NotInWork(rev.state));
        }
        let changed = rev.iterations.last().map(|i| i.hash.as_str()) != Some(hash.as_str());
        let letter = rev.letter.clone();
        let (number, it) = if changed {
            let n = next_number(rev)?;
            let it = Iteration {
                number: n,
                hash: hash.clone(),
                name: sum.name.clone(),
                part_number: sum.part_number.clone(),
                author: ctx.actor.name.clone(),
                agent: ctx.actor.agent.clone(),
                date: ctx.now.clone(),
                comment: comment.to_owned(),
                links,
            };
            rev.iterations.push(it.clone());
            (n, it)
        } else {
            let it = rev
                .iterations
                .last()
                .cloned()
                .unwrap_or_else(|| unreachable!());
            (it.number, it)
        };
        if changed {
            self.put_object(&hash, &file)?;
            item.name = sum.name;
            item.part_number = sum.part_number;
            self.change_item(&before, &item)?;
        }
        self.store.delete(&lock_key(id)).map_err(store_err)?;
        let label = revision::label(&letter, number);
        self.log(
            ctx,
            if changed {
                "check_in"
            } else {
                "check_in_unchanged"
            },
            id,
            &label,
            comment,
        )?;
        let text = self.materialize(&item, &label, it)?;
        Ok(CheckIn {
            label,
            changed,
            text,
            unvaulted,
        })
    }

    /// Undo Check Out: the lock goes, the working copy is no longer the
    /// vault's concern.
    pub fn undo_check_out(&mut self, ctx: &Ctx, id: &str) -> Result<Lock, Error> {
        let lock = self.require_own_lock(ctx, id)?;
        self.store.delete(&lock_key(id)).map_err(store_err)?;
        self.log(ctx, "undo_check_out", id, &lock.label, "")?;
        Ok(lock)
    }

    // ---- lifecycle -------------------------------------------------------------

    /// The linked documents that stop `revision` of `item` being Released.
    pub fn blockers(&mut self, item: &Item, letter: &str) -> Result<Vec<Blocker>, Error> {
        let Some(rev) = item.revision(letter) else {
            return Ok(Vec::new());
        };
        let links = rev
            .iterations
            .last()
            .map(|i| i.links.clone())
            .unwrap_or_default();
        let mut out = Vec::new();
        for p in links {
            let target = match &p.label {
                Some(l) => self
                    .item(&p.id)?
                    .and_then(|it| it.iteration(l).map(|(r, _)| (r.letter.clone(), r.state))),
                None => None,
            };
            match target {
                Some((_, State::Released)) => {}
                Some((_, s)) => out.push(Blocker {
                    id: p.id,
                    name: p.name,
                    label: p.label,
                    state: Some(s),
                }),
                None => out.push(Blocker {
                    id: p.id,
                    name: p.name,
                    label: p.label,
                    state: None,
                }),
            }
        }
        Ok(out)
    }

    /// Promote: In Work to Frozen, Frozen to Released, Released to Obsolete,
    /// for revision `letter` (the newest when `None`). A Release needs every
    /// pinned link Released; with `with_links` the linked revisions are
    /// promoted first (the dialog's "promote them too"). Release and Obsolete
    /// need a human unless `agents_may_release`.
    pub fn promote(
        &mut self,
        ctx: &Ctx,
        id: &str,
        letter: Option<&str>,
        with_links: bool,
    ) -> Result<Moved, Error> {
        self.promote_in(ctx, id, letter, with_links, 0)
    }

    fn promote_in(
        &mut self,
        ctx: &Ctx,
        id: &str,
        letter: Option<&str>,
        with_links: bool,
        depth: usize,
    ) -> Result<Moved, Error> {
        let item = self
            .item(id)?
            .ok_or_else(|| Error::NotInVault(id.to_owned()))?;
        let rev = match letter {
            Some(l) => item
                .revision(l)
                .ok_or_else(|| Error::NoSuchRevision(l.to_owned()))?,
            None => item
                .latest()
                .ok_or_else(|| Error::Invalid("no revision".into()))?,
        };
        let (letter, from) = (rev.letter.clone(), rev.state);
        let to = from.next().ok_or(Error::BadMove(from, "promoted"))?;
        if matches!(to, State::Released | State::Obsolete)
            && ctx.actor.agent.is_some()
            && !self.settings.agents_may_release
        {
            return Err(Error::HumanOnly(to));
        }
        if to == State::Frozen {
            if let Some(l) = self.lock(id)? {
                return Err(Error::StillCheckedOut(l.user));
            }
        }
        let mut also = Vec::new();
        if to == State::Released {
            let blockers = self.blockers(&item, &letter)?;
            if !blockers.is_empty() {
                let fixable = blockers.iter().all(|b| {
                    b.label.is_some() && matches!(b.state, Some(State::InWork | State::Frozen))
                });
                if !with_links || !fixable || depth > 32 {
                    return Err(Error::ReleaseBlocked(blockers));
                }
                for b in blockers {
                    let target = self.item(&b.id)?.and_then(|i| {
                        i.iteration(b.label.as_deref()?)
                            .map(|(r, _)| r.letter.clone())
                    });
                    let Some(target) = target else { continue };
                    loop {
                        let state = self
                            .item(&b.id)?
                            .and_then(|i| i.revision(&target).map(|r| r.state));
                        if state == Some(State::Released) || state.is_none() {
                            break;
                        }
                        let m = self.promote_in(ctx, &b.id, Some(&target), true, depth + 1)?;
                        also.extend(m.also);
                        also.push((b.name.clone(), target.clone(), m.to));
                    }
                }
            }
        }
        let before = item;
        let mut item = before.clone();
        if let Some(r) = item.revisions.iter_mut().find(|r| r.letter == letter) {
            r.state = to;
        }
        self.change_item(&before, &item)?;
        self.log(
            ctx,
            "promote",
            id,
            &letter,
            &format!("{} -> {}", from.key(), to.key()),
        )?;
        Ok(Moved {
            from,
            to,
            letter,
            also,
        })
    }

    /// Demote: Frozen back to In Work. Nothing else goes back (Revise makes
    /// a new revision of a Released one).
    pub fn demote(&mut self, ctx: &Ctx, id: &str, letter: Option<&str>) -> Result<Moved, Error> {
        let mut item = self
            .item(id)?
            .ok_or_else(|| Error::NotInVault(id.to_owned()))?;
        let rev = match letter {
            Some(l) => item
                .revision(l)
                .ok_or_else(|| Error::NoSuchRevision(l.to_owned()))?,
            None => item
                .latest()
                .ok_or_else(|| Error::Invalid("no revision".into()))?,
        };
        let (letter, from) = (rev.letter.clone(), rev.state);
        let to = from.previous().ok_or(Error::BadMove(from, "demoted"))?;
        let before = item.clone();
        if let Some(r) = item.revisions.iter_mut().find(|r| r.letter == letter) {
            r.state = to;
        }
        self.change_item(&before, &item)?;
        self.log(
            ctx,
            "demote",
            id,
            &letter,
            &format!("{} -> {}", from.key(), to.key()),
        )?;
        Ok(Moved {
            from,
            to,
            letter,
            also: Vec::new(),
        })
    }

    /// Revise: the next revision of a Released item, `B.1`, In Work and
    /// checked out by the actor to `work_path`.
    pub fn revise(&mut self, ctx: &Ctx, id: &str, work_path: &str) -> Result<Revised, Error> {
        let mut item = self
            .item(id)?
            .ok_or_else(|| Error::NotInVault(id.to_owned()))?;
        let last = item
            .latest()
            .ok_or_else(|| Error::Invalid("no revision".into()))?;
        if last.state != State::Released {
            return Err(Error::BadMove(last.state, "revised"));
        }
        let letter = revision::next(&last.letter)
            .ok_or_else(|| Error::Invalid("no next revision letter".into()))?;
        let prev = last
            .iterations
            .last()
            .cloned()
            .ok_or_else(|| Error::Invalid("no iteration".into()))?;
        let from = revision::label(&last.letter, prev.number);
        let label = revision::label(&letter, 1);
        self.take_lock(ctx, &item, &label, work_path)?;
        let before = item.clone();
        let it = Iteration {
            number: 1,
            author: ctx.actor.name.clone(),
            agent: ctx.actor.agent.clone(),
            date: ctx.now.clone(),
            comment: format!("Revised from {from}"),
            ..prev
        };
        item.revisions.push(Revision {
            letter,
            state: State::InWork,
            iterations: vec![it.clone()],
        });
        if let Err(e) = self.change_item(&before, &item) {
            let _ = self.store.delete(&lock_key(id));
            return Err(e);
        }
        self.log(ctx, "revise", id, &label, &format!("from {from}"))?;
        let text = self.materialize(&item, &label, it)?;
        Ok(Revised { label, text })
    }

    /// Promote iteration: copies an old iteration of the newest, In Work
    /// revision as its newest one. History is never rewritten.
    pub fn promote_iteration(&mut self, ctx: &Ctx, id: &str, label: &str) -> Result<String, Error> {
        let mut item = self
            .item(id)?
            .ok_or_else(|| Error::NotInVault(id.to_owned()))?;
        let old = item
            .iteration(label)
            .map(|(_, i)| i.clone())
            .ok_or_else(|| Error::NoSuchRevision(label.to_owned()))?;
        if let Some(l) = self.lock(id)? {
            return Err(Error::StillCheckedOut(l.user));
        }
        let before = item.clone();
        let rev = item
            .revisions
            .last_mut()
            .ok_or_else(|| Error::Invalid("the item has no revision".into()))?;
        if rev.state != State::InWork {
            return Err(Error::NotInWork(rev.state));
        }
        let n = next_number(rev)?;
        rev.iterations.push(Iteration {
            number: n,
            author: ctx.actor.name.clone(),
            agent: ctx.actor.agent.clone(),
            date: ctx.now.clone(),
            comment: format!("Promoted from {label}"),
            ..old
        });
        let new = revision::label(&rev.letter, n);
        self.change_item(&before, &item)?;
        self.log(ctx, "promote_iteration", id, &new, &format!("from {label}"))?;
        Ok(new)
    }

    // ---- where used and impact -------------------------------------------------

    /// Every revision of every item whose pinned links name `id` (a given
    /// revision `letter` of it, when given): the newest iteration of each
    /// revision that does.
    pub fn where_used(&mut self, id: &str, letter: Option<&str>) -> Result<Vec<Use>, Error> {
        let mut out = Vec::new();
        for item in self.items()? {
            for rev in &item.revisions {
                let hit = rev.iterations.iter().rev().find_map(|it| {
                    let pin = it.links.iter().find(|p| {
                        p.id == id
                            && letter.is_none_or(|l| {
                                p.label
                                    .as_deref()
                                    .and_then(revision::split)
                                    .is_some_and(|(pl, _)| pl == l)
                            })
                    })?;
                    Some((it.number, pin.label.clone().unwrap_or_default()))
                });
                if let Some((n, pinned)) = hit {
                    out.push(Use {
                        item: item.id.clone(),
                        name: item.name.clone(),
                        part_number: item.part_number.clone(),
                        label: revision::label(&rev.letter, n),
                        state: rev.state,
                        pinned,
                    });
                }
            }
        }
        Ok(out)
    }

    /// Where used all the way to the top: what a change to `id` would touch,
    /// with the states, nearest first.
    pub fn impact(&mut self, id: &str, letter: Option<&str>) -> Result<Vec<ImpactRow>, Error> {
        let mut out: Vec<ImpactRow> = Vec::new();
        let mut seen: Vec<(String, String)> = Vec::new();
        let mut queue = vec![(id.to_owned(), letter.map(str::to_owned), 1usize)];
        while !queue.is_empty() {
            let (target, l, depth) = queue.remove(0);
            for u in self.where_used(&target, l.as_deref())? {
                let letter = revision::split(&u.label)
                    .map(|(l, _)| l.to_owned())
                    .unwrap_or_default();
                let key = (u.item.clone(), letter.clone());
                if seen.contains(&key) {
                    continue;
                }
                seen.push(key);
                queue.push((u.item.clone(), Some(letter), depth + 1));
                out.push(ImpactRow { depth, usage: u });
            }
        }
        Ok(out)
    }
}
