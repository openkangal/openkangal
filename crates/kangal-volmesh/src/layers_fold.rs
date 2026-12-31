// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a prism between two layers is cut into tets, and columns that go back
//! where those tets would fold.
//!
//! A column is looked at while it moves, with the ones beside it where they
//! are then. Those may go back later, where the layers run out, and leave a
//! prism twisted between a full column and an empty one. So all the prisms
//! are looked at once more, the way they will be cut, before any is made.
//!
//! Design: `docs/design/mesh-layers.md`, "Columns that go back".

use crate::layers::{Column, Columns, Layers, KEEP, LEAST, SMOOTH};
use crate::mesher::Mesher;
use crate::predicates::orient;
use crate::shape::level;
use glam::DVec3;

/// Times the columns of folded prisms go back; the last ends at nothing.
const ROUNDS: usize = 8;
/// And this part of the way is left each time.
const BACK: f64 = 0.7;
/// The elements behind may lose shape down to this angle, degrees: a column
/// that stays folds its prisms, and there would be no layers at all.
const KEEP_LAST: f64 = 4.0;

/// The corners of a triangle with the lowest number first, the way round
/// kept, and whether they rise from the second to the third. The cuts of the
/// sides go from low to high, so that prisms side by side fit.
pub(crate) fn from_lowest(v: [u32; 3]) -> ([u32; 3], bool) {
    let low = (0..3).min_by_key(|i| v[*i]).unwrap_or(0);
    let v = [0, 1, 2].map(|i| v[(low + i) % 3]);
    (v, v[1] < v[2])
}

/// The tets of the prism between `o`, the side at the face, and `i`. The
/// face looks out of the material, away from the inner ends.
pub(crate) fn cut_prism<T: Copy>(o: [T; 3], i: [T; 3], rising: bool) -> [[T; 4]; 3] {
    if rising {
        [
            [o[0], o[2], o[1], i[2]],
            [o[0], i[2], o[1], i[1]],
            [o[0], i[2], i[1], i[0]],
        ]
    } else {
        [
            [o[0], o[2], o[1], i[1]],
            [o[0], o[2], i[1], i[2]],
            [o[0], i[2], i[1], i[0]],
        ]
    }
}

impl Mesher<'_> {
    /// Columns around prisms that would fold go back towards the face.
    pub(crate) fn unfold(&mut self, layers: &Layers, columns: &mut Columns) {
        let parts = layers.levels();
        let roofs: Vec<[u32; 3]> = (self.subs.iter())
            .filter(|s| s.alive && layers.faces.contains(&(s.face as usize)))
            .map(|s| s.v)
            .collect();
        for round in 1..=ROUNDS {
            let folded = roofs.iter().filter(|v| self.folds(**v, &parts, columns));
            let mut around: Vec<u32> = folded.flatten().copied().collect();
            around.sort_unstable();
            around.dedup();
            let mut moved = false;
            for v in around {
                let c = columns[&v];
                if c.is_empty() {
                    continue;
                }
                let less = BACK * c.part;
                let to = if less < LEAST || round == ROUNDS {
                    0.0
                } else {
                    less
                };
                let ways = [(to, KEEP), (to, KEEP_LAST), (0.0, KEEP_LAST)];
                let found = ways.iter().find(|w| self.advance(v, &c, w.0, w.1));
                if let Some(&(part, _)) = found {
                    columns.insert(v, Column { part, ..c });
                    moved = true;
                }
            }
            if !moved {
                return;
            }
            // Those behind make room again.
            let ids: Vec<u32> = roofs.iter().flatten().copied().collect();
            for v in self.behind(&ids, columns) {
                self.smooth_cheap(v);
                self.smooth_search(v, level(SMOOTH));
            }
        }
    }

    /// Is a tet of the prisms below the triangle `v` turned over?
    fn folds(&self, v: [u32; 3], parts: &[f64], columns: &Columns) -> bool {
        let (v, rising) = from_lowest(v);
        // The number tells the ends of an empty column to be one.
        let place = |x: u32, k: usize| -> ((u32, usize), DVec3) {
            let c = &columns[&x];
            if c.is_empty() || k + 1 == parts.len() {
                let k = if c.is_empty() { 0 } else { k };
                return ((x, k), self.pt(x));
            }
            let part = parts[k] * c.part;
            let at = self.along(c, part).filter(|_| k > 0);
            ((x, k), at.map_or(c.start + c.way * part, |at| at.0))
        };
        (1..parts.len()).any(|k| {
            let [o, i] = [k - 1, k].map(|k| v.map(|x| place(x, k)));
            cut_prism(o, i, rising).iter().any(|t| {
                let twice = (0..4).any(|a| t[a + 1..].iter().any(|b| b.0 == t[a].0));
                let p = t.map(|x| x.1);
                !twice && orient(p[0], p[1], p[2], p[3]) <= 0.0
            })
        })
    }
}
