// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet of four-sided patches with fewer control points
//! (docs/design/surface-options.md §13).
//!
//! Patches that share a border are thinned together along it, by the same
//! knots, so the border stays one curve and a smooth join stays smooth. What
//! does not fit that picture is left as it is.

use crate::brep::Solid;
use crate::bspline::{lighter, lines_of, with_lines, BsplineCurve, BsplineSurface, Lines};
use crate::curve::Curve;
use crate::surface::Surface;
use std::sync::Arc;

/// Border curve and patch agree this well, mm.
const SAME: f64 = 1e-9;

/// What thinning a sheet did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lightened {
    /// Control points of all patches before and after.
    pub before: usize,
    pub after: usize,
    /// No place of the sheet has moved further, mm.
    pub bound: f64,
}

/// The border of `s` a loop runs along at place `side`: u at the start of v, v
/// at the end of u, u at the end of v, v at the start of u.
fn border(s: &BsplineSurface, side: usize) -> Option<BsplineCurve> {
    let [u, v] = s.domain();
    let made = match side {
        0 => s.iso(1, v[0]),
        1 => s.iso(0, u[1]),
        2 => s.iso(1, v[1]),
        _ => s.iso(0, u[0]),
    };
    made.ok()
}

fn same(a: &BsplineCurve, b: &BsplineCurve) -> bool {
    a.knots() == b.knots()
        && a.points().len() == b.points().len()
        && (a.points().iter().zip(b.points())).all(|(p, q)| p.distance(*q) <= SAME)
}

fn points(patches: &[BsplineSurface]) -> usize {
    patches.iter().map(|s| s.count()[0] * s.count()[1]).sum()
}

/// `sheet` with as few control points as keep every place within `tolerance`
/// (mm), and what that did.
pub fn lighter_sheet(sheet: &Solid, tolerance: f64) -> (Solid, Lightened) {
    let faces: Option<Vec<BsplineSurface>> = (sheet.faces.iter())
        .map(|f| match &f.surface {
            Surface::Bspline(s) if s.periodic() == [false; 2] => Some((**s).clone()),
            _ => None,
        })
        .collect();
    let same_sheet = |count: usize| {
        let told = Lightened {
            before: count,
            after: count,
            bound: 0.0,
        };
        (sheet.clone(), told)
    };
    let Some(mut patches) = faces else {
        return same_sheet(0);
    };
    let before = points(&patches);
    match thinned(sheet, &mut patches, tolerance) {
        Some((out, bound)) => (
            out,
            Lightened {
                before,
                after: points(&patches),
                bound,
            },
        ),
        None => same_sheet(before),
    }
}

fn thinned(sheet: &Solid, patches: &mut [BsplineSurface], tolerance: f64) -> Option<(Solid, f64)> {
    // Which border of which patch every edge is.
    let mut uses: Vec<Vec<(usize, usize)>> = vec![Vec::new(); sheet.edges.len()];
    for (f, face) in sheet.faces.iter().enumerate() {
        let [around] = face.loops.as_slice() else {
            return None;
        };
        if around.len() != 4 {
            return None;
        }
        for (side, c) in around.iter().enumerate() {
            let Curve::Bspline(curve) = &sheet.edges[c.edge].curve else {
                return None;
            };
            if !same(curve, &border(&patches[f], side)?) {
                return None;
            }
            uses[c.edge].push((f, side));
        }
    }
    // The directions of patches that must have the same knots: 2 f + u or v.
    let mut group: Vec<usize> = (0..2 * patches.len()).collect();
    for edge in &uses {
        for w in edge.windows(2) {
            let [a, b] = [w[0], w[1]].map(|(f, side)| group[2 * f + side % 2]);
            for g in &mut group {
                if *g == b {
                    *g = a;
                }
            }
        }
    }
    let mut bounds = vec![[0.0f64; 2]; patches.len()];
    let mut any = false;
    for dir in 0..2 {
        // Only what has not been thinned yet: a group may hold both ways.
        for g in 0..group.len() {
            let own: Vec<(usize, usize)> = (0..group.len())
                .filter(|&k| group[k] == g)
                .map(|k| (k / 2, k % 2))
                .collect();
            let first = |x: &(usize, usize)| x.1 == dir;
            if !own.first().is_some_and(first) {
                continue;
            }
            // Both ways of one patch in one group cannot go at once.
            if (own.iter()).any(|x| own.contains(&(x.0, 1 - x.1))) {
                continue;
            }
            let all: Vec<Lines> = own.iter().map(|x| lines_of(&patches[x.0], x.1)).collect();
            if all.iter().any(|l| l.knots != all[0].knots) {
                continue;
            }
            let joint = Lines {
                degree: all[0].degree,
                knots: all[0].knots.clone(),
                points: all.iter().flat_map(|l| l.points.clone()).collect(),
            };
            let made = lighter(&joint, 0.5 * tolerance);
            if made.removed == 0 {
                continue;
            }
            any = true;
            let mut at = 0;
            for (x, l) in own.iter().zip(&all) {
                let lines = Lines {
                    points: made.lines.points[at..at + l.points.len()].to_vec(),
                    ..made.lines.clone()
                };
                at += l.points.len();
                patches[x.0] = with_lines(&patches[x.0], x.1, &lines).ok()?;
                bounds[x.0][x.1] = made.bound;
            }
        }
    }
    if !any {
        return None;
    }
    let mut out = sheet.clone();
    for (face, s) in out.faces.iter_mut().zip(patches.iter()) {
        face.surface = Surface::Bspline(Arc::new(s.clone()));
    }
    for (edge, of) in out.edges.iter_mut().zip(&uses) {
        let Some(&(f, side)) = of.first() else {
            continue;
        };
        let curve = border(&patches[f], side)?;
        [edge.t0, edge.t1] = curve.domain();
        edge.curve = Curve::Bspline(Arc::new(curve));
    }
    let bound = bounds.iter().map(|b| b[0] + b[1]).fold(0.0, f64::max);
    Some((out, bound))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::check_sheet;
    use crate::curve::{Circle, Line};
    use crate::gsd_surface::{chain, sweep_explicit_law, Value};
    use glam::{DVec2, DVec3};

    #[test]
    fn a_swept_sheet_gets_light_and_stays_closed_up() {
        let profile = chain(&[(
            Curve::Line(Line {
                origin: DVec3::new(40.0, 0.0, 0.0),
                dir: DVec3::Z,
            }),
            [0.0, 10.0],
        )])
        .unwrap();
        let guide = chain(&[(
            Curve::Circle(Circle {
                center: DVec3::ZERO,
                x: DVec3::X,
                y: DVec3::Y,
                radius: 40.0,
            }),
            [0.0, 2.0],
        )])
        .unwrap();
        let turn = Value::Linear(0.0, 0.5);
        let full = sweep_explicit_law(&profile, &guide, None, &turn).unwrap();
        let (light, told) = lighter_sheet(&full, 0.01);
        assert!(told.after < told.before, "{told:?}");
        assert!(told.bound > 0.0 && told.bound <= 0.01);
        assert!(check_sheet(&light).is_ok());
        for (a, b) in full.faces.iter().zip(&light.faces) {
            let (Surface::Bspline(a), Surface::Bspline(b)) = (&a.surface, &b.surface) else {
                panic!("patches")
            };
            let [u, v] = a.domain();
            for i in 0..=20 {
                for j in 0..=20 {
                    let at = DVec2::new(
                        u[0] + (u[1] - u[0]) * f64::from(i) / 20.0,
                        v[0] + (v[1] - v[0]) * f64::from(j) / 20.0,
                    );
                    assert!(a.eval(at).distance(b.eval(at)) <= told.bound + 1e-9);
                }
            }
        }
    }
}
