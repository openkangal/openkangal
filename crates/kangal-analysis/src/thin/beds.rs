// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces of a thin part that lie on a bed of springs. The springs hold the
//! material at the face, not the middle of the wall: half a thickness away, where
//! a push along the wall also bends it.

use super::faces::{Faces, OnFace, Rim};
use glam::{DMat3, DVec3};
use kangal_geom::brep::FaceId;
use kangal_shell::Spring;

/// The two places of Gauss between 0 and 1.
const PLACES: [f64; 2] = [0.211_324_865_405_187_1, 0.788_675_134_594_812_9];

/// N/mm³ square to the face and along it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bed {
    pub across: f64,
    pub along: f64,
}

impl Bed {
    /// For an area with the normal `n`, N/mm.
    fn over(self, area: f64, n: DVec3) -> DMat3 {
        let square = DMat3::from_cols(n * n.x, n * n.y, n * n.z);
        (square * (self.across - self.along) + DMat3::IDENTITY * self.along) * area
    }

    /// The springs under a face.
    pub fn under(self, faces: &Faces, face: FaceId, on: &OnFace) -> Vec<Spring> {
        match on {
            OnFace::Side(shells) => (shells.iter())
                .flat_map(|(shell, is_top)| self.side(faces, face, *shell, *is_top))
                .collect(),
            OnFace::End(rims) => (rims.iter())
                .flat_map(|rim| self.end(faces, face, rim))
                .collect(),
        }
    }

    fn side(self, faces: &Faces, face: FaceId, shell: usize, is_top: bool) -> Vec<Spring> {
        let corners = faces.middle.cells[shell].corners();
        let up = faces.up(shell);
        let half = 0.5 * faces.thickness(shell);
        let arm = up * (faces.offsets[shell] + if is_top { half } else { -half });
        let x = |k: usize| faces.middle.points[corners[k] as usize];
        let spot = |shares: Vec<f64>, area: f64| {
            let at: DVec3 = (0..shares.len()).map(|k| x(k) * shares[k]).sum();
            Spring {
                of: corners.iter().copied().zip(shares).collect(),
                arm,
                stiffness: self.over(area, faces.normal_at(face, at + arm)),
            }
        };
        if corners.len() == 3 {
            // The middles of the sides.
            let third = faces.area(shell) / 3.0;
            return (0..3)
                .map(|k| {
                    let mut shares = vec![0.5; 3];
                    shares[k] = 0.0;
                    spot(shares, third)
                })
                .collect();
        }
        let mut out = Vec::with_capacity(4);
        for s in PLACES {
            for t in PLACES {
                let one = (x(1) - x(0)) * (1.0 - t) + (x(2) - x(3)) * t;
                let two = (x(3) - x(0)) * (1.0 - s) + (x(2) - x(1)) * s;
                let shares = vec![(1.0 - s) * (1.0 - t), s * (1.0 - t), s * t, (1.0 - s) * t];
                out.push(spot(shares, 0.25 * one.cross(two).length()));
            }
        }
        out
    }

    fn end(self, faces: &Faces, face: FaceId, rim: &Rim) -> Vec<Spring> {
        let [a, b] = rim.ends.map(|p| faces.middle.points[p as usize]);
        let up = faces.up(rim.shell);
        let area = 0.25 * a.distance(b) * rim.thickness;
        let mut out = Vec::with_capacity(4);
        for s in PLACES {
            for t in PLACES {
                let arm = up * (rim.offset + rim.thickness * (t - 0.5));
                out.push(Spring {
                    of: vec![(rim.ends[0], 1.0 - s), (rim.ends[1], s)],
                    arm,
                    stiffness: self.over(area, faces.normal_at(face, a.lerp(b, s) + arm)),
                });
            }
        }
        out
    }
}
