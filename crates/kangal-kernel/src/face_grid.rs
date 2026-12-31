// SPDX-License-Identifier: AGPL-3.0-or-later
//! A face read through its parameters (docs/design/artisan-core.md §13,
//! Divide surface): the box its boundary spans in the parameter plane,
//! whether a parameter point lies on the face, the surface point, normal
//! and frame there, and the face trimmed to a parameter box (one cell of a
//! U × V division).
//!
//! The boundary is mapped into the parameter plane as the booleans do (the
//! face chart: every loop sampled and unwrapped across seams). A cell is
//! made with [`crate::body::surface_patch`] when it lies inside the face;
//! a cell crossed by the face's boundary (a hole, a trimmed edge) is
//! reported as such, not cut: trimming a patch by a curved boundary is
//! left for later.

use crate::body::{surface_patch, BodyError};
use crate::boolean::chart::{shifts, FaceChart, Where};
use crate::brep::{FaceId, Solid};
use crate::check::{check_sheet, check_solid, Defect};
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::fmt;

/// Samples on each side of a cell when it is classified.
const CELL_SIDE_SAMPLES: usize = 6;

/// Why a face cannot be read through its parameters.
#[derive(Clone, Debug, PartialEq)]
pub enum FaceGridError {
    UnknownFace(FaceId),
    /// The body is neither a valid sheet nor a valid solid.
    InvalidInput(Vec<Defect>),
    /// The face's boundary cannot be mapped to its parameter plane.
    Chart(String),
    /// An empty or non-finite parameter box.
    BadValue(&'static str),
    /// The patch of a cell could not be made.
    Patch(BodyError),
}

impl fmt::Display for FaceGridError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FaceGridError::UnknownFace(face) => write!(f, "there is no face {face}"),
            FaceGridError::InvalidInput(d) => {
                write!(f, "the body is not valid ({} defects)", d.len())
            }
            FaceGridError::Chart(e) => {
                write!(f, "the face cannot be mapped to its parameters: {e}")
            }
            FaceGridError::BadValue(what) => write!(f, "bad value: {what}"),
            FaceGridError::Patch(e) => write!(f, "the cell cannot be made: {e}"),
        }
    }
}

impl std::error::Error for FaceGridError {}

/// How a parameter box lies relative to a face.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    /// Inside the face: the patch of the box, oriented like the face
    /// (passes [`check_sheet`]).
    Inside(Solid),
    /// Wholly off the face.
    Outside,
    /// The face's boundary runs through the box.
    Crossed,
}

/// A face mapped into its parameter plane.
#[derive(Clone, Debug)]
pub struct FaceGrid {
    chart: FaceChart,
}

impl FaceGrid {
    /// Face `face` of `solid` (a valid sheet or solid).
    pub fn new(solid: &Solid, face: FaceId) -> Result<FaceGrid, FaceGridError> {
        if check_sheet(solid).is_err() {
            check_solid(solid).map_err(FaceGridError::InvalidInput)?;
        }
        let f = solid
            .faces
            .get(face)
            .ok_or(FaceGridError::UnknownFace(face))?;
        let chart = FaceChart::new(&solid.vertices, &solid.edges, f)
            .map_err(|e| FaceGridError::Chart(e.to_string()))?;
        if !(chart.lo.is_finite() && chart.hi.is_finite()) {
            return Err(FaceGridError::Chart("the boundary has no extent".into()));
        }
        Ok(FaceGrid { chart })
    }

    pub fn surface(&self) -> &Surface {
        &self.chart.surface
    }

    /// The face's outward normal is the surface normal turned over.
    pub fn reversed(&self) -> bool {
        self.chart.reversed
    }

    /// The `u` range the boundary spans (within the surface's domain).
    pub fn u(&self) -> [f64; 2] {
        let d = self.chart.surface.domain();
        [self.chart.lo.x.max(d.u[0]), self.chart.hi.x.min(d.u[1])]
    }

    /// The `v` range the boundary spans (within the surface's domain).
    pub fn v(&self) -> [f64; 2] {
        let d = self.chart.surface.domain();
        [self.chart.lo.y.max(d.v[0]), self.chart.hi.y.min(d.v[1])]
    }

    /// The point of `(u, v)`.
    pub fn point(&self, uv: DVec2) -> DVec3 {
        self.chart.surface.eval(uv)
    }

    /// The face's outward unit normal at `(u, v)`.
    pub fn normal(&self, uv: DVec2) -> DVec3 {
        let n = self.chart.surface.normal(uv);
        if self.chart.reversed {
            -n
        } else {
            n
        }
    }

    /// The parameters of the surface point nearest to `p`.
    pub fn uv_of(&self, p: DVec3) -> DVec2 {
        crate::boolean::chart::face_uv(&self.chart.surface, p)
    }

    /// The unit directions of growing `u` and `v` at `(u, v)` (zero where
    /// the surface degenerates, at a pole).
    pub fn directions(&self, uv: DVec2) -> [DVec3; 2] {
        let [du, dv] = self.chart.surface.d1(uv);
        [du.normalize_or_zero(), dv.normalize_or_zero()]
    }

    /// Is `(u, v)` on the face (inside or on its boundary)?
    pub fn contains(&self, uv: DVec2) -> bool {
        matches!(
            self.chart.contains(self.chart.surface.eval(uv)),
            Where::In | Where::On | Where::Near
        ) && self.in_chart(uv)
    }

    /// `uv` (or a copy shifted by whole periods) lies within the boundary's
    /// box: the 3D test alone accepts a point of a closed surface that is
    /// on the face in another period.
    fn in_chart(&self, uv: DVec2) -> bool {
        let eps = DVec2::splat(tol::PARAM);
        shifts(&self.chart.surface, uv, self.chart.lo, self.chart.hi)
            .into_iter()
            .any(|q| q.cmpge(self.chart.lo - eps).all() && q.cmple(self.chart.hi + eps).all())
    }

    /// Where the box `u × v` lies relative to the face: inside (with its
    /// patch, oriented like the face), outside, or crossed by the boundary.
    pub fn cell(&self, u: [f64; 2], v: [f64; 2]) -> Result<Cell, FaceGridError> {
        if u.iter().chain(&v).any(|x| !x.is_finite())
            || u[1] - u[0] <= tol::PARAM
            || v[1] - v[0] <= tol::PARAM
        {
            return Err(FaceGridError::BadValue("empty or non-finite parameter box"));
        }
        let s = &self.chart.surface;
        let at = |a: f64, b: f64| s.eval(DVec2::new(a, b));
        let side = |w: Where| match w {
            Where::In => 1,
            Where::Out => -1,
            Where::On | Where::Near => 0,
        };
        let center = side(
            self.chart
                .contains(at(0.5 * (u[0] + u[1]), 0.5 * (v[0] + v[1]))),
        );
        let mut inside = center > 0;
        let mut outside = center < 0;
        let n = CELL_SIDE_SAMPLES;
        for k in 0..n {
            let t = k as f64 / n as f64;
            let (x, y) = (u[0] + (u[1] - u[0]) * t, v[0] + (v[1] - v[0]) * t);
            let x1 = u[0] + (u[1] - u[0]) * (1.0 - t);
            let y1 = v[0] + (v[1] - v[0]) * (1.0 - t);
            for p in [at(x, v[0]), at(u[1], y), at(x1, v[1]), at(u[0], y1)] {
                match side(self.chart.contains(p)) {
                    1 => outside = false,
                    -1 => inside = false,
                    _ => {}
                }
            }
        }
        // A piece of the boundary strictly inside the box (a hole in it).
        let eps = DVec2::new(
            (u[1] - u[0]) * 1e-6 + tol::PARAM,
            (v[1] - v[0]) * 1e-6 + tol::PARAM,
        );
        let (lo, hi) = (DVec2::new(u[0], v[0]) + eps, DVec2::new(u[1], v[1]) - eps);
        let boundary_inside = self.chart.polys.iter().flatten().any(|q| {
            shifts(s, *q, lo, hi)
                .into_iter()
                .any(|r| r.cmpgt(lo).all() && r.cmplt(hi).all())
        });
        if boundary_inside {
            return Ok(Cell::Crossed);
        }
        if inside {
            let mut patch = surface_patch(s, u, v).map_err(FaceGridError::Patch)?;
            if self.chart.reversed {
                patch.invert_faces();
            }
            return Ok(Cell::Inside(patch));
        }
        if outside {
            return Ok(Cell::Outside);
        }
        Ok(Cell::Crossed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Frame;
    use crate::measure::sheet_properties;
    use crate::primitive::{make_box, make_cylinder};

    /// The face of `s` whose outward normal at its centre is `n`.
    fn face_facing(s: &Solid, n: DVec3) -> FaceId {
        (0..s.faces.len())
            .find(|&f| {
                let g = FaceGrid::new(s, f).unwrap();
                let (u, v) = (g.u(), g.v());
                let c = DVec2::new(0.5 * (u[0] + u[1]), 0.5 * (v[0] + v[1]));
                g.normal(c).distance(n) < 1e-9
            })
            .expect("a face facing that way")
    }

    #[test]
    fn the_top_of_a_plate_divides_into_cells_that_tile_it() {
        let plate = make_box(&Frame::WORLD, 40.0, 20.0, 5.0).unwrap();
        let top = face_facing(&plate, DVec3::Z);
        let g = FaceGrid::new(&plate, top).unwrap();
        let (u, v) = (g.u(), g.v());
        // The box of a 40 x 20 face (its plane's axes either way round).
        let (a, b) = (u[1] - u[0], v[1] - v[0]);
        assert!(
            ((a.max(b) - 40.0).abs() < 1e-9) && ((a.min(b) - 20.0).abs() < 1e-9),
            "{u:?} {v:?}"
        );
        // 4 x 2 cells, every one inside, together the face's area.
        let mut area = 0.0;
        for i in 0..4 {
            for j in 0..2 {
                let cu = [
                    u[0] + (u[1] - u[0]) * i as f64 / 4.0,
                    u[0] + (u[1] - u[0]) * (i + 1) as f64 / 4.0,
                ];
                let cv = [
                    v[0] + (v[1] - v[0]) * j as f64 / 2.0,
                    v[0] + (v[1] - v[0]) * (j + 1) as f64 / 2.0,
                ];
                let Cell::Inside(sheet) = g.cell(cu, cv).unwrap() else {
                    panic!("cell {i} {j} is not inside");
                };
                check_sheet(&sheet).unwrap();
                // Oriented like the face: up.
                let f = &sheet.faces[0];
                let mid = DVec2::new(0.5 * (cu[0] + cu[1]), 0.5 * (cv[0] + cv[1]));
                let n = f.surface.normal(mid) * if f.reversed { -1.0 } else { 1.0 };
                assert!(n.dot(DVec3::Z) > 0.999, "{n:?}");
                area += sheet_properties(&sheet).unwrap().area;
            }
        }
        assert!((area - 800.0).abs() < 1e-9, "{area}");
        // The centre is on the face, a point past its box is not.
        assert!(g.contains(DVec2::new(0.5 * (u[0] + u[1]), 0.5 * (v[0] + v[1]))));
        assert!(!g.contains(DVec2::new(u[1] + 5.0, v[0])));
        // A box beyond the face is outside.
        assert_eq!(
            g.cell([u[1] + 1.0, u[1] + 2.0], [v[0], v[1]]).unwrap(),
            Cell::Outside
        );
        // An empty box is refused.
        assert!(matches!(
            g.cell([u[0], u[0]], v),
            Err(FaceGridError::BadValue(_))
        ));
    }

    #[test]
    fn a_hole_in_the_face_marks_the_cells_it_crosses() {
        let plate = make_box(&Frame::WORLD, 40.0, 20.0, 5.0).unwrap();
        let pin = make_cylinder(
            &Frame {
                origin: DVec3::new(10.0, 10.0, -1.0),
                ..Frame::WORLD
            },
            3.0,
            10.0,
        )
        .unwrap();
        let cut = crate::boolean::subtract(&plate, &pin).unwrap();
        let solid = cut.solid().expect("the plate is not gone").clone();
        let top = face_facing(&solid, DVec3::Z);
        let g = FaceGrid::new(&solid, top).unwrap();
        let (u, v) = (g.u(), g.v());
        let to_uv = |p: DVec3| {
            let uv = g.uv_of(p);
            assert!(g.point(uv).distance(p) < 1e-9);
            uv
        };
        // The hole's centre is off the face, a corner region on it.
        assert!(!g.contains(to_uv(DVec3::new(10.0, 10.0, 5.0))));
        assert!(g.contains(to_uv(DVec3::new(30.0, 15.0, 5.0))));
        // The cell around the hole is crossed; the far cell is inside.
        let around = to_uv(DVec3::new(5.0, 5.0, 5.0));
        let beyond = to_uv(DVec3::new(15.0, 15.0, 5.0));
        let cu = [around.x.min(beyond.x), around.x.max(beyond.x)];
        let cv = [around.y.min(beyond.y), around.y.max(beyond.y)];
        assert_eq!(g.cell(cu, cv).unwrap(), Cell::Crossed);
        let a = to_uv(DVec3::new(25.0, 5.0, 5.0));
        let b = to_uv(DVec3::new(35.0, 15.0, 5.0));
        let far = g
            .cell([a.x.min(b.x), a.x.max(b.x)], [a.y.min(b.y), a.y.max(b.y)])
            .unwrap();
        assert!(matches!(far, Cell::Inside(_)));
        assert!(u[0] < u[1] && v[0] < v[1]);
    }

    #[test]
    fn a_cylinder_side_divides_around_its_seam() {
        let c = make_cylinder(&Frame::WORLD, 5.0, 12.0).unwrap();
        let side = (0..c.faces.len())
            .find(|&f| matches!(c.faces[f].surface, Surface::Cylinder(_)))
            .unwrap();
        let g = FaceGrid::new(&c, side).unwrap();
        let (u, v) = (g.u(), g.v());
        assert!(
            ((u[1] - u[0]) - std::f64::consts::TAU).abs() < 1e-6,
            "{u:?}"
        );
        assert!(((v[1] - v[0]) - 12.0).abs() < 1e-9, "{v:?}");
        // Six cells around, two up: each the sixth of half the side.
        let du = (u[1] - u[0]) / 6.0;
        let dv = (v[1] - v[0]) / 2.0;
        let mut area = 0.0;
        for i in 0..6 {
            for j in 0..2 {
                let cell = g
                    .cell(
                        [u[0] + du * i as f64, u[0] + du * (i + 1) as f64],
                        [v[0] + dv * j as f64, v[0] + dv * (j + 1) as f64],
                    )
                    .unwrap();
                let Cell::Inside(s) = cell else {
                    panic!("cell {i} {j}: {cell:?}");
                };
                area += sheet_properties(&s).unwrap().area;
            }
        }
        let want = std::f64::consts::TAU * 5.0 * 12.0;
        assert!((area - want).abs() < 1e-6 * want, "{area} vs {want}");
        // The normal points away from the axis.
        let p = DVec2::new(u[0] + 0.3, v[0] + 1.0);
        let q = g.point(p);
        let radial = DVec3::new(q.x, q.y, 0.0).normalize();
        assert!(g.normal(p).dot(radial) > 0.999);
    }

    #[test]
    fn an_unknown_face_is_refused() {
        let b = make_box(&Frame::WORLD, 1.0, 1.0, 1.0).unwrap();
        assert!(matches!(
            FaceGrid::new(&b, 99),
            Err(FaceGridError::UnknownFace(99))
        ));
    }
}
