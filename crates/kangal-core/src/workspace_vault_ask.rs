// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an agent or a script may ask of the vault without a dialog
//! (the MCP tools, docs/design/vault.md).

use super::*;

impl Workspace {
    /// Carries out `order` now, as a dialog's OK would; the note it leaves
    /// for the status bar.
    pub fn vault_run(&mut self, order: VOrder) -> Result<String, String> {
        self.holder_mut().status_text = None;
        self.vault.failed = false;
        self.apply_vault_order(order);
        self.vault.dirty = true;
        self.apply_vault();
        let note = self.holder_mut().status_text.take().unwrap_or_default();
        if std::mem::take(&mut self.vault.failed) {
            Err(note)
        } else {
            Ok(note)
        }
    }

    /// The name of the open vault and whether agents may release.
    pub fn vault_info(&self) -> Option<(String, bool)> {
        let v = self.vault.vault.as_ref()?;
        Some((v.settings().name.clone(), v.settings().agents_may_release))
    }

    /// Every item of the vault, searched by `query` (name, part number, kind)
    /// and `state` when given.
    pub fn vault_search(&mut self, query: &str, state: Option<State>) -> Vec<ItemRow> {
        let query = kangal_vault::Query {
            state,
            ..kangal_vault::Query::words(query)
        };
        self.vault_ask(&query).unwrap_or_default()
    }

    /// The items `query` asks for.
    pub fn vault_ask(&mut self, query: &kangal_vault::Query) -> Result<Vec<ItemRow>, String> {
        self.vault_query(query).map_err(|e| e.to_string())
    }

    /// The baselines of the vault, newest first.
    pub fn vault_baselines(&mut self) -> Vec<kangal_vault::Baseline> {
        self.vault_records().0
    }

    /// The change requests of the vault, the ones moved last first.
    pub fn vault_changes(&mut self) -> Vec<kangal_vault::ChangeOrder> {
        self.vault_records().1
    }

    /// Reads the whole vault: the iterations read, and what is wrong.
    pub fn vault_check(&mut self) -> Result<(usize, Vec<kangal_vault::Fault>), String> {
        let v = self.vault.vault.as_mut().ok_or("no vault is open")?;
        v.verify().map_err(|e| e.to_string())
    }

    /// What the vault knows about item `id`.
    pub fn vault_inspect_item(&mut self, id: &str) -> Option<Inspect> {
        self.inspect_item(id)
    }

    /// The differences between iteration `from` of `id` and iteration `to`
    /// (or the active document).
    pub fn vault_compare_item(
        &mut self,
        id: &str,
        from: &str,
        to: Option<&str>,
    ) -> Result<Vec<kangal_vault::Change>, String> {
        self.compare_item(id, from, to).map_err(|e| e.to_string())
    }

    /// The open documents with their place in the vault, the active one and
    /// what it links to first (children before parents), then the rest.
    pub fn vault_documents(&mut self) -> Vec<TreeRow> {
        let mut order = self.vault_tree();
        for d in self.docs.iter().map(|e| e.id).collect::<Vec<_>>() {
            if !order.contains(&d) {
                order.push(d);
            }
        }
        let mut rows = Vec::new();
        for d in order {
            let Some(i) = self.index(d) else { continue };
            let status = self.doc_status(i);
            let s = &self.docs[i].session;
            rows.push(TreeRow {
                doc: d,
                name: s.cx.doc.state.name.clone(),
                kind: DocumentKind::of(&s.cx.doc).key(),
                modified: s.cx.doc.is_modified(),
                status,
            });
        }
        rows
    }

    /// The active document with the documents it links to that are open,
    /// children first.
    pub fn vault_active_tree(&mut self) -> Vec<DocumentId> {
        self.vault_tree()
    }

    /// Where working copies go by default.
    pub fn vault_default_folder(&mut self) -> String {
        self.vault_work_folder()
    }
}
