// SPDX-License-Identifier: AGPL-3.0-or-later
//! The metal of all welds a product shows, its own and those of the products in
//! it (docs/design/welds.md), for Measure Inertia: the same that the mass of the
//! product counts (workspace_mass.rs).

use super::Workspace;
use crate::welds::Metal;

impl Workspace {
    /// Gives every open product its metal, once all of them have laid their
    /// welds.
    pub(super) fn gather_weld_metal(&mut self) {
        let of = |j: usize| self.docs[j].session.own_weld_metal();
        let every: Vec<Vec<Metal>> = (0..self.docs.places()).map(of).collect();
        for i in 0..every.len() {
            let mut all = every[i].clone();
            for (id, at, shown) in &self.docs[i].session.assembly.inside {
                let Some(j) = self.index_permanent(id) else {
                    continue;
                };
                all.extend(every[j].iter().map(|m| m.below(*shown, at)));
            }
            self.docs[i].session.cx.constraints.metal = all;
        }
    }
}
