// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of a body a fill leaves solid, and the wall that leaves the share
//! asked for (docs/design/implicit-core.md, "Fills by a rule").
//!
//! Both are counted at places spread evenly. For the wall no search is
//! needed: with the distance to the middle of the nearest wall at every place,
//! in order, the one at the share asked for is half the wall.

use super::infill::{Is, WALLS_LEAF};
use super::rule::SHARE;
use super::{
    derived, document, fill, input, json, leaf_name, raw, Generator, Grade, ImplicitBody, Value,
};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use glam::DVec3;
use kangal_implicit::infill::spread;
use kangal_implicit::{PointEval, Tape};
use std::sync::{Arc, Mutex};

/// How much of a body a fill leaves, counted at places spread evenly.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Share {
    /// Of the whole body, 0 to 1.
    pub part: f64,
    /// Of what lies under the skins; none when they leave nothing.
    pub inside: Option<f64>,
}

/// Places looked at, and in one go.
const PLACES: usize = 60_000;
const ROW: usize = 2_000;
/// Fewer places than this in the room say nothing about its share.
const LEAST: usize = 200;
/// Laid on a distance so that it stays over that of the body, which gives the
/// expression its box.
const LIFT: f64 = 1e6;
/// A wall of no thickness, mm.
const NONE: f64 = 1e-9;

type Bodies<'a> = &'a dyn Fn(FeatureId) -> Option<Arc<Body>>;

impl ImplicitBody {
    /// The parameters that hold the wall, or the radius, over the part.
    fn sizes(&self) -> Vec<String> {
        let first = self.first_name();
        let mut names = vec![first.to_string()];
        match self.grading.thickness {
            Grade::Linear => names.push(format!("{first}End")),
            Grade::Faces => names.push(format!("{first}Far")),
            Grade::Constant | Grade::Stored => {}
        }
        names
    }

    /// The feature with the expression `nodes`.
    fn with_nodes(&self, nodes: Vec<Value>) -> ImplicitBody {
        ImplicitBody {
            generator: Generator::Graph,
            graph: document(nodes),
            ..self.clone()
        }
    }

    /// The nodes of what a fill adds to its cells: skins and what is kept
    /// solid.
    fn beside_cells(&self) -> Vec<Value> {
        let leaf = |name: String| json!({"op": "leaf@1", "name": name});
        let nothing = json!({"op": "const@1", "value": LIFT});
        let Some(pattern) = self.infill_pattern() else {
            let skin = self.rule("Skin") > 0.0;
            return fill(vec![leaf(leaf_name(0)), nothing], skin, &self.keep_out);
        };
        // The leaf of the walls is named and not used: it stands for the
        // outline a skin may read.
        let walls = leaf(format!("{WALLS_LEAF}{}", pattern.name()));
        let mut nodes = fill(
            vec![leaf(leaf_name(0)), walls, nothing],
            false,
            &self.keep_out,
        );
        for skin in self.skin_nodes(&mut nodes) {
            let last = nodes.len() - 1;
            nodes.push(json!({"op": "union@1", "a": last, "b": skin}));
        }
        nodes
    }
}

/// `data` as its expression is made: written from its parameters, which a
/// formula may have set, and with the wall that leaves the share asked for.
/// None when nothing asks for it.
pub(super) fn settled(
    doc: &Document,
    out: &Build,
    data: &ImplicitBody,
    body: Bodies,
) -> Result<Option<ImplicitBody>, Failure> {
    if !data.is_ruled() && data.infill_pattern().is_none() {
        return Ok(None);
    }
    let mut own = data.clone();
    if data.is_fill() && data.rule(SHARE) > 0.0 {
        let by = factor(doc, out, data, body)?;
        for name in data.sizes() {
            let v = data.rule(&name);
            own.set_param(&name, v * by);
        }
        own.set_param(SHARE, 0.0);
    }
    own.regenerate();
    Ok(Some(own))
}

/// What the factor was found for.
struct Last {
    of: Vec<Is>,
    line: [f64; 7],
    data: ImplicitBody,
    factor: f64,
}

static LAST: Mutex<Vec<Last>> = Mutex::new(Vec::new());
const REMEMBERED: usize = 4;

/// By how much the walls of `data` must grow for the share it asks for.
fn factor(doc: &Document, out: &Build, data: &ImplicitBody, body: Bodies) -> Result<f64, Failure> {
    let goal = data.rule(SHARE) / 100.0;
    let sizes: Vec<f64> = data.sizes().iter().map(|n| data.rule(n)).collect();
    let largest = sizes.iter().copied().fold(0.0, f64::max);
    if !(goal < 1.0 && sizes.iter().all(|v| v.is_finite() && *v > 0.0)) {
        return Err("err_gt_rule_values".into());
    }
    if data.grading.thickness == Grade::Stored {
        return Err("err_gt_share_stored".into());
    }
    let first = *data.inputs.first().ok_or("err_gt_missing")?;
    let from = input(doc, out, body, 0, first, false)?;
    let line = derived(doc, out, data, Some(&from))?;
    let mut of = vec![Is::of(&from)?];
    for id in &data.keep_out.bodies {
        of.push(Is::held(&body(*id).ok_or("err_ref_missing")?));
    }
    let same = |l: &&Last| {
        l.line == line
            && l.data == *data
            && l.of.len() == of.len()
            && l.of.iter().zip(&of).all(|(a, b)| a.same(b))
    };
    if let Ok(last) = LAST.lock() {
        if let Some(l) = last.iter().find(same) {
            return Ok(l.factor);
        }
    }
    let mut found = ratios(doc, out, data, body)?;
    if kangal_kernel::interrupt::stopped() {
        return Err(raw("err_gt_mesh", "stopped"));
    }
    if found.len() < LEAST {
        return Err("err_gt_share_room".into());
    }
    found.sort_by(f64::total_cmp);
    let all = found.len() as f64;
    let by = found[((goal * all) as usize).min(found.len() - 1)];
    // Past half a cell the walls meet, and struts past a quarter.
    let cell = match (data.grading.cell, data.param("CellEnd")) {
        (Grade::Linear, Some(end)) => end.min(data.rule("Cell")),
        _ => data.rule("Cell"),
    };
    let widest = match data.generator {
        Generator::LatticeFill(_) => 0.24 * cell,
        _ => 0.5 * cell,
    };
    let most = found.partition_point(|v| *v < widest / largest) as f64 / all;
    let least = found.partition_point(|v| *v <= 0.0) as f64 / all;
    let told =
        |word: &str, share: f64| raw("err_gt_share", format!("{word} {:.0} %", 100.0 * share));
    if goal > most {
        return Err(told("at most", most));
    }
    if by <= 0.0 {
        return Err(told("more than", least));
    }
    if let Ok(mut last) = LAST.lock() {
        last.truncate(REMEMBERED - 1);
        last.insert(
            0,
            Last {
                of,
                line,
                data: data.clone(),
                factor: by,
            },
        );
    }
    Ok(by)
}

/// At each place in the room of the cells: how much its wall must grow to
/// reach it.
fn ratios(
    doc: &Document,
    out: &Build,
    data: &ImplicitBody,
    body: Bodies,
) -> Result<Vec<f64>, Failure> {
    let tape = |of: &ImplicitBody, nodes: Vec<Value>| {
        let own = of.with_nodes(nodes);
        let (graph, root, bounds) = super::expression(doc, out, &own, body)?;
        let tape = Tape::new(&graph, root).map_err(|e| raw("err_gt_graph", e.to_string()))?;
        Ok::<_, Failure>((tape, bounds))
    };
    // Bound by the body, under which its value never falls.
    let lifted = |mut nodes: Vec<Value>| {
        let last = nodes.len() - 1;
        nodes.push(json!({"op": "const@1", "value": LIFT}));
        nodes.push(json!({"op": "add@1", "a": last, "b": last + 1}));
        nodes.push(json!({"op": "intersection@1", "a": last + 2, "b": 0}));
        nodes
    };
    let mut thin = data.clone();
    for name in data.sizes() {
        thin.set_param(&name, NONE);
    }
    let (middle, (lo, hi)) = tape(&thin, lifted(thin.cells().ok_or("err_gt_rule_values")?))?;
    let mut sizes = vec![json!({"op": "leaf@1", "name": leaf_name(0)})];
    let at = data.graded(&mut sizes, data.first_name());
    debug_assert_eq!(at, sizes.len() - 1);
    let (sizes, _) = tape(data, lifted(sizes))?;
    let (plain, _) = tape(data, vec![json!({"op": "leaf@1", "name": leaf_name(0)})])?;
    let (beside, _) = tape(data, data.beside_cells())?;
    let part = match data.generator {
        Generator::LatticeFill(_) => 1.0,
        _ => 0.5,
    };
    let rows = kangal_kernel::parallel::map(PLACES.div_ceil(ROW), |row| {
        let mut eval = PointEval::new();
        let mut found = Vec::new();
        for i in row * ROW..(row + 1) * ROW {
            let at: DVec3 = lo + (hi - lo) * spread(i);
            if eval.eval(&plain, at) < 0.0 && eval.eval(&beside, at) >= 0.0 {
                let far = eval.eval(&middle, at) - LIFT;
                let size = eval.eval(&sizes, at) - LIFT;
                found.push(far / (part * size));
            }
        }
        found
    });
    Ok(rows.into_iter().flatten().collect())
}

/// The share of the body that `data`, a fill, leaves solid.
pub fn fill_share(doc: &Document, out: &Build, data: &ImplicitBody, body: Bodies) -> Option<Share> {
    let own = settled(doc, out, data, body).ok()?;
    let data = own.as_ref().unwrap_or(data);
    if !data.is_fill() && data.infill_pattern().is_none() {
        return None;
    }
    let tape = |data: &ImplicitBody| {
        let (graph, root, bounds) = super::expression(doc, out, data, body).ok()?;
        Some((Tape::new(&graph, root).ok()?, bounds))
    };
    let (whole, _) = tape(data)?;
    let leaf = json!({"op": "leaf@1", "name": leaf_name(0)});
    let (plain, (lo, hi)) = tape(&data.with_nodes(vec![leaf]))?;
    let (beside, _) = tape(&data.with_nodes(data.beside_cells()))?;
    let counts = kangal_kernel::parallel::map(PLACES.div_ceil(ROW), |row| {
        let mut eval = PointEval::new();
        let mut n = [0usize; 4];
        for i in row * ROW..(row + 1) * ROW {
            let at = lo + (hi - lo) * spread(i);
            if eval.eval(&plain, at) >= 0.0 {
                continue;
            }
            let solid = eval.eval(&whole, at) < 0.0;
            n[0] += 1;
            n[1] += usize::from(solid);
            if eval.eval(&beside, at) >= 0.0 {
                n[2] += 1;
                n[3] += usize::from(solid);
            }
        }
        n
    });
    let n = counts
        .iter()
        .fold([0usize; 4], |a, b| [0, 1, 2, 3].map(|k| a[k] + b[k]));
    let share = |k: usize| (n[k] > 0).then(|| n[k + 1] as f64 / n[k] as f64);
    Some(Share {
        part: share(0)?,
        inside: share(2),
    })
}
