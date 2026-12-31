// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places on a free-form surface: the same as the search finds, with fewer
//! searches.

use super::*;
use kangal_geom::bspline::BsplineSurface;
use std::sync::Arc;

fn bump() -> Surface {
    let z = [[18.0, 24.0, 20.0], [24.0, 34.0, 19.0], [21.0, 27.0, 25.0]];
    let mut points = Vec::new();
    for (i, row) in z.iter().enumerate() {
        for (j, h) in row.iter().enumerate() {
            points.push(DVec3::new(30.0 * i as f64, 24.0 * j as f64, *h));
        }
    }
    let k = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let s = BsplineSurface::new([2, 2], [k.clone(), k], [3, 3], points, None).unwrap();
    Surface::Bspline(Arc::new(s))
}

#[test]
fn the_middle_of_an_edge_is_found_from_its_ends() {
    let (surface, feet) = (bump(), Feet::default());
    let n = 10;
    let at = |i: i32, j: i32| {
        surface.eval(DVec2::new(
            f64::from(i) / f64::from(n),
            f64::from(j) / f64::from(n),
        ))
    };
    for _ in 0..3 {
        for i in 0..n {
            for j in 0..n {
                let ends = [at(i, j), at(i + 1, j + 1)];
                let m = (ends[0] + ends[1]) * 0.5;
                let found = surface.eval(feet.of_middle(0, &surface, &ends, m));
                let exact = surface.eval(surface.project(m));
                assert!(found.distance(exact) < 1e-7, "{i} {j}: {found} {exact}");
            }
        }
    }
    // The corners are on the surface and found from the one before: a search only where
    // a row begins, far from the end of the last.
    assert!(
        feet.searches.get() <= n as usize + 1,
        "{}",
        feet.searches.get()
    );
}
