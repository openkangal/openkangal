// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pictures of the studies as textures. They belong to the window that
//! drew them, and last as long as their study and its document are in front.

use super::Key;
use eframe::egui::{TextureHandle, TextureId};
use kangal_core::analysis::ItemId;
use std::collections::HashMap;

#[derive(Default)]
pub(in crate::app) struct Pictures(HashMap<ItemId, (Key, Option<TextureHandle>)>);

impl Pictures {
    /// The picture of study `id` on the map read at `key`: the one there
    /// is, or what `make` gives.
    pub(super) fn of(
        &mut self,
        id: ItemId,
        key: &Key,
        make: impl FnOnce() -> Option<TextureHandle>,
    ) -> Option<TextureId> {
        if self.0.get(&id).is_none_or(|(of, _)| of != key) {
            self.0.insert(id, (key.clone(), make()));
        }
        let (_, texture) = self.0.get(&id)?;
        texture.as_ref().map(|t| t.id())
    }

    /// Only the studies that are still there keep theirs.
    pub(super) fn keep_studies(&mut self, there: impl Fn(ItemId) -> bool) {
        self.0.retain(|id, _| there(*id));
    }

    /// Another document is in front, or none: only the pictures of
    /// `document` stay.
    pub(super) fn keep_document(&mut self, document: &str) {
        self.0.retain(|_, (key, _)| key.document == document);
    }

    /// The window goes, and the device its textures are on.
    pub(in crate::app) fn clear(&mut self) {
        self.0.clear();
    }

    #[cfg(test)]
    pub(in crate::app) fn len(&self) -> usize {
        self.0.len()
    }

    /// A picture of study `id` of `document`.
    #[cfg(test)]
    pub(in crate::app) fn put(&mut self, ctx: &eframe::egui::Context, id: ItemId, document: &str) {
        let key = Key {
            document: document.to_owned(),
            state: (0, 0),
            lang: kangal_core::i18n::Lang::En,
        };
        let image = eframe::egui::ColorImage::example();
        self.of(id, &key, || {
            Some(ctx.load_texture("study_card", image, Default::default()))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;

    #[test]
    fn a_picture_goes_with_its_study_and_its_document() {
        let ctx = Context::default();
        let count = || ctx.tex_manager().read().num_allocated();
        let before = count();
        let mut pictures = Pictures::default();
        for id in [1, 2, 3] {
            pictures.put(&ctx, id, "one");
        }
        assert_eq!(count(), before + 3);
        pictures.keep_studies(|id| id != 2);
        assert_eq!((pictures.len(), count()), (2, before + 2));
        pictures.put(&ctx, 3, "two");
        pictures.keep_document("two");
        assert_eq!((pictures.len(), count()), (1, before + 1));
        pictures.clear();
        assert_eq!(count(), before);
    }
}
