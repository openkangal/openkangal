// SPDX-License-Identifier: AGPL-3.0-or-later
//! What products a STEP file has, told from its product entities alone
//! (docs/design/import.md, "Choosing before reading"): no shape is built, so
//! that a person can leave out what is not wanted before the long part.

use super::{items_below, parse, pd_name, product_definitions, shape_reps, Graph, Param};
use crate::import::ImportError;
use std::collections::{HashMap, HashSet};

/// The most rows an outline has; a file with more is read whole.
const MOST_ROWS: usize = 20_000;

/// A product of the file, below the one that holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// The entity of the product in the file. One used in several places has a
    /// row in each, with the same number.
    pub id: u64,
    pub name: String,
    /// 0: at the top.
    pub depth: usize,
    /// So many instances the product above it has.
    pub times: usize,
    /// So many solids, surfaces and sets of curves of its own.
    pub shapes: usize,
}

/// The product each NEXT_ASSEMBLY_USAGE_OCCURRENCE places, below the one that
/// holds it.
pub(super) fn children(g: &Graph) -> HashMap<u64, Vec<u64>> {
    let mut out: HashMap<u64, Vec<u64>> = HashMap::new();
    for n in g.all("NEXT_ASSEMBLY_USAGE_OCCURRENCE") {
        let r = (g.get(n)).and_then(|e| e.record("NEXT_ASSEMBLY_USAGE_OCCURRENCE"));
        let at = |i: usize| r?.params.get(i).and_then(Param::as_ref_id);
        if let (Some(above), Some(below)) = (at(3), at(4)) {
            out.entry(above).or_default().push(below);
        }
    }
    out
}

/// The products of the STEP file `bytes`, each above those it holds.
pub fn outline(bytes: &[u8]) -> Result<Vec<Listed>, ImportError> {
    let g = parse::parse(bytes)?;
    let below = children(&g);
    let held: HashSet<u64> = below.values().flatten().copied().collect();
    let mut shapes: HashMap<u64, usize> = HashMap::new();
    let all = product_definitions(&g);
    for &pd in &all {
        let items = shape_reps(&g, pd).into_iter();
        let mut items: Vec<u64> = items
            .flat_map(|rep| items_below(&g, rep))
            .map(|i| i.0)
            .collect();
        items.sort_unstable();
        items.dedup();
        shapes.insert(pd, items.len());
    }
    let mut out = Vec::new();
    // The last is taken first: a product comes before those it holds.
    let mut todo: Vec<(u64, usize, usize)> = all
        .iter()
        .rev()
        .filter(|pd| !held.contains(pd))
        .map(|&pd| (pd, 0, 1))
        .collect();
    while let Some((pd, depth, times)) = todo.pop() {
        // As when the file is read.
        if depth > 32 {
            let why = "the product structure has a cycle".to_owned();
            return Err(ImportError::new("err_step_bad_assembly", why));
        }
        if out.len() >= MOST_ROWS {
            let why = format!("it has more than {MOST_ROWS} products");
            return Err(ImportError::new("err_step_bad_assembly", why));
        }
        out.push(Listed {
            id: pd,
            name: pd_name(&g, pd).unwrap_or_else(|| format!("#{pd}")),
            depth,
            times,
            shapes: shapes.get(&pd).copied().unwrap_or(0),
        });
        let mut each: Vec<(u64, usize)> = Vec::new();
        for &child in below.get(&pd).into_iter().flatten() {
            match each.iter_mut().find(|(c, _)| *c == child) {
                Some((_, n)) => *n += 1,
                None => each.push((child, 1)),
            }
        }
        todo.extend(each.into_iter().rev().map(|(c, n)| (c, depth + 1, n)));
    }
    Ok(out)
}

/// The products that lead to one of `parts`, themselves among them.
pub(super) fn leading_to(g: &Graph, parts: impl Iterator<Item = u64>) -> HashSet<u64> {
    let mut above: HashMap<u64, Vec<u64>> = HashMap::new();
    for (parent, all) in children(g) {
        for child in all {
            above.entry(child).or_default().push(parent);
        }
    }
    let mut out = HashSet::new();
    let mut todo: Vec<u64> = parts.collect();
    while let Some(pd) = todo.pop() {
        if out.insert(pd) {
            todo.extend(above.get(&pd).into_iter().flatten());
        }
    }
    out
}
