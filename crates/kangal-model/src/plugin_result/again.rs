// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part as it was for a plugin when it made a result: the result, and
//! what follows from it, taken out, and new features going where it began.
//! The plugin's script then runs in this copy, and `change.rs` puts what
//! came of it into the part.

use super::PluginResult;
use crate::doc::{Document, FeatureId, FeatureKind};

impl Document {
    /// The copy for the result feature `at` is of; `None`: it is of none.
    pub fn before_result(&self, at: FeatureId) -> Option<Document> {
        let result = self.plugin_result(at)?;
        let mut doc = self.without_history();
        let made: Vec<FeatureId> = (self.state.features.iter())
            .map(|f| f.id)
            .filter(|&id| result.holds(id))
            .collect();
        let first = *made.first()?;
        let before = self.feature_before(first, result);
        // What must be updated after it goes, with the features that come
        // later in its body: the script finds the body as it was then.
        let later = self.after_any(&made);
        for id in later.into_iter().rev().chain(made.into_iter().rev()) {
            if doc.feature(id).is_some() {
                doc.delete_with(id, true);
            }
        }
        doc.state.plugin_results.retain(|r| !r.holds(at));
        let table = &mut doc.state.parameters;
        let of_it = |id| result.holds_parameter(id);
        table.user.retain(|p| !of_it(p.id));
        table.relations.retain(|r| !of_it(r.id));
        if let Some(id) = before.filter(|&id| doc.feature(id).is_some()) {
            doc.set_in_work(id);
        }
        Some(doc)
    }

    /// What new features follow when they are to stand where `first` does:
    /// the feature before it in its container, or the container.
    fn feature_before(&self, first: FeatureId, result: &PluginResult) -> Option<FeatureId> {
        let own = |f: &FeatureId| *f != first && !result.holds(*f);
        let Some(container) = self.container_of(first).filter(own) else {
            // A body or a set it made itself: what was in work stays.
            return self.state.in_work.filter(own);
        };
        let at = self.index(first)?;
        let start = self.index(container)?;
        let section = &self.state.features[start + 1..at];
        let last = section.iter().rev().map(|f| f.id).find(own);
        // The In Work Object of a set is the set.
        Some(
            last.filter(|_| self.is_body(container))
                .unwrap_or(container),
        )
    }

    /// The features that must be updated after one of `made`.
    fn after_any(&self, made: &[FeatureId]) -> Vec<FeatureId> {
        let of_result = |id: FeatureId| made.contains(&id);
        let all = self.state.features.iter();
        all.filter(|f| !of_result(f.id) && !matches!(f.kind, FeatureKind::Plane(_)))
            .filter(|f| Some(f.id) != self.main_body())
            .filter(|f| made.iter().any(|&m| self.is_downstream(f.id, m)))
            .map(|f| f.id)
            .collect()
    }

    /// May the result that `at` is of be made from feature `used`? Not from
    /// itself or from what follows from it.
    pub fn result_may_use(&self, at: FeatureId, used: FeatureId) -> bool {
        let Some(result) = self.plugin_result(at) else {
            return true;
        };
        // A body that holds it is no input that follows from it.
        self.is_container(used) && !result.holds(used)
            || !(result.made.iter()).any(|m| self.is_downstream(used, m.feature))
    }
}
