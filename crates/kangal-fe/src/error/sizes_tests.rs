// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wanted element sizes against hand calculations.

use super::*;
use kangal_field::generate::{box_tet4, linspace};

/// A bar of unit cells whose elements all have the same size, with an
/// estimate to be filled in.
fn bar(cells: usize) -> (Mesh, ErrorEstimate) {
    let one = [0.0, 1.0];
    let mesh = box_tet4(&linspace(0.0, cells as f64, cells), &one, &one);
    let count = mesh.element_count();
    let flux = Flux::new(&mesh, 1, vec![1.0; count]).unwrap();
    let mut e = estimate(&mesh, &flux, &[], |_, s| s[0] * s[0], &|| false).unwrap();
    e.norm = 1.0;
    (mesh, e)
}

fn set_errors(e: &mut ErrorEstimate, f: impl Fn(usize) -> f64) {
    for (i, x) in e.element_error.iter_mut().enumerate() {
        *x = f(i);
    }
    e.error = e.element_error.iter().map(|x| x * x).sum::<f64>().sqrt();
}

fn wide() -> SizeLimits {
    SizeLimits {
        growth: 1e9,
        step: [1e-3, 1e3],
        ..SizeLimits::new(1e-6, 1e6)
    }
}

/// Equal errors: linear elements halve for half the error, which takes
/// eight times as many; parabolic ones shrink by the square root.
#[test]
fn equal_errors_scale_by_the_order() {
    let (mesh, mut e) = bar(4);
    set_errors(&mut e, |_| 0.01);
    let half = 0.5 * e.percent();
    for (order, ratio) in [(1, 0.5f64), (2, 0.5f64.sqrt())] {
        e.order = order;
        let plan = plan_sizes(&mesh, &e, half, &wide()).unwrap();
        for (new, old) in plan.element_size.iter().zip(&e.element_size) {
            assert!((new / old - ratio).abs() < 1e-9);
        }
        let want = mesh.element_count() as f64 / ratio.powi(3);
        assert!((plan.expected_elements / want - 1.0).abs() < 1e-9);
        assert!((plan.expected_percent / half - 1.0).abs() < 1e-9);
        assert_eq!(plan.sources.len(), mesh.element_count());
    }
}

/// Unequal errors: for the fewest elements the sizes go with the error to
/// the power -2 / (2p + 3), here -0.4.
#[test]
fn larger_errors_get_smaller_elements() {
    let (mesh, mut e) = bar(4);
    set_errors(&mut e, |i| if i < 6 { 0.08 } else { 0.01 });
    let target = 0.5 * e.percent();
    let plan = plan_sizes(&mesh, &e, target, &wide()).unwrap();
    let ratio = plan.element_size[0] / plan.element_size[20];
    assert!((ratio - 8f64.powf(-0.4)).abs() < 1e-9, "{ratio}");
    assert!((plan.expected_percent / target - 1.0).abs() < 1e-9);
}

/// One bad element in a long bar: sizes rise from it by the growth, the kept
/// sources alone describe them, and nothing falls below the smallest size.
#[test]
fn growth_and_smallest_size_hold() {
    let (mesh, mut e) = bar(12);
    set_errors(&mut e, |i| if i == 0 { 1.0 } else { 1e-4 });
    let limits = SizeLimits {
        step: [0.01, 10.0],
        ..SizeLimits::new(0.1, 5.0)
    };
    let plan = plan_sizes(&mesh, &e, 0.5, &limits).unwrap();
    let least = plan.element_size.iter().copied().fold(f64::MAX, f64::min);
    assert!((least - 0.1).abs() < 1e-9, "{least}");
    assert!(
        plan.expected_percent > 0.5,
        "the smallest size is in the way"
    );
    assert!(plan.sources.len() < mesh.element_count());
    let block = &mesh.blocks[0];
    for (i, &size) in plan.element_size.iter().enumerate() {
        let mut c = [0.0; 3];
        for &n in block.element(i) {
            for (c, x) in c.iter_mut().zip(mesh.nodes[n as usize]) {
                *c += 0.25 * x;
            }
        }
        let reach = |s: &SizeSource| s.size + 0.5 * (distance(c, s.point) - s.radius).max(0.0);
        let from_sources = plan.sources.iter().map(reach).fold(5.0, f64::min);
        assert!(from_sources <= size * (1.0 + 1e-9), "{from_sources} {size}");
        // Never more than the growth from the smallest element allows.
        let first = plan
            .sources
            .iter()
            .min_by(|a, b| a.size.total_cmp(&b.size))
            .unwrap();
        let path = distance(c, first.point);
        assert!(size <= 0.1 + 0.5 * 2.0 * (path + 2.0), "{size} at {path}");
    }
}

#[test]
fn no_error_means_the_largest_step_up() {
    let (mesh, mut e) = bar(3);
    set_errors(&mut e, |_| 0.0);
    let plan = plan_sizes(&mesh, &e, 1.0, &SizeLimits::new(0.1, 100.0)).unwrap();
    for (new, old) in plan.element_size.iter().zip(&e.element_size) {
        assert!((new / old - 2.0).abs() < 1e-9);
    }
    assert_eq!(plan.expected_percent, 0.0);
}

#[test]
fn settings_without_sense_are_refused() {
    let (mesh, e) = bar(1);
    let refused = |target: f64, l: SizeLimits| plan_sizes(&mesh, &e, target, &l).is_err();
    assert!(refused(0.0, SizeLimits::new(0.1, 1.0)));
    assert!(refused(5.0, SizeLimits::new(0.0, 1.0)));
    assert!(refused(5.0, SizeLimits::new(2.0, 1.0)));
    let flat = SizeLimits {
        growth: 1.0,
        ..SizeLimits::new(0.1, 1.0)
    };
    assert!(refused(5.0, flat));
}

/// Two parts with the same errors get the sizes each would get alone; a part
/// without errors gets the largest, and leaves the others as they are.
#[test]
fn parts_share_one_target() {
    let (mesh, mut e) = bar(4);
    set_errors(&mut e, |i| if i < 6 { 0.08 } else { 0.01 });
    let mut still = e.clone();
    set_errors(&mut still, |_| 0.0);
    still.norm = 0.0;
    let limits = wide();
    let part = |estimate| PartToSize {
        mesh: &mesh,
        estimate,
        limits: &limits,
    };
    let target = 0.5 * e.percent();
    let alone = plan_sizes(&mesh, &e, target, &limits).unwrap();
    let both = plan_parts(&[part(&e), part(&e)], target).unwrap();
    let with_still = plan_parts(&[part(&e), part(&still)], target).unwrap();
    for plan in [&both[0], &both[1], &with_still[0]] {
        for (a, b) in plan.element_size.iter().zip(&alone.element_size) {
            assert!((a / b - 1.0).abs() < 1e-6, "{a} for {b}");
        }
    }
    let largest = |h: &f64| *h > 10.0 * alone.element_size[20];
    assert!(with_still[1].element_size.iter().all(largest));
    // Each says its part of the error of the whole.
    let sum: f64 = both.iter().map(|p| p.expected_percent.powi(2)).sum();
    assert!((sum.sqrt() / target - 1.0).abs() < 1e-6);
}
