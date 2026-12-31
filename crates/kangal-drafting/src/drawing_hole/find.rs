// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which hole of the part an edge of a view belongs to, and the notes of a
//! view told again after the part changed.

use super::{HoleSource, HoleSpec};
use crate::drawing::{CachedPrim, View};
use crate::drawing_annot::{hole_circles, AnnotKind, Target};
use crate::drawing_dim::{GeomRef, StoredTolerance};
use glam::DVec2;
use kangal_kernel::brep::Solid;

const SQUARE: f64 = 1e-6;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-4 * (1.0 + b.abs())
}

/// How well a hole fits what was clicked, the least first: another feature
/// than the one known, one that goes towards the eye, how far off.
type Fit = (bool, bool, f64);

/// The hole of `holes` that edge `r` of view `v`, clicked at `q`, belongs to:
/// one seen from above by a circle of it, one seen from the side by its
/// outline. `known`: the feature it was before.
pub fn at<'a>(
    holes: &'a [HoleSource],
    v: &View,
    r: &GeomRef,
    q: DVec2,
    known: Option<&str>,
) -> Option<&'a HoleSource> {
    let frame = v.frame.view_frame();
    let look = frame.look().normalize_or_zero();
    let mut best: Option<(Fit, &HoleSource)> = None;
    for h in holes {
        let other = known.is_some_and(|k| k != h.spec.feature);
        for [top, dir] in &h.places {
            let p = frame.to_plane(*top);
            let fit = match &r.last {
                CachedPrim::Circle { center, radius } | CachedPrim::Arc { center, radius, .. } => {
                    let off = DVec2::from_array(*center).distance(p);
                    let faces = dir.cross(look).length() <= SQUARE;
                    let same = h.spec.radii().iter().any(|s| near(*radius, *s));
                    // The feature known has a new size: its circle counts.
                    let same = same || (known.is_some() && !other);
                    let there = off <= 1e-4 * (1.0 + p.length());
                    (faces && same && there).then(|| (other, dir.dot(look) < 0.0, off))
                }
                CachedPrim::Line { a, .. } => {
                    let across = dir.dot(look).abs() <= SQUARE;
                    let along = (frame.to_plane(*top + *dir) - p).normalize_or_zero();
                    let off = (DVec2::from_array(*a) - p).perp_dot(along).abs();
                    let down = (q - p).dot(along);
                    let inside = (-1e-3..=h.reach + 1e-3).contains(&down);
                    let same = h.spec.radii().iter().any(|s| near(off, *s));
                    (across && same && inside).then_some((other, false, down.abs()))
                }
                CachedPrim::Polyline { .. } => None,
            };
            let Some(fit) = fit else { continue };
            let better = |b: &(Fit, &HoleSource)| {
                (fit.0, fit.1) < (b.0 .0, b.0 .1)
                    || ((fit.0, fit.1) == (b.0 .0, b.0 .1) && fit.2 < b.0 .2 - 1e-9)
            };
            if best.as_ref().is_none_or(better) {
                best = Some((fit, h));
            }
        }
    }
    best.map(|(_, h)| h)
}

/// The size of the hole whose circle `r` is, measured in view `v` of
/// `solids`: for a part without the feature that made it. `None`: no hole.
pub fn measured(v: &View, r: &GeomRef, solids: &[&Solid]) -> Option<HoleSpec> {
    let CachedPrim::Circle { center, radius } = r.last else {
        return None;
    };
    let circles = hole_circles(v, solids);
    let centre = DVec2::from_array(center);
    if !circles
        .iter()
        .any(|(c, s)| c.distance(centre) < 1e-6 && near(*s, radius))
    {
        return None;
    }
    let mut alike: Vec<DVec2> = Vec::new();
    for (c, s) in circles {
        if near(s, radius) && !alike.iter().any(|a| a.distance(c) < 1e-6) {
            alike.push(c);
        }
    }
    Some(HoleSpec {
        feature: String::new(),
        diameter: 2.0 * radius,
        tolerance: StoredTolerance::None,
        depth: None,
        through: false,
        thread: None,
        head: None,
        count: alike.len(),
    })
}

/// Tells the hole notes of view `v` again from `holes` and `solids`, what it
/// shows as it is now. Its edges were looked up before
/// (`drawing_annot::refresh`). A note whose hole is gone is lost.
pub fn refresh(v: &mut View, holes: &[HoleSource], solids: &[&Solid]) {
    let words = v.words();
    let mut found: Vec<(usize, Option<HoleSpec>)> = Vec::new();
    for (i, a) in v.annotations.iter().enumerate() {
        let AnnotKind::HoleNote {
            target: Target::Edge { edge, near },
            hole,
            ..
        } = &a.kind
        else {
            continue;
        };
        let q = DVec2::from_array(*near);
        let now = match hole.feature.is_empty() {
            true => measured(v, edge, solids),
            false => at(holes, v, edge, q, Some(&hole.feature)).map(|h| h.spec.clone()),
        };
        found.push((i, now.filter(|_| !a.lost)));
    }
    for (i, now) in found {
        let a = &mut v.annotations[i];
        let AnnotKind::HoleNote {
            hole, look, was, ..
        } = &mut a.kind
        else {
            continue;
        };
        let Some(now) = now else {
            a.lost = true;
            continue;
        };
        let (before, after) = (hole.note(look, &words), now.note(look, &words));
        match was {
            Some(w) if *w == after => *was = None,
            None if before != after => *was = Some(before),
            _ => {}
        }
        *hole = now;
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::plain;
    use super::super::HoleNoteLook;
    use super::*;
    use crate::drawing::ViewCache;
    use crate::drawing_annot::Annotation;
    use crate::drawing_dim::reference_to;
    use crate::test_view::{edge, view};
    use glam::DVec3;

    fn source(name: &str, diameter: f64, x: f64) -> HoleSource {
        let mut spec = plain(diameter);
        spec.feature = name.into();
        HoleSource {
            spec,
            places: vec![[DVec3::new(x, 0.0, 10.0), -DVec3::Z]],
            reach: 10.0,
        }
    }

    fn circle(x: f64, radius: f64) -> CachedPrim {
        CachedPrim::Circle {
            center: [x, 0.0],
            radius,
        }
    }

    #[test]
    fn a_note_follows_its_feature_and_is_lost_with_it() {
        let shown = |a: f64| ViewCache {
            edges: vec![edge(1, circle(0.0, a / 2.0)), edge(2, circle(30.0, 5.0))],
            ..Default::default()
        };
        let mut v = view(shown(8.0));
        let r = reference_to(&v, &v.cache.edges[0]).unwrap();
        let holes = [source("Hole.2", 10.0, 30.0), source("Hole.1", 8.0, 0.0)];
        let q = DVec2::new(4.0, 0.0);
        let hole = at(&holes, &v, &r, q, None).unwrap().spec.clone();
        assert_eq!(hole.feature, "Hole.1");
        v.annotations.push(Annotation {
            id: 9,
            kind: AnnotKind::HoleNote {
                target: Target::Edge {
                    edge: r,
                    near: q.to_array(),
                },
                look: HoleNoteLook::default(),
                hole,
                was: None,
            },
            at: [20.0, 20.0],
            lost: false,
            pen: None,
        });
        // The part changes: Hole.1 has 12.
        v.cache = shown(12.0);
        crate::drawing_annot::refresh(&mut v);
        let holes = [source("Hole.2", 10.0, 30.0), source("Hole.1", 12.0, 0.0)];
        refresh(&mut v, &holes, &[]);
        let AnnotKind::HoleNote { hole, was, .. } = &v.annotations[0].kind else {
            panic!()
        };
        assert_eq!((hole.diameter, was.as_deref()), (12.0, Some("Ø8")));
        assert!(!v.annotations[0].lost);
        refresh(&mut v, &holes[..1], &[]);
        assert!(v.annotations[0].lost);
    }
}
