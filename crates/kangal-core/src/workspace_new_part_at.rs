// SPDX-License-Identifier: AGPL-3.0-or-later
//! New Part at a Place (docs/design/component-state.md, "A new part on a
//! face"): the empty part and its instance, whose frame is where the dialog
//! said. The rest is as New Part does it (workspace_assembly.rs).

use super::assembly::link_of;
use super::Workspace;
use crate::asm_journal::ProductStep;
use crate::product::{LinkKind, Placement};
use kangal_kernel::transform::Transform;

impl Workspace {
    /// Makes the parts asked for since the last event.
    pub(super) fn apply_new_part(&mut self) {
        for j in 0..self.docs.len() {
            let live = &mut self.docs[j].session.cx.constraints;
            let Some(at) = live.new_part.take() else {
                continue;
            };
            let parent = live.active;
            let Some(p) = self.docs[j].session.cx.doc.product() else {
                continue;
            };
            let holder = parent.and_then(|c| p.world(c));
            let back = holder.map_or_else(Transform::identity, |t| t.inverse());
            let place = Placement::from_transform(&at.then(&back));

            let mut part = self.fresh_part();
            part.begin_in_units(self.units_beside_active());
            self.untaken(j, &mut part, false);
            let link = link_of(&part, LinkKind::Part);
            self.insert_inactive(part);
            self.docs[j].session.insert_links(ProductStep::Insert {
                parent,
                links: vec![link],
                at: vec![place],
                fix: false,
            });
        }
    }
}
