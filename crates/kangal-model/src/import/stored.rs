// SPDX-License-Identifier: AGPL-3.0-or-later
//! The datum solid: an imported B-rep kept in the part file as it is, with no
//! history (an imported datum solid).
//!
//! The kernel's types are not stored (they are not serializable and hold cached
//! geometry); [`StoredSolid`] mirrors the analytic and B-spline part of them
//! one to one: the same vertices, edges, faces, shells and lumps, the same
//! indices, so a stored solid reads back into exactly the solid it was made
//! from.

use crate::body::{Body, Failure};
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, CoEdge, Edge, Face, Lump, Shell, Solid};
use kangal_kernel::bspline::{BsplineCurve, BsplineSurface};
use kangal_kernel::curve::{Circle, Curve, Ellipse, Line};
use kangal_kernel::geom::{Frame, Plane};
use kangal_kernel::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

fn neither(b: &[bool; 2]) -> bool {
    !b[0] && !b[1]
}

const BAD: &str = "err_datum_solid_invalid";

/// A Solid.n feature: an imported solid added to its body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DatumSolid {
    /// The name of the file it came from, for the tree's tooltip.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// Shared by the undo steps: copied only when changed (shared.rs).
    pub solid: crate::shared::Shared<StoredSolid>,
    /// Paste Special As Result With Link: the body whose result this is
    /// (docs/design/paste-special.md); the solid follows it while both
    /// documents are open. Absent: no link (an import, As Result, or an
    /// isolated copy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<ResultLink>,
}

/// A Surface.n, Curve.n or Point.n feature: an imported sheet, wire or point
/// body as the file has it, in a geometrical set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DatumShape {
    /// The name of the file it came from, for the tree's tooltip.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// Shells and no lump: a sheet; edges and no face: curves; vertices
    /// alone: points. Shared by the undo steps.
    pub shape: crate::shared::Shared<StoredSolid>,
    /// Curves or a face copied from another component, and where they come from
    /// (docs/design/in-context.md). Absent: an import, or an isolated copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<crate::in_context::Link>,
}

impl DatumShape {
    /// The base of its name in the tree.
    pub fn base_name(&self) -> &'static str {
        match (self.shape.faces.is_empty(), self.shape.edges.is_empty()) {
            (false, _) => "Surface",
            (true, false) => "Curve",
            (true, true) => "Point",
        }
    }
}

/// Where a linked result comes from: a body of another part document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultLink {
    /// The permanent id of the source part document (`FileMeta::id`).
    pub document: String,
    /// The source body.
    pub feature: FeatureId,
}

/// A B-rep solid in the part file (docs/format/kpart.md, `StoredSolid`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredSolid {
    pub vertices: Vec<DVec3>,
    pub edges: Vec<StoredEdge>,
    pub faces: Vec<StoredFace>,
    /// Each shell: its faces.
    pub shells: Vec<Vec<usize>>,
    /// Each lump: its shells, the outer first.
    pub lumps: Vec<Vec<usize>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredEdge {
    pub curve: StoredCurve,
    /// `[t0, t1]` on the curve.
    pub range: [f64; 2],
    /// Start and end vertex.
    pub vertices: [usize; 2],
    #[serde(default, skip_serializing_if = "is_false")]
    pub seam: bool,
    /// How far it may lie off its faces (mm): the file it came from promises
    /// no more. Absent: they meet exactly.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gap: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum StoredCurve {
    Line {
        origin: DVec3,
        dir: DVec3,
    },
    Circle {
        center: DVec3,
        x: DVec3,
        y: DVec3,
        radius: f64,
    },
    Ellipse {
        center: DVec3,
        x: DVec3,
        y: DVec3,
        a: f64,
        b: f64,
    },
    /// A (rational) B-spline: clamped, or periodic in its full form.
    Bspline {
        degree: usize,
        knots: Vec<f64>,
        points: Vec<DVec3>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        weights: Option<Vec<f64>>,
        #[serde(default, skip_serializing_if = "is_false")]
        periodic: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredFace {
    pub surface: StoredSurface,
    #[serde(default, skip_serializing_if = "is_false")]
    pub reversed: bool,
    /// The loops, the outer first; each co-edge is `[edge, reversed]`.
    pub loops: Vec<Vec<(usize, bool)>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum StoredSurface {
    Plane(Plane),
    Cylinder {
        frame: Frame,
        radius: f64,
    },
    Cone {
        frame: Frame,
        radius: f64,
        half_angle: f64,
    },
    Sphere {
        frame: Frame,
        radius: f64,
    },
    Torus {
        frame: Frame,
        major: f64,
        minor: f64,
    },
    /// A (rational) tensor-product B-spline, points row by row (`i·n_v + j`,
    /// `i` along u); each direction clamped or periodic.
    Bspline {
        degree: [usize; 2],
        knots: [Vec<f64>; 2],
        count: [usize; 2],
        points: Vec<DVec3>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        weights: Option<Vec<f64>>,
        #[serde(default, skip_serializing_if = "neither")]
        periodic: [bool; 2],
    },
}

impl StoredCurve {
    pub fn of(c: &Curve) -> Option<StoredCurve> {
        Some(match c {
            Curve::Line(l) => StoredCurve::Line {
                origin: l.origin,
                dir: l.dir,
            },
            Curve::Circle(c) => StoredCurve::Circle {
                center: c.center,
                x: c.x,
                y: c.y,
                radius: c.radius,
            },
            Curve::Ellipse(e) => StoredCurve::Ellipse {
                center: e.center,
                x: e.x,
                y: e.y,
                a: e.a,
                b: e.b,
            },
            Curve::Bspline(b) => StoredCurve::Bspline {
                degree: b.degree(),
                knots: b.knots().to_vec(),
                points: b.points().to_vec(),
                weights: b.weights().map(<[f64]>::to_vec),
                periodic: b.is_periodic(),
            },
            _ => return None,
        })
    }

    /// The kernel curve; a B-spline whose values do not hold together (a
    /// damaged file) is refused.
    pub fn curve(&self) -> Result<Curve, &'static str> {
        Ok(match *self {
            StoredCurve::Bspline {
                degree,
                ref knots,
                ref points,
                ref weights,
                periodic,
            } => {
                let (k, p, w) = (knots.clone(), points.clone(), weights.clone());
                let b = if periodic {
                    BsplineCurve::new_periodic(degree, k, p, w)
                } else {
                    BsplineCurve::new(degree, k, p, w)
                };
                Curve::Bspline(Arc::new(b.map_err(|_| BAD)?))
            }
            StoredCurve::Line { origin, dir } => Curve::Line(Line { origin, dir }),
            StoredCurve::Circle {
                center,
                x,
                y,
                radius,
            } => Curve::Circle(Circle {
                center,
                x,
                y,
                radius,
            }),
            StoredCurve::Ellipse { center, x, y, a, b } => {
                Curve::Ellipse(Ellipse { center, x, y, a, b })
            }
        })
    }
}

impl StoredSurface {
    pub fn of(s: &Surface) -> Option<StoredSurface> {
        Some(match s {
            Surface::Plane(p) => StoredSurface::Plane(*p),
            Surface::Cylinder(c) => StoredSurface::Cylinder {
                frame: c.frame,
                radius: c.radius,
            },
            Surface::Cone(c) => StoredSurface::Cone {
                frame: c.frame,
                radius: c.radius,
                half_angle: c.half_angle,
            },
            Surface::Sphere(c) => StoredSurface::Sphere {
                frame: c.frame,
                radius: c.radius,
            },
            Surface::Torus(t) => StoredSurface::Torus {
                frame: t.frame,
                major: t.major,
                minor: t.minor,
            },
            Surface::Bspline(b) => StoredSurface::Bspline {
                degree: b.degree(),
                knots: [b.knots(0).to_vec(), b.knots(1).to_vec()],
                count: b.count(),
                points: b.points().to_vec(),
                weights: b.weights().map(<[f64]>::to_vec),
                periodic: b.periodic(),
            },
            _ => return None,
        })
    }

    /// The kernel surface; a B-spline whose values do not hold together is
    /// refused.
    pub fn surface(&self) -> Result<Surface, &'static str> {
        Ok(match *self {
            StoredSurface::Bspline {
                degree,
                ref knots,
                count,
                ref points,
                ref weights,
                periodic,
            } => Surface::Bspline(Arc::new(
                BsplineSurface::new_periodic(
                    degree,
                    knots.clone(),
                    count,
                    points.clone(),
                    weights.clone(),
                    periodic,
                )
                .map_err(|_| BAD)?,
            )),
            StoredSurface::Plane(p) => Surface::Plane(p),
            StoredSurface::Cylinder { frame, radius } => {
                Surface::Cylinder(Cylinder { frame, radius })
            }
            StoredSurface::Cone {
                frame,
                radius,
                half_angle,
            } => Surface::Cone(Cone {
                frame,
                radius,
                half_angle,
            }),
            StoredSurface::Sphere { frame, radius } => Surface::Sphere(Sphere { frame, radius }),
            StoredSurface::Torus {
                frame,
                major,
                minor,
            } => Surface::Torus(Torus {
                frame,
                major,
                minor,
            }),
        })
    }
}

impl StoredSolid {
    /// The solid as stored; `None` when it holds a curve or surface that is
    /// neither analytic nor a B-spline (an intersection curve, a sweep).
    pub fn of(s: &Solid) -> Option<StoredSolid> {
        Some(StoredSolid {
            vertices: s.vertices.clone(),
            edges: s
                .edges
                .iter()
                .map(|e| {
                    Some(StoredEdge {
                        curve: StoredCurve::of(&e.curve)?,
                        range: [e.t0, e.t1],
                        vertices: [e.start, e.end],
                        seam: e.seam,
                        gap: e.gap,
                    })
                })
                .collect::<Option<_>>()?,
            faces: s
                .faces
                .iter()
                .map(|f| {
                    Some(StoredFace {
                        surface: StoredSurface::of(&f.surface)?,
                        reversed: f.reversed,
                        loops: f
                            .loops
                            .iter()
                            .map(|l| l.iter().map(|ce| (ce.edge, ce.reversed)).collect())
                            .collect(),
                    })
                })
                .collect::<Option<_>>()?,
            shells: s.shells.iter().map(|sh| sh.faces.clone()).collect(),
            lumps: s.lumps.iter().map(|l| l.shells.clone()).collect(),
        })
    }

    /// The kernel solid. A stored solid whose indices do not hold together
    /// (a damaged file) is refused; its geometry is checked by the update
    /// (`check_solid`).
    pub fn solid(&self) -> Result<Solid, &'static str> {
        let (nv, ne, nf, ns) = (
            self.vertices.len(),
            self.edges.len(),
            self.faces.len(),
            self.shells.len(),
        );
        let bad = BAD;
        let edges = self
            .edges
            .iter()
            .map(|e| {
                if e.vertices.iter().any(|&v| v >= nv) {
                    return Err(bad);
                }
                Ok(Edge {
                    curve: e.curve.curve()?,
                    t0: e.range[0],
                    t1: e.range[1],
                    start: e.vertices[0],
                    end: e.vertices[1],
                    seam: e.seam,
                    gap: e.gap.max(0.0),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let faces = self
            .faces
            .iter()
            .map(|f| {
                let loops = f
                    .loops
                    .iter()
                    .map(|l| {
                        l.iter()
                            .map(|&(edge, reversed)| {
                                (edge < ne).then_some(CoEdge { edge, reversed }).ok_or(bad)
                            })
                            .collect::<Result<Vec<_>, _>>()
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Face {
                    surface: f.surface.surface()?,
                    reversed: f.reversed,
                    loops,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if self.shells.iter().flatten().any(|&f| f >= nf)
            || self.lumps.iter().flatten().any(|&s| s >= ns)
        {
            return Err(bad);
        }
        Ok(Solid {
            vertices: self.vertices.clone(),
            edges,
            faces,
            shells: self
                .shells
                .iter()
                .map(|faces| Shell {
                    faces: faces.clone(),
                })
                .collect(),
            lumps: self
                .lumps
                .iter()
                .map(|shells| Lump {
                    shells: shells.clone(),
                })
                .collect(),
        })
    }

    /// The box around its vertices.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let mut it = self.vertices.iter();
        let first = *it.next()?;
        Some(it.fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))))
    }
}

/// The solid a datum solid adds to its body; its faces are named by their
/// place in the stored solid (`Role::Imported`).
pub fn tool(x: &DatumSolid, feature: FeatureId) -> Result<Body, Failure> {
    let solid = x.solid.solid().map_err(Failure::from)?;
    let faces = (0..solid.faces.len())
        .map(|k| FaceName::new(feature, Role::Imported, ElementId(k as u32 + 1), 0))
        .collect();
    Ok(Body::new(solid, faces))
}

/// The sheet, wire or point body of a [`DatumShape`], checked as what it is.
/// Its faces, else its edges, else its vertices, are named by their place in
/// the stored shape.
pub fn shape(x: &DatumShape, feature: FeatureId) -> Result<Body, Failure> {
    use crate::naming::SubRef;
    let solid = x.shape.solid().map_err(Failure::from)?;
    let sound = match solid.kind() {
        Some(BodyKind::Sheet) => kangal_kernel::check::check_sheet(&solid),
        Some(BodyKind::Wire) => kangal_kernel::check::check_wire(&solid),
        Some(BodyKind::Point) => kangal_kernel::check::check_point(&solid),
        Some(BodyKind::Solid) | None => return Err(BAD.into()),
    };
    if let Err(defects) = sound {
        return Err(Failure {
            key: BAD,
            detail: Some(crate::body::Detail::raw(kangal_kernel::check::said(
                &defects,
            ))),
        });
    }
    let name = |k: usize| FaceName::new(feature, Role::Imported, ElementId(k as u32 + 1), 0);
    if !solid.faces.is_empty() {
        let faces = (0..solid.faces.len()).map(name).collect();
        return Ok(Body::new(solid, faces));
    }
    let lone = match solid.edges.len() {
        0 => (0..solid.vertices.len())
            .map(|k| (SubRef::Vertex(k), name(k)))
            .collect(),
        n => (0..n).map(|k| (SubRef::Edge(k), name(k))).collect(),
    };
    Ok(Body::with_lone(solid, lone))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::primitive::{make_cone, make_cylinder, make_sphere, make_torus};

    #[test]
    fn analytic_solids_are_stored_exactly() {
        let f = Frame::new(
            DVec3::new(1.0, 2.0, 3.0),
            DVec3::new(0.3, 0.1, 1.0),
            DVec3::X,
        )
        .unwrap();
        for solid in [
            make_cylinder(&f, 5.0, 12.0).unwrap(),
            make_cone(&f, 5.0, 2.0, 7.0).unwrap(),
            make_sphere(&f, 4.0).unwrap(),
            make_torus(&f, 10.0, 3.0).unwrap(),
        ] {
            let stored = StoredSolid::of(&solid).unwrap();
            let text = serde_json::to_string(&stored).unwrap();
            let back: StoredSolid = serde_json::from_str(&text).unwrap();
            assert_eq!(back, stored);
            assert_eq!(back.solid().unwrap(), solid);
        }
    }

    #[test]
    fn sheets_curves_and_points_are_stored_as_what_they_are() {
        use kangal_kernel::body::{extract_faces, point_body, wire};
        let f = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
        let block = kangal_kernel::primitive::make_box(&f, 10.0, 10.0, 10.0).unwrap();
        let sheet = extract_faces(&block, &[0, 1, 2]).unwrap().sheet;
        let line = Curve::Line(Line::through(DVec3::ZERO, DVec3::X));
        let curve = wire(&[(line, [0.0, 4.0])]).unwrap();
        let points = point_body(&[DVec3::X, DVec3::Y]).unwrap();
        for (body, name, named) in [
            (&sheet, "Surface", 3),
            (&curve, "Curve", 1),
            (&points, "Point", 2),
        ] {
            let x = DatumShape {
                source: String::new(),
                shape: StoredSolid::of(body).unwrap().into(),
                link: None,
            };
            assert_eq!(x.base_name(), name);
            let made = shape(&x, FeatureId(7)).unwrap();
            assert_eq!(&made.solid, body);
            assert_eq!(made.faces.len() + made.lone.len(), named);
        }
        let solid = DatumShape {
            source: String::new(),
            shape: StoredSolid::of(&block).unwrap().into(),
            link: None,
        };
        assert_eq!(shape(&solid, FeatureId(7)).unwrap_err().key, BAD);
    }

    #[test]
    fn a_damaged_solid_is_refused() {
        let f = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
        let mut stored = StoredSolid::of(&make_cylinder(&f, 5.0, 12.0).unwrap()).unwrap();
        stored.edges[0].vertices[0] = 99;
        assert_eq!(stored.solid(), Err("err_datum_solid_invalid"));
    }
}
