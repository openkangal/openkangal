// SPDX-License-Identifier: AGPL-3.0-or-later
//! Search, baselines, change requests and the check of the vault, as the
//! Data dialogs order them, and the working files of a product's documents
//! (docs/design/vault.md).

use super::*;
use kangal_vault::{Baseline, ChangeOrder, Item, Pin, Query, Summary};

/// Says which iteration of a linked document is wanted.
type Choose<'a> = &'a dyn Fn(&mut Vault<Box<dyn VaultStore>>, &Pin) -> Option<String>;

/// A document written into a work folder.
struct Written {
    id: String,
    label: String,
    path: String,
    text: String,
}

impl Workspace {
    /// The baselines and the change requests, for the dialogs that list them.
    pub(super) fn vault_records(&mut self) -> (Vec<Baseline>, Vec<ChangeOrder>) {
        let Some(v) = self.vault.vault.as_mut() else {
            return Default::default();
        };
        (
            v.baselines().unwrap_or_default(),
            v.changes().unwrap_or_default(),
        )
    }

    pub(super) fn vault_find(&mut self, query: &Query) {
        match self.vault_query(query) {
            Ok(found) => self.holder_mut().cx.vault.found = found,
            Err(e) => self.vault_error(&e),
        }
    }

    pub(super) fn vault_query(&mut self, query: &Query) -> Result<Vec<ItemRow>, Error> {
        let v = self.vault.vault.as_mut().ok_or(Error::NoVault)?;
        let items = v.search(query)?;
        Ok(self.rows_of(items))
    }

    // ---- baselines -------------------------------------------------------------

    pub(super) fn vault_make_baseline(&mut self, id: &str, name: &str, comment: &str) {
        let ctx = self.vault_ctx();
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        match v.make_baseline(&ctx, name, id, None, comment) {
            Ok(b) => {
                let mut note = format!("Baseline {} holds {} document(s)", b.name, b.entries.len());
                if !b.missing.is_empty() {
                    note.push_str(&format!("; not in the vault: {}", b.missing.join(", ")));
                }
                self.vault_note(note);
                self.show_records();
            }
            Err(e) => self.vault_error(&e),
        }
    }

    /// Tells the open dialog what the records are now.
    pub(super) fn show_records(&mut self) {
        let (baselines, changes) = self.vault_records();
        let bridge = &mut self.holder_mut().cx.vault;
        bridge.baselines = baselines;
        bridge.changes = changes;
    }

    /// Where the documents of baseline `name` are written: a folder of its
    /// own, so that they never replace the working copies.
    pub(super) fn baseline_folder(&mut self, name: &str, folder: &str) -> String {
        let folder = match folder.trim() {
            "" => self.default_work_folder(),
            given => given.to_owned(),
        };
        let own = file_name(name.trim(), "baseline");
        join(&folder, &own)
    }

    pub(super) fn vault_open_baseline(&mut self, name: &str, folder: &str) {
        let folder = self.baseline_folder(name, folder);
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        let b = match v.baseline(name) {
            Ok(Some(b)) => b,
            Ok(None) => return self.vault_refuse(format!("there is no baseline {name}")),
            Err(e) => return self.vault_error(&e),
        };
        let Some(top) = b.top().cloned() else {
            return self.vault_refuse(format!("the baseline {name} is empty"));
        };
        let (item, text) = match (v.item(&top.id), v.read(&top.id, &top.label)) {
            (Ok(Some(i)), Ok(t)) => (i, t),
            (Ok(None), _) => return self.vault_error(&Error::NotInVault(top.name)),
            (Err(e), _) | (_, Err(e)) => return self.vault_error(&e),
        };
        if let Err(message) = self.close_for_vault(&top.id) {
            return self.vault_refuse(message);
        }
        let path = join(&folder, &file_name(&top.name, &item.kind));
        self.hand_out(&path, &text);
        let kept = self.write_children(&text, &folder, &|_, pin| {
            b.label_of(&pin.id).map(str::to_owned)
        });
        self.open_document(&text, Some(path));
        let mut note = format!("Baseline {} opened read-only", b.name);
        if !kept.is_empty() {
            // One document is open once: the one being worked on stays.
            note.push_str(&format!(
                "; shown as you have them checked out: {}",
                kept.join(", ")
            ));
        }
        self.vault_note(note);
    }

    // ---- the documents of a product ---------------------------------------------

    /// Writes the documents `text` links to (the iterations `rule` picks) into
    /// `folder`, so the product finds them there.
    pub(super) fn vault_children(&mut self, text: &str, rule: Rule, folder: &str) {
        self.write_children(text, folder, &|v, pin| {
            v.resolve(&pin.id, rule, pin.label.as_deref())
                .ok()
                .flatten()
        });
    }

    /// Writes the documents `text` links to, all the way down, into `folder`,
    /// each at the iteration `choose` says. A working file of the actor is
    /// not written over. The ones that are open at another iteration are
    /// opened again at this one, so that the product does not show an old
    /// part; the names of those that stay as they are, being worked on.
    fn write_children(&mut self, text: &str, folder: &str, choose: Choose) -> Vec<String> {
        let me = self.vault_ctx().actor.name;
        let mut seen: Vec<String> = Vec::new();
        let mut written: Vec<Written> = Vec::new();
        let mut todo: Vec<String> = vec![text.to_owned()];
        while let Some(t) = todo.pop() {
            let Ok((_, Summary { links, .. })) = kangal_vault::summarize(&t) else {
                continue;
            };
            for pin in links {
                if seen.contains(&pin.id) {
                    continue;
                }
                seen.push(pin.id.clone());
                let Some(v) = self.vault.vault.as_mut() else {
                    return Vec::new();
                };
                let Ok(Some(item)) = v.item(&pin.id) else {
                    continue;
                };
                let path = join(folder, &file_name(&item.name, &item.kind));
                let lock = v.lock(&pin.id).ok().flatten();
                if lock.is_some_and(|l| l.user == me && same_location(&l.work_path, &path)) {
                    continue;
                }
                let Some(label) = choose(v, &pin) else {
                    continue;
                };
                if let Ok(child) = v.read(&pin.id, &label) {
                    self.hand_out(&path, &child);
                    todo.push(child.clone());
                    written.push(Written {
                        id: pin.id,
                        label,
                        path,
                        text: child,
                    });
                }
            }
        }
        // What stands deepest first: a sub-product finds its parts open.
        let mut kept = Vec::new();
        for w in written.into_iter().rev() {
            kept.extend(self.show_iteration(w));
        }
        kept
    }

    /// When the document of `w` is open at another iteration, opens the one
    /// just written in its place; its name when it cannot, being worked on.
    fn show_iteration(&mut self, w: Written) -> Option<String> {
        let i = self.index_permanent(&w.id)?;
        let session = &self.docs[i].session;
        let revision = session.cx.doc.meta.revision.as_ref();
        let open = revision
            .and_then(|r| r.get("label"))
            .and_then(|l| l.as_str());
        let mine = session.read_only().is_none();
        if open == Some(w.label.as_str()) && !mine {
            return None;
        }
        let name = session.cx.doc.state.name.clone();
        // Checked out, or not known to the vault as it is: it stays.
        if mine || self.close_for_vault(&w.id).is_err() {
            return Some(name);
        }
        self.open_document(&w.text, Some(w.path));
        None
    }

    /// Opens the working file of an item the actor has checked out.
    pub(super) fn vault_open_work(&mut self, item: &Item) {
        let lock = self.vault.vault.as_mut().map(|v| v.lock(&item.id));
        let Some(Ok(Some(lock))) = lock else {
            return self.vault_error(&Error::NotCheckedOut);
        };
        let place = lock.work_path;
        let file = place.rsplit(['/', '\\']).next().map(str::to_owned);
        let kind = match item.kind.as_str() {
            crate::name::ending::PRODUCT => crate::product::LinkKind::Product,
            crate::name::ending::ANALYSIS => crate::product::LinkKind::Analysis,
            _ => crate::product::LinkKind::Part,
        };
        let link = crate::product::Link {
            id: item.id.clone(),
            kind,
            name: item.name.clone(),
            part_number: None,
            path: file,
            revision: None,
            extra: Default::default(),
        };
        self.look_again(Some(place.clone()), &link);
        self.vault_note(format!("Opening your working file {place}"));
    }

    // ---- change requests and the check --------------------------------------------

    pub(super) fn vault_request_change(&mut self, name: &str, problem: &str, ids: &[String]) {
        let ctx = self.vault_ctx();
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        match v.request_change(&ctx, name, problem, ids) {
            Ok(c) => {
                self.vault_note(format!(
                    "Change request {} about {} item(s)",
                    c.name,
                    c.items.len()
                ));
                self.show_records();
            }
            Err(e) => self.vault_error(&e),
        }
    }

    pub(super) fn vault_verify(&mut self) {
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        match v.verify() {
            Ok((looked, faults)) => {
                self.vault_note(format!(
                    "{looked} iteration(s) read, {} fault(s)",
                    faults.len()
                ));
                self.holder_mut().cx.vault.verified = Some((looked, faults));
            }
            Err(e) => self.vault_error(&e),
        }
    }
}
