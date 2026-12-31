// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list of open documents, with the variants of them behind it
//! (docs/design/product-versions.md). Whoever goes through the list sees the
//! documents a person opened; a place in it (an index) may be that of a
//! variant too, and reads the same way.

use super::Entry;
use std::ops::{Deref, DerefMut, Index, IndexMut};

#[derive(Default)]
pub(super) struct Docs {
    own: Vec<Entry>,
    /// Variants shown now; their places follow those of the documents.
    pub(super) variants: Vec<Entry>,
}

impl Docs {
    /// How many places there are, those of variants with them.
    pub(super) fn places(&self) -> usize {
        self.own.len() + self.variants.len()
    }

    /// Every one with its place.
    pub(super) fn every(&self) -> impl Iterator<Item = (usize, &Entry)> {
        self.own.iter().chain(&self.variants).enumerate()
    }
}

impl Deref for Docs {
    type Target = Vec<Entry>;
    fn deref(&self) -> &Vec<Entry> {
        &self.own
    }
}

impl DerefMut for Docs {
    fn deref_mut(&mut self) -> &mut Vec<Entry> {
        &mut self.own
    }
}

impl Index<usize> for Docs {
    type Output = Entry;
    fn index(&self, i: usize) -> &Entry {
        match i.checked_sub(self.own.len()) {
            Some(k) => &self.variants[k],
            None => &self.own[i],
        }
    }
}

impl IndexMut<usize> for Docs {
    fn index_mut(&mut self, i: usize) -> &mut Entry {
        match i.checked_sub(self.own.len()) {
            Some(k) => &mut self.variants[k],
            None => &mut self.own[i],
        }
    }
}

impl<'a> IntoIterator for &'a Docs {
    type Item = &'a Entry;
    type IntoIter = std::slice::Iter<'a, Entry>;
    fn into_iter(self) -> Self::IntoIter {
        self.own.iter()
    }
}

impl<'a> IntoIterator for &'a mut Docs {
    type Item = &'a mut Entry;
    type IntoIter = std::slice::IterMut<'a, Entry>;
    fn into_iter(self) -> Self::IntoIter {
        self.own.iter_mut()
    }
}
