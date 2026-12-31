// SPDX-License-Identifier: AGPL-3.0-or-later
//! The directions a part is machined from, and how often it is clamped.
//!
//! The directions tried are those the part itself gives: the normals of its
//! flat faces and the axes of its round ones. Of these the one that reaches
//! most is taken, then the one that reaches most of the rest, and so on. That
//! is not always the least number; what turns out not to be needed is dropped
//! at the end. Inner corners count as well as faces: one is only made from a
//! direction whose flat tool leaves it sharp, when there is one.

use super::holding::Held;
use super::reach::{Tool, ALONG, FLOOR};
use crate::part::{Fold, Joint, Part, Spot};
use crate::round::Hole;
use crate::shop::Cutter;
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::parallel;
use kangal_kernel::surface::Surface;

/// No more directions than this are tried, those of the largest faces first.
const TRIED: usize = 26;
/// Directions closer than this are one (cosine; half a degree).
const SAME: f64 = 0.99996;
/// A clamping that adds less than this part of the area is not made.
const WORTH: f64 = 2e-4;
/// An inner corner counts as much as this part of the area.
const CORNER: f64 = 2e-3;

/// One clamping of the part.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    /// Towards the spindle as the part is clamped.
    pub up: DVec3,
    /// The directions the tool comes from in this clamping.
    pub ways: Vec<DVec3>,
    /// The faces reached first here.
    pub faces: Vec<FaceId>,
    /// What holds it, where that is looked at.
    pub held: Option<Held>,
}

/// How a part is machined.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub setups: Vec<Setup>,
    /// Whether each spot is reached.
    pub reached: Vec<bool>,
    /// Where how the part is held was looked at: which spots a tool would get to
    /// if nothing held it, and no fewer clampings do than so many.
    pub open: Vec<bool>,
    pub least: Option<usize>,
}

impl Plan {
    pub fn ways(&self) -> impl Iterator<Item = DVec3> + '_ {
        self.setups.iter().flat_map(|s| s.ways.iter().copied())
    }

    /// The part of a face that is reached, 0 to 1.
    pub fn share(&self, part: &Part, face: FaceId) -> f64 {
        let spots = part.spots.iter().zip(&self.reached);
        let (mut all, mut got) = (0.0, 0.0);
        for (s, reached) in spots.filter(|(s, _)| s.face == face) {
            all += s.area;
            got += if *reached { s.area } else { 0.0 };
        }
        got / f64::max(all, f64::MIN_POSITIVE)
    }
}

fn add(found: &mut Vec<(DVec3, f64)>, d: DVec3, weight: f64) {
    match found.iter_mut().find(|f| f.0.dot(d) > SAME) {
        Some(f) => f.1 += weight,
        None => found.push((d, weight)),
    }
}

/// The directions of the part's own faces.
pub(super) fn candidates(part: &Part) -> Vec<DVec3> {
    let mut found: Vec<(DVec3, f64)> = Vec::new();
    for (i, f) in part.solid.faces.iter().enumerate() {
        let area = part.area(i);
        let axis = match &f.surface {
            Surface::Plane(_) => {
                if let Some(s) = part.on(i).first() {
                    add(&mut found, s.n, area);
                }
                continue;
            }
            Surface::Cylinder(c) => c.frame.z,
            Surface::Cone(c) => c.frame.z,
            Surface::Torus(t) => t.frame.z,
            _ => continue,
        };
        add(&mut found, axis, 0.5 * area);
        add(&mut found, -axis, 0.5 * area);
    }
    // A part of free faces alone gives none.
    if found.is_empty() {
        for d in [DVec3::X, DVec3::Y, DVec3::Z] {
            add(&mut found, d, 1.0);
            add(&mut found, -d, 1.0);
        }
    }
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    found.truncate(TRIED);
    found.into_iter().map(|f| f.0).collect()
}

/// Does the end of a flat tool from `d` get to the corner and leave it
/// sharp? One of the faces is then its floor, the other stands on it or
/// leans back.
pub fn left_sharp(part: &Part, j: &Joint, d: DVec3) -> bool {
    let [a, b] = j.normals.map(|n| n.dot(d));
    let shaped = (a > FLOOR && b > -ALONG) || (b > FLOOR && a > -ALONG);
    shaped && part.open(j.at + (j.normals[0] + j.normals[1]) * part.off(), d)
}

/// What there is to do, the spots and then the inner corners, and from which
/// directions a tool gets there.
pub struct Todo<'a> {
    pub tried: Vec<DVec3>,
    /// Of each direction, what it reaches.
    pub got: Vec<Vec<bool>>,
    pub weights: Vec<f64>,
    pub corners: Vec<&'a Joint>,
    /// What needs no tool.
    pub done: Vec<bool>,
    /// A clamping that adds less is not made.
    pub worth: f64,
}

/// What these `cutters` get to. Spots that are `done` need no
/// tool, nor do corners between faces that are `round` on a lathe.
pub fn todo<'a>(
    part: &'a Part,
    holes: &[Hole],
    cutters: &[Cutter],
    mut done: Vec<bool>,
    round: &[bool],
) -> Todo<'a> {
    let tried = candidates(part);
    let mut in_hole: Vec<Option<&Hole>> = vec![None; part.solid.faces.len()];
    for h in holes {
        for f in &h.faces {
            in_hole[*f] = Some(h);
        }
    }
    let corners: Vec<&Joint> = part
        .joints
        .iter()
        .filter(|j| j.fold == Fold::Concave && !j.faces.iter().all(|f| round[*f]))
        .collect();
    // What there is to do: the spots, then the corners, each with its weight.
    let whole: f64 = part.spots.iter().map(|s| s.area).sum();
    let mut weights: Vec<f64> = part.spots.iter().map(|s| s.area).collect();
    weights.resize(weights.len() + corners.len(), CORNER * whole);
    let got: Vec<Vec<bool>> = parallel::map(tried.len(), |k| {
        let d = tried[k];
        let tools: Vec<Tool> = cutters.iter().map(|c| Tool::new(d, c)).collect();
        let reaches = |s: &Spot| tools.iter().any(|t| t.reaches(part, s));
        let spots = part.spots.iter().zip(&done);
        let faces = spots.map(|(s, done)| match in_hole[s.face] {
            _ if *done => false,
            // A hole is drilled along its axis or, large, milled.
            Some(h) => h.ways().any(|w| w.dot(d) > SAME) || reaches(s),
            None => reaches(s),
        });
        let sharp = corners.iter().map(|j| left_sharp(part, j, d));
        faces.chain(sharp).collect()
    });
    done.resize(weights.len(), false);
    Todo {
        tried,
        got,
        weights,
        corners,
        done,
        worth: WORTH * whole,
    }
}

/// The plan on a machine whose table or head tilts by `tilt`; 0 for one with
/// three axes.
pub fn plan(part: &Part, todo: &Todo, tilt: f64) -> Plan {
    let Todo {
        tried,
        got,
        weights,
        ..
    } = todo;
    let (before, worth) = (&todo.done, todo.worth);
    let mut plan = Plan {
        setups: Vec::new(),
        reached: before.clone(),
        ..Plan::default()
    };
    let reach = tilt.cos();
    loop {
        let gain = |k: usize, reached: &[bool]| -> f64 {
            let news = weights.iter().zip(&got[k]).zip(reached);
            news.filter(|((_, got), r)| **got && !**r)
                .map(|((w, _), _)| w)
                .sum()
        };
        // What a clamping adds: all the ways within its tilt, best first.
        let clamping = |up: DVec3| {
            let mut reached = plan.reached.clone();
            let (mut ways, mut sum) = (Vec::new(), 0.0);
            let within: Vec<usize> = (0..tried.len())
                .filter(|k| tried[*k].dot(up) >= reach.min(SAME) - 1e-9)
                .collect();
            loop {
                let gains = within.iter().map(|k| (*k, gain(*k, &reached)));
                let best = gains.fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
                if best.1 <= worth {
                    break;
                }
                sum += best.1;
                ways.push(tried[best.0]);
                for (r, g) in reached.iter_mut().zip(&got[best.0]) {
                    *r |= *g;
                }
            }
            (sum, ways, reached)
        };
        let all = tried.iter().map(|up| (*up, clamping(*up)));
        let best = all.fold(
            None,
            |best: Option<(DVec3, (f64, Vec<DVec3>, Vec<bool>))>, c| match best {
                Some(b) if b.1 .0 >= c.1 .0 * (1.0 - 1e-9) => Some(b),
                _ => Some(c),
            },
        );
        let Some((up, (sum, ways, reached))) = best else {
            break;
        };
        if sum <= worth || kangal_kernel::interrupt::stopped() {
            break;
        }
        plan.reached = reached;
        plan.setups.push(Setup {
            up,
            ways,
            faces: Vec::new(),
            held: None,
        });
    }
    let by = |s: &Setup, i: usize| {
        let mut ways = tried.iter().zip(got);
        ways.any(|(d, got)| got[i] && s.ways.contains(d))
    };
    drop_idle(&mut plan, weights, worth, |s, i| before[i] || by(s, i));
    // What each of the clampings left is for.
    let mut reached = before.clone();
    for s in &mut plan.setups {
        let mut faces: Vec<FaceId> = Vec::new();
        for (i, spot) in part.spots.iter().enumerate() {
            if !reached[i] && by(s, i) && faces.last() != Some(&spot.face) {
                faces.push(spot.face);
            }
        }
        for (i, r) in reached.iter_mut().enumerate() {
            *r |= by(s, i);
        }
        s.faces = faces;
    }
    reached.truncate(part.spots.len());
    plan.reached = reached;
    plan
}

/// Drops the clampings whose work the others do as well, the first ones
/// first: they were taken before anything was known of the later ones.
fn drop_idle(plan: &mut Plan, weights: &[f64], worth: f64, by: impl Fn(&Setup, usize) -> bool) {
    let mut k = 0;
    while k < plan.setups.len() {
        let alone = |i: usize| {
            by(&plan.setups[k], i)
                && !(plan.setups.iter().enumerate()).any(|(n, s)| n != k && by(s, i))
        };
        let lost: f64 = (0..weights.len())
            .filter(|i| alone(*i))
            .map(|i| weights[i])
            .sum();
        if lost <= worth && plan.setups.len() > 1 {
            plan.setups.remove(k);
        } else {
            k += 1;
        }
    }
}
