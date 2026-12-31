// SPDX-License-Identifier: AGPL-3.0-or-later
//! Listing the bodies of the analysed document
//! (docs/design/analysis-bodies.md): when it is chosen, and again when it
//! has got others.

use crate::analysis::Analysis;
use crate::analysis_source::Source;
use crate::session::Session;

impl Source {
    /// Lists the solids of this source that `analysis` has not listed yet:
    /// those hidden in a product are left out of the computation. A single
    /// solid needs no list. How many were added.
    #[doc(hidden)]
    pub fn list_bodies(&self, analysis: &mut Analysis) -> usize {
        if analysis.bodies.is_empty() && self.placed().len() < 2 {
            return 0;
        }
        self.list_every_body(analysis)
    }

    /// Lists a single solid too: what a body has of its own, as the axes of
    /// its material, stands in the list. How many were added.
    #[doc(hidden)]
    pub fn list_every_body(&self, analysis: &mut Analysis) -> usize {
        let new: Vec<_> = (self.placed().iter())
            .filter(|p| analysis.body_shown(p.shown).is_none())
            .collect();
        // One alone was computed before it was listed, hidden or not.
        let alone = analysis.bodies.is_empty() && new.len() == 1;
        for p in &new {
            let id = analysis.add_body(p.name.clone(), p.component.clone(), p.body);
            if let Some(b) = analysis.body_mut(id) {
                b.on = alone || !p.hidden;
            }
        }
        new.len()
    }
}

impl Session {
    /// Lists the bodies of a document chosen just now, as part of the step
    /// that chose it. True when there are several.
    pub(crate) fn adopt_bodies(&mut self) -> bool {
        let Some(source) = &self.cx.analysis.source else {
            return false;
        };
        if !std::mem::take(&mut self.cx.analysis.adopt) {
            return false;
        }
        self.cx.doc.analysis_mut().is_some_and(|a| {
            a.bodies.clear();
            a.connections.clear();
            a.simpler.clear();
            source.list_bodies(a) > 0
        })
    }
}
