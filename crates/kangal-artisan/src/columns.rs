// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boxes put in columns by their wires (docs/design/canvas-wires.md): what
//! gives stands left of what takes, so that no wire runs back unless the
//! wires make a circle, and each column in the order that lets few of them
//! cross.

use std::collections::BTreeMap;

/// How often the columns are put in order, there and back.
const ROUNDS: usize = 4;

/// How many others stand one behind the other before each of `ids`.
pub fn depths<K: Ord + Copy>(ids: &[K], links: &[(K, K)]) -> BTreeMap<K, usize> {
    let mut out: BTreeMap<K, usize> = ids.iter().map(|id| (*id, 0)).collect();
    // Without a circle all are right after as many rounds as there are
    // boxes, and with one that is where it ends.
    for _ in 0..ids.len() {
        let mut is_right = true;
        for (from, to) in links {
            let Some(next) = out.get(from).map(|d| d + 1) else {
                continue;
            };
            if let Some(own) = out.get_mut(to).filter(|own| **own < next) {
                *own = next.min(ids.len());
                is_right = false;
            }
        }
        if is_right {
            break;
        }
    }
    out
}

/// The places of boxes of these sizes, right and down, the first column at 0, `gap` between
/// columns and between the boxes of one.
pub fn columns<K: Ord + Copy>(
    sizes: &[(K, [f32; 2])],
    links: &[(K, K)],
    gap: [f32; 2],
) -> BTreeMap<K, [f32; 2]> {
    let ids: Vec<K> = sizes.iter().map(|s| s.0).collect();
    let size: BTreeMap<K, [f32; 2]> = sizes.iter().copied().collect();
    let mut by_depth: BTreeMap<usize, Vec<K>> = BTreeMap::new();
    let depth = depths(&ids, links);
    for id in &ids {
        by_depth.entry(depth[id]).or_default().push(*id);
    }
    let mut columns: Vec<Vec<K>> = by_depth.into_values().collect();
    in_order(&mut columns, links);
    let mut out = BTreeMap::new();
    let mut x = 0.0;
    for column in columns {
        let mut y = 0.0;
        let mut wide = 0.0f32;
        for id in column {
            out.insert(id, [x, y]);
            y += size[&id][1] + gap[1];
            wide = wide.max(size[&id][0]);
        }
        x += wide + gap[0];
    }
    out
}

/// Puts each box at the height of those it is wired to, as far as the order
/// within its column goes.
fn in_order<K: Ord + Copy>(columns: &mut [Vec<K>], links: &[(K, K)]) {
    let mut others: BTreeMap<K, Vec<K>> = BTreeMap::new();
    for (from, to) in links {
        others.entry(*from).or_default().push(*to);
        others.entry(*to).or_default().push(*from);
    }
    let mut row: BTreeMap<K, f32> = BTreeMap::new();
    let count = |column: &[K], row: &mut BTreeMap<K, f32>| {
        // Columns of different lengths are compared by their middles.
        let middle = 0.5 * (column.len() as f32 - 1.0);
        row.extend((column.iter().enumerate()).map(|(n, id)| (*id, n as f32 - middle)));
    };
    columns.iter().for_each(|c| count(c, &mut row));
    let last = columns.len();
    for round in 0..ROUNDS {
        // The first column keeps its order until the others follow it.
        for n in 1..last {
            let n = if round % 2 == 0 { n } else { last - 1 - n };
            let height = |id: &K| {
                let all = others.get(id).map_or(&[][..], Vec::as_slice);
                let rows: Vec<f32> = all.iter().filter_map(|o| row.get(o).copied()).collect();
                match rows.is_empty() {
                    true => row[id],
                    false => rows.iter().sum::<f32>() / rows.len() as f32,
                }
            };
            let mut column: Vec<(f32, K)> = columns[n].iter().map(|id| (height(id), *id)).collect();
            column.sort_by(|a, b| a.0.total_cmp(&b.0));
            columns[n] = column.into_iter().map(|c| c.1).collect();
            count(&columns[n], &mut row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(links: &[(u32, u32)], count: u32) -> BTreeMap<u32, [f32; 2]> {
        let sizes: Vec<_> = (0..count).map(|n| (n, [100.0, 50.0])).collect();
        columns(&sizes, links, [60.0, 30.0])
    }

    #[test]
    fn no_wire_runs_back_when_there_is_no_circle() {
        let links = [(5, 0), (0, 3), (5, 3), (3, 1), (4, 1), (2, 4)];
        let at = placed(&links, 6);
        for (from, to) in links {
            assert!(at[&from][0] + 100.0 < at[&to][0], "{from} to {to}: {at:?}");
        }
        let mut all: Vec<_> = at.values().map(|p| p.map(|v| v as i32)).collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 6, "none covers another");
    }

    #[test]
    fn a_column_stands_in_the_order_of_what_feeds_it() {
        // Straight across, but told in the wrong order.
        let at = placed(&[(0, 5), (1, 4), (2, 3)], 6);
        assert!(at[&5][1] < at[&4][1] && at[&4][1] < at[&3][1]);
    }

    #[test]
    fn a_circle_comes_to_an_end() {
        let at = placed(&[(0, 1), (1, 2), (2, 0)], 4);
        assert_eq!(at.len(), 4);
        assert!(at.values().all(|p| p.iter().all(|v| v.is_finite())));
    }
}
