// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the built part tells of a feature's values: the axis a profile was
//! turned about, every place a radius was used, where a fillet and a
//! chamfer are.

use super::{Anchor, DesignDim, DesignKind, Source};
use crate::build::{Build, Shape};
use crate::doc::FeatureId;
use crate::naming::FaceName;
use glam::DVec3;
use kangal_kernel::brep::{Face, Solid};
use kangal_kernel::curve::Curve;
use kangal_kernel::surface::Surface;
use std::collections::HashSet;

/// The axis a profile is turned about.
#[derive(Clone, Copy, Debug)]
pub(super) struct Turning {
    pub point: DVec3,
    pub dir: DVec3,
}

impl Turning {
    /// The point of the axis across from `p`.
    pub fn across(&self, p: DVec3) -> DVec3 {
        self.point + self.dir * (p - self.point).dot(self.dir)
    }
}

/// The faces of `names` that features `of` made, then the copies patterns
/// and mirrors made of those, and of the copies in turn.
fn made_by(names: &[FaceName], of: &[FeatureId]) -> Vec<usize> {
    let key = |feature: FeatureId, n: &FaceName| (feature, n.role, n.element);
    let mut made: Vec<usize> = Vec::new();
    for id in of {
        made.extend((0..names.len()).filter(|&f| names[f].feature == *id));
    }
    let mut from: HashSet<_> = made
        .iter()
        .map(|&f| key(names[f].feature, &names[f]))
        .collect();
    // A face of a copy is of the same role and element as its original.
    let mut copies: Vec<usize> = (0..names.len())
        .filter(|&f| names[f].instance.is_some() && !of.contains(&names[f].feature))
        .collect();
    loop {
        let (found, left): (Vec<usize>, Vec<usize>) = copies.into_iter().partition(|&f| {
            let n = &names[f];
            n.instance.is_some_and(|i| from.contains(&key(i.of, n)))
        });
        if found.is_empty() {
            return made;
        }
        from.extend(found.iter().map(|&f| key(names[f].feature, &names[f])));
        made.extend(found);
        copies = left;
    }
}

/// The faces of the built part that features `of` made, those of their
/// copies in patterns and mirrors after them.
fn faces<'a>(built: &'a Build, of: &[FeatureId]) -> impl Iterator<Item = (&'a Solid, &'a Face)> {
    let each = |s: &'a Shape| {
        let made = made_by(&s.faces, of).into_iter();
        made.map(move |f| (&s.solid, &s.solid.faces[f]))
    };
    let all: Vec<_> = built.shapes.iter().flat_map(|s| each(s)).collect();
    all.into_iter()
}

/// The axis the features `of`, shafts and grooves, turn about.
pub(super) fn turning(built: &Build, of: &[FeatureId]) -> Option<Turning> {
    faces(built, of).find_map(|(_, f)| {
        let frame = match &f.surface {
            Surface::Cylinder(c) => c.frame,
            Surface::Cone(c) => c.frame,
            Surface::Torus(t) => t.frame,
            _ => return None,
        };
        Some(Turning {
            point: frame.origin,
            dir: frame.z,
        })
    })
}

fn same_axis(p: DVec3, d: DVec3, q: DVec3, e: DVec3) -> bool {
    let off = q - p;
    d.cross(e).length() < 1e-9 && (off - d * off.dot(d)).length() < 1e-6 * (1.0 + off.length())
}

/// The round walls of `features` with the radius of `kind`, beside the one
/// `kind` is: the other holes of a pattern, the other corners of a profile.
pub(super) fn rounds(built: &Build, of: &[FeatureId], kind: &DesignKind) -> Vec<DesignKind> {
    let DesignKind::Round {
        center,
        normal,
        radius,
        diameter,
    } = *kind
    else {
        return Vec::new();
    };
    let mut found: Vec<(DVec3, DVec3)> = vec![(center, normal)];
    for (_, f) in faces(built, of) {
        let Surface::Cylinder(c) = &f.surface else {
            continue;
        };
        let (p, d) = (c.frame.origin, c.frame.z);
        let alike = (c.radius - radius).abs() <= 1e-6 * radius && d.cross(normal).length() < 1e-9;
        if alike && !found.iter().any(|(q, e)| same_axis(p, d, *q, *e)) {
            found.push((p, d));
        }
    }
    found
        .into_iter()
        .skip(1)
        .map(|(center, normal)| DesignKind::Round {
            center,
            normal,
            radius,
            diameter,
        })
        .collect()
}

/// The way the walls of hole `id` nearest `top` run, into the material away
/// from `top`.
pub(super) fn axis_near(built: &Build, id: FeatureId, top: DVec3) -> Option<DVec3> {
    let axes = faces(built, &[id]).filter_map(|(solid, f)| match &f.surface {
        Surface::Cylinder(c) => {
            let d = c.frame.z.normalize_or_zero();
            let off = (c.frame.origin - top).cross(d).length();
            Some((off, d, solid, f))
        }
        _ => None,
    });
    let (_, d, solid, f) = axes.min_by(|a, b| a.0.total_cmp(&b.0))?;
    let mut ends = f.loops.iter().flatten().map(|ce| {
        let e = &solid.edges[ce.edge];
        (e.eval(e.t0) - top).dot(d)
    });
    let first = ends.next()?;
    let far = ends.fold(first, |a, b| if b.abs() > a.abs() { b } else { a });
    Some(if far < 0.0 { -d } else { d })
}

/// How far from `at`, along the unit `dir`, the walls that hole `id` and its
/// copies have about the axis through `at` begin and end.
pub(super) fn wall_along(
    built: &Build,
    id: FeatureId,
    at: DVec3,
    dir: DVec3,
) -> Option<(f64, f64)> {
    let mut span: Option<(f64, f64)> = None;
    for shape in &built.shapes {
        let made = made_by(&shape.faces, &[id]).into_iter().filter(|&f| {
            shape.faces[f].element == crate::hole::WALL
                && matches!(&shape.solid.faces[f].surface, Surface::Cylinder(c)
                    if same_axis(at, dir, c.frame.origin, c.frame.z.normalize_or_zero()))
        });
        let walls: Vec<usize> = made.collect();
        if walls.is_empty() {
            continue;
        }
        let found = kangal_kernel::extents::faces_along(&shape.solid, &walls, &[dir]);
        let Some((spans, _)) = found else { continue };
        let [lo, hi] = spans[0].map(|v| v - at.dot(dir));
        let (a, b) = span.unwrap_or((lo, hi));
        span = Some((a.min(lo), b.max(hi)));
    }
    span
}

/// The dimension `name` of feature value `value` that is at each of
/// `places`; `None` for none.
fn at_places(name: String, value: f64, places: Vec<DesignKind>) -> Option<DesignDim> {
    let mut places = places.into_iter();
    let mut dim = DesignDim::new(name, Source::Feature, places.next()?, value);
    dim.also = places.collect();
    Some(dim)
}

/// The radius of fillet `id`: along its straight edges and round its
/// circular ones.
pub(super) fn fillet(built: &Build, id: FeatureId, name: String, radius: f64) -> Option<DesignDim> {
    let near = |r: f64| (r - radius).abs() <= 1e-6 * radius;
    let mut places: Vec<DesignKind> = Vec::new();
    for (_, f) in faces(built, &[id]) {
        let kind = match &f.surface {
            Surface::Cylinder(c) if near(c.radius) => DesignKind::Round {
                center: c.frame.origin,
                normal: c.frame.z,
                radius,
                diameter: false,
            },
            Surface::Torus(t) if near(t.minor) => DesignKind::Ring {
                center: t.frame.origin,
                axis: t.frame.z,
                major: t.major,
                minor: radius,
            },
            _ => continue,
        };
        if !places.contains(&kind) {
            places.push(kind);
        }
    }
    at_places(name, radius, places)
}

/// The section of a straight chamfer face: across its longest edge.
fn flat_section(solid: &Solid, f: &Face) -> Option<DesignKind> {
    let normal = f.plane()?.normal().try_normalize()?;
    let mut points = Vec::new();
    let mut longest = DVec3::ZERO;
    for ce in f.loops.first()? {
        let e = &solid.edges[ce.edge];
        let (a, b) = (e.eval(e.t0), e.eval(e.t1));
        points.extend([a, b]);
        if matches!(e.curve, Curve::Line(_)) && (b - a).length() > longest.length() {
            longest = b - a;
        }
    }
    let along = longest.try_normalize()?;
    let across = normal.cross(along);
    let from = *points.first()?;
    let reach = points.iter().map(|p| (*p - from).dot(across));
    let (lo, hi) = reach.fold((0.0_f64, 0.0_f64), |(lo, hi), t| (lo.min(t), hi.max(t)));
    Some(DesignKind::Chamfer {
        a: from + across * lo,
        b: from + across * hi,
        along,
    })
}

/// The two rims of a chamfer round an axis.
fn round_section(solid: &Solid, f: &Face, axis: DVec3) -> Option<DesignKind> {
    let mut rims: Vec<(DVec3, f64)> = Vec::new();
    for ce in f.loops.iter().flatten() {
        if let Curve::Circle(c) = &solid.edges[ce.edge].curve {
            let rim = (c.center, c.radius);
            let known = |r: &(DVec3, f64)| r.0.distance(rim.0) < 1e-9 && (r.1 - rim.1).abs() < 1e-9;
            if !rims.iter().any(known) {
                rims.push(rim);
            }
        }
    }
    let [a, b] = rims[..] else { return None };
    Some(DesignKind::Cone { axis, rims: [a, b] })
}

/// The first length of chamfer `id`, at each of its edges.
pub(super) fn chamfer(
    built: &Build,
    id: FeatureId,
    name: String,
    length: f64,
) -> Option<DesignDim> {
    let places = faces(built, &[id])
        .filter_map(|(solid, f)| match &f.surface {
            Surface::Plane(_) => flat_section(solid, f),
            Surface::Cone(c) => round_section(solid, f, c.frame.z),
            _ => None,
        })
        .collect();
    at_places(name, length, places)
}

/// The spacing of a rectangular pattern, between the round walls of two
/// neighbours of what it repeats (`objects`), in another direction than
/// that of `taken`.
pub(super) fn spacing(
    built: &Build,
    objects: &[FeatureId],
    name: String,
    spacing: f64,
    taken: Option<&DesignDim>,
) -> Option<DesignDim> {
    let mut axes: Vec<(DVec3, DVec3)> = Vec::new();
    for (_, f) in faces(built, objects) {
        if let Surface::Cylinder(c) = &f.surface {
            let (p, d) = (c.frame.origin, c.frame.z);
            if !axes.iter().any(|(q, e)| same_axis(p, d, *q, *e)) {
                axes.push((p, d));
            }
        }
    }
    let taken = taken.and_then(|d| match d.kind {
        DesignKind::Distance { dir, .. } => Some(dir),
        _ => None,
    });
    for (i, (p, d)) in axes.iter().enumerate() {
        for (q, e) in &axes[i + 1..] {
            let way = *q - *p;
            let way = way - *d * way.dot(*d);
            let apart = way.length();
            if d.cross(*e).length() > 1e-9 || (apart - spacing).abs() > 1e-6 * (1.0 + spacing) {
                continue;
            }
            let dir = way / apart;
            if taken.is_some_and(|t| t.cross(dir).length() < 1e-6) {
                continue;
            }
            let kind = DesignKind::Distance {
                a: Anchor::Point(*p),
                b: Anchor::Point(*p + way),
                dir,
            };
            return Some(DesignDim::new(name, Source::Feature, kind, spacing));
        }
    }
    None
}
