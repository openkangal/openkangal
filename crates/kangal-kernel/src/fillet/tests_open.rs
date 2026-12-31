// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillets and chamfers along open free-form edges and round rims no torus
//! can follow (docs/design/fillet-general.md §8): a housing wall with a
//! styled outline, a block whose corners are as round as its rim.

use super::tests::*;
use super::*;
use crate::chamfer::{chamfer, ChamferSpec};
use crate::check::check_solid_deep;
use crate::geom::Plane;
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use std::f64::consts::PI;

const LENGTH: f64 = 70.0;

/// The styled wall's outline, from `x = 0` to `x = LENGTH`.
fn outline() -> Curve2 {
    Curve2::Spline {
        points: [(0.0, 0.0), (20.0, -6.0), (45.0, 4.0), (LENGTH, 0.0)]
            .map(|(x, y)| DVec2::new(x, y))
            .to_vec(),
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    }
}

/// A block 40 deep and 20 high whose front wall follows [`outline`].
fn styled_block() -> Solid {
    let line = |a: [f64; 2], b: [f64; 2]| Curve2::Line {
        a: DVec2::from(a),
        b: DVec2::from(b),
    };
    let profile = [
        outline(),
        line([LENGTH, 0.0], [LENGTH, 40.0]),
        line([LENGTH, 40.0], [0.0, 40.0]),
        line([0.0, 40.0], [0.0, 0.0]),
    ];
    prism(&Plane::XY, &regions(&find_loops(&profile, 1e-6)), 0.0, 20.0).0
}

/// The spline edge at height `z`.
fn wall_edge(s: &Solid, z: f64) -> EdgeId {
    (0..s.edges.len())
        .find(|&e| {
            matches!(s.edges[e].curve, Curve::Spline(_))
                && (s.vertices[s.edges[e].start].z - z).abs() < 1e-9
        })
        .expect("the wall's edge")
}

/// What a section reaching `reach` into the block and `h(x)` deep at `x`
/// from the wall removes: the curves parallel to the wall, carried straight
/// on at their ends and cut by the end faces, times their depth.
fn along_the_wall(s: &Solid, h: &dyn Fn(f64) -> f64, reach: f64) -> f64 {
    let edge = &s.edges[wall_edge(s, 20.0)];
    let n = 4000;
    let samples: Vec<(DVec3, DVec3)> = (0..=n)
        .map(|k| {
            let t = edge.t0 + (edge.t1 - edge.t0) * k as f64 / n as f64;
            let d = edge.curve.d1(t).normalize();
            (edge.eval(t), if d.x < 0.0 { -d } else { d })
        })
        .collect();
    let length = |x: f64| -> f64 {
        let mut line: Vec<DVec3> = samples
            .iter()
            .map(|(p, d)| *p + DVec3::Z.cross(*d) * x)
            .collect();
        if line[0].x > line[n].x {
            line.reverse();
        }
        let ends = [(line[0], samples[0].1), (line[n], samples[n].1)];
        line.insert(0, ends[0].0 - ends[0].1 * 5.0);
        line.push(ends[1].0 + ends[1].1 * 5.0);
        line.windows(2)
            .map(|w| {
                let (a, b) = (w[0].x.clamp(0.0, LENGTH), w[1].x.clamp(0.0, LENGTH));
                w[0].distance(w[1]) * (b - a) / (w[1].x - w[0].x)
            })
            .sum()
    };
    // Over an angle, so that the ball's vertical end is met evenly.
    let m = 200;
    (0..=m)
        .map(|k| {
            let a = PI / 2.0 * k as f64 / m as f64;
            let x = reach * (1.0 - a.cos());
            let w = match k {
                0 => 1.0,
                k if k == m => 1.0,
                k if k % 2 == 1 => 4.0,
                _ => 2.0,
            };
            w * h(x) * length(x) * reach * a.sin()
        })
        .sum::<f64>()
        * (PI / 2.0 / m as f64)
        / 3.0
}

fn sound(s: &Solid) -> f64 {
    assert_eq!(check_solid(s), Ok(()));
    assert_eq!(check_solid_deep(s), Ok(()));
    integrated(s)
}

#[test]
fn an_open_free_form_edge_is_filleted_between_leaning_ends() {
    let s = styled_block();
    let r = 2.0;
    let filleted = fillet(&s, &[wall_edge(&s, 20.0)], r).unwrap();
    let removed = along_the_wall(&s, &|x| r - (r * r - (r - x) * (r - x)).max(0.0).sqrt(), r);
    close(exact(&s, &filleted), integrated(&s) - removed, 1e-7);
    assert_eq!(fillets(&filleted), 1);
    assert_eq!(filleted.solid.faces.len(), s.faces.len() + 1);
}

#[test]
fn an_open_free_form_edge_is_chamfered_between_leaning_ends() {
    let s = styled_block();
    let spec = ChamferSpec::symmetric(2.0);
    let c = chamfer(&s, &[wall_edge(&s, 20.0)], &spec).unwrap();
    let removed = along_the_wall(&s, &|x| 2.0 - x, 2.0);
    close(sound(&c.solid), integrated(&s) - removed, 1e-6);
    assert_eq!(c.solid.faces.len(), s.faces.len() + 1);
}

/// A rim filleted 3 over corners of 5 and of 3.5: the torus of each corner
/// would meet itself (major radius 2 and 0.5).
#[test]
fn a_rim_is_filleted_over_corners_little_larger_than_its_radius() {
    let (a, b, h, r) = (60.0, 40.0, 30.0, 3.0);
    let s = bx([0.0; 3], [a, b, h]);
    let corners: &[f64] = if cfg!(feature = "slow-tests") {
        &[5.0, 3.5]
    } else {
        &[5.0]
    };
    for &big in corners {
        let upright: Vec<EdgeId> = [[0.0, 0.0], [a, 0.0], [a, b], [0.0, b]]
            .iter()
            .map(|p| edge(&s, [p[0], p[1], 0.0], [p[0], p[1], h]))
            .collect();
        let block = fillet(&s, &upright, big).unwrap().solid;
        let rim = edge(&block, [big, 0.0, h], [a - big, 0.0, h]);
        let f = fillet(&block, &[rim], r).unwrap();
        // At each corner the section turns a quarter about the corner's
        // axis: the integral of 2 pi (big - x) h(x) / 4.
        let turned = PI / 2.0 * (big * corner_area(r) - r.powi(3) * (0.5 - (PI / 4.0 - 1.0 / 3.0)));
        let straight = 2.0 * (a + b - 4.0 * big) * corner_area(r);
        close(
            exact(&block, &f),
            integrated(&block) - straight - 4.0 * turned,
            1e-7,
        );
        // Wall by wall, with a piece round every corner.
        assert_eq!(fillets(&f), 8);
    }
}
