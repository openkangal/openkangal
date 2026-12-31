// SPDX-License-Identifier: AGPL-3.0-or-later
//! Peaks that belong to the model and not to the part (docs/design/
//! solution-quality.md, "False peaks"): where on a skin a stress may have no
//! limit, the highest places with that said of each, and the largest value
//! away from such lines. It reads a skin with values on its nodes, whatever
//! they were computed with.

use crate::narrow::stops;
use crate::{Cause, Hold, Restraint};
use glam::DVec3;
use kangal_fe::error::{segment_distance, skin_edges, SkinEdge, SkinFace, SHARP_TURN};
use kangal_geom::brep::Solid;

/// A place this many elements from a line is at it.
const REACH: f64 = 2.0;
/// The value away from the lines is taken once twice the distance changes it
/// by less than this part.
const FLAT: f64 = 0.05;
/// The distance grows by this factor until then, and is not more than this
/// part of the diagonal of the body.
const WIDER: f64 = 1.4;
const MOST: f64 = 0.1;
/// The highest places are this part of the diagonal from each other.
const APART: f64 = 0.04;
/// A held direction within some degrees of the normal of its face.
const SQUARE: f64 = 0.99;

/// The skin of one body: nodes and triangles as `Skin` of a result has them.
#[derive(Clone, Copy)]
pub struct SkinOf<'a> {
    /// Of the whole mesh; those inside have a value too.
    pub nodes: &'a [DVec3],
    /// By their numbers in `nodes`.
    pub triangles: &'a [[u32; 3]],
    /// Four triangles for each element face, the last one in its middle.
    pub parabolic: bool,
    /// The face of the solid each triangle lies on; empty: not known.
    pub faces: &'a [u32],
}

/// A line along which the stress may have no limit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EndlessLine {
    pub ends: [DVec3; 2],
    /// The size of the elements there, mm.
    pub size: f64,
    pub cause: Cause,
}

/// All such lines of a body, ready to be asked for distances.
#[derive(Clone, Debug, Default)]
pub struct EndlessLines {
    /// By the place of their middles along `axis`.
    lines: Vec<(f64, EndlessLine)>,
    axis: usize,
    /// The longest half line and the largest size.
    half: f64,
    size: f64,
}

/// A line and how far something is from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    pub line: EndlessLine,
    pub distance: f64,
}

/// One of the highest places.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub node: usize,
    /// Why its value may be false.
    pub cause: Option<Cause>,
}

/// The largest value away from the lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Away {
    pub node: usize,
    /// How far around the line nearest to the highest place nothing was
    /// looked at, mm; 0 when there is no such line.
    pub left_out: f64,
    /// Does the value stay when more is left out?
    pub settled: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Held {
    Free,
    /// Only square to the face, as a plane of symmetry holds it.
    Square,
    Fast,
}

fn held(hold: &Hold, at: DVec3, normal: DVec3) -> Held {
    match hold {
        Hold::Clamp => Held::Fast,
        // It moves as the coarse study says: no edge between held and free.
        Hold::Carried => Held::Free,
        Hold::Slide => Held::Square,
        Hold::Directions { axes, .. } => {
            let along = axes.held_at(at, hold.held());
            match along.as_slice() {
                [] => Held::Free,
                [one] if one.dot(normal).abs() > SQUARE => Held::Square,
                _ => Held::Fast,
            }
        }
        // It gives way.
        _ => Held::Free,
    }
}

/// Is a line between a held and a free face one without a limit? A face held
/// only square to itself is a mirror: the material and its image have twice
/// the angle, which makes an inner corner beyond 90 degrees. Any other border
/// of a support counts, though a pointed one can have a limit.
fn ends_sharply(held: Held, degrees: f64) -> bool {
    match held {
        Held::Free => false,
        Held::Square => 2.0 * degrees >= 180.0 + SHARP_TURN,
        Held::Fast => true,
    }
}

impl SkinOf<'_> {
    /// The element faces, each with the number of its first triangle.
    fn element_faces(&self) -> Vec<(usize, SkinFace)> {
        let group = if self.parabolic { 4 } else { 1 };
        let face = |(i, t): (usize, &[[u32; 3]])| match t {
            // Each of the first three has one corner and two middles.
            [a, b, c, _] if self.parabolic => Some((
                group * i,
                SkinFace {
                    corners: [a[0], b[1], c[2]],
                    middles: Some([a[1], b[2], a[2]]),
                },
            )),
            [t] => Some((
                i,
                SkinFace {
                    corners: *t,
                    middles: None,
                },
            )),
            _ => None,
        };
        let all = self.triangles.chunks(group).enumerate();
        all.filter_map(face).collect()
    }

    fn diagonal(&self) -> f64 {
        let first = self.nodes.first().copied().unwrap_or_default();
        let ends = (self.nodes.iter()).fold([first; 2], |[l, h], p| [l.min(*p), h.max(*p)]);
        ends[0].distance(ends[1])
    }

    /// The size of the elements on the skin nearest to `at`, mm.
    pub fn size_at(&self, at: DVec3) -> Option<f64> {
        let corners = |f: &(usize, SkinFace)| f.1.corners.map(|n| self.nodes[n as usize]);
        let off = |f: &(usize, SkinFace)| {
            let [a, b, c] = corners(f);
            ((a + b + c) / 3.0).distance_squared(at)
        };
        let faces = self.element_faces().into_iter();
        let nearest = faces.min_by(|a, b| off(a).total_cmp(&off(b)))?;
        Some(size_of(corners(&nearest)))
    }

    /// Where the stress may have no limit; `supports` hold `solid`.
    pub fn endless_lines(&self, solid: Option<&Solid>, supports: &[Restraint]) -> EndlessLines {
        let faces = self.element_faces();
        let plain: Vec<SkinFace> = faces.iter().map(|f| f.1).collect();
        let nodes: Vec<[f64; 3]> = self.nodes.iter().map(|p| p.to_array()).collect();
        let held_at = |(first, face): &(usize, SkinFace)| {
            let of = self.faces.get(*first);
            let [a, b, c] = face.corners.map(|n| self.nodes[n as usize]);
            let normal = (b - a).cross(c - a).normalize_or_zero();
            let on = |r: &&Restraint| of.is_some_and(|f| r.faces.contains(&(*f as usize)));
            let own = supports.iter().filter(on);
            let own = own.map(|r| held(&r.hold, (a + b + c) / 3.0, normal));
            own.fold(Held::Free, |most, h| match (most, h) {
                (Held::Fast, _) | (_, Held::Fast) => Held::Fast,
                (Held::Square, _) | (_, Held::Square) => Held::Square,
                _ => Held::Free,
            })
        };
        let holding: Vec<Held> = faces.iter().map(held_at).collect();
        let size = |face: usize| size_of(plain[face].corners.map(|n| self.nodes[n as usize]));
        // A face has no corner in it: between two of its own elements the angle
        // is that of a coarse mesh, or of poor elements on a round face.
        let inside_one = |e: &SkinEdge| {
            let [p, q] = e.faces.map(|f| self.faces.get(faces[f].0));
            p.is_some() && p == q
        };
        let line = |e: SkinEdge| {
            let [p, q] = e.faces.map(|f| holding[f]);
            let cause = match (p, q) {
                (Held::Free, Held::Free) => {
                    let sharp = e.degrees >= 180.0 + SHARP_TURN && !inside_one(&e);
                    sharp.then_some(Cause::InnerCorner { degrees: e.degrees })
                }
                (Held::Free, h) | (h, Held::Free) => {
                    ends_sharply(h, e.degrees).then_some(Cause::SupportBorder)
                }
                // Between two supports nothing is free to grow.
                _ => None,
            }?;
            Some(EndlessLine {
                ends: e.nodes.map(|n| self.nodes[n as usize]),
                size: 0.5 * (size(e.faces[0]) + size(e.faces[1])),
                cause,
            })
        };
        let edges = skin_edges(&nodes, &plain);
        let mut out: Vec<EndlessLine> = edges.into_iter().filter_map(line).collect();
        let near = |p: DVec3| {
            let off = |f: &SkinFace| self.nodes[f.corners[0] as usize].distance_squared(p);
            (0..plain.len()).min_by(|a, b| off(&plain[*a]).total_cmp(&off(&plain[*b])))
        };
        // An edge or a corner that is held cuts into the part.
        for r in supports {
            let Some(solid) = solid else { break };
            for n in &r.narrow {
                let course = n.places(solid);
                let pieces: Vec<[DVec3; 2]> = match course.as_slice() {
                    [one] => vec![[*one; 2]],
                    all => all.windows(2).map(|w| [w[0], w[1]]).collect(),
                };
                let holding = pieces
                    .into_iter()
                    .filter(|p| !stops(r.hold, p[0]).is_empty());
                out.extend(holding.filter_map(|ends| {
                    Some(EndlessLine {
                        ends,
                        size: size(near((ends[0] + ends[1]) / 2.0)?),
                        cause: Cause::SupportBorder,
                    })
                }));
            }
        }
        EndlessLines::of(out)
    }

    /// The `count` highest places of `values`: peaks of the skin, and the
    /// highest node of all, also when it lies inside.
    pub fn highest(&self, values: &[f64], lines: &EndlessLines, count: usize) -> Vec<Place> {
        // A node lower than one beside it is no peak.
        let mut top = vec![false; self.nodes.len()];
        let used = self.triangles.iter().flatten();
        used.for_each(|n| top[*n as usize] = true);
        let value = |n: u32| values.get(n as usize).copied().unwrap_or(0.0);
        for t in self.triangles {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let lower = if value(a) < value(b) { a } else { b };
                if value(a) != value(b) {
                    top[lower as usize] = false;
                }
            }
        }
        let order = falling(values);
        let first = order.first().copied();
        let apart = APART * self.diagonal();
        let mut out: Vec<Place> = Vec::new();
        for n in order {
            if out.len() == count || values[n] <= 0.0 {
                break;
            }
            let at = self.nodes[n];
            let is_peak = top[n] || Some(n) == first;
            let far = |p: &Place| self.nodes[p.node].distance(at) >= apart;
            if is_peak && out.iter().all(far) {
                let near = lines.nearest(at).filter(|l| l.is_at());
                out.push(Place {
                    node: n,
                    cause: near.map(|l| l.line.cause),
                });
            }
        }
        out
    }

    /// The largest of `values` away from `lines`; `None` when nothing is far
    /// enough. So much is left out around the lines that twice the distance
    /// hardly changes the value. That distance belongs to the part: it does
    /// not shrink with the elements, and neither does the value then grow
    /// with them.
    pub fn away(&self, values: &[f64], lines: &EndlessLines) -> Option<Away> {
        let order = falling(values);
        let highest = *order.first()?;
        if lines.lines.is_empty() {
            return Some(Away {
                node: highest,
                left_out: 0.0,
                settled: true,
            });
        }
        let most = MOST * self.diagonal();
        let mut known: Vec<Option<f64>> = vec![None; self.nodes.len()];
        // In reaches of the line it is nearest to.
        let mut beyond = |reaches: f64| {
            order.iter().copied().find(|&n| {
                let own = *known[n].get_or_insert_with(|| {
                    let near = lines.nearest(self.nodes[n]);
                    near.map_or(f64::INFINITY, |l| l.reaches())
                });
                own >= reaches
            })
        };
        let here = lines.nearest(self.nodes[highest])?;
        let reach = REACH * here.line.size;
        let mut reaches = 1.0;
        let mut node = beyond(reaches)?;
        loop {
            let next = beyond(2.0 * reaches);
            let stays = next.is_some_and(|n| values[n] >= (1.0 - FLAT) * values[node]);
            let wider = WIDER * reaches;
            let more = (!stays && wider * reach <= most).then(|| beyond(wider));
            match more.flatten() {
                Some(n) => (node, reaches) = (n, wider),
                None => {
                    return Some(Away {
                        node,
                        left_out: reaches * reach,
                        settled: stays,
                    })
                }
            }
        }
    }
}

/// The mean edge of a face.
fn size_of([a, b, c]: [DVec3; 3]) -> f64 {
    (a.distance(b) + b.distance(c) + c.distance(a)) / 3.0
}

/// The nodes by falling value; those without a number are left out.
fn falling(values: &[f64]) -> Vec<usize> {
    let known = |n: &usize| values[*n].is_finite();
    let mut out: Vec<usize> = (0..values.len()).filter(known).collect();
    out.sort_by(|a, b| values[*b].total_cmp(&values[*a]));
    out
}

impl Near {
    /// Is the place at the line and not beside it?
    pub fn is_at(&self) -> bool {
        self.reaches() < 1.0
    }

    fn reaches(&self) -> f64 {
        self.distance / (REACH * self.line.size)
    }
}

impl EndlessLines {
    pub fn of(all: Vec<EndlessLine>) -> EndlessLines {
        let middle = |l: &EndlessLine| (l.ends[0] + l.ends[1]) / 2.0;
        let mut all = all;
        all.retain(|l| l.size > 0.0);
        let first = all.first().map(middle).unwrap_or_default();
        let ends = (all.iter().map(middle)).fold([first; 2], |[l, h], p| [l.min(p), h.max(p)]);
        let long = (ends[1] - ends[0]).to_array();
        let axis = (0..3)
            .max_by(|a, b| long[*a].total_cmp(&long[*b]))
            .unwrap_or(0);
        let mut lines: Vec<(f64, EndlessLine)> =
            all.into_iter().map(|l| (middle(&l)[axis], l)).collect();
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        let most = |of: &dyn Fn(&EndlessLine) -> f64| {
            let all = lines.iter().map(|l| of(&l.1));
            all.fold(0.0, kangal_field::larger)
        };
        EndlessLines {
            half: most(&|l| l.ends[0].distance(l.ends[1]) / 2.0),
            size: most(&|l| l.size),
            axis,
            lines,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The line `at` is nearest to, counted in the elements of each.
    pub fn nearest(&self, at: DVec3) -> Option<Near> {
        let x = at[self.axis];
        let start = self.lines.partition_point(|l| l.0 < x);
        let mut best: Option<Near> = None;
        // Outwards on both sides, until no line further on can be nearer.
        let mut look = |(place, line): &(f64, EndlessLine)| {
            let least = ((place - x).abs() - self.half) / (REACH * self.size);
            if best.is_some_and(|b| b.reaches() <= least) {
                return false;
            }
            let [a, b] = line.ends.map(|p| p.to_array());
            let own = Near {
                line: *line,
                distance: segment_distance(at.to_array(), a, b),
            };
            if best.is_none_or(|b| own.reaches() < b.reaches()) {
                best = Some(own);
            }
            true
        };
        let (before, after) = self.lines.split_at(start);
        let (mut before, mut after) = (before.iter().rev(), after.iter());
        let (mut left, mut right) = (true, true);
        while left || right {
            left = left && before.next().is_some_and(&mut look);
            right = right && after.next().is_some_and(&mut look);
        }
        best
    }
}

/// The largest value of each node over `steps`, and the step it is of. Steps
/// without values are passed over.
pub fn largest_of<'a>(steps: impl Iterator<Item = &'a [f64]>) -> (Vec<f64>, Vec<usize>) {
    let (mut most, mut of) = (Vec::new(), Vec::new());
    for (i, own) in steps.enumerate() {
        if own.is_empty() {
            continue;
        }
        if most.is_empty() {
            (most, of) = (own.to_vec(), vec![i; own.len()]);
            continue;
        }
        for ((m, step), v) in most.iter_mut().zip(&mut of).zip(own) {
            if *v > *m {
                (*m, *step) = (*v, i);
            }
        }
    }
    (most, of)
}

#[cfg(test)]
#[path = "false_peaks_tests.rs"]
mod tests;
