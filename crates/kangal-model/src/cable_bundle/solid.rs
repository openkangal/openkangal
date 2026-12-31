// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solid of a bundle: round bars along its lines. Runs of one thickness
//! that pass a point go through it in one sweep; where others meet a ball
//! closes the joint, as tape does.

use super::worked::{worked, Worked};
use super::CableBundle;
use crate::body::{self, Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{BarSection, Document, FeatureId};
use crate::naming::{FaceName, Role};
use crate::rib::section;
use crate::sketch::ElementId;
use glam::DVec3;
use kangal_kernel::boolean::Operation;
use kangal_kernel::bspline::BsplineCurve;
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::make_sphere;
use kangal_kernel::rib::{sweep, CenterCurve, Control, PathSeg, SweepSpec, SweepTag};
use std::sync::Arc;

/// The ball where runs meet over the thickest of them: their ends lie in it.
const KNOT: f64 = 1.2;
/// A line bent to more than this is straight, mm.
const STRAIGHT: f64 = 1e9;
/// The thickness is no thicker than this part of the bend, or the bar would
/// run into itself.
const FOLDED: f64 = 0.98;

/// The solid the feature adds to its body; what is wrong with the bundle goes
/// into `note`.
pub fn tool(
    doc: &Document,
    built: &Build,
    data: &CableBundle,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let worked = worked(doc, built, data, feature, input)?;
    let body = made(doc, data, &worked, feature)?;
    if note.is_none() {
        *note = worked.warning();
    }
    Ok(body)
}

fn failed(key: &'static str, what: &str) -> Failure {
    Failure {
        key,
        detail: Some(Detail::raw(what)),
    }
}

/// The solid of a bundle that is worked out.
pub fn made(
    doc: &Document,
    data: &CableBundle,
    worked: &Worked,
    feature: Option<FeatureId>,
) -> Result<Body, Failure> {
    let me = feature.unwrap_or(FeatureId(0));
    for run in &worked.runs {
        if run.diameter > 2.0 * FOLDED * run.least.0 {
            return Err(failed("err_cable_folded", &run.name));
        }
    }
    let mut parts = Vec::new();
    for (p, (at, runs)) in worked.points.iter().enumerate() {
        if runs.len() < 2 || through(worked, p) {
            continue;
        }
        let largest = runs.iter().map(|r| worked.runs[*r].diameter);
        let radius = 0.5 * KNOT * largest.reduce(f64::max).unwrap_or(0.0);
        let frame = Frame {
            origin: *at,
            ..Frame::WORLD
        };
        let name = &data.points[p].name;
        let ball = make_sphere(&frame, radius).map_err(|_| failed("err_cable_shape", name))?;
        let face = FaceName::new(me, Role::OtherSide, ElementId(data.points[p].id), 0);
        parts.push(Body::new(ball, vec![face]));
    }
    for chain in chains(worked) {
        parts.push(bar(data, worked, &chain, me)?);
    }
    let mut parts = parts.into_iter();
    let mut whole = parts.next().ok_or("err_cable_no_run")?;
    for part in parts {
        let both = body::combine(doc, Operation::Unite, &whole, &part)?;
        whole = both.ok_or("err_bool_result")?;
    }
    Ok(whole)
}

/// Do two runs go through point `p` in one direction?
fn through(worked: &Worked, p: usize) -> bool {
    let &[a, b] = worked.points[p].1.as_slice() else {
        return false;
    };
    let held = |r: usize| {
        let run = &worked.runs[r];
        run.along[usize::from(run.ends[0] != p)].is_some()
    };
    held(a) && held(b)
}

/// Do they go through it as one bar?
fn joined(worked: &Worked, p: usize) -> bool {
    let runs = &worked.points[p].1;
    through(worked, p) && {
        let [a, b] = [runs[0], runs[1]].map(|r| worked.runs[r].diameter);
        (a - b).abs() <= 1e-9 * a
    }
}

/// Runs one after the other, and whether each is gone through backwards.
type Chain = Vec<(usize, bool)>;

/// The runs that are swept in one go. A ring is cut in two.
pub(super) fn chains(worked: &Worked) -> Vec<Chain> {
    let mut used = vec![false; worked.runs.len()];
    let mut out: Vec<Chain> = Vec::new();
    // From the ends first; what is left then are rings.
    for ring in [false, true] {
        for first in 0..worked.runs.len() {
            let ends = worked.runs[first].ends;
            let open = [0, 1].into_iter().find(|k| !joined(worked, ends[*k]));
            let start = open.or(ring.then_some(0));
            let Some(start) = start.filter(|_| !used[first]) else {
                continue;
            };
            let mut chain = vec![(first, start == 1)];
            used[first] = true;
            let mut at = ends[1 - start];
            while joined(worked, at) {
                let next = worked.points[at].1.iter().find(|r| !used[**r]);
                let Some(&next) = next else { break };
                used[next] = true;
                let [a, b] = worked.runs[next].ends;
                chain.push((next, b == at));
                at = if a == at { b } else { a };
            }
            if ring && chain.len() > 1 {
                let rest = chain.split_off(chain.len() / 2);
                out.push(rest);
            }
            out.push(chain);
        }
    }
    out
}

/// A round bar along `chain`.
fn bar(data: &CableBundle, worked: &Worked, chain: &Chain, me: FeatureId) -> Result<Body, Failure> {
    let first = &worked.runs[chain[0].0];
    let refused = || failed("err_cable_shape", &first.name);
    // The run every piece belongs to.
    let (mut segs, mut of) = (Vec::new(), Vec::new());
    for &(r, backwards) in chain {
        for seg in pieces(worked, r, backwards).ok_or_else(refused)? {
            segs.push(seg);
            of.push(data.runs[r].id);
        }
    }
    let path = CenterCurve {
        segs,
        closed: false,
    };
    let (at, way) = path.segs[0].start();
    let (regions, _) = section::outline(&BarSection::Round {
        outer: first.diameter,
        inner: 0.0,
    })?;
    let plane = section::plane(at, way, 0.0);
    let spec = SweepSpec::new(Control::KeepAngle);
    let swept = sweep(&plane, &regions, &path, &spec).map_err(|_| refused())?;
    let last = of.len() - 1;
    let name = |tag: &SweepTag| {
        let (role, k) = match tag {
            SweepTag::Side { segment, .. } => (Role::Side, *segment),
            SweepTag::StartCap { .. } => (Role::StartCap, 0),
            SweepTag::EndCap { .. } => (Role::EndCap, last),
        };
        FaceName::new(me, role, ElementId(of[k.min(last)]), 0)
    };
    let mut faces: Vec<FaceName> = swept.tags.iter().map(name).collect();
    body::number_pieces(&swept.solid, &mut faces);
    Ok(Body::new(swept.solid, faces))
}

/// The curves of a run: its line between its straight pieces.
fn pieces(worked: &Worked, r: usize, backwards: bool) -> Option<Vec<PathSeg>> {
    let run = &worked.runs[r];
    let mut points = run.line.points.clone();
    let mut along = run.along;
    let mut ends = run.ends.map(|p| worked.points[p].0);
    if backwards {
        points.reverse();
        ends.reverse();
        along = [along[1].map(|d| -d), along[0].map(|d| -d)];
    }
    along_line(points, along, ends, run.least.0)
}

/// The path through `points` with the directions `along` at its ends, and
/// straight from there to `ends`; `least`: the least radius it is bent to.
pub(crate) fn along_line(
    points: Vec<DVec3>,
    along: [Option<DVec3>; 2],
    ends: [DVec3; 2],
    least: f64,
) -> Option<Vec<PathSeg>> {
    let line = |a: DVec3, b: DVec3| PathSeg::Line { a, b };
    let (a, b) = (*points.first()?, *points.last()?);
    if least > STRAIGHT {
        return Some(vec![line(ends[0], ends[1])]);
    }
    let curve = BsplineCurve::through_points(&points, false, along).ok()?;
    let mut out = Vec::new();
    if ends[0].distance(a) > 1e-6 {
        out.push(line(ends[0], a));
    }
    out.push(PathSeg::Curve(Arc::new(curve)));
    if ends[1].distance(b) > 1e-6 {
        out.push(line(b, ends[1]));
    }
    Some(out)
}
