// SPDX-License-Identifier: AGPL-3.0-or-later
//! The design dimensions of a product: its constraints with a value, in
//! the frame of the product.

use super::{Anchor, DesignDim, DesignKind, Source};
use crate::asm_constraint::{ConstraintKind, Element};
use crate::asm_flexible::AsBuilt;
use crate::product::Product;
use glam::DVec3;

fn anchor(e: &Element) -> Anchor {
    match *e {
        Element::Point(p)
        | Element::Sphere { center: p, .. }
        | Element::Frame { origin: p, .. } => Anchor::Point(p),
        Element::Line { origin, dir }
        | Element::Cylinder { origin, dir, .. }
        | Element::Cone {
            tip: origin, dir, ..
        } => Anchor::Line(origin, origin + dir),
        Element::Plane { origin, normal } => Anchor::Plane(origin, normal),
    }
}

/// The way the distance between `a` and `b` runs.
fn way(a: &Anchor, b: &Anchor) -> Option<DVec3> {
    let point = |x: &Anchor| match *x {
        Anchor::Point(p) | Anchor::Line(p, _) | Anchor::Plane(p, _) => p,
    };
    let between = point(b) - point(a);
    let off = |p: DVec3, q: DVec3| {
        let d = (q - p).normalize();
        between - d * between.dot(d)
    };
    match (*a, *b) {
        (Anchor::Plane(_, n), _) | (_, Anchor::Plane(_, n)) => n,
        (Anchor::Line(p, q), _) | (_, Anchor::Line(p, q)) => off(p, q),
        _ => between,
    }
    .try_normalize()
}

/// The lines two elements at an angle show to an eye that looks square to
/// both: a line itself, the trace of a plane.
fn angle(a: &Element, b: &Element) -> Option<DesignKind> {
    let common = a.direction()?.cross(b.direction()?).try_normalize()?;
    let line = |e: &Element| match *e {
        Element::Plane { origin, normal } => Some((origin, origin + common.cross(normal))),
        Element::Line { origin, dir }
        | Element::Cylinder { origin, dir, .. }
        | Element::Cone {
            tip: origin, dir, ..
        } => Some((origin, origin + dir)),
        _ => None,
    };
    Some(DesignKind::Angle {
        a: line(a)?,
        b: line(b)?,
    })
}

/// The Offset and Angle constraints of `p`, the product at the top, where
/// the view `built` shows their elements.
pub fn product_dims(p: &Product, built: &AsBuilt) -> Vec<DesignDim> {
    let of = p
        .constraints
        .iter()
        .filter(|k| k.active && k.owner.is_none());
    of.filter_map(|k| {
        let [a, b] = &k.elements[..] else { return None };
        let (a, b) = (built.element(a)?, built.element(b)?);
        let value = k.value()?.abs();
        let (kind, value) = match k.kind {
            ConstraintKind::Offset { .. } if value > 1e-9 => {
                let (a, b) = (anchor(&a), anchor(&b));
                let dir = way(&a, &b)?;
                (DesignKind::Distance { a, b, dir }, value)
            }
            ConstraintKind::Angle { .. } => {
                let turn = value.to_degrees();
                (angle(&a, &b).filter(|_| turn < 180.0)?, turn)
            }
            _ => return None,
        };
        Some(DesignDim::new(k.name.clone(), Source::Product, kind, value))
    })
    .collect()
}
