// SPDX-License-Identifier: AGPL-3.0-or-later
//! Broken-out sections (docs/design/drawing-views.md): inside an outline
//! drawn on the view the material in front of a plane is taken away, so that
//! a keyway, a centre hole or a bolt is seen inside while the rest of the
//! view stays as it is. The plane lies at a depth from the front of the
//! part, or through the axis of the hole or round body under the outline.

use super::marks::revolution;
use super::model::Model;
use super::section::{one_plane, SectionOptions};
use super::{check, cut_source, project, HlrError, HlrOptions, ProjectedEdge, ViewFrame};
use crate::brep::Solid;
use crate::draw2d::{ClipRegion, Prim};
use crate::tess::tessellate;
use glam::{DVec2, DVec3};

/// One broken-out part of a view.
#[derive(Clone, Debug, PartialEq)]
pub struct BrokenOut {
    /// Its outline in the view plane, closed.
    pub profile: Vec<DVec2>,
    /// How far behind the foremost point of the solids the plane lies;
    /// absent: through the axis of the hole (else of the round body) under
    /// the outline.
    pub depth: Option<f64>,
}

/// A view with its broken-out parts.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct OpenedView {
    pub edges: Vec<ProjectedEdge>,
    /// The cut faces, as those of a [`super::Section`].
    pub faces: Vec<Vec<Vec<DVec2>>>,
    pub owners: Vec<usize>,
    /// The parts of the outlines that run over material taken away: where
    /// the break line is drawn.
    pub borders: Vec<Vec<DVec2>>,
}

/// Project `solids` as [`project`] does, with `openings` broken out of them;
/// `how` names the solids left whole. An edge seen in opening `k` has its
/// source marked with cut `k + 1` ([`cut_source`]).
pub fn broken_out(
    solids: &[&Solid],
    frame: &ViewFrame,
    opts: &HlrOptions,
    how: &SectionOptions,
    openings: &[BrokenOut],
) -> Result<OpenedView, HlrError> {
    check(frame)?;
    let regions: Vec<ClipRegion> = openings
        .iter()
        .map(|o| ClipRegion::Polygon(o.profile.clone()))
        .collect();
    let mut out = OpenedView::default();
    for e in project(solids, frame, opts)? {
        keep(&e, 0, None, &regions, &mut out.edges);
    }
    let ids: Vec<usize> = (0..solids.len()).collect();
    let model = Model::new(solids, &ids, frame)?;
    // A break line runs over what is cut, not over a bolt left whole.
    let is_cut = |i: &usize| !how.whole.contains(i);
    let cut_ids: Vec<usize> = ids.iter().copied().filter(is_cut).collect();
    let cut_solids: Vec<&Solid> = cut_ids.iter().map(|i| solids[*i]).collect();
    let cut_model = Model::new(&cut_solids, &cut_ids, frame)?;
    for (k, o) in openings.iter().enumerate() {
        let level = match o.depth {
            Some(d) => front(solids, frame) + d,
            None => axis_level(&model, frame, &o.profile).ok_or(HlrError::NoAxis(k))?,
        };
        let plane = ViewFrame {
            origin: frame.origin + frame.look() * level,
            ..*frame
        };
        let cut = SectionOptions {
            whole: how.whole.clone(),
            ribs: how.ribs.clone(),
            ..Default::default()
        };
        let s = one_plane(solids, &plane, opts, &cut)?;
        // An outline drawn over an earlier one leaves that as it is.
        for e in &s.edges {
            keep(e, k + 1, Some(&regions[k]), &regions[..k], &mut out.edges);
        }
        for (face, owner) in s.faces.into_iter().zip(s.owners) {
            for loops in cut_area(face, &regions[k], &regions[..k]) {
                out.faces.push(loops);
                out.owners.push(owner);
            }
        }
        out.borders.extend(border(&cut_model, &plane, &o.profile));
    }
    Ok(out)
}

/// Adds what is left of `e`, seen in cut `cut`, inside `inside` and outside
/// all of `outside`.
fn keep(
    e: &ProjectedEdge,
    cut: usize,
    inside: Option<&ClipRegion>,
    outside: &[ClipRegion],
    out: &mut Vec<ProjectedEdge>,
) {
    let mut prims = match inside {
        Some(r) => e.prim.clipped(r, true),
        None => vec![e.prim.clone()],
    };
    for r in outside {
        prims = prims.iter().flat_map(|p| p.clipped(r, false)).collect();
    }
    out.extend(prims.into_iter().map(|prim| ProjectedEdge {
        prim,
        source: e.source.map(|(s, n)| (s, cut_source(cut, n))),
        ..e.clone()
    }));
}

/// The loops of a cut face inside `inside` and outside all of `outside`.
fn cut_area(
    face: Vec<Vec<DVec2>>,
    inside: &ClipRegion,
    outside: &[ClipRegion],
) -> Vec<Vec<Vec<DVec2>>> {
    let area = Prim::Area {
        loops: face,
        pattern: None,
    };
    let mut parts = area.clipped(inside, true);
    for r in outside {
        parts = parts.iter().flat_map(|p| p.clipped(r, false)).collect();
    }
    parts
        .into_iter()
        .filter_map(|p| match p {
            Prim::Area { loops, .. } if !loops.is_empty() => Some(loops),
            _ => None,
        })
        .collect()
}

/// How far along the line of sight a point lies behind the view plane.
fn level(frame: &ViewFrame, p: DVec3) -> f64 {
    (p - frame.origin).dot(frame.look())
}

/// The level of the foremost point of `solids`: on an edge, exactly, else
/// that of the display triangles.
fn front(solids: &[&Solid], frame: &ViewFrame) -> f64 {
    const PARTS: usize = 32;
    let mut best = f64::INFINITY;
    for s in solids {
        for t in &tessellate(s).tris {
            best = t.p.iter().fold(best, |b, p| b.min(level(frame, *p)));
        }
        for e in &s.edges {
            let at = |k: f64| level(frame, e.eval(e.t0 + (e.t1 - e.t0) * k));
            let step = 1.0 / PARTS as f64;
            let Some(k) = (0..=PARTS)
                .map(|i| i as f64 * step)
                .min_by(|a, b| at(*a).total_cmp(&at(*b)))
            else {
                continue;
            };
            let (mut lo, mut hi) = ((k - step).max(0.0), (k + step).min(1.0));
            for _ in 0..60 {
                let third = (hi - lo) / 3.0;
                if at(lo + third) < at(hi - third) {
                    hi -= third;
                } else {
                    lo += third;
                }
            }
            best = best.min(at((lo + hi) / 2.0)).min(at(0.0)).min(at(1.0));
        }
    }
    best
}

/// How much of the segment `a`-`b` lies inside the closed `profile`, its edge
/// included: a half section ends on the axis it is cut through.
fn length_inside(profile: &[DVec2], a: DVec2, b: DVec2) -> f64 {
    const PARTS: usize = 64;
    let region = ClipRegion::Polygon(profile.to_vec());
    let slack = 1e-6 * a.distance(b).max(1.0);
    let on_edge = |p: DVec2| {
        (0..profile.len()).any(|i| {
            let (c, d) = (profile[i], profile[(i + 1) % profile.len()]);
            let t = (p - c).dot(d - c) / (d - c).length_squared().max(f64::MIN_POSITIVE);
            p.distance(c.lerp(d, t.clamp(0.0, 1.0))) <= slack
        })
    };
    let inside = (0..PARTS)
        .map(|i| a.lerp(b, (i as f64 + 0.5) / PARTS as f64))
        .filter(|p| region.contains(*p) || on_edge(*p))
        .count();
    a.distance(b) * inside as f64 / PARTS as f64
}

/// The level of the axis under outline `profile`: of a hole when there is
/// one, else of a round body; the one with the most of its axis inside, the
/// foremost of equals.
fn axis_level(m: &Model, frame: &ViewFrame, profile: &[DVec2]) -> Option<f64> {
    let look = frame.look();
    let mut best: Option<(bool, f64, f64)> = None;
    for (si, s) in m.solids.iter().enumerate() {
        for (fi, f) in s.faces.iter().enumerate() {
            let (Some((o, z, _)), Some(chart)) = (revolution(&f.surface), &m.charts[si][fi]) else {
                continue;
            };
            let turn = chart.hi.x - chart.lo.x;
            if z.dot(look).abs() > 1e-6 || turn < std::f64::consts::PI - 1e-6 {
                continue;
            }
            let ends = f.loops.iter().flatten().flat_map(|ce| {
                let e = &s.edges[ce.edge];
                (0..=16).map(move |k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 16.0))
            });
            let (lo, hi) = ends
                .map(|p| (p - o).dot(z))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), t| {
                    (l.min(t), h.max(t))
                });
            if lo >= hi {
                continue;
            }
            let on = |t: f64| frame.to_plane(o + z * t);
            let inside = length_inside(profile, on(lo), on(hi));
            let at = level(frame, o);
            let better = best.is_none_or(|(hole, most, front)| {
                let tie = 1e-6 * most.max(1.0);
                (f.reversed && !hole)
                    || (f.reversed == hole
                        && (inside > most + tie || (inside > most - tie && at < front)))
            });
            if inside > 1e-6 && better {
                best = Some((f.reversed, inside, at));
            }
        }
    }
    best.map(|(_, _, at)| at)
}

/// The runs of outline `profile` with material in front of `plane`.
fn border(m: &Model, plane: &ViewFrame, profile: &[DVec2]) -> Vec<Vec<DVec2>> {
    let n = profile.len();
    let around: f64 = (0..n)
        .map(|i| profile[i].distance(profile[(i + 1) % n]))
        .sum();
    let step = (around / 400.0).max(1e-9);
    let covered = |p: DVec2| m.hidden(plane.origin + plane.x * p.x + plane.y * p.y);
    let mut runs: Vec<Vec<DVec2>> = Vec::new();
    let mut open = false;
    for i in 0..n {
        let (a, b) = (profile[i], profile[(i + 1) % n]);
        let parts = (a.distance(b) / step).ceil().max(1.0) as usize;
        for k in 0..parts {
            let at = |k: usize| a.lerp(b, k as f64 / parts as f64);
            if !covered(at(k).midpoint(at(k + 1))) {
                open = false;
                continue;
            }
            if !open {
                runs.push(vec![at(k)]);
                open = true;
            }
            let run = runs.last_mut().expect("a run was begun");
            // Straight on: only its end moves.
            if k > 0 && run.len() > 1 {
                run.pop();
            }
            run.push(at(k + 1));
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::{subtract, BooleanResult};
    use crate::draw2d::signed_area;
    use crate::geom::Frame;
    use crate::primitive::make_cylinder;

    /// A shaft Ø40 x 100 along x with a centre hole Ø10 x 30 in its left end.
    fn shaft() -> Solid {
        let along = |x: f64| Frame::new(DVec3::new(x, 0.0, 0.0), DVec3::X, DVec3::Y).unwrap();
        let body = make_cylinder(&along(0.0), 20.0, 100.0).unwrap();
        let hole = make_cylinder(&along(-5.0), 5.0, 35.0).unwrap();
        match subtract(&body, &hole).unwrap() {
            BooleanResult::Solid { solid, .. } => solid,
            BooleanResult::Empty => panic!("nothing left"),
        }
    }

    fn front_view() -> ViewFrame {
        ViewFrame {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Z,
        }
    }

    fn window() -> Vec<DVec2> {
        [(-10.0, -12.0), (50.0, -12.0), (50.0, 12.0), (-10.0, 12.0)]
            .map(|(x, y)| DVec2::new(x, y))
            .to_vec()
    }

    fn hatched(v: &OpenedView) -> f64 {
        v.faces.iter().flatten().map(|l| signed_area(l)).sum()
    }

    fn opened(depth: Option<f64>) -> OpenedView {
        let s = shaft();
        let o = BrokenOut {
            profile: window(),
            depth,
        };
        let opts = HlrOptions::default();
        broken_out(
            &[&s],
            &front_view(),
            &opts,
            &SectionOptions::default(),
            &[o],
        )
        .unwrap()
    }

    #[test]
    fn a_centre_hole_is_opened_through_its_axis() {
        let v = opened(None);
        // 50 x 24 of the shaft less the 30 x 10 of the hole.
        assert!(
            (hatched(&v) - (50.0 * 24.0 - 300.0)).abs() < 1e-6,
            "{}",
            hatched(&v)
        );
        // Its walls are seen, at z = 5 and -5 from 0 to 30.
        let walls = v.edges.iter().filter(|e| {
            matches!(e.prim, Prim::Line { a, b }
                if (a.y.abs() - 5.0).abs() < 1e-6 && (b.y.abs() - 5.0).abs() < 1e-6
                    && (a.distance(b) - 30.0).abs() < 1e-6)
        });
        assert_eq!(walls.count(), 2, "{:#?}", v.edges);
        // The shaft's outlines above and below stay whole.
        assert!(v.edges.iter().any(|e| {
            matches!(e.prim, Prim::Line { a, b }
                if (a.y - 20.0).abs() < 1e-6 && (a.distance(b) - 100.0).abs() < 1e-6)
        }));
        // The break line runs over the shaft only: 50 above, 24 at the
        // side, 50 below.
        let long: f64 = v
            .borders
            .iter()
            .flat_map(|r| r.windows(2).map(|w| w[0].distance(w[1])))
            .sum();
        assert!((long - 124.0).abs() < 1.0, "{long}");
    }

    #[test]
    fn a_half_section_ends_on_the_axis_it_is_cut_through() {
        // A sleeve Ø60 along z with a bore Ø20, 50 long, and beside it on the
        // right a hole Ø8, 10 deep, whose axis lies 15 nearer the eye.
        let up =
            |x: f64, y: f64, z: f64| Frame::new(DVec3::new(x, y, z), DVec3::Z, DVec3::X).unwrap();
        let mut body = make_cylinder(&up(0.0, 0.0, 0.0), 30.0, 50.0).unwrap();
        for (at, r, l) in [
            (up(0.0, 0.0, -5.0), 10.0, 60.0),
            (up(15.0, -15.0, 40.0), 4.0, 20.0),
        ] {
            let tool = make_cylinder(&at, r, l).unwrap();
            body = match subtract(&body, &tool).unwrap() {
                BooleanResult::Solid { solid, .. } => solid,
                BooleanResult::Empty => panic!("nothing left"),
            };
        }
        let right = [(0.0, -200.0), (200.0, -200.0), (200.0, 200.0), (0.0, 200.0)];
        let o = BrokenOut {
            profile: right.map(|(x, y)| DVec2::new(x, y)).to_vec(),
            depth: None,
        };
        let how = SectionOptions::default();
        let v = broken_out(&[&body], &front_view(), &HlrOptions::default(), &how, &[o]).unwrap();
        // Through the bore: the wall, 20 x 50.
        assert!((hatched(&v) - 1000.0).abs() < 1e-6, "{}", hatched(&v));
    }

    #[test]
    fn a_part_left_whole_gets_no_break_line() {
        let s = shaft();
        let o = BrokenOut {
            profile: window(),
            depth: None,
        };
        let how = SectionOptions {
            whole: vec![0],
            ..Default::default()
        };
        let v = broken_out(&[&s], &front_view(), &HlrOptions::default(), &how, &[o]).unwrap();
        assert!(
            v.faces.is_empty() && v.borders.is_empty(),
            "{:?}",
            v.borders
        );
    }

    #[test]
    fn a_depth_is_measured_from_the_front_of_the_part() {
        // 20 from the front is the axis; 12 passes above the hole.
        assert!((hatched(&opened(Some(20.0))) - 900.0).abs() < 1e-6);
        assert!((hatched(&opened(Some(12.0))) - 1200.0).abs() < 1e-6);
    }
}
