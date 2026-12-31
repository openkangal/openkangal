// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a Surface Extrude ends that goes up to elements
//! (docs/design/surface-options.md §14): it is made long enough to run
//! through them and cut there.

use crate::body::{Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, Reference};
use crate::surface_ops::{up_to, UpTo};
use crate::surface_sweep::{BodyOf, SurfaceExtrude};
use glam::DVec3;
use kangal_kernel::boolean::split::{plane_cutter, SplitError};
use kangal_kernel::brep::Solid;
use kangal_kernel::gsd_ops::cut_off;
use kangal_kernel::wireframe::Piece;

/// How far past a limit the surface is made, in the unit of the way to it.
const PAST: f64 = 1.1;

/// One end that goes up to an element.
struct End {
    to: UpTo,
    /// The length the surface is made with before it is cut.
    length: f64,
}

/// The two ends of an extruded surface: Limit 1 and Limit 2; `None` for one
/// with a length.
pub(crate) struct Ends {
    ends: [Option<End>; 2],
    /// Points spread over the profile.
    profile: Vec<DVec3>,
    /// The unit direction of Limit 1.
    dir: DVec3,
}

impl Ends {
    pub fn of(
        doc: &Document,
        built: &Build,
        body_of: BodyOf,
        def: &SurfaceExtrude,
        profile: &[Piece],
        dir: DVec3,
    ) -> Result<Ends, Failure> {
        let points: Vec<DVec3> = profile
            .iter()
            .flat_map(|(c, [a, b])| (0..=8).map(move |k| c.eval(a + (b - a) * k as f64 / 8.0)))
            .collect();
        let end = |r: &Option<Reference>, way: DVec3| -> Result<Option<End>, Failure> {
            if r.is_none() {
                return Ok(None);
            }
            let to = up_to(doc, built, body_of, r.as_ref())?;
            let length = past(&to, &points, way).ok_or("err_extrapolate_unreached")?;
            Ok(Some(End { to, length }))
        };
        let dir = dir.normalize_or_zero();
        Ok(Ends {
            ends: [end(&def.up_to, dir)?, end(&def.up_to_second, -dir)?],
            profile: points,
            dir,
        })
    }

    /// The lengths along and against the direction the surface is made with.
    pub fn lengths(&self, def: &SurfaceExtrude) -> [f64; 2] {
        let typed = [def.first, def.second_length()];
        [0, 1].map(|k| self.ends[k].as_ref().map_or(typed[k], |e| e.length))
    }

    /// The surface cut at its limits, and what each of its faces was made
    /// of.
    pub fn cut(&self, mut made: (Solid, Vec<usize>)) -> Result<(Solid, Vec<usize>), Failure> {
        for (end, way) in self.ends.iter().zip([self.dir, -self.dir]) {
            let Some(end) = end else {
                continue;
            };
            let far: Vec<DVec3> = (self.profile.iter())
                .map(|p| *p + way * end.length)
                .collect();
            made = cut_at(made, &end.to, &self.profile, &far)?;
        }
        Ok(made)
    }
}

/// `sheet` up to the limit, seen from its points `profile`; `far` are points
/// of its other end. With what each of its faces was made of.
pub(crate) fn cut_at(
    (sheet, from): (Solid, Vec<usize>),
    to: &UpTo,
    profile: &[DVec3],
    far: &[DVec3],
) -> Result<(Solid, Vec<usize>), Failure> {
    let made = match to {
        UpTo::Surface(limit) => cut_off(&sheet, limit, profile, far),
        UpTo::Plane(p) => {
            let limit = plane_cutter(p.origin, p.normal(), &sheet).ok_or("err_cut_failed")?;
            cut_off(&sheet, &limit, profile, far)
        }
    };
    let (cut, faces) = made.map_err(refused)?;
    Ok((cut, faces.iter().map(|&f| from[f]).collect()))
}

/// A length along `way` that runs through the limit from every point of the
/// profile; `None` when the limit lies behind one.
fn past(to: &UpTo, profile: &[DVec3], way: DVec3) -> Option<f64> {
    let furthest = match to {
        UpTo::Plane(p) => {
            let n = p.normal();
            let across = way.dot(n);
            let ways = profile.iter().map(|q| (p.origin - *q).dot(n) / across);
            (across.abs() > 1e-9)
                .then(|| ways.fold((f64::MAX, f64::MIN), |(l, m), w| (l.min(w), m.max(w))))
                .filter(|(least, _)| *least > kangal_kernel::tol::LINEAR)?
                .1
        }
        UpTo::Surface(sheet) => {
            // Nothing of a sheet is further than its furthest place seen on
            // a coarse mesh, and a little.
            let mesh = kangal_kernel::tess::tessellate(sheet);
            let places = mesh.tris.iter().flat_map(|t| t.p);
            let height = |p: DVec3| p.dot(way);
            let least = profile.iter().copied().map(height).fold(f64::MAX, f64::min);
            places.map(height).fold(f64::MIN, f64::max) - least
        }
    };
    (furthest > kangal_kernel::tol::LINEAR).then_some(PAST * furthest)
}

fn refused(e: SplitError) -> Failure {
    match e {
        SplitError::NoIntersection => "err_extrapolate_unreached".into(),
        SplitError::NotThrough => "err_extrapolate_not_through".into(),
        SplitError::Undecided | SplitError::Empty => "err_gsd_limit_on_profile".into(),
        e => Failure {
            key: "err_cut_failed",
            detail: Some(Detail::raw(e.to_string())),
        },
    }
}
