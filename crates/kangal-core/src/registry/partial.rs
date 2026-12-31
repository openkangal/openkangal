// SPDX-License-Identifier: AGPL-3.0-or-later
//! The registry of a program built without some of its workbenches
//! (docs/DEVELOPING.md, "Small builds"). Modules name commands and groups of
//! other modules: a group of the PART tab lists Sketch, the tree menu lists
//! what several workbenches bring. In a whole program a name that leads
//! nowhere is a mistake; here it belongs to a workbench that is not there,
//! and is dropped.

use super::{leak, Family, Registrar, Registry, TreeMenuEntry, Workbench};
use crate::registry::{Module, Place};
use crate::workbench::WorkbenchId;
use std::collections::HashSet;

/// Every workbench a document may ask for, with its name's text key and its
/// order (as its module registers it).
const WORKBENCHES: [(WorkbenchId, &str, u32); 6] = [
    (WorkbenchId::PartDesign, "wb_part_design", 10),
    (WorkbenchId::Sketcher, "wb_sketcher", 20),
    (WorkbenchId::Assembly, "wb_assembly", 30),
    (WorkbenchId::Drafting, "wb_drafting", 40),
    (WorkbenchId::Analysis, "wb_analysis", 50),
    (WorkbenchId::DesignGraph, "wb_design_graph", 60),
];

impl Registrar {
    /// Runs `modules` in order and builds the registry of what they bring,
    /// without what they expect of workbenches that are left out.
    pub fn build_partial(modules: &[Module]) -> Registry {
        let mut r = Registrar::default();
        r.run(modules);
        r.drop_what_is_left_out();
        r.finish()
    }

    fn drop_what_is_left_out(&mut self) {
        let commands: HashSet<&str> = self.commands.iter().map(|c| c.2.id).collect();
        let known = |id: &str| commands.contains(id);
        let groups: HashSet<&str> = self.groups.iter().map(|g| g.1.name).collect();

        self.items.retain(|group, _| groups.contains(group));
        for items in self.items.values_mut() {
            items.retain(|p| known(p.id));
        }
        let items = &self.items;
        self.families.retain_mut(|(group, f)| {
            let Some(placed) = items.get(group) else {
                return false;
            };
            let left: Vec<&'static str> = f
                .commands
                .iter()
                .copied()
                .filter(|c| placed.iter().any(|p| p.id == *c))
                .collect();
            let any = !left.is_empty();
            if left.len() < f.commands.len() {
                *f = Family {
                    name: f.name,
                    commands: leak(left),
                };
            }
            any
        });
        let families = &self.families;
        for (_, g, _) in &mut self.groups {
            let shown = |key: &&'static str| {
                items
                    .get(g.name)
                    .is_some_and(|placed| placed.iter().any(|p| p.id == *key))
                    || families
                        .iter()
                        .any(|(group, f)| *group == g.name && f.name == *key)
            };
            g.large = leak(g.large.iter().copied().filter(shown).collect());
            g.small = leak(g.small.iter().copied().filter(shown).collect());
        }
        self.mode_families
            .retain(|name| families.iter().any(|(_, f)| f.name == *name));

        let tabs: HashSet<&str> = self
            .groups
            .iter()
            .filter_map(|(_, g, _)| match g.place {
                Place::Ribbon(_, tab) => Some(tab),
                _ => None,
            })
            .collect();
        self.shared
            .retain(|(_, tab, group, ..)| groups.contains(group) && tabs.contains(tab));
        self.menus.retain(|m| known(m.3));
        self.tree_menu
            .retain(|t| !matches!(t.2, TreeMenuEntry::Command(id) if !known(id)));
        self.aliases.retain(|(_, to)| known(to));
        for f in &mut self.features {
            f.command = f.command.filter(|c| known(c));
        }

        for (_, _, wb) in &mut self.workbenches {
            wb.finish = wb.finish.filter(|c| known(c));
        }
        for (id, name, order) in WORKBENCHES {
            if !self.workbenches.iter().any(|w| w.2.id == id) {
                let seq = self.next();
                self.workbenches.push((
                    order,
                    seq,
                    Workbench {
                        id,
                        name,
                        tabs: &[],
                        finish: None,
                    },
                ));
            }
        }
    }
}
