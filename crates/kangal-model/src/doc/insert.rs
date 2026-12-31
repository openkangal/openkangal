// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where new and moved features go in the feature list of a document.

use super::{Document, FeatureId, FeatureKind};

impl Document {
    /// Adds a body after the others: `Body.2`, `Body.3`, ... (PartBody
    /// counts as the first).
    pub fn add_body(&mut self) -> FeatureId {
        self.count_part_body();
        self.add("Body", FeatureKind::Body)
    }

    /// Adds a body with `kind` in it, named `name` when that is free; the
    /// body in work stays.
    pub fn add_body_of(&mut self, name: Option<&str>, base: &str, kind: FeatureKind) -> FeatureId {
        let in_work = self.state.in_work;
        let body = self.add_body();
        self.name_body(body, name);
        let id = self.add_to(Some(body), base, kind);
        self.state.in_work = in_work;
        id
    }

    /// Gives body `id` the name `name`, unless another feature has it or it
    /// is empty.
    pub fn name_body(&mut self, id: FeatureId, name: Option<&str>) {
        let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) else {
            return;
        };
        if self.state.features.iter().any(|f| f.name == name) {
            return;
        }
        if let Some(f) = self.feature_mut(id) {
            f.name = name.to_owned();
        }
    }

    /// PartBody counts as the first body: the next body is `Body.2` at least.
    pub(crate) fn count_part_body(&mut self) {
        let n = self.state.counters.entry("Body".into()).or_insert(0);
        *n = (*n).max(1);
    }

    /// Adds a feature named `Base.N` at `body`'s insertion point (a boolean
    /// goes into its target, whatever is in work): right after the In Work
    /// Object when it is a feature of that body (the new feature then
    /// becomes the In Work Object, features.md §15), else at the end of the
    /// section; `None` adds it at the end of the list.
    pub fn add_to(&mut self, body: Option<FeatureId>, base: &str, kind: FeatureKind) -> FeatureId {
        let key = if kind.base_name() == base {
            kind.counter_key()
        } else {
            base
        };
        let name = self.next_name_counted(base, key);
        let at = body
            .and_then(|b| self.insertion_index(b))
            .unwrap_or(self.state.features.len());
        let after_in_work = self.after_in_work(at);
        let id = self.insert(at, name, kind);
        if after_in_work {
            self.state.in_work = Some(id);
        }
        id
    }

    /// Moves feature `id` to `body`'s insertion point (a boolean whose
    /// target changed).
    pub fn move_to_end(&mut self, id: FeatureId, body: FeatureId) {
        let Some(from) = self.index(id) else { return };
        let f = self.state.features.remove(from);
        let at = self
            .insertion_index(body)
            .unwrap_or(self.state.features.len());
        self.state.features.insert(at, f);
    }

    /// Where a new feature of `body` (a body or a geometrical set) goes:
    /// just after the In Work Object when that is a feature of `body`, else
    /// at the end of the section.
    pub fn insertion_index(&self, body: FeatureId) -> Option<usize> {
        match self.in_work_feature() {
            Some(f) if self.body_of(f) == Some(body) => self.index(f).map(|i| i + 1),
            _ => self.section_end(body),
        }
    }

    /// Is list index `at` just after the In Work Object (a feature)?
    fn after_in_work(&self, at: usize) -> bool {
        self.in_work_feature()
            .and_then(|f| self.index(f))
            .is_some_and(|i| i + 1 == at)
    }

    /// The list index just after the last feature of `body`'s section (a
    /// body's or a geometrical set's: it ends at the next container).
    pub fn section_end(&self, body: FeatureId) -> Option<usize> {
        let start = self.index(body)?;
        let rest = &self.state.features[start + 1..];
        let len = rest
            .iter()
            .position(|f| f.kind.is_container())
            .unwrap_or(rest.len());
        Some(start + 1 + len)
    }
}
