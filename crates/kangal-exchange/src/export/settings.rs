// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a mesh export (docs/design/general-options.md, "Export"):
//! how fine, in which unit and scale, and how the parts stand in the file.
//! The Export dialog keeps the last ones for its next run
//! (`ToolMemory::export`).

use super::{Beams, Body, Format, Tolerance};
use crate::import::LengthUnit;
use glam::{DMat3, DVec3};
use std::sync::Arc;

/// A named fineness of the triangles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Coarse,
    Normal,
    Fine,
    VeryFine,
}

impl Quality {
    pub const ALL: [Quality; 4] = [
        Quality::Coarse,
        Quality::Normal,
        Quality::Fine,
        Quality::VeryFine,
    ];

    pub fn tolerance(self) -> Tolerance {
        let (linear, angular) = match self {
            Quality::Coarse => (0.1, 20f64),
            Quality::Normal => return Tolerance::default(),
            Quality::Fine => (0.002, 5.0),
            Quality::VeryFine => (0.0005, 2.0),
        };
        Tolerance {
            linear,
            angular: angular.to_radians(),
        }
    }

    /// The quality with these tolerances; `None`: they are the user's own.
    pub fn of(t: Tolerance) -> Option<Quality> {
        Quality::ALL.into_iter().find(|q| q.tolerance() == t)
    }
}

/// What an export was made with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExportSettings {
    pub format: Format,
    pub tolerance: Tolerance,
    /// The unit of the numbers in an STL or OBJ file, which name none; a
    /// 3MF says it is in millimetres and always is.
    pub unit: LengthUnit,
    /// The size of the exported parts over the model's.
    pub scale: f64,
    /// The model's Z along the file's Y (many programs for pictures and
    /// games have Y up).
    pub y_up: bool,
    /// The parts moved together so that they stand on the file's ground
    /// plane, the middle of their box over its origin (a printer's plate).
    pub grounded: bool,
    /// With no body chosen: the hidden bodies too.
    pub hidden: bool,
}

impl ExportSettings {
    pub fn new(format: Format) -> ExportSettings {
        ExportSettings {
            format,
            tolerance: Tolerance::default(),
            unit: LengthUnit::Mm,
            scale: 1.0,
            y_up: false,
            grounded: false,
            hidden: false,
        }
    }

    /// What [`Self::place`] does to a point, apart from standing on the
    /// ground: the sides of the matrix and how far everything is shifted
    /// before, for bodies between the corners `lo` and `hi`.
    pub(super) fn matrix(&self, (lo, hi): (DVec3, DVec3)) -> (DMat3, DVec3) {
        let unit = match self.format {
            Format::ThreeMf => 1.0,
            _ => self.unit.mm(),
        };
        // A quarter turn about X keeps the triangles' sense.
        let turn = match self.y_up {
            true => DMat3::from_cols(DVec3::X, -DVec3::Z, DVec3::Y),
            false => DMat3::IDENTITY,
        };
        let shift = match self.grounded {
            true => -DVec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z),
            false => DVec3::ZERO,
        };
        (turn * (self.scale / unit), shift)
    }

    /// Scales, turns and moves the meshes as the settings say.
    pub fn place(&self, bodies: &mut [Body]) {
        let unit = match self.format {
            Format::ThreeMf => 1.0,
            _ => self.unit.mm(),
        };
        let factor = self.scale / unit;
        let mut shift = DVec3::ZERO;
        if self.grounded {
            let points = || {
                let tris = bodies.iter().flat_map(|b| &b.mesh.tris);
                tris.flat_map(|t| t.p)
            };
            let lo = points().fold(DVec3::MAX, DVec3::min);
            let hi = points().fold(DVec3::MIN, DVec3::max);
            if lo.cmple(hi).all() {
                shift = -DVec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, lo.z);
            }
        }
        if factor == 1.0 && shift == DVec3::ZERO && !self.y_up {
            return;
        }
        // A quarter turn about X keeps the triangles' sense.
        let turn = |p: DVec3| match self.y_up {
            true => DVec3::new(p.x, p.z, -p.y),
            false => p,
        };
        let put = |p: DVec3| turn((p + shift) * factor);
        let place = |mesh: &mut kangal_kernel::geom::Mesh| {
            for t in &mut mesh.tris {
                t.p = t.p.map(put);
                t.normal = turn(t.normal);
            }
        };
        for body in bodies {
            place(&mut body.mesh);
            if let Some(beams) = &body.beams {
                let mut b: Beams = beams.as_ref().clone();
                place(&mut b.skin);
                b.lattice.vertices.iter_mut().for_each(|v| *v = put(*v));
                for beam in &mut b.lattice.beams {
                    beam.r = beam.r.map(|r| r * factor);
                }
                b.balls.iter_mut().for_each(|(_, r)| *r *= factor);
                body.beams = Some(Arc::new(b));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Mesh;

    /// A wedge above the ground, away from the origin.
    fn wedge() -> Body {
        let p = [
            DVec3::new(10.0, 20.0, 5.0),
            DVec3::new(30.0, 20.0, 5.0),
            DVec3::new(10.0, 60.0, 5.0),
            DVec3::new(10.0, 20.0, 35.0),
        ];
        let mut mesh = Mesh::default();
        for [a, b, c] in [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]] {
            mesh.push_tri(p[a], p[b], p[c], 0);
        }
        Body {
            name: "Wedge".into(),
            mesh,
            beams: None,
            appearance: None,
        }
    }

    fn volume(b: &Body) -> f64 {
        let six = |t: &kangal_kernel::geom::Tri| t.p[0].dot(t.p[1].cross(t.p[2]));
        b.mesh.tris.iter().map(six).sum::<f64>() / 6.0
    }

    #[test]
    fn the_file_has_its_unit_scale_and_ground() {
        let mut s = ExportSettings::new(Format::StlBinary);
        let mut plain = [wedge()];
        s.place(&mut plain);
        assert_eq!(plain[0].mesh.tris[0].p, wedge().mesh.tris[0].p);
        s.unit = LengthUnit::Inch;
        s.scale = 2.0;
        s.y_up = true;
        s.grounded = true;
        let mut placed = [wedge()];
        s.place(&mut placed);
        let k = 2.0 / 25.4;
        // Outward still, and as large as asked.
        let ratio = volume(&placed[0]) / volume(&wedge());
        assert!((ratio - k * k * k).abs() < 1e-12, "{ratio}");
        let points: Vec<DVec3> = placed[0].mesh.tris.iter().flat_map(|t| t.p).collect();
        let lo = points.iter().copied().fold(DVec3::MAX, DVec3::min);
        let hi = points.iter().copied().fold(DVec3::MIN, DVec3::max);
        assert!(
            lo.distance(DVec3::new(-10.0, 0.0, -20.0) * k) < 1e-12,
            "{lo}"
        );
        assert!(
            hi.distance(DVec3::new(10.0, 30.0, 20.0) * k) < 1e-12,
            "{hi}"
        );
        // A 3MF says millimetres and keeps them.
        s = ExportSettings::new(Format::ThreeMf);
        s.unit = LengthUnit::Inch;
        let mut mm = [wedge()];
        s.place(&mut mm);
        assert_eq!(mm[0].mesh.tris[1].p, wedge().mesh.tris[1].p);
    }

    #[test]
    fn a_quality_is_known_by_its_tolerances() {
        for q in Quality::ALL {
            assert_eq!(Quality::of(q.tolerance()), Some(q));
        }
        let own = Tolerance {
            linear: 0.03,
            ..Tolerance::default()
        };
        assert_eq!(Quality::of(own), None);
    }
}
