// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies turned about one axis whose seams start in the same half-plane and
//! whose faces cross close to a rim.
//!
//! Where the seam of one body goes through a face of the other a little way
//! from the end of that face's own seam, the point lies exactly between the two
//! sectors of the corner there and must not be taken for outside: the crossing
//! needs its vertex on the seams (two fillets on both sides of a thin web).

use super::chart::{FaceChart, Where};
use super::{intersect, unite};
use crate::brep::Solid;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::make_cone;
use crate::surface::Surface;
use crate::testing::valid;
use glam::{DVec2, DVec3};

/// A cone frustum about z from `z0` with its seam at the angle `turn`.
fn frustum(z0: f64, [r0, r1]: [f64; 2], h: f64, turn: f64) -> Solid {
    let x = DVec3::new(turn.cos(), turn.sin(), 0.0);
    let frame = Frame::new(DVec3::Z * z0, DVec3::Z, x).unwrap();
    make_cone(&frame, r0, r1, h).unwrap()
}

fn volume(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

/// Two mirrored rings of cones whose tips overlap by a little: a wide body
/// that tapers up from its foot, and one that widens upwards through that
/// foot's rim. The crossings lie `deep` from the rim, some nearer than the
/// width in which the corner decides (a part of 400 of the radius).
#[test]
fn cones_that_cross_beside_a_rim_are_united() {
    for deep in [0.02, 0.05, 0.08, 0.1, 0.3] {
        for turn in [0.0, 0.4] {
            let wide = frustum(0.0, [50.0, 45.0], 5.0, 0.0);
            // Through (50 - deep, deep), rising outwards.
            let up = frustum(deep - 1.0, [49.0 - deep, 55.0 - deep], 6.0, turn);
            let both = unite(&wide, &up).unwrap_or_else(|e| panic!("{deep} {turn}: {e}"));
            let both = valid(&both, &wide, &up).expect("a solid");
            let common = intersect(&wide, &up).unwrap_or_else(|e| panic!("{deep} {turn}: {e}"));
            let common = valid(&common, &wide, &up).expect("a solid");
            let (sum, parts) = (volume(&both) + volume(&common), volume(&wide) + volume(&up));
            assert!(
                (sum / parts - 1.0).abs() < 1e-9,
                "{deep} {turn}: {sum} {parts}"
            );
        }
    }
}

/// Every point of a cone's seam but its ends is inside the face.
#[test]
fn the_seam_is_inside_its_face_up_to_the_rims() {
    let s = frustum(0.0, [50.0, 45.0], 5.0, 0.7);
    let cone = |f: &&crate::brep::Face| matches!(f.surface, Surface::Cone(_));
    let face = s.faces.iter().find(cone).unwrap();
    let chart = FaceChart::new(&s.vertices, &s.edges, face).unwrap();
    let v = [chart.lo.y, chart.hi.y];
    for part in [1e-6, 1e-4, 1e-3, 0.01, 0.02, 0.5, 0.99, 0.999, 1.0 - 1e-6] {
        let p = |u: f64, part: f64| {
            face.surface
                .eval(DVec2::new(u, v[0] + (v[1] - v[0]) * part))
        };
        assert_eq!(chart.contains(p(chart.lo.x, part)), Where::In, "{part}");
        for beyond in [-0.01, 1.01] {
            assert_eq!(chart.contains(p(chart.lo.x, beyond)), Where::Out);
        }
    }
}
