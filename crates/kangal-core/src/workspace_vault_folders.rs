// SPDX-License-Identifier: AGPL-3.0-or-later
//! The folders the files of a vault order go to are there before the order
//! is carried out (docs/design/vault.md, "Working folders"): what is stored
//! or locked cannot be taken back when the working copy cannot be written.
//! An order of a dialog waits while the front end makes them
//! (`FileRequest::PrepareFolders`); the agent's tools ask first.

use super::*;
use crate::product::folder_of;
use std::collections::VecDeque;

/// The orders not carried out yet, in their order.
#[derive(Default)]
pub(super) struct Waiting {
    orders: VecDeque<VOrder>,
    /// The front end was asked for the folders of the first.
    asked: bool,
}

impl Workspace {
    /// Carries `orders` out, up to the first that needs its folders.
    pub(super) fn carry_out(&mut self, orders: Vec<VOrder>) {
        self.vault.waiting.orders.extend(orders);
        while !self.vault.waiting.asked {
            let Some(order) = self.vault.waiting.orders.front().cloned() else {
                break;
            };
            if !self.vault_order_folders(&order).is_empty() {
                break;
            }
            self.vault.waiting.orders.pop_front();
            self.apply_vault_order(order);
            self.vault.dirty = true;
        }
    }

    /// The request for the folders the first order waits for, once.
    pub(super) fn ask_for_folders(&mut self) -> Option<FileRequest> {
        if self.vault.waiting.asked {
            return None;
        }
        let order = self.vault.waiting.orders.front().cloned()?;
        self.vault.waiting.asked = true;
        let folders = self.vault_order_folders(&order);
        Some(FileRequest::PrepareFolders { folders })
    }

    /// The front end has made the folders it was asked for
    /// (`FileRequest::PrepareFolders`), or says why it cannot: then the
    /// order is not carried out at all.
    pub fn folders_ready(&mut self, ready: Result<(), String>) {
        if !std::mem::take(&mut self.vault.waiting.asked) {
            return;
        }
        let Some(order) = self.vault.waiting.orders.pop_front() else {
            return;
        };
        match ready {
            Ok(()) => self.apply_vault_order(order),
            Err(why) => self.vault_refuse(format!(
                "Nothing was done: the folder for the working files cannot be used ({why})"
            )),
        }
        self.vault.dirty = true;
        self.apply_vault();
    }

    /// The folders `order` writes working files into; none when it writes
    /// no files.
    pub fn vault_order_folders(&mut self, order: &VOrder) -> Vec<String> {
        if self.vault.vault.is_none() {
            return Vec::new();
        }
        let mut out = match order {
            // Everything is in the vault already.
            VOrder::Save { docs, .. } if docs.is_empty() => Vec::new(),
            VOrder::Save { folder, .. } => vec![match folder.trim() {
                "" => self.default_or_active_folder(),
                given => given.to_owned(),
            }],
            VOrder::OpenBaseline { name, folder } => vec![self.baseline_folder(name, folder)],
            // One's own working file is opened where it is.
            VOrder::OpenItem { id, .. } if self.work_path(id).is_some() => Vec::new(),
            VOrder::CheckOut { folder, .. }
            | VOrder::Revise { folder, .. }
            | VOrder::OpenItem { folder, .. }
            | VOrder::OpenIteration { folder, .. } => vec![match folder.trim() {
                "" => self.default_work_folder(),
                given => given.to_owned(),
            }],
            // The working files are written anew where they are.
            VOrder::CheckIn { docs, .. } | VOrder::UndoCheckOut { docs } => {
                let of = |d: &DocumentId| {
                    let i = self.index(*d)?;
                    let id = self.docs[i].session.cx.doc.meta.id.clone();
                    let place = self.work_path(&id)?;
                    folder_of(&place).map(str::to_owned)
                };
                docs.iter().filter_map(of).collect()
            }
            _ => Vec::new(),
        };
        out.retain(|f| !f.is_empty());
        out.sort();
        out.dedup();
        out
    }

    /// Where the actor has item `id` checked out to.
    fn work_path(&mut self, id: &str) -> Option<String> {
        let me = self.vault_ctx().actor.name;
        let lock = self.vault.vault.as_mut()?.lock(id).ok().flatten()?;
        (lock.user == me).then_some(lock.work_path)
    }
}
