// SPDX-License-Identifier: AGPL-3.0-or-later
//! The trade-off of two goals: points no other beats in both.

/// Which of `costs` (less is better) no other beats, by the first cost.
pub(crate) fn unbeaten(costs: &[[f64; 2]]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..costs.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (costs[a], costs[b]);
        a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1]))
    });
    let mut least = f64::INFINITY;
    order.retain(|&n| {
        let better = costs[n][1] < least;
        if better {
            least = costs[n][1];
        }
        better
    });
    order
}

/// The area between the points and `corner`, which is worse than all of
/// interest in both costs: the larger, the better the trade-off.
pub fn hypervolume(costs: &[[f64; 2]], corner: [f64; 2]) -> f64 {
    let inside: Vec<[f64; 2]> = costs
        .iter()
        .copied()
        .filter(|c| c[0] < corner[0] && c[1] < corner[1])
        .collect();
    let mut top = corner[1];
    let mut area = 0.0;
    for n in unbeaten(&inside) {
        let [a, b] = inside[n];
        area += (corner[0] - a) * (top - b);
        top = b;
    }
    area
}
