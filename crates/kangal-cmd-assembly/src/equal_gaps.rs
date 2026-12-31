// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equal gaps between components in a row (docs/design/assembly.md, "Equal
//! Gaps"): how far each goes along the direction. It moves nothing itself.

/// What makes the gaps equal.
#[derive(Clone, Debug, PartialEq)]
pub struct EqualGaps {
    /// The gap between neighbours; below 0 they overlap by so much.
    pub gap: f64,
    /// The pieces from the first to the last one along the direction.
    pub order: Vec<usize>,
    /// How far each piece goes, in the order they were given.
    pub moves: Vec<f64>,
}

/// `spans`: from where to where each piece reaches along the direction.
/// `None` for fewer than three, which have no gap to share out.
pub fn equal_gaps(spans: &[[f64; 2]]) -> Option<EqualGaps> {
    if spans.len() < 3 || !spans.iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    let mut order: Vec<usize> = (0..spans.len()).collect();
    // Decision: by the middles, not by the near ends, so that a long piece
    // round a short one keeps its place in the row. Alike ones stay as given.
    let middle = |i: usize| 0.5 * (spans[i][0] + spans[i][1]);
    order.sort_by(|a, b| middle(*a).total_cmp(&middle(*b)));
    let (first, last) = (order[0], order[order.len() - 1]);
    let size = |i: usize| spans[i][1] - spans[i][0];
    let sizes: f64 = order.iter().map(|i| size(*i)).sum();
    // Decision: from the near end of the first to the far end of the last,
    // since these two stay, even when one between them reaches further.
    let gap = (spans[last][1] - spans[first][0] - sizes) / (order.len() - 1) as f64;
    let mut moves = vec![0.0; spans.len()];
    let mut at = spans[first][1] + gap;
    for &i in &order[1..order.len() - 1] {
        moves[i] = at - spans[i][0];
        at += size(i) + gap;
    }
    Some(EqualGaps { gap, order, moves })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sizes 10, 20, 30 and 40 between 0 and 160: 60 are left for three gaps.
    #[test]
    fn four_pieces_share_the_room_between_them() {
        // Given out of order, the ones between anywhere.
        let spans = [[120.0, 160.0], [15.0, 35.0], [0.0, 10.0], [50.0, 80.0]];
        let found = equal_gaps(&spans).unwrap();
        assert!((found.gap - 20.0).abs() < 1e-12);
        assert_eq!(found.order, [2, 1, 3, 0]);
        let starts = [120.0, 30.0, 0.0, 70.0];
        for ((span, by), start) in spans.iter().zip(&found.moves).zip(starts) {
            assert!((span[0] + by - start).abs() < 1e-12);
        }
        // Those at the ends do not move at all.
        assert_eq!([found.moves[0], found.moves[2]], [0.0, 0.0]);
    }

    #[test]
    fn too_little_room_is_a_gap_below_nothing() {
        let found = equal_gaps(&[[0.0, 10.0], [5.0, 25.0], [20.0, 30.0]]).unwrap();
        assert!((found.gap + 5.0).abs() < 1e-12);
        assert_eq!(equal_gaps(&[[0.0, 1.0], [2.0, 3.0]]), None);
    }
}
