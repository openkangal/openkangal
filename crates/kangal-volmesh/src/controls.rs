// SPDX-License-Identifier: AGPL-3.0-or-later
//! The size controls of [`MeshOptions`] beyond the global size: sizes on
//! edges and vertices, regions of influence, sizes at points, divided edges
//! and the largest size; their checks, and the sources they give to the
//! size field.
//!
//! Design and the rules where several controls meet:
//! `docs/design/mesh-sizing.md`.

use crate::body_sizes::BodySize;
use crate::divisions;
use crate::size::SizeField;
use crate::sources::Shape;
use crate::{MeshError, MeshOptions};
use glam::DVec3;
use kangal_geom::brep::{Edge, Solid};
use kangal_geom::curve::Curve;
use kangal_geom::geom::Frame;

/// A region of space, in the solid or not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Region {
    Sphere {
        center: DVec3,
        radius: f64,
    },
    /// From the origin of `frame` by `size` along its axes.
    Box {
        frame: Frame,
        size: DVec3,
    },
    /// Around `frame.z`, from its origin up to `height`.
    Cylinder {
        frame: Frame,
        radius: f64,
        height: f64,
    },
}

/// A size inside a region; outside it the size grows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Influence {
    pub region: Region,
    pub size: f64,
}

/// A size at a point, held within `radius` (which may be zero). Many
/// thousands are fine: an error estimate gives one per element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizePoint {
    pub at: DVec3,
    pub radius: f64,
    pub size: f64,
}

/// The checked controls, ready for the size field.
pub(crate) struct Controls {
    sources: Vec<(Shape, f64)>,
    /// Pieces of divided edges with their lengths.
    pieces: Vec<([DVec3; 2], f64)>,
    bodies: Vec<BodySize>,
}

fn bad<T>(what: String) -> Result<T, MeshError> {
    Err(MeshError::BadInput(what))
}

fn positive(x: f64, what: impl Fn() -> String) -> Result<(), MeshError> {
    if x > 0.0 && x.is_finite() {
        Ok(())
    } else {
        bad(format!("{} must be positive", what()))
    }
}

/// `id` is one of `count`, and its size positive.
fn check_local(kind: &str, id: usize, count: usize, h: f64) -> Result<(), MeshError> {
    if id >= count {
        return bad(format!("the solid has no {kind} {id} to size"));
    }
    positive(h, || format!("the size of {kind} {id}"))
}

fn check_frame(f: &Frame, what: &str) -> Result<(), MeshError> {
    let unit = |v: DVec3| (v.length_squared() - 1.0).abs() < 1e-6;
    let square = |a: DVec3, b: DVec3| a.dot(b).abs() < 1e-6;
    if f.origin.is_finite()
        && [f.x, f.y, f.z].into_iter().all(unit)
        && square(f.x, f.y)
        && square(f.y, f.z)
        && square(f.z, f.x)
    {
        Ok(())
    } else {
        bad(format!("the axes of {what} are not a right-angled frame"))
    }
}

fn region_shape(region: &Region) -> Result<Shape, MeshError> {
    Ok(match *region {
        Region::Sphere { center, radius } => {
            if !center.is_finite() {
                return bad("the centre of a sphere of influence is not finite".into());
            }
            positive(radius, || "the radius of a sphere of influence".into())?;
            Shape::Ball { center, radius }
        }
        Region::Box { frame, size } => {
            check_frame(&frame, "a box of influence")?;
            for x in size.to_array() {
                positive(x, || "each side of a box of influence".into())?;
            }
            Shape::Box { frame, size }
        }
        Region::Cylinder {
            frame,
            radius,
            height,
        } => {
            check_frame(&frame, "a cylinder of influence")?;
            positive(radius, || "the radius of a cylinder of influence".into())?;
            positive(height, || "the height of a cylinder of influence".into())?;
            Shape::Cylinder {
                frame,
                radius,
                height,
            }
        }
    })
}

/// Segments along an edge, short enough for a source of size `h` to follow
/// the curve.
fn edge_segments(e: &Edge, h: f64) -> Vec<[DVec3; 2]> {
    let polyline = |n: usize| -> Vec<[DVec3; 2]> {
        let at = |i: usize| e.eval(e.t0 + (e.t1 - e.t0) * i as f64 / n as f64);
        (0..n).map(|i| [at(i), at(i + 1)]).collect()
    };
    if matches!(e.curve, Curve::Line(_)) {
        return polyline(1);
    }
    let rough = polyline(32);
    let length: f64 = rough.iter().map(|s| s[0].distance(s[1])).sum();
    let n = (length / h).ceil().min(4096.0) as usize;
    if n <= 32 {
        rough
    } else {
        polyline(n)
    }
}

/// The limits of the whole mesh agree with each other.
fn check_limits(opts: &MeshOptions) -> Result<(), MeshError> {
    let mut largest = opts.size;
    if let Some(h) = opts.max_size {
        positive(h, || "the largest size".into())?;
        largest = h;
    }
    if let Some(h) = opts.min_size {
        positive(h, || "the smallest size".into())?;
        if h > largest {
            return bad(format!(
                "the smallest size {h} is above the largest size {largest}"
            ));
        }
    }
    if let Some(h) = opts.leave_out {
        positive(h, || "the length below which details are left out".into())?;
    }
    if !(opts.growth >= 1.0 && opts.growth.is_finite()) {
        return bad("the growth rate must be at least 1".into());
    }
    if opts.per_circle.is_some_and(|n| n < 3) {
        return bad("a full circle needs at least 3 elements".into());
    }
    Ok(())
}

impl Controls {
    /// Check every control of `opts` and collect the sources.
    pub fn new(solid: &Solid, opts: &MeshOptions) -> Result<Controls, MeshError> {
        check_limits(opts)?;
        opts.joined.check(solid)?;
        for &(f, h) in &opts.local_sizes {
            check_local("face", f, solid.faces.len(), h)?;
        }
        for l in &opts.layers {
            l.check(solid.faces.len())?;
        }
        let mut sources = Vec::new();
        for &(e, h) in &opts.edge_sizes {
            check_local("edge", e, solid.edges.len(), h)?;
            for [a, b] in edge_segments(&solid.edges[e], h) {
                sources.push((Shape::Triangle([a, b, b]), h));
            }
        }
        for &(v, h) in &opts.vertex_sizes {
            check_local("vertex", v, solid.vertices.len(), h)?;
            // Held over one element, so the first one has this size.
            let center = solid.vertices[v];
            sources.push((Shape::Ball { center, radius: h }, h));
        }
        for i in &opts.influences {
            positive(i.size, || "the size in a region of influence".into())?;
            sources.push((region_shape(&i.region)?, i.size));
        }
        for b in &opts.bodies {
            b.check()?;
        }
        for p in &opts.points {
            positive(p.size, || "the size at a point".into())?;
            if !(p.at.is_finite() && p.radius >= 0.0 && p.radius.is_finite()) {
                return bad("a point with a size needs a finite place and radius".into());
            }
            let (center, radius) = (p.at, p.radius);
            sources.push((Shape::Ball { center, radius }, p.size));
        }
        let mut pieces = Vec::new();
        for d in &opts.divisions {
            if d.count > opts.max_nodes {
                return Err(MeshError::TooManyNodes(opts.max_nodes));
            }
            let points = divisions::points(solid, d)?;
            if divisions::of_edge(&opts.divisions, d.edge) != Some(d) {
                continue;
            }
            for w in points.windows(2) {
                pieces.push(([w[0].0, w[1].0], w[0].0.distance(w[1].0)));
            }
        }
        Ok(Controls {
            sources,
            pieces,
            bodies: opts.bodies.clone(),
        })
    }

    /// The smallest size any control asks for.
    pub fn smallest(&self) -> f64 {
        let sources = self.sources.iter().map(|s| s.1);
        let pieces = self.pieces.iter().map(|p| p.1);
        let bodies = self.bodies.iter().map(|b| b.size);
        (sources.chain(pieces).chain(bodies)).fold(f64::INFINITY, f64::min)
    }

    /// Give the sources to `field`; nothing is raised above `largest`.
    pub fn apply(&self, field: &mut SizeField, largest: Option<f64>) {
        for &(shape, h) in &self.sources {
            field.control(shape, h);
        }
        for b in &self.bodies {
            field.control_in_body(b.clone());
        }
        for &([a, b], h) in &self.pieces {
            field.control(Shape::Triangle([a, b, b]), h);
            field.lift(a, b, largest.map_or(h, |l| h.min(l)));
        }
    }
}

#[cfg(test)]
#[path = "controls_tests.rs"]
mod tests;
