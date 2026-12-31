// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface / surface intersections with an extruded spline
//! (docs/design/spline.md §Intersections).
//!
//! An extrusion is a cylinder over a planar curve, so every pair whose other
//! surface is also "vertical" over the frame's plane reduces to a 2D
//! intersection there, and a plane across the extrusion direction cuts the
//! curve itself:
//!
//! - plane perpendicular to `Z`: the spline at that height;
//! - plane oblique to `Z`: the spline mapped onto it along `Z` (affine);
//! - plane containing `Z`: rulings over the 2D line ∩ spline points;
//! - cylinder with its axis along `Z`: rulings over 2D circle ∩ spline;
//! - extrusion along `Z` (either sense): rulings over 2D spline ∩ spline,
//!   or coincidence.
//!
//! Every other position (a cylinder or an extrusion in another direction,
//! cones, spheres, tori) has no closed form: [`with_extrusion`] answers
//! [`Extruded::General`]. A cylinder, cone or sphere is then solved along
//! the spline's parameter, each point on its ruling in closed form
//! (`ssi_extrusion_quadric`); the rest, and the cases that leaves, go to
//! the general method on the extrusion's exact B-spline form
//! ([`PlanarSpline::to_bspline`], same parameters and normal) over the
//! region, the curves traced on the extrusion itself. A spline face lying partly on the
//! other surface is refused with [`IsectError::Uncertain`] naming the case,
//! never approximated.

use super::{Coincidence, Contact, IsectCurve, IsectError, IsectGeom, SurfaceSurface};
use crate::bspline::{Contact as Contact2, Hit2};
use crate::curve::{Curve, Line};
use crate::spline::PlanarSpline;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};

/// What [`with_extrusion`] found.
pub(crate) enum Extruded {
    /// The closed form (curves not yet oriented).
    Exact(SurfaceSurface),
    /// No closed form: intersect the exact B-spline form of the extrusions
    /// by the general method.
    General,
}

/// The intersection when one of the surfaces is an extrusion (`None`
/// otherwise).
pub(crate) fn with_extrusion(a: &Surface, b: &Surface) -> Option<Result<Extruded, IsectError>> {
    let (ex, other) = match (a, b) {
        // A free-form face is subdivided by the general method instead.
        (Surface::Bspline(_), _) | (_, Surface::Bspline(_)) => return None,
        (Surface::Extrusion(x), o) => (x, o),
        (o, Surface::Extrusion(x)) => (x, o),
        _ => return None,
    };
    Some(intersect(ex, other).map(|r| r.map_or(Extruded::General, Extruded::Exact)))
}

/// The extrusions among `s` replaced by their exact B-spline form over the
/// heights the region spans (with a margin), for the general method.
pub(crate) fn as_bspline(s: &Surface, region: &super::Aabb) -> Option<Surface> {
    let Surface::Extrusion(x) = s else {
        return None;
    };
    let (lo, hi) = (region.min, region.max);
    let mut h = [f64::INFINITY, f64::NEG_INFINITY];
    for k in 0..8 {
        let p = DVec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        );
        let z = x.height(p);
        h = [h[0].min(z), h[1].max(z)];
    }
    let margin = 0.05 * (h[1] - h[0]) + 1e3 * tol::LINEAR;
    x.to_bspline([h[0] - margin, h[1] + margin])
        .map(|b| Surface::Bspline(std::sync::Arc::new(b)))
}

fn unsupported(reason: &'static str, ex: &PlanarSpline) -> IsectError {
    IsectError::Uncertain {
        reason,
        near: ex.eval(ex.domain()[0]),
    }
}

fn intersect(ex: &PlanarSpline, other: &Surface) -> Result<Option<SurfaceSurface>, IsectError> {
    let z = ex.frame.z;
    let hits = match other {
        Surface::Plane(p) => {
            let n = p.normal();
            if n.cross(z).length() <= tol::ANGULAR {
                // Across the extrusion: the curve at the plane's height.
                let h = ex.height(p.origin);
                let curve = ex.at_height(h);
                return Ok(Some(SurfaceSurface::Curves {
                    curves: vec![IsectCurve {
                        geom: IsectGeom::Exact {
                            range: curve.domain(),
                            curve: Curve::Spline(curve),
                        },
                        contact: Contact::Transversal,
                    }],
                    points: Vec::new(),
                }));
            }
            if n.dot(z).abs() > tol::ANGULAR {
                // Oblique (the foot of an oblique pad on a face): the
                // profile curve mapped onto the plane along `Z`, exact.
                let curve = ex.on_plane(p);
                return Ok(Some(SurfaceSurface::Curves {
                    curves: vec![IsectCurve {
                        geom: IsectGeom::Exact {
                            range: curve.domain(),
                            curve: Curve::Spline(curve),
                        },
                        contact: Contact::Transversal,
                    }],
                    points: Vec::new(),
                }));
            }
            // The plane's trace in the frame plane: n2·q = c.
            let n2 = ex.local_vec(n);
            let c = (p.origin - ex.frame.origin).dot(n);
            let origin = n2 * (c / n2.length_squared());
            ex.curve.intersect_line(origin, n2.perp())
        }
        Surface::Cylinder(k) => {
            if k.frame.z.cross(z).length() > tol::ANGULAR {
                return Ok(None);
            }
            ex.curve
                .intersect_circle(ex.local(k.frame.origin), k.radius)
        }
        Surface::Extrusion(y) => {
            if y.frame.z.cross(z).length() > tol::ANGULAR {
                return Ok(None);
            }
            if let Some(same) = ex.coincident(y) {
                return Ok(Some(SurfaceSurface::Coincident(if same {
                    Coincidence::Same
                } else {
                    Coincidence::Opposite
                })));
            }
            ex.curve.intersect(&y.curve_in(&ex.frame))
        }
        // Cones, spheres, tori.
        _ => return Ok(None),
    };
    let mut curves = Vec::new();
    for h in hits {
        match h {
            Hit2::Point { p, contact, .. } => curves.push(ruling(ex, p, contact)),
            Hit2::Overlap { .. } => {
                return Err(unsupported(
                    "an extruded spline face lying partly on another face is not supported yet",
                    ex,
                ))
            }
        }
    }
    Ok(Some(SurfaceSurface::Curves {
        curves,
        points: Vec::new(),
    }))
}

/// The line of the extrusion over the plane point `p`.
fn ruling(ex: &PlanarSpline, p: DVec2, contact: Contact2) -> IsectCurve {
    let origin: DVec3 = ex.lift(p);
    IsectCurve {
        geom: IsectGeom::Exact {
            curve: Curve::Line(Line {
                origin,
                dir: ex.frame.z,
            }),
            range: [f64::NEG_INFINITY, f64::INFINITY],
        },
        contact: match contact {
            Contact2::Cross => Contact::Transversal,
            Contact2::Touch => Contact::Tangent,
        },
    }
}
