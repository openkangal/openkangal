// SPDX-License-Identifier: AGPL-3.0-or-later
//! The order in which things that read each other are worked out, and the
//! circles that have none (docs/design/values.md). Things are numbers here,
//! in the order of their place in the tree; `reads[n]` is what `n` reads.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

/// Each after all it reads, equal ones by their place, so that the order is
/// the same on every machine (Kahn); and what is left over: the circles and
/// everything behind them, by place.
pub(crate) fn work_order(reads: &[Vec<usize>]) -> (Vec<usize>, Vec<usize>) {
    let n = reads.len();
    let mut need = vec![0usize; n];
    let mut readers: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, own) in reads.iter().enumerate() {
        for &r in own {
            readers[r].push(i);
            need[i] += 1;
        }
    }
    let ready = (0..n).filter(|&i| need[i] == 0).map(Reverse);
    let mut ready: BinaryHeap<Reverse<usize>> = ready.collect();
    let mut order = Vec::with_capacity(n);
    while let Some(Reverse(i)) = ready.pop() {
        order.push(i);
        for &m in &readers[i] {
            need[m] -= 1;
            if need[m] == 0 {
                ready.push(Reverse(m));
            }
        }
    }
    let left = (0..n).filter(|&i| need[i] > 0).collect();
    (order, left)
}

/// The groups in which everything reads everything else, at once or through
/// others, out of what is `left` (Tarjan's method, without recursion).
pub(crate) fn knots(reads: &[Vec<usize>], left: &[usize]) -> Vec<Vec<usize>> {
    const NEW: usize = usize::MAX;
    let n = reads.len();
    let mut among = vec![false; n];
    left.iter().for_each(|&i| among[i] = true);
    let (mut number, mut low) = (vec![NEW; n], vec![0usize; n]);
    let mut stacked = vec![false; n];
    let (mut stack, mut out, mut count) = (Vec::new(), Vec::new(), 0);
    for &start in left {
        if number[start] != NEW {
            continue;
        }
        // Each open thing with how many of its reads were followed.
        let mut open: Vec<(usize, usize)> = vec![(start, 0)];
        while let Some(&mut (i, ref mut at)) = open.last_mut() {
            if number[i] == NEW {
                number[i] = count;
                low[i] = count;
                count += 1;
                stack.push(i);
                stacked[i] = true;
            }
            if let Some(&r) = reads[i].get(*at) {
                *at += 1;
                if !among[r] {
                    continue;
                }
                if number[r] == NEW {
                    open.push((r, 0));
                } else if stacked[r] {
                    low[i] = low[i].min(number[r]);
                }
                continue;
            }
            open.pop();
            if let Some(&(father, _)) = open.last() {
                low[father] = low[father].min(low[i]);
            }
            if low[i] != number[i] {
                continue;
            }
            let mut group = Vec::new();
            while let Some(m) = stack.pop() {
                stacked[m] = false;
                group.push(m);
                if m == i {
                    break;
                }
            }
            if group.len() > 1 || reads[i].contains(&i) {
                group.sort_unstable();
                out.push(group);
            }
        }
    }
    out.sort();
    out
}

/// The shortest way from `from` along what each reads to one of `to`: both
/// ends are in it. `from` itself counts only when the way comes back to it.
pub(crate) fn way(reads: &[Vec<usize>], from: usize, to: &[usize]) -> Option<Vec<usize>> {
    let mut came: Vec<Option<usize>> = vec![None; reads.len()];
    let mut open = VecDeque::from([from]);
    while let Some(i) = open.pop_front() {
        for &r in &reads[i] {
            if to.contains(&r) {
                let mut out = vec![r, i];
                let mut at = i;
                while at != from {
                    let Some(before) = came[at] else { break };
                    out.push(before);
                    at = before;
                }
                out.reverse();
                return Some(out);
            }
            if r != from && came[r].is_none() {
                came[r] = Some(i);
                open.push_back(r);
            }
        }
    }
    None
}

/// The shortest way round from `from` back to it, `from` first and only once.
pub(crate) fn way_round(reads: &[Vec<usize>], from: usize) -> Option<Vec<usize>> {
    let mut out = way(reads, from, &[from])?;
    out.pop();
    Some(out)
}

/// All that `from` reads, at once or through others, and `from` itself.
pub(crate) fn reach(reads: &[Vec<usize>], from: usize) -> Vec<bool> {
    let mut seen = vec![false; reads.len()];
    let mut open = vec![from];
    while let Some(i) = open.pop() {
        if !std::mem::replace(&mut seen[i], true) {
            open.extend(reads[i].iter().copied().filter(|&r| !seen[r]));
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clearance, Pad.1, Pad.2, Gap (a measure of both pads), Cover.Length,
    /// Cover.
    fn cover() -> Vec<Vec<usize>> {
        vec![vec![], vec![], vec![1], vec![1, 2], vec![0, 3], vec![2, 4]]
    }

    #[test]
    fn a_measure_between_two_features_is_worked_out_in_its_place() {
        let (order, left) = work_order(&cover());
        assert_eq!(order, [0, 1, 2, 3, 4, 5]);
        assert!(left.is_empty());
        assert!(knots(&cover(), &left).is_empty());
    }

    #[test]
    fn a_circle_is_told_from_what_hangs_behind_it() {
        // Pad.1.Length (6) = Cover.Length, and a rib (7) behind the cover.
        let mut reads = cover();
        reads[1].push(6);
        reads.push(vec![4]);
        reads.push(vec![5]);
        let (order, left) = work_order(&reads);
        assert_eq!(order, [0]);
        assert_eq!(left.len(), 7);
        assert_eq!(knots(&reads, &left), [vec![1, 2, 3, 4, 6]]);
        // Pad.1.Length reads Cover.Length reads Gap reads Pad.1 reads it.
        assert_eq!(way_round(&reads, 6), Some(vec![6, 4, 3, 1]));
        assert_eq!(way_round(&reads, 5), None, "the cover is only behind it");
        assert_eq!(way(&reads, 7, &[1, 2, 3, 4, 6]), Some(vec![7, 5, 2]));
    }

    #[test]
    fn one_that_reads_itself_is_a_circle() {
        let reads = [vec![0], vec![0]];
        assert_eq!(work_order(&reads), (vec![], vec![0, 1]));
        assert_eq!(knots(&reads, &[0, 1]), [vec![0]]);
        assert_eq!(way_round(&reads, 0), Some(vec![0]));
        assert_eq!(reach(&reads, 1), [true, true]);
    }
}
