// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cut line of a section view (docs/design/drawing-views.md): straight,
//! in parallel steps, or aligned, that is with bends whose legs are turned
//! into the plane of the first; how the kernel is asked to cut along it, and
//! how it and the other views made from a view follow that view when the
//! model changes: a cut goes on through the hole centre it was put on, an
//! auxiliary view stays square to its edge, a detail round its circle.

use crate::drawing::{CachedPrim, Frame, View, ViewCache, ViewKind};
use crate::drawing_dim::{GeomRef, RefPoint};
use crate::drawing_shape::Region;
use crate::drawing_view as dv;
use crate::drawing_view_look::Parts;
use glam::DVec2;
use kangal_kernel::brep::Solid;
use kangal_kernel::draw2d::ClipRegion;
use kangal_kernel::hlr::{BrokenOut, SectionLeg, SectionOptions, ViewFrame};
use serde::{Deserialize, Serialize};

/// Longer than any view, model mm.
const FAR: f64 = 1e6;

/// A hole centre a cut line follows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CutPin {
    /// The point of the cut line that lies on it (0 the start, 1 the end of
    /// the first cut, 2 that of the next, ...), or with `leg` the cut that
    /// runs through it (0 the first).
    pub on: usize,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub leg: bool,
    pub at: GeomRef,
}

/// The points of a cut line as given: its start, then the end of each cut.
#[derive(Clone, Debug, PartialEq)]
pub struct CutLine {
    pub points: Vec<DVec2>,
    pub flip: bool,
    pub aligned: bool,
}

impl CutLine {
    /// That of view kind `k`, when it is a section.
    pub fn of(k: &ViewKind) -> Option<CutLine> {
        let ViewKind::Section {
            from,
            to,
            flip,
            steps,
            aligned,
            ..
        } = k
        else {
            return None;
        };
        let ends = [from, to].into_iter().chain(steps);
        Some(CutLine {
            points: ends.map(|p| DVec2::from_array(*p)).collect(),
            flip: *flip,
            aligned: *aligned,
        })
    }

    /// The direction of the first cut.
    fn along(&self) -> Option<DVec2> {
        (self.points.get(1)? - self.points[0]).try_normalize()
    }

    /// Can the cut line go on to `p`? A stepped one runs on in the direction
    /// of its first cut, an aligned one does not turn back on itself.
    pub fn takes(&self, p: DVec2) -> bool {
        let (Some(d), Some(&end)) = (self.along(), self.points.last()) else {
            return false;
        };
        if !self.aligned {
            return (p - end).dot(d) > 1e-6;
        }
        let before = (end - self.points[self.points.len() - 2]).normalize_or_zero();
        (p - end)
            .try_normalize()
            .is_some_and(|n| n.dot(before) > -0.999 && p.distance(end) > 1e-6)
    }

    /// Its corners in the parent's view plane: an aligned one's points; a
    /// stepped one turns square at the end of each cut.
    pub fn corners(&self) -> Vec<DVec2> {
        let Some(d) = self.along() else {
            return self.points.clone();
        };
        if self.aligned {
            return self.points.clone();
        }
        let mut out = self.points[..2].to_vec();
        for w in self.points[1..].windows(2) {
            // Square to the line at the last end, then along it.
            out.push(w[1] - d * (w[1] - w[0]).dot(d));
            out.push(w[1]);
        }
        out
    }

    /// The further cuts of a section whose first lies in `frame`.
    fn legs(&self, frame: &ViewFrame) -> Vec<SectionLeg> {
        let Some(d) = self.along() else {
            return Vec::new();
        };
        let mut start = self.points[1].dot(d);
        let mut out = Vec::new();
        for w in self.points[1..].windows(2) {
            if !self.aligned {
                let offset = (w[1] - self.points[0]).dot(dv::across_look(d, self.flip));
                out.push(SectionLeg {
                    start,
                    frame: ViewFrame {
                        origin: frame.origin + frame.look() * offset,
                        ..*frame
                    },
                });
                start = w[1].dot(d);
                continue;
            }
            // The parent's plane in space: along the first cut, and across it.
            let (l, m) = (frame.x * d.x + frame.y * d.y, frame.y * d.x - frame.x * d.y);
            let across = -frame.look() * if self.flip { -1.0 } else { 1.0 };
            let foot = self.points[0] - d * self.points[0].dot(d);
            let turn = (w[1] - w[0]).normalize_or_zero();
            let ln = l * turn.dot(d) + across * turn.dot(d.perp());
            let corner = w[0] - foot;
            let origin = frame.origin + l * corner.dot(d) + across * corner.dot(d.perp());
            out.push(SectionLeg {
                start,
                frame: ViewFrame {
                    origin: origin - ln * start,
                    x: (ln * d.x - m * d.y).normalize(),
                    y: (ln * d.y + m * d.x).normalize(),
                },
            });
            start += w[0].distance(w[1]);
        }
        out
    }
}

/// The parts a section leaves whole.
pub(crate) fn left_whole(view: &View, parts: &Parts) -> Vec<usize> {
    let whole = |row: &usize| {
        parts
            .names
            .get(*row)
            .is_some_and(|n| view.look.leaves_whole(n))
    };
    (0..parts.rows.len())
        .filter(|i| whole(&parts.rows[*i]))
        .collect()
}

/// How the kernel cuts section view `view` of a source with `parts`.
pub fn section_options(view: &View, parts: &Parts) -> SectionOptions {
    let line = CutLine::of(&view.kind);
    let frame = view.frame.view_frame();
    // Each plane of an aligned cut meets a rib in its own way.
    let turned = line.as_ref().is_some_and(|l| l.aligned);
    SectionOptions {
        ribs: match turned {
            true => Vec::new(),
            false => parts.ribs_along(frame.look()),
        },
        whole: left_whole(view, parts),
        depth: view.look.depth,
        cut_only: view.look.cut_only,
        along: line.as_ref().and_then(CutLine::along).unwrap_or_default(),
        legs: line.map_or_else(Vec::new, |l| l.legs(&frame)),
    }
}

/// How the openings of `view` are cut.
pub fn opened_options(view: &View, parts: &Parts) -> SectionOptions {
    SectionOptions {
        whole: left_whole(view, parts),
        ribs: parts.ribs_along(view.frame.view_frame().look()),
        ..Default::default()
    }
}

/// The openings of `view` for the kernel; a half reaches past `solids`.
pub fn openings(view: &View, solids: &[&Solid]) -> Vec<BrokenOut> {
    let frame = view.frame.view_frame();
    let reach = solids
        .iter()
        .flat_map(|s| {
            let middles = s.edges.iter().map(|e| e.eval((e.t0 + e.t1) / 2.0));
            s.vertices.iter().copied().chain(middles)
        })
        .map(|p| frame.to_plane(p).length())
        .fold(1.0_f64, f64::max);
    let of = view.shape.openings.iter();
    of.map(|o| BrokenOut {
        profile: o.region.polygon(4.0 * reach),
        depth: o.depth,
    })
    .collect()
}

/// The planes view `view` looks at, each with the part of the view it fills
/// (absent: all of it): one, or one for each leg of an aligned cut.
pub fn panes(view: &View) -> Vec<(ViewFrame, Option<ClipRegion>)> {
    let frame = view.frame.view_frame();
    let line = CutLine::of(&view.kind).filter(|l| l.aligned);
    let Some((line, d)) = line.and_then(|l| Some((l.along()?, l)).map(|(d, l)| (l, d))) else {
        return vec![(frame, None)];
    };
    let legs = line.legs(&frame);
    (0..=legs.len())
        .map(|k| {
            let leg = k.checked_sub(1).map(|i| &legs[i]);
            let lo = leg.map_or(-FAR, |l| l.start);
            let hi = legs.get(k).map_or(FAR, |l| l.start);
            let at = |t: f64, u: f64| d * t + d.perp() * u;
            let strip = vec![at(lo, -FAR), at(hi, -FAR), at(hi, FAR), at(lo, FAR)];
            (
                leg.map_or(frame, |l| l.frame),
                Some(ClipRegion::Polygon(strip)),
            )
        })
        .collect()
}

// ---- Following the parent ------------------------------------------------------------------

/// The centre of the circle or arc of `v` nearest to `p` within `tol`.
pub fn centre_at(v: &View, p: DVec2, tol: f64) -> Option<GeomRef> {
    nearest_centre(v, tol, |c| c.distance(p))
}

/// The axis nearest to `p`, within `tol`, of a round body or hole seen
/// side-on in `v`, as a place along `across` (the view's x or y): midway
/// between the two outlines of one curved face.
pub fn axis_at(v: &View, p: DVec2, across: DVec2, tol: f64) -> Option<f64> {
    let mut sides = std::collections::BTreeMap::<[usize; 2], Vec<(usize, f64)>>::new();
    for e in &v.cache.edges {
        let (CachedPrim::Line { a, b }, Some([solid, n])) = (&e.prim, e.source) else {
            continue;
        };
        let (a, b) = (DVec2::from_array(*a), DVec2::from_array(*b));
        if (b - a).dot(across).abs() > 1e-6 {
            continue;
        }
        if let Some((face, k)) = kangal_kernel::hlr::silhouette_of(n) {
            let at = a.dot(across);
            sides.entry([solid, face]).or_default().push((k, at));
        }
    }
    let far = |x: &f64| (x - p.dot(across)).abs();
    let middles = sides.values().flat_map(|s| {
        let first = s[0];
        let other = s.iter().filter(move |o| o.0 != first.0);
        other.map(move |o| (first.1 + o.1) / 2.0)
    });
    middles
        .filter(|x| far(x) <= tol)
        .min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// The centre nearest to the segment `a`-`b`, beside it, within `tol`.
pub fn centre_on(v: &View, a: DVec2, b: DVec2, tol: f64) -> Option<GeomRef> {
    let d = (b - a).try_normalize()?;
    let long = a.distance(b);
    nearest_centre(v, tol, |c| {
        let t = (c - a).dot(d);
        if (0.0..=long).contains(&t) {
            (c - a).perp_dot(d).abs()
        } else {
            f64::INFINITY
        }
    })
}

fn nearest_centre(v: &View, tol: f64, far: impl Fn(DVec2) -> f64) -> Option<GeomRef> {
    let mut best: Option<(f64, GeomRef)> = None;
    for e in &v.cache.edges {
        let (CachedPrim::Circle { center, .. } | CachedPrim::Arc { center, .. }, Some(edge)) =
            (&e.prim, e.source)
        else {
            continue;
        };
        let d = far(DVec2::from_array(*center));
        if d <= tol && best.as_ref().is_none_or(|b| d < b.0 - 1e-9) {
            let at = GeomRef {
                edge,
                point: Some(RefPoint::Center),
                last: e.prim.clone(),
                among: Some(crate::drawing_dim::edges_shown(&v.cache)),
                crossing: None,
            };
            best = Some((d, at));
        }
    }
    best.map(|b| b.1)
}

/// Puts the cut line `points` on the hole centres of `parent` it passes
/// within `tol`, and says which they are: a bend of an aligned cut on a
/// centre, then each cut through one.
pub fn pin(parent: &View, points: &mut [DVec2], aligned: bool, tol: f64) -> Vec<CutPin> {
    let mut pins: Vec<CutPin> = Vec::new();
    let last = points.len() - 1;
    if aligned {
        for (i, p) in points.iter_mut().enumerate().take(last).skip(1) {
            if let Some(at) = centre_at(parent, *p, tol) {
                *p = at.point();
                pins.push(CutPin {
                    on: i,
                    leg: false,
                    at,
                });
            }
        }
    }
    for k in 0..last {
        // A cut between two centres is fixed by them.
        let held = |i: usize| pins.iter().any(|p| !p.leg && p.on == i);
        if held(k) && held(k + 1) {
            continue;
        }
        // The centre the bend lies on does not say which way the cut goes.
        let (mut a, mut b) = (points[k], points[k + 1]);
        if !aligned && k > 0 {
            let d = (points[1] - points[0]).normalize_or_zero();
            a = b - d * (b - a).dot(d);
        }
        let clear = (b - a).normalize_or_zero() * 2.0 * tol;
        if held(k) {
            a += clear;
        }
        if held(k + 1) {
            b -= clear;
        }
        let Some(at) = centre_on(parent, a, b, tol) else {
            continue;
        };
        let pin = CutPin {
            on: k,
            leg: true,
            at,
        };
        lead(points, aligned, &pins, &pin);
        pins.push(pin);
    }
    pins
}

/// Moves cut `pin.on` of `points` through the centre `pin` is on: parallel,
/// or for an aligned cut turned about its bend.
fn lead(points: &mut [DVec2], aligned: bool, pins: &[CutPin], pin: &CutPin) {
    let (k, to) = (pin.on, pin.at.point());
    if k + 1 >= points.len() {
        return;
    }
    if !aligned {
        let d = (points[1] - points[0]).normalize_or_zero();
        let off = d.perp() * (to - points[k + 1]).dot(d.perp());
        points[k + 1] += off;
        if k == 0 {
            points[0] += off;
        }
        return;
    }
    // About the bend it starts from; the first about its end.
    let held = |i: usize| pins.iter().any(|p| !p.leg && p.on == i);
    let (hub, end) = if (held(k + 1) && !held(k)) || (k == 0 && points.len() > 2) {
        (k + 1, k)
    } else {
        (k, k + 1)
    };
    let long = points[hub].distance(points[end]);
    if let Some(d) = (to - points[hub]).try_normalize() {
        points[end] = points[hub] + d * long;
    }
}

/// Looks the centres of `pins` up again and moves `points` with them.
fn follow_pins(points: &mut [DVec2], aligned: bool, pins: &mut [CutPin], cache: &ViewCache) {
    for p in pins.iter_mut() {
        p.at.resolve(cache);
        if let (false, Some(q)) = (p.leg, points.get_mut(p.on)) {
            *q = p.at.point();
        }
    }
    for p in pins.iter().filter(|p| p.leg) {
        lead(points, aligned, pins, p);
    }
}

/// Lets `child`, made from `parent`, follow what the parent shows now.
pub fn follow(parent: &View, child: &mut View) {
    let pf = parent.frame.view_frame();
    match &mut child.kind {
        ViewKind::Section {
            from,
            to,
            flip,
            steps,
            aligned,
            pins,
            ..
        } if !pins.is_empty() => {
            let ends = [*from, *to].into_iter().chain(steps.iter().copied());
            let mut points: Vec<DVec2> = ends.map(DVec2::from_array).collect();
            follow_pins(&mut points, *aligned, pins, &parent.cache);
            let Some(f) = dv::section_frame(&pf, points[0], points[1], *flip) else {
                return;
            };
            *from = points[0].to_array();
            *to = points[1].to_array();
            *steps = points[2..].iter().map(|p| p.to_array()).collect();
            child.frame = Frame::of(&f);
        }
        ViewKind::Auxiliary {
            angle, flip, edge, ..
        } => {
            let Some(e) = edge.as_mut() else {
                return;
            };
            e.resolve(&parent.cache);
            let Some(now) = e.line().and_then(|l| square_to(l, *angle)) else {
                return;
            };
            if let Some(f) = dv::auxiliary_frame(&pf, now, *flip) {
                *angle = now;
                child.frame = Frame::of(&f);
            }
        }
        ViewKind::Detail {
            center,
            outline,
            pin: Some(pin),
            ..
        } => {
            let before = pin.point();
            pin.resolve(&parent.cache);
            let by = pin.point() - before;
            for p in outline.iter_mut().chain([center]) {
                *p = (DVec2::from_array(*p) + by).to_array();
            }
        }
        _ => {}
    }
}

/// The angle of line `l`, degrees, the one of its two directions nearer to
/// `like`.
pub fn square_to(l: (DVec2, DVec2), like: f64) -> Option<f64> {
    let d = (l.1 - l.0).try_normalize()?;
    let a = d.y.atan2(d.x).to_degrees();
    Some(a + ((like - a) / 180.0).round() * 180.0)
}

/// Is `region` something a view of box `lo`-`hi` shows a part of?
pub fn region_meets(region: &Region, lo: DVec2, hi: DVec2) -> bool {
    use kangal_kernel::draw2d::Prim;
    let corners = vec![lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
    let part = Prim::Area {
        loops: vec![corners],
        pattern: None,
    };
    !part.clipped(&region.clip(FAR), true).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(points: &[(f64, f64)], aligned: bool) -> CutLine {
        CutLine {
            points: points.iter().map(|(x, y)| DVec2::new(*x, *y)).collect(),
            flip: false,
            aligned,
        }
    }

    #[test]
    fn a_stepped_cut_line_turns_square_at_each_end() {
        let l = line(
            &[(0.0, 10.0), (40.0, 10.0), (80.0, 30.0), (100.0, 5.0)],
            false,
        );
        let want = [
            (0.0, 10.0),
            (40.0, 10.0),
            (40.0, 30.0),
            (80.0, 30.0),
            (80.0, 5.0),
            (100.0, 5.0),
        ];
        assert_eq!(l.corners(), want.map(|(x, y)| DVec2::new(x, y)));
        assert!(line(&[(0.0, 10.0), (40.0, 10.0)], false).takes(DVec2::new(41.0, -5.0)));
        assert!(!l.takes(DVec2::new(60.0, 0.0)));
        // An aligned one goes on anywhere but straight back.
        let bent = line(&[(0.0, 10.0), (40.0, 10.0)], true);
        assert!(bent.takes(DVec2::new(20.0, -30.0)));
        assert!(!bent.takes(DVec2::new(20.0, 10.0)));
    }

    #[test]
    fn a_bent_leg_goes_on_from_the_corner_in_space() {
        // From above, down the y axis to the middle, then 30 degrees below
        // the horizontal.
        let parent = ViewFrame {
            origin: glam::DVec3::ZERO,
            x: glam::DVec3::X,
            y: glam::DVec3::Y,
        };
        let (s, c) = (-30f64).to_radians().sin_cos();
        let end = DVec2::new(70.0 * c, 70.0 * s);
        for flip in [false, true] {
            let mut l = line(&[(0.0, 70.0), (0.0, 0.0), (end.x, end.y)], true);
            l.flip = flip;
            let f = dv::section_frame(&parent, l.points[0], l.points[1], flip).unwrap();
            let leg = &l.legs(&f)[0];
            let tip = leg.frame.to_plane(end.extend(0.0));
            // Down the paper, 70 below the corner; in the plane of the leg.
            assert!((tip - DVec2::new(0.0, -70.0)).length() < 1e-9, "{tip}");
            let off = (end.extend(0.0) - leg.frame.origin).dot(leg.frame.look());
            assert!(off.abs() < 1e-9);
            // Both look to the same side of the line.
            let turn = f.look().truncate().perp_dot(DVec2::NEG_Y);
            let turned = leg.frame.look().truncate().perp_dot(end.normalize());
            assert!((turn - turned).abs() < 1e-9, "{turn} {turned}");
        }
    }
}
