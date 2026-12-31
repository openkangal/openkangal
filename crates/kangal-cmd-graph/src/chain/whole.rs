// SPDX-License-Identifier: AGPL-3.0-or-later
//! All studies of an analysis as blocks, wired as the analysis links them:
//! its Study Map as a chain.

use super::ports::{inputs, Takes};
use super::study_block::block_id;
use crate::analysis::{Analysis, ItemId, Study};
use crate::builder::{Builder, COLUMN, ROW};
use crate::design_loop::{StudyRef, STUDY};
use crate::graph_source::Named;
use kangal_artisan::{NodeId, Value};
use std::collections::BTreeMap;

pub(crate) fn add(b: &mut Builder, named: &Named) -> Result<(), String> {
    let a = named.document.analysis().ok_or("it is no analysis")?;
    let top = b.below();
    let mut rows: BTreeMap<usize, usize> = BTreeMap::new();
    let mut blocks: BTreeMap<ItemId, NodeId> = BTreeMap::new();
    for s in &a.studies {
        let column = depth(a, s, a.studies.len());
        let row = rows.entry(column).or_default();
        let at = [COLUMN * column as f32, top + ROW * *row as f32];
        *row += 1;
        let node = b.add(&block_id(s.kind), at)?;
        let of = StudyRef {
            document: named.id().to_owned(),
            study: s.id,
        };
        b.option(node, STUDY, Value::Text(of.to_string()))?;
        blocks.insert(s.id, node);
    }
    for s in &a.studies {
        // One wire brings a result to every bearing of the study it is for.
        let mut wired: Vec<(ItemId, &str)> = Vec::new();
        for i in &s.inputs {
            if wired.contains(&(i.from, i.what.as_str())) {
                continue;
            }
            wired.push((i.from, i.what.as_str()));
            let (Some(from), Some(to)) = (blocks.get(&i.from), blocks.get(&s.id)) else {
                continue;
            };
            let into = inputs(s.kind).into_iter();
            let mut feeds = into.filter_map(|p| match p.role {
                Takes::Feed(f) => Some(f),
                _ => None,
            });
            if let Some(f) = feeds.find(|f| f.what == i.what) {
                b.wire((*from, f.carries()), (*to, f.what))?;
            }
        }
    }
    Ok(())
}

/// How many studies one after the other lead to `s`; at most `left`, should
/// they ever go round.
fn depth(a: &Analysis, s: &Study, left: usize) -> usize {
    if left == 0 {
        return 0;
    }
    let from = s.inputs.iter().filter_map(|i| a.study(i.from));
    from.map(|f| 1 + depth(a, f, left - 1)).max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Input, StudyKind, SOLUTION};

    #[test]
    fn a_study_stands_behind_what_it_takes() {
        let mut a = Analysis::with_static_case();
        let mesh = a.meshes[0].id;
        let first = a.studies[0].id;
        let second = a.add_study(StudyKind::Combined, mesh, None);
        let input = Input::new(first, SOLUTION);
        a.study_mut(second).unwrap().inputs.push(input);
        let of = |id| depth(&a, a.study(id).unwrap(), 9);
        assert_eq!((of(first), of(second)), (0, 1));
    }
}
