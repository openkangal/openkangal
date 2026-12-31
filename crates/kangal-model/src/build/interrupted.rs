// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an update leaves out, and what stays when Cancel stops it
//! (docs/design/long-operations.md, "Cancel: an interrupted update").

use super::Build;
use crate::doc::FeatureId;
use crate::update::{missing_key, Key};
use std::collections::{HashMap, HashSet};

/// What the walk through the features left behind so far: the features
/// without a result, and the bodies that stopped at one of them. What reads
/// either is left out too.
pub(super) struct Walk {
    pub failed: HashSet<FeatureId>,
    pub stopped: HashSet<FeatureId>,
}

impl Walk {
    pub fn new(failed_before: &[FeatureId]) -> Walk {
        Walk {
            failed: failed_before.iter().copied().collect(),
            stopped: HashSet::new(),
        }
    }

    /// Feature `id` of `body` is not updated: its body stops here.
    pub fn leave_out(
        &mut self,
        out: &mut Build,
        keys: &mut HashMap<FeatureId, Key>,
        id: FeatureId,
        body: Option<FeatureId>,
    ) {
        self.stopped.extend(body);
        self.failed.insert(id);
        out.not_updated.push(id);
        keys.insert(id, missing_key(id));
    }

    /// [`Walk::leave_out`] because Cancel stopped the update, before `id`
    /// ran or inside it.
    pub fn interrupt(
        &mut self,
        out: &mut Build,
        keys: &mut HashMap<FeatureId, Key>,
        id: FeatureId,
        body: Option<FeatureId>,
    ) {
        out.interrupted = true;
        self.leave_out(out, keys, id, body);
    }
}

impl Build {
    /// The features this interrupted update left out keep the results they
    /// had in `old`, an earlier update of the same document, and their
    /// bodies are shown as they were with them: Cancel takes nothing out of
    /// the view. They stay marked to update.
    pub fn keep_results_of(&mut self, old: &Build) {
        let left: HashSet<FeatureId> = self.not_updated.iter().copied().collect();
        macro_rules! keep {
            ($($list:ident),*) => {$(
                for entry in &old.$list {
                    if left.contains(&entry.0) && !self.$list.iter().any(|e| e.0 == entry.0) {
                        self.$list.push(entry.clone());
                    }
                }
            )*};
        }
        // Not what the update writes back into the document (moved sketches,
        // graphs): that has it.
        keep!(
            planes,
            refs,
            tools,
            inputs,
            sketch_inputs,
            threads,
            freeform,
            implicit,
            measures
        );
        for c in &old.thread_copies {
            if left.contains(&c.pattern) && !self.thread_copies.contains(c) {
                self.thread_copies.push(c.clone());
            }
        }
        for &g in &old.geometry {
            if left.contains(&g) && !self.geometry.contains(&g) {
                self.geometry.push(g);
            }
        }
        let mut bodies: Vec<FeatureId> = Vec::new();
        for &(feature, body) in &old.members {
            if left.contains(&feature) && !self.members.iter().any(|m| m.0 == feature) {
                self.members.push((feature, body));
                if !bodies.contains(&body) {
                    bodies.push(body);
                }
            }
        }
        for id in bodies {
            if let Some(body) = old.bodies.iter().find(|b| b.0 == id) {
                match self.bodies.iter_mut().find(|b| b.0 == id) {
                    Some(b) => *b = body.clone(),
                    None => self.bodies.push(body.clone()),
                }
            }
            let shown = old.shapes.iter().find(|s| s.feature == id);
            let absorbed = self.absorbed.iter().any(|a| a.0 == id);
            if let Some(shape) = shown.filter(|_| !absorbed) {
                match self.shapes.iter_mut().find(|s| s.feature == id) {
                    Some(s) => *s = shape.clone(),
                    None => self.shapes.push(shape.clone()),
                }
            }
        }
    }
}
