// SPDX-License-Identifier: AGPL-3.0-or-later
//! The order parts are laid in: the large ones first, then two of them
//! exchanged again and again, and kept so when less of the sheets is needed.
//! The number of tries is given and the choice of the two always the same, so
//! the same parts always get the same layout.

use super::place::Table;
use super::polygon::Shape;
use super::{Ask, Laid};

type Layout = (Vec<Laid>, Vec<usize>);

pub fn lay(ask: &Ask, shapes: &[Shape], counts: &[usize]) -> Layout {
    let mut table = Table::new(ask, shapes);
    let mut order: Vec<usize> = Vec::new();
    let mut kinds: Vec<usize> = (0..shapes.len()).collect();
    let size = |i: &usize| {
        let [lo, hi] = shapes[*i].extent();
        ((hi - lo).max_element(), shapes[*i].area)
    };
    kinds.sort_by(|a, b| {
        let (a, b) = (size(a), size(b));
        b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1))
    });
    for k in kinds {
        order.extend(std::iter::repeat_n(k, counts[k]));
    }
    let mut best = table.lay(&order);
    turned_alike(ask, &mut table, &order, &mut best);
    let mut least = needed(ask, shapes, &best);
    let mixed = order.iter().any(|k| *k != order[0]);
    let mut dice = 0x9e37_79b9_7f4a_7c15_u64;
    let mut pick = |n: usize| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        (dice % n as u64) as usize
    };
    for _ in 0..ask.tries {
        if !mixed || kangal_kernel::interrupt::stopped() {
            break;
        }
        let i = pick(order.len());
        let mut j = pick(order.len());
        while order[i] == order[j] {
            j = (j + 1) % order.len();
        }
        order.swap(i, j);
        let made = table.lay(&order);
        let now = needed(ask, shapes, &made);
        if now <= least + 1e-9 {
            (best, least) = (made, now);
        } else {
            order.swap(i, j);
        }
    }
    best
}

/// Lays all parts level with each other, one direction after the other, and
/// takes that when it needs fewer sheets.
///
/// Decision: part by part the turn that ends nearest to the start wins, and
/// that can waste the end of a sheet: of plates of 100 x 50 only three went on
/// 210 x 110, upright, where two by two lie level. Only fewer sheets count, so
/// every other layout stays as it was.
fn turned_alike(ask: &Ask, table: &mut Table, order: &[usize], best: &mut Layout) {
    let sheets = |l: &Layout| l.0.iter().map(|l| l.sheet + 1).max().unwrap_or(0);
    let all = ask.turns.angles().len();
    // Half a turn keeps the direction.
    let half = all / 2;
    if half < 2 || sheets(best) < 2 {
        return;
    }
    for way in 0..half {
        table.ways = vec![way, way + half];
        let made = table.lay(order);
        if made.1.len() <= best.1.len() && sheets(&made) < sheets(best) {
            *best = made;
        }
    }
    table.ways = (0..all).collect();
}

/// Whole sheets before the last, and how far the last is used; a part that
/// fits on none weighs more than any sheet.
fn needed(ask: &Ask, shapes: &[Shape], (laid, left): &Layout) -> f64 {
    let last = laid.iter().map(|l| l.sheet).max();
    let end = |l: &Laid| shapes[l.part].turned(l.turn).extent()[1].x + l.at.x;
    let used = (laid.iter())
        .filter(|l| Some(l.sheet) == last)
        .map(end)
        .fold(0.0, f64::max);
    1e6 * left.len() as f64 + last.unwrap_or(0) as f64 + used / ask.sheet.x
}
