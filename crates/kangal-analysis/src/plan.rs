// SPDX-License-Identifier: AGPL-3.0-or-later
//! Before a mesh is made: about how many elements it will have, and sizes
//! made from the smallest things of the part instead of its longest side
//! (docs/design/analysis-options.md, "Mesh"); the same size on faces that
//! lie on each other.

use crate::compute::{check_mesh, options};
use crate::{AnalysisError, MeshSpec, MAX_CORNER_NODES};
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::surface::Surface;
use kangal_volmesh::Estimate;

/// Elements for one corner node, about: what a limit of nodes means.
const PER_NODE: usize = 5;
/// A proposal stays below this many elements where it can.
const ENOUGH: usize = 60_000;
/// Elements across a thin wall: two parabolic ones follow its bending.
const ACROSS: u32 = 2;
/// Elements around a small round face in a proposal.
const AROUND: u32 = 12;

/// About how many elements `solid` will have.
pub fn estimate(solid: &Solid, spec: &MeshSpec) -> Result<usize, AnalysisError> {
    Ok(estimate_in_detail(solid, spec)?.elements)
}

/// What a mesh of `solid` will leave out, before it is made.
pub fn details(solid: &Solid, spec: &MeshSpec) -> Result<kangal_volmesh::Details, AnalysisError> {
    check_mesh(solid, spec)?;
    let mut asked = options(spec, || false);
    asked.stop = None;
    kangal_volmesh::details(solid, &asked).map_err(AnalysisError::Mesh)
}

/// [`estimate`] with the work it took.
pub fn estimate_in_detail(solid: &Solid, spec: &MeshSpec) -> Result<Estimate, AnalysisError> {
    check_mesh(solid, spec)?;
    let mut asked = options(spec, || false);
    // The caller's own check, where there is one, stays in force.
    asked.stop = None;
    kangal_volmesh::estimate_in_detail(solid, &asked).map_err(AnalysisError::Mesh)
}

/// More elements than the mesher makes?
pub fn is_too_many(elements: usize) -> bool {
    elements > PER_NODE * MAX_CORNER_NODES
}

/// Faces of one body that lie on faces of another: the number of each body
/// and its faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Meeting {
    pub bodies: [usize; 2],
    pub faces: [Vec<FaceId>; 2],
}

/// Gives the faces that lie on each other the smaller of the sizes their
/// bodies have there, so that the elements on both sides of a connection
/// are alike. A size passed on to a third body goes on from there.
pub fn match_sizes(
    bodies: &mut [(&Solid, MeshSpec)],
    meetings: &[Meeting],
) -> Result<(), AnalysisError> {
    for _ in 0..bodies.len().max(1) {
        let mut changed = false;
        for m in meetings {
            let mut size = f64::INFINITY;
            for (b, faces) in m.bodies.iter().zip(&m.faces) {
                size = size.min(smallest_on(&bodies[*b], faces)?);
            }
            for (b, faces) in m.bodies.iter().zip(&m.faces) {
                let (solid, spec) = &mut bodies[*b];
                for f in faces {
                    let own = smallest_on(&(*solid, spec.clone()), &[*f])?;
                    if own > SAME * size {
                        spec.local_sizes.retain(|l| l.0 != *f);
                        spec.local_sizes.push((*f, size));
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    Ok(())
}

/// Sizes that differ by less are the same.
const SAME: f64 = 1.1;

fn smallest_on(body: &(&Solid, MeshSpec), faces: &[FaceId]) -> Result<f64, AnalysisError> {
    let (solid, spec) = body;
    check_mesh(solid, spec)?;
    let sizes = kangal_volmesh::face_sizes(solid, &options(spec, || false), faces);
    let sizes = sizes.map_err(AnalysisError::Mesh)?;
    Ok(sizes.into_iter().fold(f64::INFINITY, f64::min))
}

/// Sizes that suit the small things of a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Proposal {
    pub size: f64,
    pub min_size: f64,
    /// Elements across walls, when some wall is thin.
    pub across: Option<u32>,
    /// The thinnest wall, mm.
    pub wall: Option<f64>,
    /// The smallest radius of a round face, mm.
    pub radius: Option<f64>,
}

/// Proposes sizes for `solid` from its thinnest wall and smallest radius:
/// two elements across the wall, and the round faces followed. The size of
/// the rest grows until the number of elements stays in bounds.
pub fn propose(solid: &Solid) -> Result<Proposal, AnalysisError> {
    let usual = MeshSpec::of(solid).size;
    let wall = kangal_volmesh::smallest_wall(solid).map_err(AnalysisError::Mesh)?;
    let wall = wall.map(|w| w.value);
    let radius = smallest_radius(solid);
    let thin = wall.filter(|w| *w < f64::from(ACROSS) * usual);
    // A fillet's elements are a twelfth of its circle long.
    let round = radius.map(|r| r * std::f64::consts::TAU / f64::from(AROUND));
    let across = thin.map(|w| w / f64::from(ACROSS));
    let least = [round, across].into_iter().flatten();
    let least = least.fold(usual / 8.0, f64::min).max(usual / 50.0);
    let of = |size: f64| Proposal {
        size: two_digits(size),
        min_size: two_digits(least),
        across: thin.map(|_| ACROSS),
        wall,
        radius,
    };
    // At most four times the wall: beyond that its elements are plates.
    let mut size = thin.map_or(usual, |w| usual.min(4.0 * w));
    while size < usual && estimate(solid, &of(size).spec())? > ENOUGH {
        size = (size * 1.4).min(usual);
    }
    Ok(of(size))
}

impl Proposal {
    /// The finer of each value of two bodies that share their settings.
    pub fn finer(self, other: Proposal) -> Proposal {
        let least = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        Proposal {
            size: self.size.min(other.size),
            min_size: self.min_size.min(other.min_size),
            across: self.across.max(other.across),
            wall: least(self.wall, other.wall),
            radius: least(self.radius, other.radius),
        }
    }

    pub fn spec(&self) -> MeshSpec {
        let mut spec = MeshSpec::of_size(self.size);
        spec.detail.min_size = Some(self.min_size);
        spec.detail.across = self.across;
        spec
    }
}

/// The thinnest wall of `solid`, mm; `None` for one without opposite faces, and
/// for one that cannot be measured.
pub fn smallest_wall(solid: &Solid) -> Option<f64> {
    let wall = kangal_volmesh::smallest_wall(solid).ok()?;
    wall.map(|w| w.value)
}

/// The smallest radius a face of the part bends with.
fn smallest_radius(solid: &Solid) -> Option<f64> {
    let of = |s: &Surface| match s {
        Surface::Cylinder(c) => Some(c.radius),
        Surface::Torus(t) => Some(t.minor),
        Surface::Sphere(s) => Some(s.radius),
        _ => None,
    };
    let all = solid.faces.iter().filter_map(|f| of(&f.surface));
    all.min_by(f64::total_cmp)
}

/// `v` rounded to two digits.
pub(crate) fn two_digits(v: f64) -> f64 {
    if !(v > 0.0) {
        return v;
    }
    // Only whole powers of ten are exact: 12 / 10 is 1.2, 12 * 0.1 is not.
    let places = v.log10().floor() as i32 - 1;
    let ten = 10f64.powi(places.abs());
    if places < 0 {
        (v * ten).round() / ten
    } else {
        (v / ten).round() * ten
    }
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
