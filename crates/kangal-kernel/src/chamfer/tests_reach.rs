// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chamfers whose tools have little room behind the edge.

use super::tests::{chamfers, close, ring, valid};
use super::*;
use crate::fillet::tests_reach::{wheel, NECK};
use crate::measure::solid_properties;

#[test]
fn both_sides_of_a_thin_web_are_chamfered_at_once() {
    for web in [8.5, 4.0, 1.0] {
        let (s, edges) = wheel(web);
        let volume = |s: &Solid| solid_properties(s).expect("measurable").volume;
        let v0 = volume(&s);
        for l in [2.0, 5.0, 8.0] {
            let made = |edges: &[EdgeId]| {
                let r = chamfer(&s, edges, &ChamferSpec::symmetric(l))
                    .unwrap_or_else(|e| panic!("web {web}, {l} mm: {e}"));
                valid(&r);
                assert_eq!(chamfers(&r), edges.len(), "web {web}, {l} mm");
                volume(&r.solid)
            };
            let inwards = (17.0 - NECK, -11.0 + web / 2.0);
            let outwards = (60.81 - NECK, -10.013 + web / 2.0);
            let add = ring((NECK, -web / 2.0), inwards, l, outwards, l);
            let [one, other] = edges.map(|e| made(&[e]));
            close(one, v0 + add, 1e-8);
            close(made(&edges), one + other - v0, 1e-8);
        }
    }
}

/// A post of elliptic section whose rim is one edge or four, and the rim of
/// its top.
fn elliptic(a: f64, b: f64, height: f64, pieces: usize) -> (Solid, EdgeId) {
    use crate::bspline::{Bspline, BsplineCurve2};
    use crate::profile::{Loop, LoopKind, Region, Seg};
    let (x, y) = (DVec2::X * a, DVec2::Y * b);
    let curves: Vec<BsplineCurve2> = if pieces == 1 {
        vec![Bspline::ellipse_closed(DVec2::ZERO, x, y, 0.0).unwrap()]
    } else {
        let quarter = |[p, q]: [DVec2; 2]| {
            let weights = vec![1.0, 0.5f64.sqrt(), 1.0];
            BsplineCurve2::bezier(vec![p, p + q, q], Some(weights)).unwrap()
        };
        [[x, y], [y, -x], [-x, -y], [-y, x]].map(quarter).to_vec()
    };
    let outer = Loop {
        points: curves.iter().map(|c| c.eval(c.domain()[0])).collect(),
        kind: LoopKind::Chain,
        src: (0..curves.len()).collect(),
        segs: (curves.into_iter())
            .map(|curve| Seg::Spline {
                curve: std::sync::Arc::new(curve),
                reversed: false,
            })
            .collect(),
    };
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let area = [Region {
        outer,
        holes: Vec::new(),
    }];
    let s = crate::prism::prism(&plane, &area, 0.0, height).0;
    let on_top = |&e: &EdgeId| {
        let g = &s.edges[e];
        let z = |t: f64| g.eval(t).z;
        (z(g.t0) - height).abs() < 1e-9 && (z(0.5 * (g.t0 + g.t1)) - height).abs() < 1e-9
    };
    let rim = (0..s.edges.len()).find(on_top).expect("a rim");
    (s, rim)
}

/// Where the chamfer is wider than the rim is bent, its line on the top runs
/// back over itself. The least radius of an ellipse is `b^2 / a`.
#[test]
fn a_chamfer_wider_than_the_rim_is_bent_is_refused() {
    let volume = |s: &Solid| solid_properties(s).expect("measurable").volume;
    for (a, b, height, pieces) in [
        (10.792376688045996, 4.818785009620577, 6.454747542679089, 4),
        (10.80737143552114, 4.411251976757405, 5.401630947509238, 1),
    ] {
        let (s, rim) = elliptic(a, b, height, pieces);
        let bent = b * b / a;
        for over in [1.00001, 1.0005, 1.05, 1.5] {
            let made = chamfer(&s, &[rim], &ChamferSpec::symmetric(over * bent));
            assert!(
                matches!(made, Err(ChamferError::DoesNotFit { .. })),
                "{over}: {:?}",
                made.map(|r| volume(&r.solid))
            );
        }
        // What a narrower one takes: in planes square to the rim a triangle,
        // whose centre stands a third of the length off the wall.
        let l = 0.9 * bent;
        let r = chamfer(&s, &[rim], &ChamferSpec::symmetric(l)).unwrap();
        valid(&r);
        let n = 4000;
        let length: f64 = (0..n)
            .map(|i| {
                let t = std::f64::consts::TAU * i as f64 / n as f64;
                (a * t.sin()).hypot(b * t.cos()) * std::f64::consts::TAU / n as f64
            })
            .sum();
        let off = 0.5 * l * l * (length - std::f64::consts::TAU * l / 3.0);
        close(volume(&r.solid), volume(&s) - off, 1e-6);
    }
}
