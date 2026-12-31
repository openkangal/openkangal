// SPDX-License-Identifier: AGPL-3.0-or-later
//! The points the skin starts with on the edges of the part, and how far a
//! chord of the skin lies from what it stands for.
//!
//! An edge gets the whole number of pieces nearest to what the sizes ask for.
//! Rounded down, a piece may be a trace too long for the sag. Every piece of
//! the circle would then be split in two, and the skin be twice as fine as
//! the sizes the inside is filled with: such an edge gets one piece more.
//!
//! Design: `docs/design/mesher-robustness.md`, "The skin and the sizes".

use crate::divisions;
use crate::mesher::{Mesher, On};
use crate::skin::ekey;
use crate::MeshError;
use glam::DVec3;
use kangal_geom::brep::Edge;
use kangal_geom::surface::Surface;

/// An edge in many small steps, with the elements up to each as the sizes
/// have it.
struct Steps {
    t: Vec<f64>,
    elements: Vec<f64>,
}

impl Steps {
    fn total(&self) -> f64 {
        self.elements.last().copied().unwrap_or(0.0)
    }

    /// The parameters that part the edge into `n` pieces of the same share.
    fn parted(&self, n: usize) -> Vec<f64> {
        let (ts, w) = (&self.t, &self.elements);
        let last = ts.len() - 1;
        let mut j = 1;
        let inner = (1..n).map(|k| {
            let target = self.total() * k as f64 / n as f64;
            while j < last && w[j] < target {
                j += 1;
            }
            let f = if w[j] > w[j - 1] {
                (target - w[j - 1]) / (w[j] - w[j - 1])
            } else {
                0.5
            };
            ts[j - 1] + f * (ts[j] - ts[j - 1])
        });
        let mut out = vec![ts[0]];
        out.extend(inner);
        out.push(ts[last]);
        out
    }
}

impl Mesher<'_> {
    /// Points along every edge, with their parameters: at the given number
    /// of divisions, else at the local size.
    pub(crate) fn sample_edges(&self) -> Result<Vec<Vec<(DVec3, f64)>>, MeshError> {
        let s = self.solid;
        let mut count = 0usize;
        s.edges
            .iter()
            .enumerate()
            .map(|(i, e)| {
                if let Some(d) = divisions::of_edge(&self.opts.divisions, i) {
                    return divisions::points(s, d);
                }
                let steps = self.steps(e);
                let total = steps.total();
                let mut n = total.round().max(1.0) as usize;
                if e.is_closed() {
                    n = n.max(3);
                }
                // Asked before the points are made: there may be too many.
                count = count.saturating_add(n);
                if count > self.opts.max_nodes {
                    return Err(MeshError::TooManyNodes(self.opts.max_nodes));
                }
                let mut ts = steps.parted(n);
                if (n as f64) < total && self.passes_the_sag(e, &ts) {
                    count += 1;
                    ts = steps.parted(n + 1);
                }
                let last = ts.len() - 1;
                let at = |(k, t): (usize, f64)| match k {
                    0 => (s.vertices[e.start], t),
                    k if k == last => (s.vertices[e.end], t),
                    _ => (e.eval(t), t),
                };
                Ok(ts.into_iter().enumerate().map(at).collect())
            })
            .collect()
    }

    fn steps(&self, e: &Edge) -> Steps {
        let s = self.solid;
        let n = self.edge_steps(e);
        let t: Vec<f64> = (0..=n)
            .map(|i| e.t0 + (e.t1 - e.t0) * i as f64 / n as f64)
            .collect();
        let mut elements = vec![0.0];
        let mut before = s.vertices[e.start];
        for i in 1..=n {
            let p = if i == n {
                s.vertices[e.end]
            } else {
                e.eval(t[i])
            };
            let h = self.size.at((before + p) * 0.5);
            elements.push(elements[i - 1] + before.distance(p) / h);
            before = p;
        }
        Steps { t, elements }
    }

    /// Is a chord between neighbours of `ts` farther from the edge than the
    /// sag allows, where that counts?
    fn passes_the_sag(&self, e: &Edge, ts: &[f64]) -> bool {
        ts.windows(2).any(|t| {
            let middle = (e.eval(t[0]) + e.eval(t[1])) * 0.5;
            let off = e.eval(0.5 * (t[0] + t[1])).distance(middle);
            off > self.sag && !self.size.lifted(middle)
        })
    }

    /// Steps the size is summed with along `e`: a small control on a long
    /// edge must not fall between two of them.
    fn edge_steps(&self, e: &Edge) -> usize {
        const STEPS: usize = 256;
        let Some(h) = self.size.finest_control() else {
            return STEPS;
        };
        let at = |i: usize| e.eval(e.t0 + (e.t1 - e.t0) * i as f64 / 32.0);
        let length: f64 = (0..32).map(|i| at(i).distance(at(i + 1))).sum();
        ((4.0 * length / h) as usize).clamp(STEPS, 16_384)
    }

    /// How far the middle of skin edge `(a, b)` is from the curve or the
    /// surface it stands for. On a face the ends may lie beside the surface by the
    /// gap an import gives their edges, or because a detail was drawn together
    /// there; no shorter chord is closer, so it does not count.
    pub(crate) fn off_chord(&self, a: u32, b: u32) -> f64 {
        let (pa, pb) = (self.pt(a), self.pt(b));
        let middle = (pa + pb) * 0.5;
        if let Some(&s) = self.seg_key.get(&ekey(a, b)) {
            let seg = self.segs[s as usize];
            let q = self.along_segment(&seg, 0.5 * (seg.t[0] + seg.t[1]));
            return if q.is_finite() {
                q.distance(middle)
            } else {
                0.0
            };
        }
        let Some(&s) = self.subs_of_edge(a, b).first() else {
            return 0.0;
        };
        let f = self.subs[s as usize].face;
        if matches!(self.solid.faces[f as usize].surface, Surface::Plane(_)) {
            return 0.0;
        }
        let q = self.project_middle(f, [pa, pb], pa.distance(pb));
        let [off_a, off_b] = self.off_face(f, [a, b]).map(DVec3::length);
        let gap = self.gap_at(a).max(self.gap_at(b));
        (q.distance(middle) - gap.max(off_a).max(off_b)).max(0.0)
    }

    /// How far vertex `v` may lie beside the faces it is on.
    fn gap_at(&self, v: u32) -> f64 {
        match self.on[v as usize] {
            On::Edge(e) => self.solid.edges[e as usize].gap,
            On::Vertex(c) if self.has_gaps => {
                let at = |e: &&Edge| [e.start, e.end].contains(&(c as usize));
                let ends = self.solid.edges.iter().filter(at);
                ends.fold(0.0, |most, e| e.gap.max(most))
            }
            _ => 0.0,
        }
    }
}
