// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `sources`: distances to the shapes, and the tree against
//! the plain minimum.

use super::*;

/// A fixed sequence of numbers in `[0, 1)`.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn point(&mut self, l: f64) -> DVec3 {
        DVec3::new(self.next(), self.next(), self.next()) * l
    }
}

#[test]
fn distances_to_the_shapes() {
    // z along world x, so x -> y, y -> z.
    let frame = Frame {
        origin: DVec3::new(1.0, 0.0, 0.0),
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    };
    let ball = Shape::Ball {
        center: DVec3::X,
        radius: 2.0,
    };
    assert_eq!(ball.distance(DVec3::ZERO), 0.0);
    assert!((ball.distance(DVec3::new(1.0, 5.0, 0.0)) - 3.0).abs() < 1e-14);
    let b = Shape::Box {
        frame,
        size: DVec3::new(2.0, 3.0, 4.0),
    };
    // World extent: x 1..5, y 0..2, z 0..3.
    assert_eq!(b.distance(DVec3::new(3.0, 1.0, 1.0)), 0.0);
    assert!((b.distance(DVec3::new(8.0, 6.0, 1.0)) - 5.0).abs() < 1e-14);
    let c = Shape::Cylinder {
        frame,
        radius: 2.0,
        height: 4.0,
    };
    assert_eq!(c.distance(DVec3::new(3.0, 1.0, 1.0)), 0.0);
    // 3 beyond the end and 4 beyond the side.
    assert!((c.distance(DVec3::new(8.0, 0.0, 6.0)) - 5.0).abs() < 1e-14);
}

#[test]
fn the_tree_gives_the_plain_minimum() {
    let mut r = Numbers(7);
    let mut tree = SourceTree::default();
    let mut all = Vec::new();
    for i in 0..500 {
        let a = r.point(100.0);
        let shape = match i % 4 {
            0 => Shape::Triangle([a, a + r.point(8.0), a + r.point(8.0)]),
            1 => Shape::Ball {
                center: a,
                radius: 3.0 * r.next(),
            },
            2 => Shape::Box {
                frame: Frame {
                    origin: a,
                    ..Frame::WORLD
                },
                size: r.point(5.0),
            },
            _ => Shape::Cylinder {
                frame: Frame {
                    origin: a,
                    ..Frame::WORLD
                },
                radius: 2.0 * r.next(),
                height: 6.0 * r.next(),
            },
        };
        let s = Source {
            shape,
            h: 0.2 + 5.0 * r.next(),
            slope: 0.2 + 0.5 * r.next(),
        };
        tree.push(s);
        all.push(s);
    }
    tree.build();
    for _ in 0..2000 {
        let p = r.point(140.0) - DVec3::splat(20.0);
        let plain = all
            .iter()
            .map(|s| s.h + s.slope * s.shape.distance(p))
            .fold(9.0, f64::min);
        assert_eq!(tree.lowest(p, 9.0), plain, "at {p}");
    }
    assert_eq!(SourceTree::default().lowest(DVec3::ZERO, 9.0), 9.0);
}
