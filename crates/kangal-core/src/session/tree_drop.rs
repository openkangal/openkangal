// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tree row dragged onto another one (docs/design/features.md §15,
//! "Dragging in the tree"): Reorder after it, or with Ctrl a copy in its
//! body or set. Both are the ordinary commands, so the journal, the undo
//! step and the refusals are theirs.

use super::Session;
use crate::command::SelItem;
use crate::doc::FeatureId;
use crate::i18n::tr;

impl Session {
    /// Can a row of the tree be dragged now?
    pub fn can_drag_in_tree(&self, id: FeatureId) -> bool {
        let doc = &self.cx.doc;
        self.active_id().is_none()
            && self.cx.active_sketch.is_none()
            && doc.state.product.is_none()
            && doc.feature(id).is_some()
            && (doc.container_of(id).is_some() || doc.is_body(id))
    }

    /// What dropping `id` on `onto` does, in words, or why it cannot be
    /// done.
    pub fn tree_drop_text(
        &self,
        id: FeatureId,
        onto: FeatureId,
        copy: bool,
    ) -> Result<String, String> {
        let doc = &self.cx.doc;
        let name = |f| doc.feature(f).map_or("", |f| f.name.as_str());
        let say =
            |key, a: &str, b: &str| tr(self.lang, key).replacen("{}", a, 1).replacen("{}", b, 1);
        if copy {
            return match self.drop_container(onto) {
                Some(c) => Ok(say("tree_drop_copy", name(id), name(c))),
                None => Err(tr(self.lang, "tree_drop_nowhere").to_owned()),
            };
        }
        match doc.plan_reorder(id, onto) {
            Ok(_) => Ok(say("tree_drop_move", name(id), name(onto))),
            Err(e) => Err(e.text(self.lang)),
        }
    }

    fn drop_container(&self, onto: FeatureId) -> Option<FeatureId> {
        self.cx.container_of_item(&SelItem::Feature(onto))
    }

    /// Drops `id` on `onto`: moved after it, or a copy into its body or set.
    /// Whether it was done; if not the reason is the session's error.
    pub fn drop_in_tree(&mut self, id: FeatureId, onto: FeatureId, copy: bool) -> bool {
        if id == onto || !self.can_drag_in_tree(id) {
            return false;
        }
        if let Err(why) = self.tree_drop_text(id, onto, copy) {
            self.tell_refusal(why);
            return false;
        }
        let steps = self.cx.doc.undo_depth();
        self.click_empty();
        self.click(id, false);
        if copy {
            self.run("copy");
            self.click(onto, false);
            self.run("paste");
        } else if self.run("reorder") {
            self.click(onto, false);
            self.ok();
            if self.active_id().is_some() {
                self.cancel();
            }
        }
        self.cx.doc.undo_depth() > steps
    }
}
