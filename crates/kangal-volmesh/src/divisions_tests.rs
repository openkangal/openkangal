// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `divisions`: the lengths of the pieces by hand.

use super::*;
use kangal_geom::geom::Frame;

fn lengths(count: usize, bias: Bias) -> Vec<f64> {
    fractions(count, bias)
        .windows(2)
        .map(|w| w[1] - w[0])
        .collect()
}

fn close(a: &[f64], b: &[f64]) {
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() < 1e-14, "{a:?} is not {b:?}");
    }
}

#[test]
fn lengths_follow_the_bias() {
    close(&lengths(4, Bias::Even), &[0.25; 4]);
    // 1 2 4, sum 7.
    let w = [1.0 / 7.0, 2.0 / 7.0, 4.0 / 7.0];
    close(&lengths(3, Bias::Start(4.0)), &w);
    close(&lengths(3, Bias::End(4.0)), &[w[2], w[1], w[0]]);
    // 1 2 4 2 1, sum 10; 1 4 4 1, sum 10.
    close(&lengths(5, Bias::BothEnds(4.0)), &[0.1, 0.2, 0.4, 0.2, 0.1]);
    close(&lengths(4, Bias::BothEnds(4.0)), &[0.1, 0.4, 0.4, 0.1]);
    // 4 2 1 2 4, sum 13.
    let m = [4.0, 2.0, 1.0, 2.0, 4.0].map(|x| x / 13.0);
    close(&lengths(5, Bias::Middle(4.0)), &m);
    // Too few pieces for a bias.
    close(&lengths(1, Bias::Start(4.0)), &[1.0]);
    close(&lengths(2, Bias::BothEnds(4.0)), &[0.5, 0.5]);
}

#[test]
fn a_circle_is_cut_evenly_and_not_too_coarsely() {
    let s = kangal_geom::primitive::make_cylinder(&Frame::WORLD, 5.0, 10.0).unwrap();
    let edge = (0..s.edges.len())
        .find(|&e| s.edges[e].is_closed())
        .expect("a rim");
    let d = |count| EdgeDivisions {
        edge,
        count,
        bias: Bias::Even,
    };
    let p = points(&s, &d(8)).unwrap();
    assert_eq!(p.len(), 9);
    let chord = 10.0 * (std::f64::consts::PI / 8.0).sin();
    for w in p.windows(2) {
        assert!((w[0].0.distance(w[1].0) - chord).abs() < 1e-9);
    }
    assert!(points(&s, &d(3)).is_ok());
    for count in [0, 1, 2] {
        assert!(matches!(points(&s, &d(count)), Err(MeshError::BadInput(_))));
    }
}

#[test]
fn the_larger_count_holds() {
    let d = |edge, count| EdgeDivisions {
        edge,
        count,
        bias: Bias::Even,
    };
    let all = [d(1, 4), d(2, 9), d(1, 6), d(1, 5)];
    assert_eq!(of_edge(&all, 1), Some(&all[2]));
    assert_eq!(of_edge(&all, 3), None);
}
