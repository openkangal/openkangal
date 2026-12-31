// SPDX-License-Identifier: AGPL-3.0-or-later
//! The places the verdict of a fatigue study goes by: its Judged Faces, or
//! all when it has none (docs/design/study-kinds.md, "Fatigue").

use super::{Fed, Job};
use crate::analysis::{Item, Load, JUDGED_FACES};
use crate::analysis_case::faces;
use glam::DVec3;
use kangal_analysis::AnalysisError;
use std::collections::{HashMap, HashSet};

fn why(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}

/// Which nodes of `fed` are judged; `None`: all of them.
pub(super) fn judged(job: &Job, fed: &Fed) -> Result<Option<Vec<bool>>, AnalysisError> {
    let items: Vec<&Item<Load>> = (job.study.loads.iter())
        .filter(|l| l.what.is_form(JUDGED_FACES.id))
        .collect();
    if items.is_empty() {
        return Ok(None);
    }
    let count = fed.fields.skin.nodes.len();
    let (mut only, mut without) = (None, vec![false; count]);
    for item in items {
        let Load::Form(form) = item.what else {
            continue;
        };
        let near = around(
            &fed.fields.skin.nodes,
            &nodes_on(job, fed, item)?,
            form.settings.get("around"),
        );
        let into = match form.settings.chosen("how") {
            "without" => &mut without,
            _ => only.get_or_insert_with(|| vec![false; count]),
        };
        for (i, is) in into.iter_mut().zip(near) {
            *i |= is;
        }
    }
    let all = only.unwrap_or_else(|| vec![true; count]);
    let out: Vec<bool> = all.iter().zip(&without).map(|(a, w)| *a && !w).collect();
    match out.contains(&true) {
        true => Ok(Some(out)),
        false => Err(why("the Judged Faces leave no place to judge")),
    }
}

/// The nodes on the faces of `item`.
fn nodes_on(job: &Job, fed: &Fed, item: &Item<Load>) -> Result<Vec<usize>, AnalysisError> {
    let on = job.a.with_groups(&item.supports, &item.groups);
    let skin = &fed.fields.skin;
    if skin.faces.len() != skin.triangles.len() {
        return Err(why(
            "the case with the stresses does not say which face a place is on: compute it again",
        ));
    }
    let mut out = HashSet::new();
    for body in job.bodies()? {
        let own = match body.id {
            None => 0..skin.triangles.len(),
            Some(id) => match fed.solution.bodies.iter().find(|b| b.body == id) {
                Some(b) => b.skin[0]..b.skin[1],
                None => continue,
            },
        };
        let on = faces(body.solid, &on);
        for t in own {
            if on.contains(&(skin.faces[t] as usize)) {
                out.extend(skin.triangles[t].map(|n| n as usize));
            }
        }
    }
    match out.is_empty() {
        true => Err(why(format!(
            "{} is on no face of the bodies the stresses were computed on",
            item.name
        ))),
        false => Ok(out.into_iter().collect()),
    }
}

/// Is each of `nodes` one of `these`, or no further than `reach` from one?
fn around(nodes: &[DVec3], these: &[usize], reach: f64) -> Vec<bool> {
    let mut out = vec![false; nodes.len()];
    for &i in these {
        out[i] = true;
    }
    if reach <= 0.0 {
        return out;
    }
    let cell = |p: DVec3| (p / reach).floor().to_array().map(|v| v as i64);
    let mut cells: HashMap<[i64; 3], Vec<DVec3>> = HashMap::new();
    for &i in these {
        cells.entry(cell(nodes[i])).or_default().push(nodes[i]);
    }
    let is_near = |p: DVec3| {
        let [x, y, z] = cell(p);
        (0..27).any(|k| {
            let at = [x + k / 9 - 1, y + k / 3 % 3 - 1, z + k % 3 - 1];
            let own = cells.get(&at);
            own.is_some_and(|own| own.iter().any(|q| q.distance(p) <= reach))
        })
    };
    for (near, p) in out.iter_mut().zip(nodes) {
        *near = *near || is_near(*p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_around_a_face_are_found_across_cells() {
        let nodes: Vec<DVec3> = (-10..=10)
            .map(|i| DVec3::new(0.5 * f64::from(i), 0.0, 0.0))
            .collect();
        let count = |reach| around(&nodes, &[10], reach).iter().filter(|n| **n).count();
        assert_eq!(count(0.0), 1);
        assert_eq!(count(1.0), 5);
        assert_eq!(count(1.4), 5);
        assert_eq!(count(100.0), 21);
    }
}
