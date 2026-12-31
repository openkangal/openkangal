// SPDX-License-Identifier: AGPL-3.0-or-later
//! The picture of a cut that is held: what the plane met when it was made,
//! whatever became of the plane and the parts since (docs/design/assembly.md,
//! "Held sections").

use glam::{DVec2, DVec3};
use kangal_kernel::hlr::ViewFrame;
use serde::{Deserialize, Serialize};

/// When the picture of a cut is made anew.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Renewal {
    /// At every change.
    #[default]
    Follows,
    /// When asked; until then it says whether it is out of date.
    OnClick,
    /// When asked; it is not compared.
    Held,
}

/// A cut that does not follow, with its picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeldCut {
    pub renewal: Renewal,
    pub planes: Vec<HeldPlane>,
}

/// What one plane cut.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeldPlane {
    /// Where it stood along its direction, mm.
    pub at: f64,
    pub origin: DVec3,
    pub x: DVec3,
    pub y: DVec3,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<HeldBody>,
}

/// The cut faces of one body, in the coordinates of the plane.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeldBody {
    /// Its number in the view of the product.
    pub body: u64,
    /// For each face its outline and its holes.
    pub faces: Vec<Vec<Vec<DVec2>>>,
}

impl HeldPlane {
    pub fn frame(&self) -> ViewFrame {
        ViewFrame {
            origin: self.origin,
            x: self.x,
            y: self.y,
        }
    }

    /// The box about what was cut, in the plane.
    pub fn bounds(&self) -> Option<(DVec2, DVec2)> {
        let faces = self.bodies.iter().flat_map(|b| &b.faces);
        let points = faces.flatten().flatten().map(|p| (*p, *p));
        points.reduce(|(lo, hi), (a, b)| (lo.min(a), hi.max(b)))
    }
}

/// Two numbers of a picture are the same, mm: what a file and a second
/// making of the same cut leave between them.
const SAME: f64 = 1e-6;

/// Do two pictures show the same?
pub fn same_picture(a: &[HeldPlane], b: &[HeldPlane]) -> bool {
    let alike = |p: &HeldPlane, q: &HeldPlane| {
        [(p.origin, q.origin), (p.x, q.x), (p.y, q.y)]
            .iter()
            .all(|(a, b)| a.distance(*b) < SAME)
            && all(&p.bodies, &q.bodies, |a, b| {
                a.body == b.body
                    && all(&a.faces, &b.faces, |a, b| {
                        all(a, b, |a, b| all(a, b, |a, b| a.distance(*b) < SAME))
                    })
            })
    };
    all(a, b, alike)
}

fn all<T>(a: &[T], b: &[T], alike: impl Fn(&T, &T) -> bool) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| alike(a, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(at: f64, side: f64) -> Vec<HeldPlane> {
        let corners = [[0.0, 0.0], [side, 0.0], [side, 10.0], [0.0, 10.0]];
        vec![HeldPlane {
            at,
            origin: DVec3::Z * at,
            x: DVec3::X,
            y: DVec3::Y,
            bodies: vec![HeldBody {
                body: 7,
                faces: vec![vec![corners.map(DVec2::from_array).to_vec()]],
            }],
        }]
    }

    #[test]
    fn a_picture_is_out_of_date_when_the_plane_or_a_part_is_another() {
        let made = picture(5.0, 20.0);
        assert!(same_picture(&made, &picture(5.0, 20.0)));
        assert!(!same_picture(&made, &picture(6.0, 20.0)));
        assert!(!same_picture(&made, &picture(5.0, 20.1)));
        assert!(!same_picture(&made, &[]));
        let (lo, hi) = made[0].bounds().unwrap();
        assert_eq!((lo, hi), (DVec2::ZERO, DVec2::new(20.0, 10.0)));
        let text = serde_json::to_string(&made).unwrap();
        let read: Vec<HeldPlane> = serde_json::from_str(&text).unwrap();
        assert!(same_picture(&made, &read));
    }
}
