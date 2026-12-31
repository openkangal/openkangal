// SPDX-License-Identifier: AGPL-3.0-or-later
//! The workspace side of the local folder vault (docs/design/vault.md): it
//! holds the open vault, tells the Data dialogs what is in it
//! (`vault_bridge::Bridge`), carries out their orders between events, and
//! keeps each open document's read-only state in step with its item.

use super::*;
use crate::file_management::join;
use crate::name::ending;
use crate::vault_bridge::*;
use kangal_vault::{Actor, Ctx, Error, Rule, State, Vault, VaultStore};

#[path = "workspace_vault_ask.rs"]
mod ask;
#[path = "workspace_vault_compare.rs"]
mod compared;
#[path = "workspace_vault_folders.rs"]
mod folders;
#[path = "workspace_vault_geometry.rs"]
mod geometry;
#[path = "workspace_vault_paper.rs"]
pub(super) mod papers;
#[path = "workspace_vault_stages.rs"]
mod stages;

/// The open vault and the front end's answers about who acts.
#[derive(Default)]
pub(super) struct VaultState {
    vault: Option<Vault<Box<dyn VaultStore>>>,
    /// Where the vault is (what the person named).
    location: String,
    actor: Actor,
    /// Text to write into working folders before anything else is asked.
    writes: Vec<(String, String)>,
    /// Orders of the dialogs not carried out yet: the first may wait for
    /// its folders (workspace_vault_folders.rs).
    waiting: folders::Waiting,
    /// A read-only state may have changed.
    dirty: bool,
    seen_docs: usize,
    /// The order last carried out was refused.
    failed: bool,
}

fn link_kind_key(kind: &str) -> &'static str {
    match kind {
        ending::PRODUCT => "product",
        ending::DRAWING => "drawing",
        ending::ANALYSIS => "analysis",
        ending::GRAPH => "graph",
        _ => "part",
    }
}

fn file_name(name: &str, kind: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    format!("{stem}.{kind}")
}

fn blocked_text(blockers: &[kangal_vault::Blocker]) -> String {
    blockers
        .iter()
        .map(|b| match (&b.label, b.state) {
            (Some(l), Some(s)) => format!("{} {l} ({})", b.name, s.key()),
            _ => format!("{} (not in the vault)", b.name),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The revisions of a drawing up to iteration `label`, as rows of its list of
/// changes: what its last iteration said, by whom and when. Who approved is
/// known of the released paper only, `released`.
fn drawing_changes(
    item: &kangal_vault::Item,
    label: &str,
    released: Option<&(String, String)>,
) -> Vec<crate::sheet_lists::Change> {
    let own = kangal_vault::revision::split(label).map(|(letter, _)| letter);
    let mut out = Vec::new();
    for r in &item.revisions {
        let is_own = own.is_some_and(|o| *o == *r.letter);
        if let Some(last) = r.iterations.last() {
            out.push(crate::sheet_lists::Change {
                letter: r.letter.clone(),
                zone: String::new(),
                text: last.comment.trim().to_owned(),
                date: last.date.chars().take(10).collect(),
                who: last.author.clone(),
                approved: released
                    .filter(|_| is_own)
                    .map_or_else(String::new, |r| r.0.clone()),
                version: format!("{}.{}", r.letter, last.number),
            });
        }
        if is_own {
            break;
        }
    }
    out
}

impl Workspace {
    /// A vault is open.
    pub fn vault_open(&self) -> bool {
        self.vault.vault.is_some()
    }

    /// Who acts in the vault: a name and an e-mail from Options (the front
    /// end passes the operating system's user name by default).
    pub fn set_vault_user(&mut self, name: &str, email: Option<&str>) {
        self.vault.actor.name = name.to_owned();
        self.vault.actor.email = email.map(str::to_owned);
        self.holder_mut().cx.vault.user = name.to_owned();
    }

    /// Marks every vault event as made by an agent (the MCP server passes
    /// its client's name). An agent may check in and freeze but not release
    /// unless the vault allows it.
    pub fn set_vault_agent(&mut self, agent: Option<&str>) {
        self.vault.actor.agent = agent.map(str::to_owned);
    }

    /// The front end opened (or made) the vault in `location`: a folder, the
    /// browser's file system, memory.
    pub fn attach_vault(
        &mut self,
        store: Box<dyn VaultStore>,
        location: &str,
        create: bool,
    ) -> Result<(), String> {
        let now = self.vault_ctx().now;
        let name = location
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or("Vault")
            .to_owned();
        let opened = if create {
            Vault::create(store, &name, &now)
        } else {
            Vault::open(store)
        };
        match opened {
            Ok(v) => {
                self.vault.vault = Some(v);
                self.vault.location = location.to_owned();
                self.vault.dirty = true;
                self.sync_vault_flags();
                let name = self.vault.vault.as_ref().map(|v| v.settings().name.clone());
                self.holder_mut().status_text =
                    Some(format!("Vault {} is open", name.unwrap_or_default()));
                Ok(())
            }
            Err(e) => {
                self.holder_mut().status_text = Some(e.to_string());
                Err(e.to_string())
            }
        }
    }

    /// The front end could not open the vault folder.
    pub fn vault_failed(&mut self, message: &str) {
        self.holder_mut().status_text = Some(message.to_owned());
    }

    fn vault_ctx(&self) -> Ctx {
        let mut actor = self.vault.actor.clone();
        if actor.name.is_empty() {
            actor.name = "user".into();
        }
        Ctx {
            actor,
            now: crate::platform::now_utc().unwrap_or_else(|| "1970-01-01T00:00:00Z".into()),
        }
    }

    fn default_work_folder(&self) -> String {
        join(&self.vault.location, "work")
    }

    /// Tells every session whether a vault is open (`enabled` reads it).
    pub(super) fn sync_vault_flags(&mut self) {
        let open = self.vault.vault.is_some();
        for e in &mut self.docs {
            e.session.cx.vault.open = open;
        }
        self.blank.cx.vault.open = open;
    }

    /// Where an open document stands against the vault; `None` when it is
    /// not an item.
    pub fn vault_status(&mut self, doc: DocumentId) -> Option<DocStatus> {
        let i = self.index(doc)?;
        self.doc_status(i)
    }

    /// `BRK-001 A.3 · In Work · checked out by you` for the tree's top row;
    /// `None` when the document is not in the vault.
    pub fn vault_status_line(&mut self, doc: DocumentId) -> Option<String> {
        let st = self.vault_status(doc)?;
        let properties = &self.document(doc)?.cx.doc.state.properties;
        Some(st.line(properties.part_number.as_deref()))
    }

    fn doc_status(&mut self, i: usize) -> Option<DocStatus> {
        let me = self.vault_ctx().actor.name;
        let doc = &self.docs[i].session.cx.doc;
        let id = doc.meta.id.clone();
        let own = doc
            .meta
            .revision
            .as_ref()
            .and_then(|r| r.get("label"))
            .and_then(|l| l.as_str())
            .map(str::to_owned);
        let v = self.vault.vault.as_mut()?;
        let st = v.status(&id).ok().flatten()?;
        let label = own.unwrap_or_else(|| st.label.clone());
        let state = st.item.iteration(&label).map_or(st.state, |(r, _)| r.state);
        let released = kangal_vault::revision::split(&label)
            .filter(|_| state == State::Released && st.item.kind == ending::DRAWING)
            .and_then(|(letter, _)| v.paper(&id, letter).ok().flatten())
            .map(|p| (p.by, p.date.chars().take(10).collect()));
        let (newer_ids, newer) = v
            .newer_links(&id, &label)
            .unwrap_or_default()
            .into_iter()
            .map(|(p, n)| (p.id, (p.name, p.label.unwrap_or_default(), n)))
            .unzip();
        let location = self.docs[i].session.location.clone();
        // Mine only for the working file the lock names.
        let mine = st.lock.as_ref().is_some_and(|l| {
            l.user == me
                && location
                    .as_deref()
                    .is_some_and(|loc| same_location(loc, &l.work_path))
        });
        let changes = match st.item.kind == ending::DRAWING {
            true => drawing_changes(&st.item, &label, released.as_ref()),
            false => Vec::new(),
        };
        Some(DocStatus {
            id,
            label,
            latest: st.label,
            state,
            released,
            lock: st.lock.map(|l| l.user),
            mine,
            newer,
            newer_ids,
            changes,
        })
    }

    /// The read-only reason a status asks for (`None`: editable).
    fn vault_reason(st: &DocStatus) -> Option<&'static str> {
        match st.state {
            State::Frozen => Some(RO_FROZEN),
            State::Released => Some(RO_RELEASED),
            State::Obsolete => Some(RO_OBSOLETE),
            State::InWork if st.mine => None,
            State::InWork if st.lock.is_some() => Some(RO_OTHER),
            State::InWork => Some(RO_CHECKED_IN),
        }
    }

    /// Brings the read-only state of every document that is an item in step
    /// with the vault.
    fn refresh_vault_read_only(&mut self) {
        if self.vault.vault.is_none() {
            return;
        }
        for i in 0..self.docs.len() {
            let status = self.doc_status(i);
            let s = &mut self.docs[i].session;
            s.cx.vault.status = status;
            let Some(want) = s.cx.vault.status.as_ref().map(Self::vault_reason) else {
                continue;
            };
            match want {
                Some(r) if s.read_only() != Some(r) => s.set_read_only(Some(r)),
                None if s.read_only().is_some_and(is_vault_reason) => s.set_read_only(None),
                _ => {}
            }
        }
    }

    fn item_rows(&mut self) -> Vec<ItemRow> {
        let all = self.vault.vault.as_mut().map(|v| v.items());
        self.rows_of(all.and_then(Result::ok).unwrap_or_default())
    }

    fn rows_of(&mut self, items: Vec<kangal_vault::Item>) -> Vec<ItemRow> {
        let me = self.vault_ctx().actor.name;
        let Some(v) = self.vault.vault.as_mut() else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for item in items {
            let lock = v.lock(&item.id).ok().flatten();
            let (Some(label), Some(state)) = (item.latest_label(), item.latest().map(|r| r.state))
            else {
                continue;
            };
            rows.push(ItemRow {
                kind: link_kind_key(&item.kind),
                name: item.name,
                part_number: item.part_number,
                label,
                state,
                mine: lock.as_ref().is_some_and(|l| l.user == me),
                lock: lock.map(|l| l.user),
                id: item.id,
            });
        }
        rows
    }

    /// The active document and the open documents it links to, children
    /// first.
    fn vault_tree(&mut self) -> Vec<DocumentId> {
        fn walk(ws: &Workspace, doc: DocumentId, out: &mut Vec<DocumentId>) {
            if out.contains(&doc) {
                return;
            }
            let Some(i) = ws.index(doc) else { return };
            // Marked first so a cycle cannot loop; moved to its place after.
            out.push(doc);
            let mut kids = Vec::new();
            for l in super::file_management::links_of(&ws.docs[i].session.cx.doc) {
                if let Some(t) = ws.index_permanent(&l.id).map(|t| ws.docs[t].id) {
                    walk(ws, t, &mut kids);
                }
            }
            out.pop();
            for k in kids {
                if !out.contains(&k) {
                    out.push(k);
                }
            }
            out.push(doc);
        }
        let mut out = Vec::new();
        if let Some(a) = self.active_document() {
            walk(self, a, &mut out);
        }
        out
    }

    /// Fills `cx.vault` of the active document before a Data dialog opens.
    pub(crate) fn feed_vault(&mut self) {
        let items = self.item_rows();
        let order = self.vault_tree();
        let mut tree = Vec::new();
        for d in order {
            let Some(i) = self.index(d) else { continue };
            let status = self.doc_status(i);
            let s = &self.docs[i].session;
            tree.push(TreeRow {
                doc: d,
                name: s.cx.doc.state.name.clone(),
                kind: DocumentKind::of(&s.cx.doc).key(),
                modified: s.cx.doc.is_modified(),
                status,
            });
        }
        let active = self.active_document();
        let (name, agents) = self
            .vault
            .vault
            .as_ref()
            .map_or((String::new(), false), |v| {
                (v.settings().name.clone(), v.settings().agents_may_release)
            });
        let user = self.vault_ctx().actor.name;
        let work = self.vault_work_folder();
        let open = self.vault.vault.is_some();
        let (baselines, changes) = self.vault_records();
        let b = &mut self.holder_mut().cx.vault;
        b.open = open;
        b.name = name;
        b.user = user;
        b.agents_may_release = agents;
        b.items = items;
        b.tree = tree;
        b.active = active;
        b.work_folder = work;
        b.inspect = None;
        b.diff.clear();
        b.found = b.items.clone();
        b.baselines = baselines;
        b.changes = changes;
        b.verified = None;
        b.orders.clear();
    }

    /// Where working copies go: the folder of the active document that is
    /// an item, else `work` inside the vault.
    fn vault_work_folder(&mut self) -> String {
        let from_doc = self
            .active_document()
            .and_then(|d| self.index(d))
            .filter(|&i| self.doc_status(i).is_some())
            .and_then(|i| self.docs[i].session.location.clone())
            .and_then(|l| crate::product::folder_of(&l).map(str::to_owned));
        from_doc.unwrap_or_else(|| self.default_work_folder())
    }

    fn vault_note(&mut self, text: impl Into<String>) {
        self.holder_mut().status_text = Some(text.into());
    }

    /// A refusal: the note, and the order did not happen.
    fn vault_refuse(&mut self, text: impl Into<String>) {
        self.vault.failed = true;
        self.vault_note(text);
    }

    fn vault_error(&mut self, e: &Error) {
        let text = match e {
            Error::ReleaseBlocked(b) => format!(
                "A Release needs every linked document Released: {}",
                blocked_text(b)
            ),
            other => other.to_string(),
        };
        self.vault_refuse(text);
    }

    /// The requests for the front end that the vault queued.
    pub(super) fn take_vault_request(&mut self) -> Option<FileRequest> {
        if self.vault.writes.is_empty() {
            return self.ask_for_folders();
        }
        Some(FileRequest::WriteFiles {
            files: std::mem::take(&mut self.vault.writes),
        })
    }

    /// Carries out what a Data dialog ordered. Called between events.
    pub(crate) fn apply_vault(&mut self) {
        let mut orders = Vec::new();
        for e in &mut self.docs {
            orders.append(&mut e.session.cx.vault.orders);
        }
        orders.append(&mut self.blank.cx.vault.orders);
        self.carry_out(orders);
        if self.vault.seen_docs != self.docs.len() {
            self.vault.seen_docs = self.docs.len();
            self.vault.dirty = true;
        }
        if std::mem::take(&mut self.vault.dirty) {
            self.sync_vault_flags();
            self.refresh_vault_read_only();
            self.holder_mut().sync_active();
        }
    }

    fn apply_vault_order(&mut self, order: VOrder) {
        if self.vault.vault.is_none() && !matches!(order, VOrder::Attach { .. }) {
            self.vault_error(&Error::NoVault);
            return;
        }
        match order {
            VOrder::Attach { directory, create } => {
                self.holder_mut().cx.file_request =
                    Some(FileRequest::OpenVault { directory, create });
            }
            VOrder::Save {
                docs,
                comment,
                folder,
            } => self.vault_save(&docs, &comment, &folder),
            VOrder::OpenItem { id, rule, folder } => self.vault_open_item(&id, rule, None, &folder),
            VOrder::OpenIteration { id, label, folder } => {
                self.vault_open_item(&id, Rule::AsSaved, Some(&label), &folder)
            }
            VOrder::CheckOut { id, folder } => self.vault_check_out(&id, &folder),
            VOrder::CheckIn {
                docs,
                comment,
                repin,
            } => self.vault_check_in(&docs, &comment, repin),
            VOrder::UndoCheckOut { docs } => self.vault_undo(&docs),
            VOrder::Promote { id, with_links } => self.vault_promote(&id, with_links),
            VOrder::Paper { id, letter } => self.vault_paper(&id, letter.as_deref()),
            VOrder::Demote { id } => {
                let ctx = self.vault_ctx();
                let Some(v) = self.vault.vault.as_mut() else {
                    return;
                };
                match v.demote(&ctx, &id, None) {
                    Ok(m) => self.vault_note(format!("{} -> {}", m.from.key(), m.to.key())),
                    Err(e) => self.vault_error(&e),
                }
            }
            VOrder::Revise { id, folder } => self.vault_revise(&id, &folder),
            VOrder::PromoteIteration { id, label } => {
                let ctx = self.vault_ctx();
                let Some(v) = self.vault.vault.as_mut() else {
                    return;
                };
                match v.promote_iteration(&ctx, &id, &label) {
                    Ok(new) => self.vault_note(format!("{label} is now also {new}")),
                    Err(e) => self.vault_error(&e),
                }
            }
            VOrder::Inspect { id } => self.vault_inspect(&id),
            VOrder::Compare { id, from, to } => self.vault_compare(&id, &from, to.as_deref()),
            VOrder::Search(query) => self.vault_find(&query),
            VOrder::Baseline { id, name, comment } => {
                self.vault_make_baseline(&id, &name, &comment)
            }
            VOrder::OpenBaseline { name, folder } => self.vault_open_baseline(&name, &folder),
            VOrder::RequestChange { name, problem, ids } => {
                self.vault_request_change(&name, &problem, &ids)
            }
            VOrder::MoveChange {
                name,
                reject,
                comment,
            } => self.vault_move_change(&name, reject, &comment),
            VOrder::Verify => self.vault_verify(),
            VOrder::AgentsMayRelease(on) => {
                let ctx = self.vault_ctx();
                let Some(v) = self.vault.vault.as_mut() else {
                    return;
                };
                match v.set_agents_may_release(&ctx, on) {
                    Ok(()) => self.vault_note(format!("Agents may release: {on}")),
                    Err(e) => self.vault_error(&e),
                }
            }
        }
    }

    fn vault_inspect(&mut self, id: &str) {
        let inspect = self.inspect_item(id);
        self.holder_mut().cx.vault.inspect = inspect;
    }

    /// What the vault knows about item `id`: its iterations, who uses it,
    /// what stops its next Release.
    fn inspect_item(&mut self, id: &str) -> Option<Inspect> {
        let me = self.vault_ctx().actor.name;
        let v = self.vault.vault.as_mut()?;
        let mut inspect = Inspect {
            id: id.to_owned(),
            ..Default::default()
        };
        if let Ok(Some(item)) = v.item(id) {
            let lock = v.lock(id).ok().flatten();
            inspect.name = item.name.clone();
            inspect.label = item.latest_label().unwrap_or_default();
            inspect.state = item.latest().map(|r| r.state);
            inspect.lock = lock.map(|l| {
                if l.user == me {
                    format!("{} (you)", l.user)
                } else {
                    l.user
                }
            });
            for r in item.revisions.iter().rev() {
                for it in r.iterations.iter().rev() {
                    inspect.history.push(HistoryRow {
                        label: kangal_vault::revision::label(&r.letter, it.number),
                        author: it.author.clone(),
                        agent: it.agent.clone(),
                        date: it.date.clone(),
                        comment: it.comment.clone(),
                        state: r.state,
                    });
                }
            }
            if let Some(r) = item.latest().filter(|r| r.state != State::Released) {
                inspect.blockers = v.blockers(&item, &r.letter).unwrap_or_default();
            }
        }
        inspect.where_used = v.where_used(id, None).unwrap_or_default();
        inspect.impact = v.impact(id, None).unwrap_or_default();
        Some(inspect)
    }

    // ---- Save to Vault, Check Out, Check In ----------------------------------

    /// Closes the open document with permanent id `id` unless it holds
    /// changes the vault does not know.
    fn close_for_vault(&mut self, id: &str) -> Result<(), String> {
        if let Some(i) = self.index_permanent(id) {
            if self.docs[i].session.cx.doc.is_modified()
                && self.docs[i].session.read_only().is_none()
            {
                return Err(format!(
                    "{} is open with changes: check it in or close it first",
                    self.docs[i].session.cx.doc.state.name
                ));
            }
            let doc = self.docs[i].id;
            let _ = self.close_document(doc, true);
        }
        Ok(())
    }

    fn vault_save(&mut self, docs: &[DocumentId], comment: &str, folder: &str) {
        let ctx = self.vault_ctx();
        let folder = if folder.trim().is_empty() {
            self.default_or_active_folder()
        } else {
            folder.trim().to_owned()
        };
        let (mut saved, mut skipped) = (0, Vec::new());
        for &d in docs {
            let Some(i) = self.index(d) else { continue };
            let text = self.docs[i].session.document_text();
            let name = self.docs[i].session.cx.doc.state.name.clone();
            let Some(v) = self.vault.vault.as_mut() else {
                return;
            };
            match v.save_new(&ctx, &text, comment) {
                Ok(stored) => {
                    saved += 1;
                    let path = join(&folder, &file_name(&name, &doc_kind(&self.docs[i].session)));
                    self.vault.writes.push((path.clone(), stored.text.clone()));
                    self.adopt_stored(i, &stored.text, path);
                }
                Err(Error::AlreadyInVault(n)) => skipped.push(n),
                Err(e) => {
                    self.vault_error(&e);
                    return;
                }
            }
        }
        let mut note = format!("{saved} document(s) saved to the vault");
        if !skipped.is_empty() {
            note.push_str(&format!("; already there: {}", skipped.join(", ")));
        }
        self.vault_note(note);
    }

    fn default_or_active_folder(&mut self) -> String {
        let f = self.holder().cx.vault.work_folder.clone();
        if f.is_empty() {
            self.vault_work_folder()
        } else {
            f
        }
    }

    /// The open document `i` is now the iteration in `text` (what the vault
    /// handed out), stored as the working file at `path`.
    fn adopt_stored(&mut self, i: usize, text: &str, path: String) {
        let revision = serde_json::from_str::<serde_json::Value>(text)
            .ok()
            .and_then(|f| f.get("revision").cloned());
        self.geometry_to_vault(i, text);
        let s = &mut self.docs[i].session;
        s.cx.doc.meta.revision = revision;
        s.saved(path);
    }

    fn vault_check_out(&mut self, id: &str, folder: &str) {
        let ctx = self.vault_ctx();
        let folder = if folder.trim().is_empty() {
            self.default_work_folder()
        } else {
            folder.trim().to_owned()
        };
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        let item = match v.item(id) {
            Ok(Some(i)) => i,
            Ok(None) => return self.vault_error(&Error::NotInVault(id.to_owned())),
            Err(e) => return self.vault_error(&e),
        };
        let path = join(&folder, &file_name(&item.name, &item.kind));
        if let Err(msg) = self.close_for_vault(id) {
            return self.vault_refuse(msg);
        }
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        match v.check_out(&ctx, id, &path) {
            Ok(out) => {
                self.hand_out(&path, &out.text);
                self.vault_children(&out.text, Rule::Latest, &folder);
                self.open_document(&out.text, Some(path));
                self.vault_note(format!("{} {} checked out", item.name, out.label));
            }
            Err(e) => self.vault_error(&e),
        }
    }

    fn vault_open_item(&mut self, id: &str, rule: Rule, label: Option<&str>, folder: &str) {
        let me = self.vault_ctx().actor.name;
        let folder = if folder.trim().is_empty() {
            self.default_work_folder()
        } else {
            folder.trim().to_owned()
        };
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        let item = match v.item(id) {
            Ok(Some(i)) => i,
            Ok(None) => return self.vault_error(&Error::NotInVault(id.to_owned())),
            Err(e) => return self.vault_error(&e),
        };
        if label.is_none() && v.lock(id).ok().flatten().is_some_and(|l| l.user == me) {
            // Already open for work: show it.
            if let Some(i) = self.index_permanent(id) {
                let d = self.docs[i].id;
                self.activate_document(d);
                return;
            }
            return self.vault_open_work(&item);
        }
        let label = match label {
            Some(l) => Some(l.to_owned()),
            None => v.resolve(id, rule, None).ok().flatten(),
        };
        let Some(label) = label else {
            return self.vault_refuse(format!("{} has no iteration for that rule", item.name));
        };
        let text = match v.read(id, &label) {
            Ok(t) => t,
            Err(e) => return self.vault_error(&e),
        };
        // The same iteration already open: just show it.
        if let Some(i) = self.index_permanent(id) {
            let open = self.docs[i]
                .session
                .cx
                .doc
                .meta
                .revision
                .as_ref()
                .and_then(|r| r.get("label"))
                .and_then(|l| l.as_str())
                == Some(label.as_str());
            if open {
                let d = self.docs[i].id;
                self.activate_document(d);
                return;
            }
        }
        if let Err(msg) = self.close_for_vault(id) {
            return self.vault_refuse(msg);
        }
        let name = if label == item.latest_label().unwrap_or_default() {
            file_name(&item.name, &item.kind)
        } else {
            file_name(&format!("{}_{label}", item.name), &item.kind)
        };
        let path = join(&folder, &name);
        self.hand_out(&path, &text);
        self.vault_children(&text, rule, &folder);
        self.open_document(&text, Some(path));
        self.vault_note(format!("{} {label} opened read-only", item.name));
    }

    fn vault_check_in(&mut self, docs: &[DocumentId], comment: &str, repin: bool) {
        let ctx = self.vault_ctx();
        let (mut done, mut same, mut warn) = (Vec::new(), 0, Vec::new());
        for &d in docs {
            let Some(i) = self.index(d) else { continue };
            let Some(st) = self.doc_status(i) else {
                continue;
            };
            let text = self.docs[i].session.document_text();
            let Some(v) = self.vault.vault.as_mut() else {
                return;
            };
            let work = v.lock(&st.id).ok().flatten().map(|l| l.work_path);
            match v.check_in(&ctx, &st.id, &text, comment, repin) {
                Ok(ci) => {
                    if ci.changed {
                        done.push(ci.label.clone());
                    } else {
                        same += 1;
                    }
                    warn.extend(ci.unvaulted.iter().cloned());
                    let path = work
                        .or_else(|| self.docs[i].session.location.clone())
                        .unwrap_or_default();
                    self.vault.writes.push((path.clone(), ci.text.clone()));
                    self.adopt_stored(i, &ci.text, path);
                }
                Err(e) => {
                    self.vault_error(&e);
                    return;
                }
            }
        }
        let mut note = format!("Checked in {} document(s)", done.len() + same);
        if !done.is_empty() {
            note.push_str(&format!(": {}", done.join(", ")));
        }
        if same > 0 {
            note.push_str(&format!("; unchanged: {same}"));
        }
        if !warn.is_empty() {
            warn.sort();
            warn.dedup();
            note.push_str(&format!(
                "; not in the vault, not pinned: {}",
                warn.join(", ")
            ));
        }
        self.vault_note(note);
    }

    fn vault_undo(&mut self, docs: &[DocumentId]) {
        let ctx = self.vault_ctx();
        let mut n = 0;
        for &d in docs {
            let Some(i) = self.index(d) else { continue };
            let Some(st) = self.doc_status(i) else {
                continue;
            };
            let Some(v) = self.vault.vault.as_mut() else {
                return;
            };
            let lock = match v.undo_check_out(&ctx, &st.id) {
                Ok(l) => l,
                Err(e) => return self.vault_error(&e),
            };
            n += 1;
            // The working copy goes back to what the vault holds.
            let Ok(text) = v.read(&st.id, &lock.label) else {
                continue;
            };
            self.hand_out(&lock.work_path, &text);
            let doc = self.docs[i].id;
            let _ = self.close_document(doc, true);
            self.open_document(&text, Some(lock.work_path));
        }
        self.vault_note(format!("Undid the check out of {n} document(s)"));
    }

    fn vault_revise(&mut self, id: &str, folder: &str) {
        let ctx = self.vault_ctx();
        let folder = if folder.trim().is_empty() {
            self.default_work_folder()
        } else {
            folder.trim().to_owned()
        };
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        let item = match v.item(id) {
            Ok(Some(i)) => i,
            Ok(None) => return self.vault_error(&Error::NotInVault(id.to_owned())),
            Err(e) => return self.vault_error(&e),
        };
        let path = join(&folder, &file_name(&item.name, &item.kind));
        if let Err(msg) = self.close_for_vault(id) {
            return self.vault_refuse(msg);
        }
        let Some(v) = self.vault.vault.as_mut() else {
            return;
        };
        match v.revise(&ctx, id, &path) {
            Ok(r) => {
                self.hand_out(&path, &r.text);
                self.vault_children(&r.text, Rule::Latest, &folder);
                self.open_document(&r.text, Some(path));
                self.vault_note(format!("{} revised: {} is checked out", item.name, r.label));
            }
            Err(e) => self.vault_error(&e),
        }
    }
}

fn doc_kind(s: &Session) -> String {
    if s.cx.doc.is_product() {
        ending::PRODUCT
    } else if s.cx.doc.is_drawing() {
        ending::DRAWING
    } else if s.cx.doc.is_analysis() {
        ending::ANALYSIS
    } else if s.cx.doc.is_design_loop() {
        ending::GRAPH
    } else {
        ending::PART
    }
    .to_owned()
}
