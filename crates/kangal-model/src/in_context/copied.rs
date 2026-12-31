// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is copied of another component (docs/design/in-context.md): a point, a
//! line or a plane, or a shape of its own, curves or a skin, as the source has
//! it, moved exactly.

use super::{element_geometry, explicit_kind, follow, moved, Link};
use crate::doc::FeatureKind;
use crate::import::{DatumShape, StoredSolid};
use crate::naming::SubRef;
use crate::reference::Resolved;
use kangal_kernel::body::{extract_faces, wire};
use kangal_kernel::brep::Solid;
use kangal_kernel::transform::Transform;

/// Curves nearer than this to where they were have not moved, mm.
const SAME: f64 = 1e-6;

/// As what an element is copied. A command is offered them in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyAs {
    /// A point, a line or a plane.
    Element,
    /// An edge, or the outline of a face with its holes.
    Curves,
    /// A face as a surface with its border.
    Skin,
}

impl CopyAs {
    pub const ALL: [CopyAs; 3] = [CopyAs::Element, CopyAs::Curves, CopyAs::Skin];

    /// As what `kind`, an external reference, was copied.
    pub fn of(kind: &FeatureKind) -> CopyAs {
        match kind {
            FeatureKind::DatumShape(x) if x.shape.faces.is_empty() => CopyAs::Curves,
            FeatureKind::DatumShape(_) => CopyAs::Skin,
            _ => CopyAs::Element,
        }
    }
}

/// A copy, in the frame it is to be used in.
#[derive(Clone, Debug, PartialEq)]
pub enum Copied {
    Element(Resolved),
    Shape(Box<Solid>),
}

impl Copied {
    /// Face, edge or vertex `sub` of `solid` copied as `way`.
    pub fn of(solid: &Solid, sub: SubRef, way: CopyAs) -> Result<Copied, &'static str> {
        let refused = "err_ref_external_kind";
        let edges: Vec<usize> = match (way, sub) {
            (CopyAs::Element, _) => return element_geometry(solid, sub).map(Copied::Element),
            (CopyAs::Skin, SubRef::Face(f)) => {
                let skin = extract_faces(solid, &[f]).map_err(|_| refused)?;
                return Ok(Copied::Shape(Box::new(skin.sheet)));
            }
            (CopyAs::Curves, SubRef::Edge(e)) => vec![e],
            (CopyAs::Curves, SubRef::Face(f)) => {
                let around = solid.faces[f].loops.iter().flatten().map(|c| c.edge);
                around.filter(|e| !solid.edges[*e].seam).collect()
            }
            _ => return Err(refused),
        };
        let curve = |e: usize| {
            let e = &solid.edges[e];
            (e.curve.clone(), [e.t0, e.t1])
        };
        let curves: Vec<_> = edges.into_iter().map(curve).collect();
        let made = wire(&curves).map_err(|_| refused)?;
        Ok(Copied::Shape(Box::new(made)))
    }

    pub fn moved(self, t: &Transform) -> Copied {
        match self {
            Copied::Element(r) => Copied::Element(moved(r, t)),
            Copied::Shape(s) => Copied::Shape(Box::new(s.transformed(t))),
        }
    }

    /// The feature that holds the copy, with the base of its name.
    pub fn kind(&self, link: Link) -> Option<(FeatureKind, &'static str)> {
        let shape = match self {
            Copied::Element(r) => return explicit_kind(*r, link),
            Copied::Shape(s) => StoredSolid::of(s)?.into(),
        };
        let x = DatumShape {
            source: String::new(),
            shape,
            link: Some(link),
        };
        let base = x.base_name();
        Some((FeatureKind::DatumShape(x), base))
    }

    /// Writes the copy into `kind` where it lies elsewhere. True when it
    /// changed; `None`: `kind` holds something else.
    pub fn write(&self, kind: &mut FeatureKind) -> Option<bool> {
        match (self, kind) {
            (Copied::Shape(s), FeatureKind::DatumShape(x)) => {
                let new = StoredSolid::of(s)?;
                if new == *x.shape || are_near(&new, &x.shape) {
                    return Some(false);
                }
                x.shape = new.into();
                Some(true)
            }
            (Copied::Element(r), kind) => {
                let fits = matches!(
                    (&*kind, r),
                    (FeatureKind::RefPoint(_), Resolved::Point(_))
                        | (FeatureKind::RefLine(_), Resolved::Line { .. })
                        | (FeatureKind::RefPlane(_), Resolved::Plane(_))
                );
                fits.then(|| follow(kind, *r))
            }
            _ => None,
        }
    }

    /// Does `kind` hold this copy as it is? `None`: something else.
    pub fn is_held(&self, kind: &FeatureKind) -> Option<bool> {
        self.write(&mut kind.clone()).map(|changed| !changed)
    }
}

/// Are both the same curves? Skins are compared exactly.
fn are_near(a: &StoredSolid, b: &StoredSolid) -> bool {
    if !a.faces.is_empty() || !b.faces.is_empty() || a.edges.len() != b.edges.len() {
        return false;
    }
    let (Ok(a), Ok(b)) = (a.solid(), b.solid()) else {
        return false;
    };
    a.edges.iter().zip(&b.edges).all(|(a, b)| {
        (0..=8).all(|k| {
            let s = f64::from(k) / 8.0;
            let at = |e: &kangal_kernel::brep::Edge| e.eval(e.t0 + (e.t1 - e.t0) * s);
            at(a).distance(at(b)) <= SAME
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use kangal_kernel::fillet::fillet;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::measure::edge_length;
    use kangal_kernel::primitive::make_box;

    fn cover(long: f64) -> Solid {
        let s = make_box(&Frame::WORLD, long, 60.0, 8.0).unwrap();
        let up = |e: &kangal_kernel::brep::Edge| {
            (s.vertices[e.end] - s.vertices[e.start])
                .truncate()
                .length()
                < 1e-9
        };
        let edges: Vec<usize> = (0..s.edges.len()).filter(|k| up(&s.edges[*k])).collect();
        fillet(&s, &edges, 10.0).unwrap().solid
    }

    fn outline(long: f64) -> Copied {
        let s = cover(long);
        let is_top = |f: &kangal_kernel::brep::Face| {
            let plane = f.plane();
            plane.is_some_and(|p| p.normal().z > 0.9)
        };
        let top = s.faces.iter().position(is_top).unwrap();
        Copied::of(&s, SubRef::Face(top), CopyAs::Curves).unwrap()
    }

    fn long(c: &Copied) -> f64 {
        let Copied::Shape(s) = c else {
            panic!("no shape");
        };
        s.edges.iter().map(|e| edge_length(e).value).sum()
    }

    /// 2 (80 + 40) + 2 π 10, and 40 more for a cover 20 longer.
    #[test]
    fn the_outline_of_a_cover_is_copied_and_follows() {
        let link = Link {
            product: "p".into(),
            instance: vec![1],
            source: vec![2],
            document: "d".into(),
            feature: crate::doc::FeatureId(1),
            element: None,
            offer: None,
            frozen: false,
            taken: None,
        };
        let one = outline(100.0);
        assert!((long(&one) - 302.8319).abs() < 1e-4);
        let (mut kind, base) = one.kind(link).unwrap();
        assert_eq!((base, CopyAs::of(&kind)), ("Curve", CopyAs::Curves));
        assert_eq!(one.is_held(&kind), Some(true));
        let longer = outline(120.0);
        assert!((long(&longer) - 342.8319).abs() < 1e-4);
        assert_eq!(longer.is_held(&kind), Some(false));
        assert_eq!(longer.write(&mut kind), Some(true));
        assert_eq!(longer.is_held(&kind), Some(true));
        // Something of another kind is not put in its place.
        let point = Copied::Element(Resolved::Point(DVec3::X));
        assert_eq!(point.write(&mut kind), None);
    }
}
