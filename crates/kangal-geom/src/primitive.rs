// SPDX-License-Identifier: AGPL-3.0-or-later
//! Primitive solids: box, cylinder, cone (and truncated cone), sphere, torus
//! (docs/design/kernel.md §7).
//!
//! Each is placed by a [`Frame`]: the axis of revolution is the frame's `Z`,
//! seams lie in the half-plane of `+X`, and the body starts at the origin
//! (box corner, base centre) or is centred on it (sphere, torus). Every
//! constructor returns a solid that passes [`crate::check::check_solid`] or an
//! error, never a degenerate solid.
//!
//! | Primitive | V | E | F | Faces |
//! |-----------|---|---|---|-------|
//! | box | 8 | 12 | 6 | planes |
//! | cylinder, truncated cone | 2 | 3 | 3 | 2 discs, lateral face with a seam |
//! | cone | 2 | 2 | 2 | disc, lateral face with a seam ending at the apex vertex |
//! | sphere | 2 | 1 | 1 | one face; a half-meridian seam between the pole vertices |
//! | torus | 1 | 2 | 1 | one face; a meridian and a parallel seam through one vertex |

use crate::brep::{CoEdge, Solid};
use crate::curve::{Circle, Curve, Line};
use crate::geom::{Frame, Plane};
use crate::prism::prism;
use crate::profile::{circle_points, Loop, LoopKind, Region};
use crate::surface::{Cone, Sphere, Surface, Torus};
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimitiveError {
    /// A dimension is NaN or infinite.
    NotFinite,
    /// The frame is not orthonormal and right-handed.
    BadFrame,
    /// The named dimension is not larger than the modelling tolerance.
    TooSmall(&'static str),
    /// A cone radius is neither 0 (an apex) nor larger than the tolerance.
    ConeRadius,
    /// A cone with equal radii: use a cylinder.
    ConeIsCylinder,
    /// The torus' minor radius is not smaller than its major radius.
    TorusNotRing,
}

impl fmt::Display for PrimitiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrimitiveError::NotFinite => write!(f, "a dimension is not a finite number"),
            PrimitiveError::BadFrame => write!(f, "the placement frame is not orthonormal"),
            PrimitiveError::TooSmall(what) => {
                write!(f, "the {what} is not larger than the modelling tolerance")
            }
            PrimitiveError::ConeRadius => {
                write!(f, "a cone radius must be 0 or larger than the tolerance")
            }
            PrimitiveError::ConeIsCylinder => write!(f, "a cone with equal radii is a cylinder"),
            PrimitiveError::TorusNotRing => {
                write!(
                    f,
                    "the torus minor radius must be smaller than its major radius"
                )
            }
        }
    }
}

impl std::error::Error for PrimitiveError {}

fn check_frame(frame: &Frame) -> Result<(), PrimitiveError> {
    if frame.is_valid() {
        Ok(())
    } else {
        Err(PrimitiveError::BadFrame)
    }
}

fn positive(value: f64, what: &'static str) -> Result<(), PrimitiveError> {
    if !value.is_finite() {
        Err(PrimitiveError::NotFinite)
    } else if value <= tol::LINEAR {
        Err(PrimitiveError::TooSmall(what))
    } else {
        Ok(())
    }
}

fn base_plane(frame: &Frame) -> Plane {
    Plane {
        origin: frame.origin,
        x: frame.x,
        y: frame.y,
    }
}

/// The box `[0, dx] × [0, dy] × [0, dz]` in `frame`.
pub fn make_box(frame: &Frame, dx: f64, dy: f64, dz: f64) -> Result<Solid, PrimitiveError> {
    check_frame(frame)?;
    positive(dx, "length")?;
    positive(dy, "width")?;
    positive(dz, "height")?;
    let points = vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(dx, 0.0),
        DVec2::new(dx, dy),
        DVec2::new(0.0, dy),
    ];
    let region = Region {
        outer: Loop::polygon(points, vec![0, 1, 2, 3]),
        holes: Vec::new(),
    };
    Ok(prism(&base_plane(frame), &[region], 0.0, dz).0)
}

/// The cylinder of radius `r` around `frame.z` from `z = 0` to `z = h`.
pub fn make_cylinder(frame: &Frame, r: f64, h: f64) -> Result<Solid, PrimitiveError> {
    check_frame(frame)?;
    positive(r, "radius")?;
    positive(h, "height")?;
    let region = Region {
        outer: Loop {
            points: circle_points(DVec2::ZERO, r),
            kind: LoopKind::Circle {
                center: DVec2::ZERO,
                radius: r,
            },
            src: vec![0],
            segs: Vec::new(),
        },
        holes: Vec::new(),
    };
    Ok(prism(&base_plane(frame), &[region], 0.0, h).0)
}

/// The (truncated) cone around `frame.z` with radius `r0` at `z = 0` and `r1`
/// at `z = h`. A radius of exactly 0 makes an apex.
pub fn make_cone(frame: &Frame, r0: f64, r1: f64, h: f64) -> Result<Solid, PrimitiveError> {
    check_frame(frame)?;
    if !r0.is_finite() || !r1.is_finite() {
        return Err(PrimitiveError::NotFinite);
    }
    positive(h, "height")?;
    for r in [r0, r1] {
        if r < 0.0 || (r > 0.0 && r <= tol::LINEAR) {
            return Err(PrimitiveError::ConeRadius);
        }
    }
    if (r0 - r1).abs() <= tol::LINEAR {
        return Err(if r0 == 0.0 {
            PrimitiveError::TooSmall("radius")
        } else {
            PrimitiveError::ConeIsCylinder
        });
    }
    let f = *frame;
    let top = f.origin + f.z * h;
    let surface = Surface::Cone(Cone {
        frame: f,
        radius: r0,
        half_angle: ((r1 - r0) / h).atan(),
    });
    let circle = |center: DVec3, radius: f64| {
        Curve::Circle(Circle {
            center,
            x: f.x,
            y: f.y,
            radius,
        })
    };
    let bottom_plane = Surface::Plane(Plane {
        origin: f.origin,
        x: f.y,
        y: f.x,
    });
    let top_plane = Surface::Plane(Plane {
        origin: top,
        x: f.x,
        y: f.y,
    });
    let mut s = Solid::default();
    let vb = s.add_vertex(f.origin + f.x * r0);
    let vt = s.add_vertex(top + f.x * r1);
    let (pb, pt) = (s.vertices[vb], s.vertices[vt]);
    let seam = s.add_edge(
        Curve::Line(Line::through(pb, pt)),
        [0.0, pb.distance(pt)],
        vb,
        vt,
        true,
    );
    let (fwd, rev) = (CoEdge::fwd, CoEdge::rev);
    let faces = if r0 == 0.0 {
        let ct = s.add_edge(circle(top, r1), [0.0, TAU], vt, vt, false);
        vec![
            s.add_face(top_plane, false, vec![vec![fwd(ct)]]),
            s.add_face(surface, false, vec![vec![fwd(seam), rev(ct), rev(seam)]]),
        ]
    } else if r1 == 0.0 {
        let cb = s.add_edge(circle(f.origin, r0), [0.0, TAU], vb, vb, false);
        vec![
            s.add_face(bottom_plane, false, vec![vec![rev(cb)]]),
            s.add_face(surface, false, vec![vec![fwd(cb), fwd(seam), rev(seam)]]),
        ]
    } else {
        let cb = s.add_edge(circle(f.origin, r0), [0.0, TAU], vb, vb, false);
        let ct = s.add_edge(circle(top, r1), [0.0, TAU], vt, vt, false);
        vec![
            s.add_face(bottom_plane, false, vec![vec![rev(cb)]]),
            s.add_face(top_plane, false, vec![vec![fwd(ct)]]),
            s.add_face(
                surface,
                false,
                vec![vec![fwd(cb), fwd(seam), rev(ct), rev(seam)]],
            ),
        ]
    };
    s.add_lump(faces);
    Ok(s)
}

/// The sphere of radius `r` centred on `frame.origin`, poles on `±frame.z`.
pub fn make_sphere(frame: &Frame, r: f64) -> Result<Solid, PrimitiveError> {
    check_frame(frame)?;
    positive(r, "radius")?;
    let f = *frame;
    let mut s = Solid::default();
    let south = s.add_vertex(f.origin - f.z * r);
    let north = s.add_vertex(f.origin + f.z * r);
    // The half meridian in the +X half-plane, from the south to the north pole.
    let meridian = Curve::Circle(Circle {
        center: f.origin,
        x: f.x,
        y: f.z,
        radius: r,
    });
    let seam = s.add_edge(meridian, [-FRAC_PI_2, FRAC_PI_2], south, north, true);
    let face = s.add_face(
        Surface::Sphere(Sphere {
            frame: f,
            radius: r,
        }),
        false,
        vec![vec![CoEdge::fwd(seam), CoEdge::rev(seam)]],
    );
    s.add_lump(vec![face]);
    Ok(s)
}

/// The ring torus around `frame.z` centred on `frame.origin`: tube radius
/// `minor` at distance `major` from the axis, `major > minor`.
pub fn make_torus(frame: &Frame, major: f64, minor: f64) -> Result<Solid, PrimitiveError> {
    check_frame(frame)?;
    positive(minor, "minor radius")?;
    positive(major, "major radius")?;
    if major - minor <= tol::LINEAR {
        return Err(PrimitiveError::TorusNotRing);
    }
    let f = *frame;
    let mut s = Solid::default();
    let v = s.add_vertex(f.origin + f.x * (major + minor));
    // The meridian circle at u = 0 (along v) and the outer parallel at v = 0
    // (along u), both through the one vertex.
    let meridian = Curve::Circle(Circle {
        center: f.origin + f.x * major,
        x: f.x,
        y: f.z,
        radius: minor,
    });
    let parallel = Curve::Circle(Circle {
        center: f.origin,
        x: f.x,
        y: f.y,
        radius: major + minor,
    });
    let eu = s.add_edge(meridian, [0.0, TAU], v, v, true);
    let ev = s.add_edge(parallel, [0.0, TAU], v, v, true);
    let (fwd, rev) = (CoEdge::fwd, CoEdge::rev);
    let face = s.add_face(
        Surface::Torus(Torus {
            frame: f,
            major,
            minor,
        }),
        false,
        vec![vec![fwd(ev), fwd(eu), rev(ev), rev(eu)]],
    );
    s.add_lump(vec![face]);
    Ok(s)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::check::check_solid;
    use crate::curve::tests::Lcg;
    use crate::surface::tests::random_frame;
    use crate::tess::tessellate_with;
    use crate::tess::tests::assert_watertight;
    pub(crate) use crate::testing::bound;
    use std::f64::consts::PI;

    /// A primitive with its closed-form volume and area.
    pub struct Body {
        pub name: &'static str,
        pub solid: Solid,
        pub volume: f64,
        pub area: f64,
        /// Number of curved parameter directions (for the error bound).
        pub curved: f64,
        /// (V, E, F)
        pub counts: (usize, usize, usize),
    }

    pub fn bodies(frame: &Frame, k: f64) -> Vec<Body> {
        let (a, b, c) = (3.0 * k, 4.0 * k, 5.0 * k);
        let slant = |r0: f64, r1: f64, h: f64| ((r0 - r1).powi(2) + h * h).sqrt();
        vec![
            Body {
                name: "box",
                solid: make_box(frame, a, b, c).unwrap(),
                volume: a * b * c,
                area: 2.0 * (a * b + b * c + c * a),
                curved: 0.0,
                counts: (8, 12, 6),
            },
            Body {
                name: "cylinder",
                solid: make_cylinder(frame, a, c).unwrap(),
                volume: PI * a * a * c,
                area: 2.0 * PI * a * a + 2.0 * PI * a * c,
                curved: 1.0,
                counts: (2, 3, 3),
            },
            Body {
                name: "truncated cone",
                solid: make_cone(frame, b, a, c).unwrap(),
                volume: PI * c * (b * b + a * b + a * a) / 3.0,
                area: PI * (a * a + b * b) + PI * (a + b) * slant(b, a, c),
                curved: 1.0,
                counts: (2, 3, 3),
            },
            Body {
                name: "widening truncated cone",
                solid: make_cone(frame, a, b, c).unwrap(),
                volume: PI * c * (b * b + a * b + a * a) / 3.0,
                area: PI * (a * a + b * b) + PI * (a + b) * slant(b, a, c),
                curved: 1.0,
                counts: (2, 3, 3),
            },
            Body {
                name: "cone, apex up",
                solid: make_cone(frame, a, 0.0, c).unwrap(),
                volume: PI * a * a * c / 3.0,
                area: PI * a * a + PI * a * slant(a, 0.0, c),
                curved: 1.0,
                counts: (2, 2, 2),
            },
            Body {
                name: "cone, apex down",
                solid: make_cone(frame, 0.0, b, c).unwrap(),
                volume: PI * b * b * c / 3.0,
                area: PI * b * b + PI * b * slant(b, 0.0, c),
                curved: 1.0,
                counts: (2, 2, 2),
            },
            Body {
                name: "sphere",
                solid: make_sphere(frame, b).unwrap(),
                volume: 4.0 / 3.0 * PI * b.powi(3),
                area: 4.0 * PI * b * b,
                curved: 2.0,
                counts: (2, 1, 1),
            },
            Body {
                name: "torus",
                solid: make_torus(frame, c, a).unwrap(),
                volume: 2.0 * PI * PI * c * a * a,
                area: 4.0 * PI * PI * c * a,
                curved: 2.0,
                counts: (1, 2, 1),
            },
        ]
    }

    #[test]
    fn primitives_are_valid_with_the_expected_topology() {
        for body in bodies(&Frame::WORLD, 1.0) {
            let s = &body.solid;
            assert_eq!(check_solid(s), Ok(()), "{}", body.name);
            assert_eq!(
                (s.vertices.len(), s.edges.len(), s.faces.len()),
                body.counts,
                "{}",
                body.name
            );
            let genus = if body.name == "torus" { 1 } else { 0 };
            assert_eq!(s.shell_euler(0), 2 - 2 * genus, "{}", body.name);
        }
    }

    #[test]
    fn volumes_and_areas_match_closed_forms_within_the_tessellation_tolerance() {
        for n in [64, 256] {
            for body in bodies(&Frame::WORLD, 1.0) {
                let mesh = tessellate_with(&body.solid, n);
                assert_watertight(&mesh);
                let ev = (mesh.volume() - body.volume).abs() / body.volume;
                let ea = (mesh.area() - body.area).abs() / body.area;
                let b = bound(body.curved, n);
                assert!(ev <= b, "{} n={n}: volume error {ev} > {b}", body.name);
                assert!(ea <= b, "{} n={n}: area error {ea} > {b}", body.name);
            }
        }
    }

    #[test]
    fn primitives_anywhere_are_valid_and_measure_the_same() {
        let mut rng = Lcg(31);
        for _ in 0..25 {
            let frame = random_frame(&mut rng);
            let k = rng.range(0.01, 40.0);
            for body in bodies(&frame, k) {
                assert_eq!(
                    check_solid(&body.solid),
                    Ok(()),
                    "{} at {frame:?}",
                    body.name
                );
                let mesh = tessellate_with(&body.solid, 64);
                assert_watertight(&mesh);
                let ev = (mesh.volume() - body.volume).abs() / body.volume;
                assert!(ev <= bound(body.curved, 64), "{}: {ev}", body.name);
            }
        }
    }

    #[test]
    fn degenerate_dimensions_are_errors_not_solids() {
        let f = Frame::WORLD;
        let bad_frame = Frame {
            x: DVec3::new(1.0, 1.0, 0.0),
            ..f
        };
        let nan = f64::NAN;
        let results = [
            make_box(&f, 0.0, 1.0, 1.0),
            make_box(&f, 1.0, -1.0, 1.0),
            make_box(&f, 1.0, 1.0, nan),
            make_box(&bad_frame, 1.0, 1.0, 1.0),
            make_cylinder(&f, 0.0, 1.0),
            make_cylinder(&f, 1.0, 0.0),
            make_cylinder(&f, f64::INFINITY, 1.0),
            make_cone(&f, 1.0, 1.0, 1.0),
            make_cone(&f, 0.0, 0.0, 1.0),
            make_cone(&f, 1.0, 0.0, 0.0),
            make_cone(&f, 1e-9, 1.0, 1.0),
            make_cone(&f, -1.0, 1.0, 1.0),
            make_cone(&f, nan, 1.0, 1.0),
            make_sphere(&f, 0.0),
            make_sphere(&f, nan),
            make_torus(&f, 1.0, 1.0),
            make_torus(&f, 1.0, 2.0),
            make_torus(&f, 2.0, 0.0),
            make_torus(&bad_frame, 2.0, 1.0),
        ];
        for (i, r) in results.iter().enumerate() {
            assert!(r.is_err(), "case {i} built a solid");
        }
        // Small but valid dimensions still give valid solids.
        let small = 1e-3;
        for s in [
            make_box(&f, small, small, small),
            make_cylinder(&f, small, small),
            make_cone(&f, small, 0.0, small),
            make_sphere(&f, small),
            make_torus(&f, 2.0 * small, small),
        ] {
            assert_eq!(check_solid(&s.unwrap()), Ok(()));
        }
    }
}
