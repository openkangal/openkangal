// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

const NEVER: &(dyn Fn() -> bool + Sync) = &|| false;

fn axes() -> Axes {
    Axes::new(DVec3::ZERO, DVec3::Z, 0.0)
}

/// A box: the distance from its faces.
fn block(half: DVec3) -> impl Fn(DVec3) -> f64 + Sync {
    move |p: DVec3| {
        let q = p.abs() - half;
        q.max(DVec3::ZERO).length() + q.max_element().min(0.0)
    }
}

#[test]
fn every_pattern_is_a_distance() {
    for pattern in InfillPattern::ALL {
        for n in 0..4000 {
            let p = (spread(n) - 0.5) * 12.0;
            let step = (spread(n * 7 + 3) - 0.5) * 0.3;
            let (a, b) = (
                walls::distance(pattern, p),
                walls::distance(pattern, p + step),
            );
            assert!(a >= -1e-12, "{pattern:?} at {p}: {a}");
            assert!(
                (a - b).abs() <= step.length() + 1e-9,
                "{pattern:?} at {p}: {a} and {b}"
            );
        }
    }
}

#[test]
fn walls_stand_where_the_pattern_says() {
    use InfillPattern as P;
    let at = |p, x: f64, y: f64| walls::distance(p, DVec3::new(x, y, 0.3));
    assert_eq!(at(P::Grid, 0.5, 0.5), 0.5);
    // Three walls meet in a point of the triangles, two between the hexagons.
    assert_eq!(at(P::Triangles, 0.0, 0.0), 0.0);
    assert!((at(P::TriangleHexagons, 0.0, 0.0)).abs() < 1e-12);
    // The middle of a hexagon and of its side.
    assert!((at(P::Honeycomb, 0.0, 0.0) - 0.5).abs() < 1e-12);
    assert!(at(P::Honeycomb, 0.5, 0.0).abs() < 1e-12);
    // A wave swings to both sides and passes the middle in between.
    assert!(at(P::Wavy, 0.0, 0.5).abs() < 1e-12);
    let swing = std::f64::consts::FRAC_1_SQRT_2 - 0.5;
    assert!(at(P::Wavy, swing, 0.0).abs() < 1e-12);
    assert!(at(P::Wavy, -swing, 1.0).abs() < 1e-12);
    // The middle of a cross is half a square from its inner corners.
    let middle = at(P::Cross, 1.0 / 6.0, 1.0 / 6.0);
    assert!((middle - 0.5f64.sqrt() / 3.0).abs() < 1e-12, "{middle}");
}

#[test]
fn a_density_gives_the_cell_that_has_it() {
    for pattern in InfillPattern::ALL {
        if pattern == InfillPattern::Tree {
            continue;
        }
        for density in [0.1, 0.3, 0.6] {
            let cell = pattern.cell_for(0.8, density).unwrap();
            let count = 60_000;
            let solid = (0..count)
                .filter(|n| {
                    let p = spread(n + 500_000) * 37.0;
                    walls::distance(pattern, p) * cell < 0.4
                })
                .count();
            let share = solid as f64 / f64::from(count as u32);
            assert!((share - density).abs() < 0.01, "{pattern:?}: {share}");
        }
        // Square cells with walls of a tenth: 19 parts of a hundred.
        assert_eq!(pattern.cell_for(0.8, 0.0), None);
        assert_eq!(pattern.cell_for(0.0, 0.2), None);
    }
    let cell = InfillPattern::Grid.cell_for(1.0, 0.19).unwrap();
    assert!((cell - 10.0).abs() < 0.05, "{cell}");
}

#[test]
fn bounds_over_a_box_hold_every_value_in_it() {
    let half = DVec3::new(20.0, 14.0, 9.0);
    let value = block(half);
    let turned = Axes::of_box(-half, half, DVec3::new(0.6, 0.0, 0.8), 0.4);
    for axes in [Axes::of_box(-half, half, DVec3::Z, 0.0), turned] {
        let outline = Arc::new(Outline::new(axes, (-half, half), true, &value, NEVER).unwrap());
        let leaves: Vec<Box<dyn DistanceLeaf>> = vec![
            Box::new(Infill::within(
                "r",
                InfillPattern::Rings,
                3.0,
                outline.clone(),
            )),
            Box::new(Infill::within(
                "s",
                InfillPattern::Spiral,
                3.0,
                outline.clone(),
            )),
            Box::new(Infill::new("h", InfillPattern::Honeycomb, 3.0, axes)),
            Box::new(Depth::new("d", outline)),
        ];
        for leaf in &leaves {
            for n in 0..400 {
                let lo = (spread(n) - 0.5) * 44.0;
                let size = spread(n * 5 + 1) * if n % 3 == 0 { 9.0 } else { 0.7 };
                let own = leaf.interval(lo, lo + size);
                for m in 0..40 {
                    let v = leaf.eval(lo + size * spread(m));
                    assert!(
                        own.lo <= v && v <= own.hi,
                        "{}: {v} outside {own:?}",
                        leaf.name()
                    );
                }
            }
        }
    }
}

#[test]
fn an_outline_is_as_deep_as_it_should_be_and_follows_a_step() {
    // A plate 40 x 40 x 10 with a hub 10 x 10 x 10 on it.
    let (plate, hub) = (
        block(DVec3::new(20.0, 20.0, 5.0)),
        block(DVec3::new(5.0, 5.0, 5.0)),
    );
    let value = move |p: DVec3| plate(p).min(hub(p - DVec3::Z * 10.0));
    let bounds = (DVec3::new(-20.0, -20.0, -5.0), DVec3::new(20.0, 20.0, 15.0));
    let o = Outline::new(axes(), bounds, true, &value, NEVER).unwrap();
    let is = |x: f64, y: f64, z: f64, d: f64| {
        let own = o.depth(DVec3::new(x, y, z));
        assert!((own - d).abs() < 0.03, "at {x} {y} {z}: {own}, not {d}");
    };
    is(15.0, 0.0, 0.0, 5.0);
    is(0.0, -18.5, 3.0, 1.5);
    is(3.0, 0.0, 12.0, 2.0);
    // Right under the step and the ends the outline is still the plate's.
    is(12.0, 0.0, 4.99, 8.0);
    is(12.0, 0.0, -4.99, 8.0);
    is(3.0, 1.0, 14.99, 2.0);
}

#[test]
fn a_tree_holds_the_top_and_thins_downwards() {
    let half = DVec3::new(30.0, 30.0, 30.0);
    let value = block(half);
    let axes = Axes::of_box(-half, half, DVec3::Z, 0.0);
    let bounds = (-half, half);
    let outline = Outline::new(axes, bounds, true, &value, NEVER).unwrap();
    let local = |q: DVec3| value(axes.world(q));
    let tree = Tree::new(&outline, bounds, 6.0, 1.0, &local, NEVER).unwrap();
    let across = |z: f64| {
        let within = |b: &&[DVec3; 2]| b[0].z >= z && b[1].z < z;
        tree.branches.iter().filter(within).count()
    };
    // Nine by nine under the top, for the outermost of eleven lie in the
    // sides; half way down few are left.
    assert_eq!(across(59.9), 81);
    assert!((1..=12).contains(&across(30.0)), "{}", across(30.0));
    assert!(across(45.0) > across(30.0));
    for [a, b] in &tree.branches {
        let way = *a - *b;
        assert!(way.z > 0.0 && way.truncate().length() <= way.z * (1.0 + 1e-9));
    }
    // Nothing floats: what does not go on ends on another or at a wall.
    let floats = tree.branches.iter().enumerate().filter(|(n, [_, end])| {
        let others = tree.branches.iter().enumerate();
        let on = others
            .filter(|(m, _)| m != n)
            .any(|(_, [a, b])| between(*a, *b, *end) <= 0.5 + 1e-9);
        !on && local(*end) < -1e-6
    });
    // Which branches float.
    let floats: Vec<_> = floats.collect();
    assert!(floats.is_empty(), "{floats:?}");
    // The list of boxes gives what all branches give.
    for n in 0..500 {
        let q = axes.local((spread(n) - 0.5) * 60.0);
        let all = tree.branches.iter().map(|[a, b]| between(*a, *b, q));
        let all = all.fold(3.0, f64::min);
        assert!((tree.distance(q) - all).abs() < 1e-12);
    }
}

fn between(a: DVec3, b: DVec3, p: DVec3) -> f64 {
    let way = b - a;
    let t = ((p - a).dot(way) / way.length_squared()).clamp(0.0, 1.0);
    p.distance(a + way * t)
}

#[test]
fn too_many_branches_and_an_empty_body_are_said() {
    let half = DVec3::splat(30.0);
    let value = block(half);
    let axes = Axes::of_box(-half, half, DVec3::Z, 0.0);
    let outline = Outline::new(axes, (-half, half), true, &value, NEVER).unwrap();
    let local = |q: DVec3| value(axes.world(q));
    let fine = Tree::new(&outline, (-half, half), 0.1, 0.1, &local, NEVER);
    assert_eq!(fine.err(), Some(TreeError::TooFine));
    let none = Outline::new(axes, (-half, half), false, &|_| 1.0, NEVER);
    assert_eq!(none.err(), Some(OutlineError::Empty));
    let stop: &(dyn Fn() -> bool + Sync) = &|| true;
    let stopped = Outline::new(axes, (-half, half), true, &value, stop);
    assert_eq!(stopped.err(), Some(OutlineError::Stopped));
}
