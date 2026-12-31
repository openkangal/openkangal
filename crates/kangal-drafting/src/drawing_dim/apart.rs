// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sizes between parts a view shows moved apart (docs/design/
//! drawing-parts.md, "Sizes between moved parts"): what they tell is no size of
//! the product.

use super::{Dimension, GeomRef, Measure};
use crate::drawing::{CachedMove, ViewCache};
use crate::view_cast::SECOND_PLACE;
use glam::DVec2;
use kangal_kernel::hlr::cut_of;

/// Moved by less than this (mm) is not moved.
const STILL: f64 = 1e-6;

/// The solids `r` hangs on, those of its second line too. `None`: a part
/// drawn in a second place; who measures to it means the way between the two.
fn solids(r: &GeomRef, out: &mut Vec<usize>) -> Option<()> {
    if cut_of(r.edge[1]) == SECOND_PLACE {
        return None;
    }
    out.push(r.edge[0]);
    r.crossing.as_deref().map_or(Some(()), |c| solids(c, out))
}

impl Dimension {
    /// Does it measure between parts that stand otherwise to each other in
    /// `cache` than in the product, so that its value is another?
    pub fn is_apart(&self, cache: &ViewCache) -> bool {
        if cache.moved.is_empty() {
            return false;
        }
        let mut of = Vec::new();
        if self.refs.iter().any(|r| solids(r, &mut of).is_none()) {
            return false;
        }
        let moves: Vec<CachedMove> = (of.iter())
            .filter_map(|i| cache.moved.get(*i).copied())
            .collect();
        let Some(first) = moves.first() else {
            return false;
        };
        if moves.iter().any(|m| m.turned != first.turned) {
            return true;
        }
        let shift = |m: &CachedMove| DVec2::from_array(m.shift) - DVec2::from_array(first.shift);
        match self.measure() {
            // A width stays right when a part is only lifted.
            Some(Measure::Linear(p, q, o)) => {
                let along = o.direction(p, q);
                moves.iter().any(|m| shift(m).dot(along).abs() > STILL)
            }
            Some(Measure::Angle(..) | Measure::Slope(..) | Measure::Taper(..)) => false,
            _ => moves.iter().any(|m| shift(m).length() > STILL),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing_dim::{reference_to, DimKind, DimOrientation};
    use crate::test_view::{edge, line, view};
    use kangal_kernel::hlr::cut_source;

    /// Two parts with an upright and a level edge each; the second is lifted by
    /// 100 in the view.
    #[test]
    fn a_height_between_lifted_parts_is_marked_and_a_width_is_not() {
        let mut edges = Vec::new();
        for (solid, x, y) in [(0, 0.0, 0.0), (1, 30.0, 100.0)] {
            for (n, end) in [(1, (x, y + 10.0)), (2, (x + 10.0, y))] {
                let mut e = edge(n, line((x, y), end));
                e.source = Some([solid, n]);
                edges.push(e);
            }
        }
        let still = CachedMove::default();
        let lifted = CachedMove {
            shift: [0.0, 100.0],
            turned: 0,
        };
        let mut v = view(ViewCache {
            edges,
            moved: vec![still, lifted],
            ..Default::default()
        });
        let of = |v: &crate::drawing::View, n: usize| reference_to(v, &v.cache.edges[n]).unwrap();
        let kind = DimKind::Linear {
            orientation: DimOrientation::Auto,
        };
        let size = |refs| Dimension::new(9, kind, refs, DVec2::new(15.0, 50.0));
        let width = size(vec![of(&v, 0), of(&v, 2)]);
        let height = size(vec![of(&v, 1), of(&v, 3)]);
        let own = size(vec![of(&v, 3)]);
        assert!(height.is_apart(&v.cache));
        assert!(!width.is_apart(&v.cache) && !own.is_apart(&v.cache));
        // To the second place of a part: the way it goes is what is asked.
        let mut far = height.clone();
        far.refs[1].edge[1] = cut_source(SECOND_PLACE, 2);
        assert!(!far.is_apart(&v.cache));
        // Turned, nothing between the two is right.
        v.cache.moved[1].turned = 1;
        assert!(width.is_apart(&v.cache) && !own.is_apart(&v.cache));
        v.cache.moved.clear();
        assert!(!height.is_apart(&v.cache));
    }
}
