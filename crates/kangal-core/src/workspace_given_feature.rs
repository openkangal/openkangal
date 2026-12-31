// SPDX-License-Identifier: AGPL-3.0-or-later
//! A feature an analysis gives to the part it is about, such as the body of
//! an optimised shape (docs/design/optimise-shape.md), and curves a product gives
//! to one of its parts (docs/design/kinematics.md "Trace"): one undo step in the
//! part, undone together with one of the giver.

use super::Workspace;
use crate::doc::FeatureKind;

/// A feature for another document.
#[derive(Clone, Debug)]
pub struct GivenFeature {
    /// The permanent id of the part.
    pub document: String,
    /// The base name of the feature: `Optimised Shape`.
    pub base: &'static str,
    pub kind: FeatureKind,
    /// More features of the same step, with their base names.
    pub beside: Vec<(&'static str, FeatureKind)>,
}

impl Workspace {
    /// Adds the features analyses asked for to their parts.
    pub(super) fn add_given_features(&mut self) {
        for i in 0..self.docs.len() {
            let own = &mut self.docs[i].session.cx.analysis;
            let Some(given) = own.given_feature.take() else {
                continue;
            };
            let done = self.add_given(i, given);
            self.docs[i].session.error = done.err();
        }
    }

    /// Adds `given`, asked for by document `i`.
    fn add_given(&mut self, i: usize, given: GivenFeature) -> Result<(), &'static str> {
        let k = self.index_permanent(&given.document);
        let k = k.ok_or("err_ana_design_closed")?;
        let before = self.depth_of(k);
        let s = &mut self.docs[k].session;
        if s.cx.read_only.is_some() {
            return Err("err_ana_design_read_only");
        }
        if s.cx.doc.product().is_some() {
            return Err("err_given_no_part");
        }
        s.cx.doc.checkpoint();
        s.cx.doc.add(given.base, given.kind);
        for (base, kind) in given.beside {
            s.cx.doc.add(base, kind);
        }
        s.refresh();
        self.link_steps(i, k, before);
        self.sync_products_only();
        Ok(())
    }
}
