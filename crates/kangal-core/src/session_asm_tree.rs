// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the rows of a product's tree do while a command runs or none does
//! (docs/design/assembly.md "The tree while a command runs"): a plane, axis
//! or point of a part is picked as a constraint's element, and Hide/Show
//! takes a component out of the view without ending the running command.

use crate::asm_constraint::ElementRef;
use crate::asm_journal::ProductStep;
use crate::command::{Flow, SelFilter, SelItem};
use crate::product::{component_at, component_of, ComponentId};
use crate::session::Session;

impl Session {
    /// A click on the tree row of a plane, axis or point of a part. False
    /// when the running command waits for no element of a component: the
    /// row then stands for its component.
    pub fn pick_element(&mut self, element: &ElementRef) -> bool {
        if self.request().pick != Some(SelFilter::AsmElement) {
            return false;
        }
        let Some(mut cmd) = self.active.take() else {
            return false;
        };
        let taken = cmd.pick_element(&mut self.cx, element);
        if taken {
            self.record_product(ProductStep::PickElement {
                element: element.clone(),
            });
        }
        let refused = cmd.take_refusal();
        self.settle(cmd, Flow::Continue);
        if refused.is_some() {
            self.error = refused;
        }
        taken
    }

    /// The components of the selection, for Hide/Show.
    fn selected_instances(&self) -> Vec<ComponentId> {
        let Some(p) = self.cx.doc.product() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for item in &self.cx.selection {
            let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
                continue;
            };
            let c = component_of(*f);
            if component_at(p, *f).is_some() && !out.contains(&c) {
                out.push(c);
            }
        }
        out
    }

    /// Whether Hide/Show has a component to act on.
    pub(crate) fn can_hide_show_components(&self) -> bool {
        !self.selected_instances().is_empty()
    }

    /// Hide/Show in a product on what is selected.
    pub(crate) fn hide_show_selected(&mut self) -> bool {
        let on = self.selected_instances();
        self.hide_show_components(&on)
    }

    /// Hides the shown ones of `components` and shows the hidden ones (one
    /// undo step). The running command, its dialog and its picks stay: what
    /// is hidden is neither drawn nor picked, but a constraint on it holds.
    pub fn hide_show_components(&mut self, components: &[ComponentId]) -> bool {
        if self.cx.read_only.is_some() || components.is_empty() {
            return false;
        }
        self.record_product(ProductStep::HideShow {
            components: components.to_vec(),
        });
        self.cx.doc.checkpoint();
        if let Some(p) = self.cx.doc.product_mut() {
            for &c in components {
                if let Some(k) = p.component_mut(c) {
                    k.hidden = !k.hidden;
                }
            }
        }
        self.refresh();
        self.generation += 1;
        true
    }

    /// Is any of `components` shown?
    pub fn any_shown(&self, components: &[ComponentId]) -> bool {
        !self.shown_among(components).is_empty()
    }

    fn shown_among(&self, components: &[ComponentId]) -> Vec<ComponentId> {
        let Some(p) = self.cx.doc.product() else {
            return Vec::new();
        };
        let shown = |c: &ComponentId| p.component(*c).is_some_and(|k| !k.hidden);
        components.iter().copied().filter(shown).collect()
    }

    /// Hides all of `components`, or shows all of them when none is shown
    /// (a group of the tree): one undo step.
    pub fn hide_or_show_all(&mut self, components: &[ComponentId]) -> bool {
        let shown = self.shown_among(components);
        if shown.is_empty() {
            self.hide_show_components(components)
        } else {
            self.hide_show_components(&shown)
        }
    }
}
