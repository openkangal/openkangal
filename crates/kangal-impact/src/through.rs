// SPDX-License-Identifier: AGPL-3.0-or-later
//! Looks afterwards whether a body went through itself or through another one.
//! A body does not meet itself, and a contact lets go of what is deeper than half
//! a facet, so nothing pushes there and the energy balances all the same.
//! Design: `docs/design/impact.md`, "Bodies in each other".
//!
//! A node of a skin, moved a little into its own body, lies once in that body and in
//! no other. How often it lies in a body is counted along a ray: skins it leaves
//! less skins it enters.

use crate::bodies::Bodies;
use crate::contact::DEEP;
use crate::search::{nearest, Bounds};
use crate::skin::{Facet, Skin};
use crate::vec3::{add, add_to, cross, dot, length, scale, sub, unit, V3};
use crate::{Fields, Frame, Study};
use std::collections::BTreeSet;

/// So far into its own body, as a part of a facet, a node is moved to look
/// whether another part of that body is there as well.
const INTO: f64 = 0.05;
/// Most cells of the net across the ray, along each side.
const CELLS: f64 = 512.0;

/// Where a body was first found in itself or in another one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Through {
    /// The body of the place, and the one it is in; twice the same for a body
    /// in itself.
    pub bodies: [usize; 2],
    /// On the undeformed body.
    pub at: V3,
    /// s, of the kept state that shows it.
    pub time: f64,
}

/// Every pair of bodies once, at the first of `frames` that shows it. What lies in
/// each other at the start is as it was drawn and is not told.
pub(crate) fn through(study: &Study, bodies: &Bodies, frames: &[Frame]) -> Vec<Through> {
    let undeformed = Skin::of(bodies, |_, _| true);
    let sizes = undeformed.sizes(&bodies.places);
    let start = study.bodies.iter().map(|b| b.displacement.as_slice());
    let Some(start) = moved(bodies, start) else {
        return Vec::new();
    };
    let known = Look::new(&undeformed, &start, &sizes).all();
    let mut out: Vec<Through> = Vec::new();
    for frame in frames {
        let now = frame.bodies.iter().map(|f| f.displacement.as_slice());
        // The numbers of a run that broke down are no places.
        let Some(places) = moved(bodies, now) else {
            break;
        };
        let whole = |b: usize, e: usize| frame.bodies.get(b).is_none_or(|f: &Fields| f.whole[e]);
        let skin = Skin::of(bodies, whole);
        for ([of, within], node) in Look::new(&skin, &places, &sizes).new_ones(&known) {
            let told = |t: &Through| t.bodies == [of, within] || t.bodies == [within, of];
            if !out.iter().any(told) {
                out.push(Through {
                    bodies: [of, within],
                    at: bodies.places[node as usize],
                    time: frame.time,
                });
            }
        }
    }
    out
}

/// Every node where the displacements of the bodies take it; a body without any
/// stays. `None` when one is no number.
fn moved<'a>(bodies: &Bodies, by: impl Iterator<Item = &'a [f64]>) -> Option<Vec<V3>> {
    let mut out = bodies.places.clone();
    for (solid, own) in bodies.solids.iter().zip(by) {
        for (x, u) in out[solid.first..].iter_mut().zip(own.chunks_exact(3)) {
            *x = add(*x, [u[0], u[1], u[2]]);
        }
    }
    let finite = out.iter().flatten().all(|v| v.is_finite());
    finite.then_some(out)
}

/// The body of a node and the one it lies in, and the node.
type Found = ([usize; 2], u32);

/// All bodies at one moment.
struct Look<'a> {
    skin: &'a Skin,
    places: &'a [V3],
    /// The mean side of the facets of each body.
    sizes: &'a [f64],
    boxes: Vec<Bounds>,
    nets: Vec<Net>,
    /// The outward direction at every node of a skin.
    outwards: Vec<V3>,
}

impl<'a> Look<'a> {
    fn new(skin: &'a Skin, places: &'a [V3], sizes: &'a [f64]) -> Look<'a> {
        let x = |n: u32| places[n as usize];
        let mut outwards = vec![[0.0; 3]; places.len()];
        (0..skin.facets.len()).for_each(|b| skin.outwards(b, &x, &mut outwards));
        let turned: Vec<V3> = places.iter().map(|p| seen(*p)).collect();
        Look {
            boxes: (skin.nodes.iter())
                .map(|nodes| Bounds::of(nodes.iter().map(|&n| x(n))))
                .collect(),
            nets: (skin.facets.iter())
                .map(|facets| Net::new(facets, &turned))
                .collect(),
            skin,
            places,
            sizes,
            outwards,
        }
    }

    /// Pairs of bodies, twice the same too, whose boxes meet.
    fn pairs(&self) -> impl Iterator<Item = [usize; 2]> + '_ {
        let count = self.boxes.len();
        let all = (0..count).flat_map(move |of| (0..count).map(move |within| [of, within]));
        all.filter(|&[of, within]| self.boxes[of].common(&self.boxes[within]).is_some())
    }

    /// Everything that lies in a body.
    fn all(&self) -> BTreeSet<Found> {
        let mut out = BTreeSet::new();
        for [of, within] in self.pairs() {
            let nodes = self.skin.nodes[of].iter();
            let nodes = nodes.filter(|&&n| self.lies(of, within, n));
            out.extend(nodes.map(|&n| ([of, within], n)));
        }
        out
    }

    /// The first node of each pair that lies there and is not `known`.
    fn new_ones(&self, known: &BTreeSet<Found>) -> Vec<Found> {
        let first = |[of, within]: [usize; 2]| {
            let mut nodes = self.skin.nodes[of].iter().map(|&n| ([of, within], n));
            nodes.find(|f| !known.contains(f) && self.lies(of, within, f.1))
        };
        self.pairs().filter_map(first).collect()
    }

    /// Does node `n` of the skin of body `of` lie in body `within`, deeper than a
    /// contact would push it out?
    fn lies(&self, of: usize, within: usize, n: u32) -> bool {
        let p = self.places[n as usize];
        let Some(out) = unit(self.outwards[n as usize]) else {
            return false;
        };
        let by = if of == within { INTO } else { DEEP };
        let mut inner = p;
        add_to(&mut inner, out, -by * self.sizes[within]);
        if !self.boxes[within].has(inner) {
            return false;
        }
        let times = self.nets[within].times(seen(inner));
        if of == within {
            return times > 1;
        }
        let deep = DEEP * self.sizes[within];
        times > 0 && !self.is_near(within, p, deep)
    }

    /// Is the skin of body `b` within `reach` of `p`?
    fn is_near(&self, b: usize, p: V3, reach: f64) -> bool {
        self.skin.facets[b].iter().any(|f| {
            let t = f.map(|n| self.places[n as usize]);
            let mut at = [0.0; 3];
            (t.iter().zip(nearest(p, t))).for_each(|(c, w)| add_to(&mut at, *c, w));
            length(sub(at, p)) <= reach
        })
    }
}

/// A place seen along the ray: two coordinates across it, then the one along it. The
/// ray goes along no axis, so that it does not run in the faces of parts.
fn seen(p: V3) -> V3 {
    const RAY: V3 = [0.351_1, 0.412_7, 0.840_5];
    const ASIDE: V3 = [0.732_1, -0.211_3, 0.103_7];
    let along = scale(RAY, 1.0 / length(RAY));
    let first = cross(along, ASIDE);
    let first = scale(first, 1.0 / length(first));
    [dot(p, first), dot(p, cross(along, first)), dot(p, along)]
}

/// The facets of a skin, seen along the ray, by the cells of a net across it.
struct Net {
    lo: [f64; 2],
    size: f64,
    count: [usize; 2],
    /// Where the triangles of each cell begin in `within`; one more at the end.
    from: Vec<u32>,
    within: Vec<u32>,
    facets: Vec<(Facet, [V3; 3])>,
}

impl Net {
    /// `turned`: every node as it is [`seen`].
    fn new(facets: &[Facet], turned: &[V3]) -> Net {
        let of = |f: &Facet| (*f, f.map(|n| turned[n as usize]));
        let facets: Vec<(Facet, [V3; 3])> = facets.iter().map(of).collect();
        let bounds = |f: &(Facet, [V3; 3])| Bounds::of(f.1.into_iter());
        let all = Bounds::of(facets.iter().flat_map(|f| f.1));
        let wide = |b: &Bounds| (b.hi[0] - b.lo[0]).max(b.hi[1] - b.lo[1]);
        let mean = facets.iter().map(|f| wide(&bounds(f))).sum::<f64>();
        let mean = mean / facets.len().max(1) as f64;
        let size = mean.max(wide(&all) / CELLS);
        let mut out = Net {
            lo: [all.lo[0], all.lo[1]],
            size: if size > 0.0 { size } else { 1.0 },
            count: [0; 2],
            from: Vec::new(),
            within: Vec::new(),
            facets,
        };
        if out.facets.is_empty() {
            return out;
        }
        out.count = [0, 1].map(|k| ((all.hi[k] - all.lo[k]) / out.size) as usize + 1);
        let cells = |f: &(Facet, [V3; 3])| {
            let b = bounds(f);
            let [i, j] = [0, 1].map(|k| out.cell(b.lo[k], k)..=out.cell(b.hi[k], k));
            let row = out.count[0];
            j.flat_map(move |j| i.clone().map(move |i| i + row * j))
                .collect::<Vec<usize>>()
        };
        let own: Vec<Vec<usize>> = out.facets.iter().map(cells).collect();
        let mut from = vec![0u32; out.count[0] * out.count[1] + 1];
        own.iter().flatten().for_each(|c| from[c + 1] += 1);
        for c in 1..from.len() {
            from[c] += from[c - 1];
        }
        let mut next = from.clone();
        let mut within = vec![0; own.iter().map(Vec::len).sum()];
        for (f, own) in own.iter().enumerate() {
            for &c in own {
                within[next[c] as usize] = f as u32;
                next[c] += 1;
            }
        }
        (out.from, out.within) = (from, within);
        out
    }

    /// The cell along side `k` of a coordinate that is not below `lo`.
    fn cell(&self, v: f64, k: usize) -> usize {
        (((v - self.lo[k]) / self.size) as usize).min(self.count[k] - 1)
    }

    /// How many times `p`, as it is [`seen`], lies in the body of the skin.
    fn times(&self, p: V3) -> i32 {
        let far = |k: usize| self.lo[k] + self.size * self.count[k] as f64;
        if self.facets.is_empty() || (0..2).any(|k| p[k] < self.lo[k] || p[k] > far(k)) {
            return 0;
        }
        let c = self.cell(p[0], 0) + self.count[0] * self.cell(p[1], 1);
        let own = self.from[c] as usize..self.from[c + 1] as usize;
        let each = self.within[own].iter();
        each.map(|&f| crossed(&self.facets[f as usize], p)).sum()
    }
}

/// 1 where the ray from `p` leaves the body through this facet, -1 where it enters,
/// else 0.
fn crossed((nodes, t): &(Facet, [V3; 3]), p: V3) -> i32 {
    // Of a side two facets share both ask the same question, so a ray through it
    // meets just one of them.
    let side = |i: usize| -> (f64, bool) {
        let j = (i + 1) % 3;
        let turned = nodes[i] > nodes[j];
        let (a, b) = if turned { (t[j], t[i]) } else { (t[i], t[j]) };
        let v = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        (if turned { -v } else { v }, (v >= 0.0) != turned)
    };
    let sides = [side(0), side(1), side(2)];
    let leaves = sides[0].1;
    if sides.iter().any(|s| s.1 != leaves) {
        return 0;
    }
    let whole: f64 = sides.iter().map(|s| s.0).sum();
    // Each side weighs the corner across it.
    let height = (sides[1].0 * t[0][2] + sides[2].0 * t[1][2] + sides[0].0 * t[2][2]) / whole;
    match (height > p[2], leaves) {
        (true, true) => 1,
        (true, false) => -1,
        _ => 0,
    }
}
