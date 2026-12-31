// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rims of bodies with a spline outline and a free-form top, rounded nearly
//! as far as the outline's tightest bend allows
//! (docs/design/fillet-general.md §9).

use super::tests::valid;
use super::*;
use crate::boolean::intersect;
use crate::geom::Plane;
use crate::measure::solid_properties;
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use crate::surface::Surface;
use crate::testing::sample_block;
use glam::DVec2;

/// An egg with a tight lower end, inside the sample block.
fn outline() -> Curve2 {
    let points = [
        [10.0, 2.0],
        [12.2, 3.2],
        [14.6, 7.0],
        [14.0, 11.5],
        [10.0, 13.5],
        [6.0, 11.5],
        [5.4, 7.0],
        [7.8, 3.2],
    ];
    Curve2::Spline {
        points: points.map(DVec2::from).to_vec(),
        closed: true,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    }
}

/// The smallest radius of curvature of the outline.
pub(crate) fn tightest() -> f64 {
    let c = outline().spline_curve().unwrap();
    let [a, b] = c.domain();
    (0..4000)
        .map(|i| {
            let d = c.ders(a + (b - a) * i as f64 / 4000.0);
            d[1].length().powi(3) / d[1].perp_dot(d[2]).abs()
        })
        .fold(f64::INFINITY, f64::min)
}

/// The egg from the block's flat bottom to its free-form top.
pub(crate) fn egg() -> Solid {
    let profile = regions(&find_loops(&[outline()], 1e-6));
    let (side, _) = prism(&Plane::XY, &profile, 0.0, 20.0);
    intersect(&sample_block(), &side)
        .unwrap()
        .solid()
        .unwrap()
        .clone()
}

/// The egg's rim on its bottom or its free-form top.
pub(crate) fn rim(s: &Solid, top: bool) -> EdgeId {
    (0..s.edges.len())
        .find(|&e| {
            let faces: Vec<FaceId> = general::uses(s, e).iter().map(|u| u.0).collect();
            let has = |want: fn(&Surface) -> bool| faces.iter().any(|&f| want(&s.faces[f].surface));
            faces.len() == 2
                && faces[0] != faces[1]
                && if top {
                    has(|x| matches!(x, Surface::Bspline(_)))
                } else {
                    has(|x| matches!(x, Surface::Plane(_)))
                }
        })
        .expect("a rim")
}

pub(crate) fn volume(s: &Solid) -> f64 {
    solid_properties(s).expect("measurable").volume
}

/// Rounds the rim with ever larger balls; every one takes away more.
fn rounded(top: bool) {
    let s = egg();
    let e = rim(&s, top);
    let whole = volume(&s);
    let mut taken = 0.0;
    for share in [0.6, 0.97] {
        let r = share * tightest();
        let f = fillet(&s, &[e], r).unwrap_or_else(|e| panic!("{share} of the bend: {e}"));
        valid(&s, &f);
        assert_eq!(f.solid.faces.len(), s.faces.len() + 1);
        let now = whole - volume(&f.solid);
        assert!(now > taken, "{share}: {now} after {taken}");
        taken = now;
    }
    let past = fillet(&s, &[e], 1.2 * tightest());
    assert!(past.is_err(), "a ball larger than the bend has no place");
}

#[test]
fn the_flat_rim_of_an_egg_is_rounded_up_to_its_tightest_bend() {
    rounded(false);
}

#[test]
fn the_free_form_rim_of_an_egg_is_rounded_up_to_its_tightest_bend() {
    rounded(true);
}
