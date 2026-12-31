// SPDX-License-Identifier: AGPL-3.0-or-later
//! Another place for what a module has registered: a command in another
//! group, a group in another tab. A module says where its commands belong
//! among those of its own trade; the order of the whole program is made in
//! one table, by the module that is registered last.
//!
//! A command or group that is not there is passed over: a small build has
//! left it out, and its workbench with it. That the table names nothing
//! unknown in the whole program is for a test to see.

use super::{Group, Place, Registrar};

impl Registrar {
    /// Declares `group` with the commands `ids`, in their order, taken out
    /// of the groups their modules placed them in. Without any of them there
    /// is no group.
    pub fn regroup(&mut self, group: Group, ids: &[&'static str]) {
        let mut any = false;
        for (n, id) in (1u32..).zip(ids) {
            let mut taken = false;
            for placed in self.items.values_mut() {
                let before = placed.len();
                placed.retain(|p| p.id != *id);
                taken |= placed.len() < before;
            }
            if taken {
                self.item(group.name, 10 * n, *id);
                any = true;
            }
        }
        if any {
            self.group(group);
        }
    }

    /// Puts the group `name`, with all that stands in it, into tab `tab` of
    /// its workbench.
    pub fn move_group(&mut self, name: &str, tab: &'static str) {
        for (_, group, _) in &mut self.groups {
            if let Place::Ribbon(_, own) = &mut group.place {
                if group.name == name {
                    *own = tab;
                }
            }
        }
    }
}
