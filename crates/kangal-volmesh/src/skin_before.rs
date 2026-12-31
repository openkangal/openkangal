// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skin as it was before details were looked for. The search turns diagonals
//! and may put points across from each other; where nothing went in the end, the
//! part is to have the very mesh it had without the search.
//!
//! Design: `docs/design/mesh-joined-faces.md`, "How it works".

use crate::mesher::{Mesher, On};
use crate::skin::{Seg, Sub};
use crate::turned::Twins;
use crate::HashMap;

pub(crate) struct SkinBefore {
    points: usize,
    on: Vec<On>,
    subs: Vec<Sub>,
    sub_free: Vec<u32>,
    sub_key: HashMap<[u32; 3], u32>,
    edges: HashMap<(u32, u32), [u32; 2]>,
    segs: Vec<Seg>,
    seg_key: HashMap<(u32, u32), u32>,
    twins: Option<Twins>,
    notes: usize,
}

impl Mesher<'_> {
    /// Before there are tetrahedra only.
    pub(crate) fn keep_skin(&self) -> SkinBefore {
        SkinBefore {
            points: self.dt.pts.len(),
            on: self.on.clone(),
            subs: self.subs.clone(),
            sub_free: self.sub_free.clone(),
            sub_key: self.sub_key.clone(),
            edges: self.edges.clone(),
            segs: self.segs.clone(),
            seg_key: self.seg_key.clone(),
            twins: self.twins.clone(),
            notes: self.notes.len(),
        }
    }

    pub(crate) fn back_to(&mut self, before: SkinBefore) {
        self.dt.pts.truncate(before.points);
        self.dt.hint.truncate(before.points);
        self.on = before.on;
        self.subs = before.subs;
        self.sub_free = before.sub_free;
        self.sub_key = before.sub_key;
        self.edges = before.edges;
        self.segs = before.segs;
        self.seg_key = before.seg_key;
        self.twins = before.twins;
        self.notes.truncate(before.notes);
    }
}
