// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which body of the older side stands for which of the newer
//! (docs/design/shape-compare.md, "Pairs").

use super::Body;

/// The rules, the surest first: two sides of one document share the ids, two
/// documents only names.
const RULES: [fn(&Body, &Body) -> bool; 3] = [
    // The same component, the same body of its part.
    |a, b| a.part == b.part && a.body == b.body && a.path == b.path,
    // Taken out and put in again under the same name.
    |a, b| a.part == b.part && a.body == b.body && a.name == b.name,
    |a, b| a.name == b.name,
];

/// Indices into the two sides; one without the other was taken away or added.
pub(super) type Pair = (Option<usize>, Option<usize>);

/// Every body once: the older ones in their order, then what was added.
pub(super) fn pairs(old: &[Body], new: &[Body]) -> Vec<Pair> {
    let mut mate: Vec<Option<usize>> = vec![None; old.len()];
    let mut taken = vec![false; new.len()];
    for rule in RULES {
        for (a, mate) in old.iter().zip(&mut mate) {
            if mate.is_some() {
                continue;
            }
            let found = (0..new.len()).find(|&j| !taken[j] && rule(a, &new[j]));
            if let Some(j) = found {
                taken[j] = true;
                *mate = Some(j);
            }
        }
    }
    // Two parts of one body each are meant to be compared, whatever the
    // bodies are called.
    let lone = |all: &[Body]| all.len() == 1 && all[0].path.is_empty();
    if lone(old) && lone(new) && mate[0].is_none() {
        mate[0] = Some(0);
        taken[0] = true;
    }
    let paired = mate.iter().enumerate().map(|(i, j)| (Some(i), *j));
    let added = (0..new.len()).filter(|&j| !taken[j]);
    paired.chain(added.map(|j| (None, Some(j)))).collect()
}
