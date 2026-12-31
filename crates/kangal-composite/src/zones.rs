// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies from zones: areas with laminates of their own become plies that run
//! through as many of them as they can.

use crate::stack::{Layer, Stack};
use serde::{Deserialize, Serialize};

/// A ply and the zones it lies in.
#[derive(Clone, Debug, PartialEq)]
pub struct ZonePly {
    pub layer: Layer,
    /// Numbers of the zones, rising.
    pub zones: Vec<usize>,
}

/// One order of plies, from the tool up, in which every zone finds its own
/// laminate when only the plies that lie in it are read. Outer layers are
/// matched first, so what ends between two zones ends inside.
pub fn plies_from_zones(zones: &[Stack]) -> Vec<ZonePly> {
    let mut order: Vec<usize> = (0..zones.len()).collect();
    order.sort_by_key(|n| std::cmp::Reverse(zones[*n].layers.len()));
    let mut out: Vec<ZonePly> = Vec::new();
    for zone in order {
        out = merged(out, &zones[zone].layers, zone);
    }
    for ply in &mut out {
        ply.zones.sort_unstable();
    }
    out
}

/// Puts one more laminate into the order, with as few new plies as possible.
fn merged(plies: Vec<ZonePly>, layers: &[Layer], zone: usize) -> Vec<ZonePly> {
    let same = |i: usize, j: usize| plies[i].layer.same(&layers[j]);
    let most = plies.len().min(layers.len());
    let below = (0..most).take_while(|&n| same(n, n)).count();
    let (p, l) = (plies.len(), layers.len());
    let above = (0..most - below)
        .take_while(|&n| same(p - 1 - n, l - 1 - n))
        .count();
    let (p_end, l_end) = (p - above, l - above);
    // common[i][j]: plies shared by what lies from i and j up.
    let (rows, cols) = (p_end - below, l_end - below);
    let mut common = vec![vec![0usize; cols + 1]; rows + 1];
    for i in (0..rows).rev() {
        for j in (0..cols).rev() {
            common[i][j] = if same(below + i, below + j) {
                1 + common[i + 1][j + 1]
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }
    let mut takes: Vec<(Option<usize>, Option<usize>)> =
        (0..below).map(|n| (Some(n), Some(n))).collect();
    let (mut i, mut j) = (0, 0);
    while i < rows || j < cols {
        if i < rows && j < cols && same(below + i, below + j) {
            takes.push((Some(below + i), Some(below + j)));
            i += 1;
            j += 1;
        } else if j == cols || (i < rows && common[i + 1][j] >= common[i][j + 1]) {
            takes.push((Some(below + i), None));
            i += 1;
        } else {
            takes.push((None, Some(below + j)));
            j += 1;
        }
    }
    takes.extend((0..above).map(|n| (Some(p_end + n), Some(l_end + n))));
    takes
        .into_iter()
        .map(|(old, new)| {
            let mut ply = match old {
                Some(n) => plies[n].clone(),
                None => ZonePly {
                    layer: layers[new.expect("one of both")],
                    zones: Vec::new(),
                },
            };
            if new.is_some() {
                ply.zones.push(zone);
            }
            ply
        })
        .collect()
}

/// Which plies end first between two zones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// Those nearest to the middle: the outer ones cover all ends.
    #[default]
    Inner,
    /// Those farthest from the middle.
    Outer,
    /// In turn from the middle down and from the top in, so that two that end
    /// one after the other are no neighbours.
    Alternating,
}

/// [`steps`] in any order. `paired`: two plies end in one place, those at the
/// same height from both sides, or two in turn when they alternate.
pub fn steps_in(
    plies: &[ZonePly],
    thick: usize,
    thin: usize,
    order: Ending,
    paired: bool,
) -> Vec<Option<usize>> {
    let inner = steps(plies, thick, thin, paired);
    let count = inner.iter().flatten().max().map_or(0, |m| m + 1);
    match order {
        Ending::Inner => inner,
        Ending::Outer => (inner.into_iter())
            .map(|s| s.map(|s| count - 1 - s))
            .collect(),
        Ending::Alternating => {
            let inside: Vec<usize> = (0..plies.len())
                .filter(|&n| plies[n].zones.contains(&thick))
                .collect();
            let ends = |n: &&usize| !plies[**n].zones.contains(&thin);
            let half = inside.len() / 2;
            let mut below = inside[..half].iter().rev().filter(ends);
            let mut above = inside[half..].iter().rev().filter(ends);
            let mut out = vec![None; plies.len()];
            let mut n = 0;
            loop {
                let pair = [below.next(), above.next()];
                if pair == [None, None] {
                    return out;
                }
                for ply in pair.into_iter().flatten() {
                    out[*ply] = Some(if paired { n / 2 } else { n });
                    n += 1;
                }
            }
        }
    }
}

/// How far from the edge of the thicker zone each ply ends that does not go on
/// into the thinner one, as steps counted from 0. Plies at the same height from
/// both sides end together (`paired`, for symmetric laminates); the ones nearest
/// to the middle end first, so the outer ones cover them.
pub fn steps(plies: &[ZonePly], thick: usize, thin: usize, paired: bool) -> Vec<Option<usize>> {
    let inside: Vec<usize> = (0..plies.len())
        .filter(|&n| plies[n].zones.contains(&thick))
        .collect();
    // Twice the distance from the middle, in layers.
    let from_middle = |k: usize| (2 * k + 1).abs_diff(inside.len());
    let mut ending: Vec<(usize, usize)> = inside
        .iter()
        .enumerate()
        .filter(|(_, n)| !plies[**n].zones.contains(&thin))
        .map(|(k, n)| (from_middle(k), *n))
        .collect();
    ending.sort_unstable();
    let mut out = vec![None; plies.len()];
    let mut step = 0;
    for (k, (distance, ply)) in ending.iter().enumerate() {
        let partner = k > 0 && ending[k - 1].0 == *distance;
        if k > 0 && !(paired && partner) {
            step += 1;
        }
        out[*ply] = Some(step);
    }
    out
}
