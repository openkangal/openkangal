// SPDX-License-Identifier: AGPL-3.0-or-later
//! A multi-sections surface along a spine (docs/design/gsd-depth.md §1).
//!
//! The spine is run by its length with its rotation-minimizing frame. Every
//! section is written in the frame where its plane crosses the spine; between
//! the sections those coordinates follow the cubic spline through them, so a
//! row of the surface lies in the plane square to the spine there (when the
//! sections are square to it). Each guide is met where it crosses the row's
//! plane, the gap spread over the row from guide to guide.
//!
//! A tangent support turns the direction in which the surface leaves the end
//! section into the support's tangent plane, the guides' share of it
//! included; a guide that is not tangent to the support itself keeps its own
//! direction at its point. A guide on a support of its own turns the rows
//! beside it into that one's tangent plane (`guide_sides.rs`).
//!
//! An end that is not relimited runs on to the end of the spine, or to where
//! the first guide ends. Without a spine of its own the surface then follows
//! its guide (one or two guides: the first; more: the mean of them all).

use super::coupled::{maps, Along};
use super::fitted::{fitted_sheet, Rims, Row, Target};
use super::guide_sides::{Across, GuideSides};
use super::multi_ends::EndBend;
use super::options::{chain_at, column_ranges, crossing, MultiOptions};
use super::track::{ArcTable, Rail, Track};
use super::{Chain, Frame, SurfError};
use crate::brep::Solid;
use crate::bspline::{BsplineCurve, Interpolation, Skin};
use crate::gsd_surface::cardinal::{Cardinal, Weights};
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Samples of a section for its centre and plane.
const SECTION_SAMPLES: usize = 64;

/// Points of a spine made of three guides or more.
const MEAN_POINTS: usize = 48;

/// A section turns by more than this (radians) at a corner.
const CORNER_ANGLE: f64 = 1e-3;

/// Steps an open end is looked for in.
const END_STEPS: usize = 64;

/// One section set in the frame of the spine.
struct Placed {
    curve: BsplineCurve,
    /// The curve's own parameter at a parameter of the surface.
    along: Along,
    s: f64,
    frame: Frame,
}

impl Placed {
    /// The point at the surface's parameter `u`.
    fn at(&self, u: f64) -> DVec3 {
        let [a, b] = self.curve.domain();
        let t = self.along.at(u);
        // A map of a closed section may run past its start.
        let t = if self.curve.start().distance(self.curve.end()) > tol::CLOSE {
            t.clamp(a, b)
        } else if t < a || t > b {
            a + (t - a).rem_euclid(b - a)
        } else {
            t
        };
        self.curve.eval(t)
    }

    fn local(&self, u: f64) -> DVec3 {
        self.frame.matrix().transpose() * (self.at(u) - self.frame.at)
    }
}

/// A guide with its `u` at every section and its height over the section's
/// frame there.
struct Guided {
    rail: Rail,
    u: Vec<f64>,
    height: Vec<f64>,
    /// What a guide let past the sections misses them by; none otherwise.
    miss: Vec<DVec3>,
}

struct Loft<'a> {
    track: Track,
    placed: Vec<Placed>,
    weights: Cardinal,
    guides: Vec<Guided>,
    supports: [Option<Surface>; 2],
    /// How fast the surface leaves either support, 1 as by itself.
    tension: [f64; 2],
    /// Per guide the surfaces it lies on, and whether their curvature is
    /// taken too.
    guide_supports: &'a [Vec<Surface>],
    guides_curved: bool,
    /// The end takes the curvature of its support too.
    curved: [bool; 2],
    /// The range and closure of the sections' parameter.
    range: [f64; 2],
    closed: bool,
    /// The sections' points at a parameter, in their frames.
    seen: RefCell<HashMap<u64, Rc<[DVec3]>>>,
}

/// The skin `skin` relaid along the spine of `opts` (or the one it computes),
/// with the curvature of its support at each end that is `curved`.
pub(super) fn along_spine(
    skin: &Skin,
    opts: &MultiOptions,
    curved: [bool; 2],
) -> Result<Solid, SurfError> {
    let curves = skin
        .sections
        .iter()
        .map(|&v| skin.surface.iso(1, v))
        .collect::<Result<Vec<_>, _>>()?;
    let open = [opts.past_start, opts.past_end];
    let chain = match &opts.spine {
        Some(s) => s.clone(),
        None if open[0] || open[1] => guide_spine(&opts.guides, &curves)?,
        None => section_spine(&curves)?,
    };
    if chain.closed {
        return Err(SurfError::SpineOrder);
    }
    let mut track = Track::new(&chain)?;
    let mut s = stations(&track, &curves)?;
    if s.windows(2).all(|w| w[1] < w[0]) {
        track = Track::new(&chain.reversed())?;
        s = stations(&track, &curves)?;
    }
    if s.windows(2).any(|w| w[1] - w[0] <= tol::LINEAR) {
        return Err(SurfError::SpineOrder);
    }
    let supports = [opts.start_support.clone(), opts.end_support.clone()];
    let weights = Cardinal::new(&s, [supports[0].is_some(), supports[1].is_some()]);
    let along = maps(skin, &curves, &opts.couplings)?;
    let placed: Vec<Placed> = curves
        .into_iter()
        .zip(along)
        .zip(&s)
        .map(|((curve, along), &s)| Placed {
            curve,
            along,
            s,
            frame: track.frame(s),
        })
        .collect();
    let mut loft = Loft {
        track,
        placed,
        weights,
        guides: Vec::new(),
        supports,
        tension: opts.tension,
        guide_supports: &opts.guide_supports,
        guides_curved: opts.guides_curved,
        curved,
        range: skin.surface.domain()[0],
        closed: skin.closed,
        seen: RefCell::default(),
    };
    loft.guides = loft.meet(&opts.guides, opts.guide_slack)?;
    loft.close_in(opts.guide_slack);
    loft.sheet(&column_ranges(skin), open)
}

/// The centre of a section and the normal of its plane (none for a straight
/// one).
fn centre(c: &BsplineCurve) -> (DVec3, Option<DVec3>) {
    let [a, b] = c.domain();
    let p: Vec<DVec3> = (0..=SECTION_SAMPLES)
        .map(|k| c.eval(a + (b - a) * k as f64 / SECTION_SAMPLES as f64))
        .collect();
    let mid = p[1..].iter().copied().sum::<DVec3>() / SECTION_SAMPLES as f64;
    let mut area = DVec3::ZERO;
    let mut size: f64 = 0.0;
    for k in 0..p.len() {
        let (q, r) = (p[k] - mid, p[(k + 1) % p.len()] - mid);
        area += q.cross(r);
        size = size.max(q.length());
    }
    let n = (area.length() > 1e-6 * size * size)
        .then(|| area.try_normalize())
        .flatten();
    (mid, n)
}

/// Where each section stands on the spine: where its plane crosses it, else
/// at the point nearest its centre.
fn stations(track: &Track, curves: &[BsplineCurve]) -> Result<Vec<f64>, SurfError> {
    curves
        .iter()
        .enumerate()
        .map(|(section, c)| match centre(c) {
            (mid, Some(n)) => track
                .crossing(mid, n)
                .ok_or(SurfError::SpineMiss { section }),
            (mid, None) => Ok(track.nearest(mid)),
        })
        .collect()
}

/// The computed spine: through the centres of the sections, square to the
/// first and the last where they are flat.
fn section_spine(curves: &[BsplineCurve]) -> Result<Chain, SurfError> {
    let mid: Vec<(DVec3, Option<DVec3>)> = curves.iter().map(centre).collect();
    let points: Vec<DVec3> = mid.iter().map(|m| m.0).collect();
    let n = points.len();
    let tangent = |k: usize, along: DVec3| {
        mid[k].1.and_then(|v| {
            // A section seen edge on gives no direction.
            (v.dot(along).abs() > 0.2 * along.length()).then(|| v * v.dot(along).signum())
        })
    };
    let opts = Interpolation {
        start_tangent: tangent(0, points[1] - points[0]),
        end_tangent: tangent(n - 1, points[n - 1] - points[n - 2]),
        ..Default::default()
    };
    Ok(Chain {
        curves: vec![BsplineCurve::interpolate(&points, &opts)?],
        closed: false,
    })
}

/// The spine of an end that runs on without one: the first guide, or the mean
/// of three guides and more.
fn guide_spine(guides: &[Chain], curves: &[BsplineCurve]) -> Result<Chain, SurfError> {
    let first = guides.first().ok_or(SurfError::NoLimit)?;
    if guides.len() < 3 {
        return Ok(first.clone());
    }
    let last = &curves[curves.len() - 1];
    let runs = guides
        .iter()
        .map(|g| {
            // Every guide from the first section to the last.
            let turned = crossing(g, &curves[0]).0 > crossing(g, last).0;
            let g = if turned { g.reversed() } else { g.clone() };
            ArcTable::new(&g.curves)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let points: Vec<DVec3> = (0..=MEAN_POINTS)
        .map(|k| {
            let x = k as f64 / MEAN_POINTS as f64;
            runs.iter().map(|r| r.at(x * r.length()).0).sum::<DVec3>() / runs.len() as f64
        })
        .collect();
    Ok(Chain {
        curves: vec![BsplineCurve::interpolate(
            &points,
            &Interpolation::default(),
        )?],
        closed: false,
    })
}

impl Loft<'_> {
    /// The guides where they cross the sections, `slack` off them at most.
    fn meet(&self, guides: &[Chain], slack: f64) -> Result<Vec<Guided>, SurfError> {
        let size = self
            .placed
            .iter()
            .map(|p| {
                let (a, b) = p.curve.bbox();
                a.distance(b)
            })
            .fold(self.track.length(), f64::max);
        let reach = 1e-3 + 1e-4 * size + slack;
        guides
            .iter()
            .enumerate()
            .map(|(guide, g)| {
                let (mut u, mut height) = (Vec::<f64>::new(), Vec::new());
                for (section, p) in self.placed.iter().enumerate() {
                    let (tau, d) = crossing(g, &p.curve);
                    if d > reach {
                        return Err(SurfError::GuideMiss { guide, section });
                    }
                    let own = p.curve.closest(chain_at(g, tau)).0;
                    let mut at = p.along.back(own, self.range);
                    if let (true, Some(before)) = (self.closed, u.last()) {
                        // The short way round.
                        let period = self.range[1] - self.range[0];
                        at -= period * ((at - before) / period).round();
                    }
                    height.push((chain_at(g, tau) - p.frame.at).dot(p.frame.t));
                    u.push(at);
                }
                Ok(Guided {
                    rail: Rail::new(g),
                    u,
                    height,
                    miss: Vec::new(),
                })
            })
            .collect()
    }

    /// What the guides miss the sections by, once they may: taken off along
    /// the way, so that the surface runs through the sections.
    fn close_in(&mut self, slack: f64) {
        if slack <= 0.0 {
            return;
        }
        let free = self.free();
        let miss: Vec<Vec<DVec3>> = (0..self.guides.len())
            .map(|g| {
                self.placed
                    .iter()
                    .map(|p| {
                        self.gap(&self.guides[g], p.s, &free)
                            .map_or(DVec3::ZERO, |x| x.1)
                    })
                    .collect()
            })
            .collect();
        for (g, miss) in self.guides.iter_mut().zip(miss) {
            g.miss = miss;
        }
    }

    /// How the surface runs through the end sections by itself.
    fn free(&self) -> [Weights; 2] {
        let s: Vec<f64> = self.placed.iter().map(|p| p.s).collect();
        let loose = Cardinal::new(&s, [false, false]);
        [loose.slope(s[0]), loose.slope(s[s.len() - 1])]
    }

    /// Where every guide crosses the row at `s`.
    fn places(&self, w: &Weights) -> Vec<f64> {
        (self.guides.iter())
            .map(|g| self.wrap(g.u.iter().zip(&w.values).map(|(a, b)| a * b).sum()))
            .collect()
    }

    fn wrap(&self, u: f64) -> f64 {
        let [a, b] = self.range;
        if self.closed {
            a + (u - a).rem_euclid(b - a)
        } else {
            u.clamp(a, b)
        }
    }

    /// How the surface leaves the first (reaches the last) section at `u`,
    /// in the coordinates of its frame: its free direction turned into the
    /// support's tangent plane, as fast as before times the tension.
    fn slope(&self, end: usize, free: &Weights, u: f64) -> DVec3 {
        let Some(support) = &self.supports[end] else {
            return DVec3::ZERO;
        };
        let p = &self.placed[if end == 0 { 0 } else { self.placed.len() - 1 }];
        let drift: DVec3 = self
            .placed
            .iter()
            .zip(&free.values)
            .map(|(p, w)| p.local(u) * *w)
            .sum();
        let own = p.at(u);
        // The frame moves along its tangent and turns with the curvature.
        let turn = p.frame.t.cross(self.track.curvature(p.s));
        let moving = p.frame.t + turn.cross(own - p.frame.at);
        let m = p.frame.matrix();
        let n = normal_at(support, own);
        let laid = |d: DVec3| (d - n * d.dot(n)).normalize_or_zero() * d.length();
        m.transpose() * (laid(moving + m * drift) * self.tension[end] - moving)
    }

    /// The point of every section at `u`, in its frame. Every row asks for the
    /// same ones.
    fn locals(&self, u: f64) -> Rc<[DVec3]> {
        self.seen
            .borrow_mut()
            .entry(u.to_bits())
            .or_insert_with(|| self.placed.iter().map(|p| p.local(u)).collect())
            .clone()
    }

    /// The point at `u` of the row in frame `f` before the guides move it.
    fn plain_in(&self, f: &Frame, w: &Weights, free: &[Weights; 2], u: f64) -> DVec3 {
        let mut q: DVec3 = self
            .locals(u)
            .iter()
            .zip(&w.values)
            .map(|(p, w)| *p * *w)
            .sum();
        for (end, share) in [(0, w.start), (1, w.end)] {
            if self.supports[end].is_some() && share != 0.0 {
                q += self.slope(end, &free[end], u) * share;
            }
        }
        f.at + f.matrix() * q
    }

    /// The gap at every guide at `s`, by the guide's `u` there; none where a
    /// guide has ended.
    fn gaps(&self, s: f64, free: &[Weights; 2]) -> Option<Vec<(f64, DVec3)>> {
        let mut out = (self.guides.iter())
            .map(|g| self.gap(g, s, free))
            .collect::<Option<Vec<_>>>()?;
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        Some(out)
    }

    /// The gap at guide `g` at `s` and the guide's `u` there.
    fn gap(&self, g: &Guided, s: f64, free: &[Weights; 2]) -> Option<(f64, DVec3)> {
        let w = self.weights.value(s);
        let f = self.track.frame(s);
        let sum = |x: &[f64]| x.iter().zip(&w.values).map(|(a, b)| a * b).sum::<f64>();
        let u = self.wrap(sum(&g.u));
        let base = self.plain_in(&f, &w, free, u);
        let p = g.rail.cross(&f, sum(&g.height), base)?;
        let miss: DVec3 = g.miss.iter().zip(&w.values).map(|(m, w)| *m * *w).sum();
        Some((u, p - base - miss))
    }

    /// The end the surface reaches past section `end` when it is not
    /// relimited there.
    fn limit(&self, end: usize, free: &[Weights; 2]) -> f64 {
        let at = self.placed[if end == 0 { 0 } else { self.placed.len() - 1 }].s;
        let far = if end == 0 { 0.0 } else { self.track.length() };
        let ok = |s: f64| self.gaps(s, free).is_some();
        if ok(far) && (0..=END_STEPS).all(|k| ok(at + (far - at) * k as f64 / END_STEPS as f64)) {
            return far;
        }
        let mut good = at;
        let mut bad = far;
        for k in 1..=END_STEPS {
            let s = at + (far - at) * k as f64 / END_STEPS as f64;
            if ok(s) {
                good = s;
            } else {
                bad = s;
                break;
            }
        }
        for _ in 0..50 {
            let mid = 0.5 * (good + bad);
            if ok(mid) {
                good = mid;
            } else {
                bad = mid;
            }
        }
        if (good - at).abs() <= 10.0 * tol::LINEAR {
            at
        } else {
            good
        }
    }

    /// The range `[lo, hi]` of a column with the knots of every section in it.
    fn breaks(&self, [lo, hi]: [f64; 2]) -> Vec<f64> {
        let period = self.range[1] - self.range[0];
        let least = 1e-5 * period;
        let mut out = vec![lo];
        for p in &self.placed {
            let [a, b] = p.curve.domain();
            for &t in p.curve.knots().iter().filter(|t| **t >= a && **t <= b) {
                let u = p.along.back(t, self.range);
                let turns: &[f64] = if self.closed {
                    &[-1.0, 0.0, 1.0]
                } else {
                    &[0.0]
                };
                out.extend(turns.iter().map(|k| u + k * period));
            }
        }
        out.retain(|u| *u == lo || (*u > lo + least && *u < hi - least));
        out.sort_by(f64::total_cmp);
        out.dedup_by(|x, y| *x - *y < least);
        out.push(hi);
        out
    }

    /// `columns` cut at every corner of a section too. Coupled by ratio the
    /// corners are no coupling rows, and one patch cannot run round a corner.
    fn cornered(&self, columns: &[[f64; 2]]) -> Vec<[f64; 2]> {
        let period = self.range[1] - self.range[0];
        let least = 1e-6 * period;
        let mut corners = Vec::new();
        for p in &self.placed {
            let [a, b] = p.curve.domain();
            let h = 1e-7 * (b - a);
            let mut last = a;
            for &t in p.curve.knots() {
                if t <= last + 2.0 * h || t >= b - 2.0 * h {
                    continue;
                }
                last = t;
                let side = |t: f64| p.curve.d1(t).normalize_or_zero();
                if side(t - h).angle_between(side(t + h)) > CORNER_ANGLE {
                    corners.push(p.along.back(t, self.range));
                }
            }
        }
        let turns: &[f64] = if self.closed {
            &[-1.0, 0.0, 1.0]
        } else {
            &[0.0]
        };
        let mut out = Vec::new();
        for &[lo, hi] in columns {
            let mut cuts = vec![lo];
            cuts.extend(
                corners
                    .iter()
                    .flat_map(|u| turns.iter().map(move |k| u + k * period))
                    .filter(|u| *u > lo + least && *u < hi - least),
            );
            cuts.sort_by(f64::total_cmp);
            cuts.dedup_by(|x, y| *x - *y <= least);
            cuts.push(hi);
            out.extend(cuts.windows(2).map(|w| [w[0], w[1]]));
        }
        out
    }

    fn sheet(&self, columns: &[[f64; 2]], open: [bool; 2]) -> Result<Solid, SurfError> {
        let n = self.placed.len();
        let s: Vec<f64> = self.placed.iter().map(|p| p.s).collect();
        let free = self.free();
        let lo = if open[0] { self.limit(0, &free) } else { s[0] };
        let hi = if open[1] {
            self.limit(1, &free)
        } else {
            s[n - 1]
        };
        // How the guides turn the surface out of the supports at the ends.
        let drift: [Vec<(f64, DVec3)>; 2] = [0, 1].map(|end| {
            if self.supports[end].is_none() || self.guides.is_empty() {
                return Vec::new();
            }
            let h = 1e-4 * (s[n - 1] - s[0]);
            let sign = if end == 0 { 1.0 } else { -1.0 };
            let from = if end == 0 { s[0] } else { s[n - 1] };
            let near = self.gaps(from + sign * h, &free).unwrap_or_default();
            let far = self.gaps(from + 2.0 * sign * h, &free).unwrap_or_default();
            near.iter()
                .zip(&far)
                .map(|(a, b)| (a.0, (4.0 * a.1 - b.1) * sign / (2.0 * h)))
                .collect()
        });
        let tangent_row = |at: f64| -> Result<Row, SurfError> {
            let gaps = self.gaps(at, &free).ok_or(SurfError::GuideMiss {
                guide: 0,
                section: if at < s[0] { 0 } else { n - 1 },
            })?;
            // The Hermite share of each end's slope at this row.
            let share = [
                hermite((at - s[0]) / (s[1] - s[0])) * (s[1] - s[0]),
                -hermite((s[n - 1] - at) / (s[n - 1] - s[n - 2])) * (s[n - 1] - s[n - 2]),
            ];
            let (w, f) = (self.weights.value(at), self.track.frame(at));
            let free = &free;
            let drift = &drift;
            Ok(Rc::new(move |u: f64| {
                let u = self.wrap(u);
                let mut p = self.plain_in(&f, &w, free, u);
                p += spread(u, &gaps, self.range, self.closed);
                for end in 0..2 {
                    let Some(support) = &self.supports[end] else {
                        continue;
                    };
                    if share[end] == 0.0 || drift[end].is_empty() {
                        continue;
                    }
                    let at = self.placed[if end == 0 { 0 } else { n - 1 }].at(u);
                    let normal = normal_at(support, at);
                    let out = spread(u, &drift[end], self.range, self.closed);
                    p -= normal * normal.dot(out) * share[end];
                }
                p
            }))
        };
        let bend = |end: usize, places: [f64; 2]| {
            let support = self.supports[end].as_ref().filter(|_| self.curved[end])?;
            EndBend::new(support, places, &|at| tangent_row(at).ok())
        };
        let bends = Rc::new([bend(0, [s[0], s[1]]), bend(1, [s[n - 1], s[n - 2]])]);
        let ended = |at: f64| -> Result<Row, SurfError> {
            let plain = tangent_row(at)?;
            if bends.iter().all(Option::is_none) {
                return Ok(plain);
            }
            let bends = bends.clone();
            let more = move |u: f64| -> DVec3 { bends.iter().flatten().map(|b| b.at(u, at)).sum() };
            // A guide keeps its own bend: the surface goes through it.
            let kept: Vec<(f64, DVec3)> = (self.gaps(at, &free).unwrap_or_default())
                .into_iter()
                .map(|(guide, _)| (guide, more(guide)))
                .collect();
            Ok(Rc::new(move |u: f64| {
                let near = |guide: f64| beside_guide(self.wrap(u) - guide, self.range, self.closed);
                let kept: DVec3 = kept.iter().map(|&(g, more)| more * near(g)).sum();
                plain(u) + more(self.wrap(u)) - kept
            }))
        };
        // The guides on supports of their own, last: the ends leave a section
        // as it is, the terms at the guides are nothing in the sections.
        let beside = {
            let rows = if self.guide_supports.iter().all(Vec::is_empty) {
                Vec::new()
            } else {
                s.iter()
                    .map(|&at| {
                        let places = self.places(&self.weights.value(at));
                        Ok((ended(at)?, self.track.frame(at).t, places))
                    })
                    .collect::<Result<Vec<_>, SurfError>>()?
            };
            let across = Across {
                range: self.range,
                closed: self.closed,
            };
            GuideSides::new(self.guide_supports, self.guides_curved, across, &rows)?
        };
        let row = |at: f64| -> Result<Row, SurfError> {
            let under = ended(at)?;
            if beside.is_empty() {
                return Ok(under);
            }
            let w = self.weights.value(at);
            Ok(beside.laid(under, self.track.frame(at).t, &self.places(&w), &w.values))
        };
        let mut breaks = vec![lo];
        breaks.extend(
            s.iter()
                .copied()
                .chain(self.track.arc.joints())
                .chain(self.track.arc.knots())
                .filter(|&x| x > lo + 1e-6 && x < hi - 1e-6),
        );
        // The bend at a curved end is as good as the rows beside it are close.
        for (end, [at, next]) in [[s[0], s[1]], [s[n - 1], s[n - 2]]].into_iter().enumerate() {
            if bends[end].is_some() {
                breaks.extend([0.25, 0.5].map(|x| at + x * (next - at)));
            }
        }
        breaks.push(hi);
        breaks.sort_by(f64::total_cmp);
        // A section's own place is kept, a knot of the spine beside it not.
        let least = 1e-3 * (hi - lo);
        let kept = |x: f64| x == lo || x == hi || s.contains(&x);
        let all = breaks.clone();
        breaks.retain(|&x| kept(x) || !all.iter().any(|&y| kept(y) && (x - y).abs() < least));
        breaks.dedup_by(|a, b| (*a - *b).abs() <= 1e-6);
        let rim = |at: f64, k: usize| {
            if (at - s[k]).abs() <= 1e-9 {
                vec![self.placed[k].curve.clone()]
            } else {
                Vec::new()
            }
        };
        fitted_sheet(&Target {
            row: &row,
            columns: self
                .cornered(columns)
                .into_iter()
                .map(|c| self.breaks(c))
                .collect(),
            rows: vec![breaks],
            closed_u: self.closed,
            closed_v: false,
            ruled: false,
            rims: Rims {
                start: rim(lo, 0),
                end: rim(hi, n - 1),
            },
        })
    }
}

/// The unit normal of `s` at its point nearest `p`.
fn normal_at(s: &Surface, p: DVec3) -> DVec3 {
    s.normal(s.closest(p).0).normalize_or_zero()
}

/// `x(1 - x)^2` from 0 to 1 and nothing after; before 0 its tangent.
fn hermite(x: f64) -> f64 {
    if x <= 0.0 {
        x
    } else if x >= 1.0 {
        0.0
    } else {
        x * (1.0 - x) * (1.0 - x)
    }
}

/// How much of what a guide keeps to itself is felt `off` beside it: all at
/// the guide, smoothly nothing a seventh of the section away.
fn beside_guide(off: f64, [a, b]: [f64; 2], closed: bool) -> f64 {
    let period = b - a;
    let off = if closed {
        off - period * (off / period).round()
    } else {
        off
    };
    let x = (7.0 * off / period).abs();
    if x >= 1.0 {
        0.0
    } else {
        (1.0 - x * x).powi(3)
    }
}

/// The gaps `g` (by increasing `u`) spread over the row: from one guide to
/// the next by a smooth step, so the surface has no crease along a guide;
/// held past the outer ones, round the seam on closed sections.
pub(super) fn spread(u: f64, g: &[(f64, DVec3)], [a, b]: [f64; 2], closed: bool) -> DVec3 {
    let n = g.len();
    match n {
        0 => return DVec3::ZERO,
        1 => return g[0].1,
        _ => {}
    }
    let step = |x: f64| {
        let x = x.clamp(0.0, 1.0);
        x * x * x * (10.0 - 15.0 * x + 6.0 * x * x)
    };
    if let Some(i) = g.windows(2).position(|w| u >= w[0].0 && u <= w[1].0) {
        let (p, q) = (g[i], g[i + 1]);
        return p.1.lerp(q.1, step((u - p.0) / (q.0 - p.0).max(1e-15)));
    }
    if !closed {
        return if u < g[0].0 { g[0].1 } else { g[n - 1].1 };
    }
    let (p, q, period) = (g[n - 1], g[0], b - a);
    let span = q.0 + period - p.0;
    let x = if u >= p.0 { u - p.0 } else { u + period - p.0 };
    p.1.lerp(q.1, step(x / span.max(1e-15)))
}
