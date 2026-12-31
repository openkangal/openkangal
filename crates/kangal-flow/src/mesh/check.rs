// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether a mesh is sound: closed cells with positive volume.

use super::{Bound, Face, Mesh};
use glam::DVec3;

impl Mesh {
    /// The largest gap in the skin of a cell, over the size of that skin.
    /// Zero but for rounding, or mass would appear from nowhere.
    pub fn worst_gap(&self) -> f64 {
        self.widest_gap().1
    }

    /// The cell with the largest gap, and the gap. Not a number where a cell has no skin.
    pub(crate) fn widest_gap(&self) -> (usize, f64) {
        let mut sum = vec![DVec3::ZERO; self.cells()];
        let mut skin = vec![0.0; self.cells()];
        let mut add = |cell: u32, area: DVec3| {
            sum[cell as usize] += area;
            skin[cell as usize] += area.length();
        };
        for (i, f) in self.faces.iter().enumerate() {
            add(f.from, f.area);
            // Across the sides of a sector as the second cell sees it.
            let turn = self.sector.filter(|s| i >= s.first).map(|s| s.turn);
            add(f.to, -turn.map_or(f.area, |t| t.transpose() * f.area));
        }
        for f in &self.solid_faces {
            add(f.from, f.area);
            add(f.to, -f.area);
        }
        for b in self.bounds.iter().chain(&self.solid_bounds) {
            add(b.cell, b.area);
        }
        (sum.iter().zip(&skin))
            .map(|(s, k)| s.length() / k)
            .enumerate()
            .fold(
                (0, 0.0),
                |a, b| if b.1 > a.1 || b.1.is_nan() { b } else { a },
            )
    }

    /// Every number is one, every volume is positive, every index exists.
    pub fn is_sound(&self) -> bool {
        let n = self.cells();
        let inside = |c: u32, fluid: bool| (c as usize) < n && ((c as usize) < self.fluid) == fluid;
        let face = |f: &Face, fluid| {
            inside(f.from, fluid)
                && inside(f.to, fluid)
                && f.area.is_finite()
                && f.step().is_finite()
        };
        let bound = |b: &Bound, fluid| inside(b.cell, fluid) && b.area.is_finite();
        self.volume.iter().all(|v| *v > 0.0 && v.is_finite())
            && self.centre.len() == n
            && self.faces.iter().all(|f| face(f, true))
            && self.solid_faces.iter().all(|f| face(f, false))
            && self.bounds.iter().all(|b| bound(b, true))
            && self.solid_bounds.iter().all(|b| bound(b, false))
    }
}
