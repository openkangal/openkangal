// SPDX-License-Identifier: AGPL-3.0-or-later
//! The driver and the judgement of values: on made-up sequences, and on
//! plates with and without a sharp corner.

use super::sharp_tests::l_plate;
use super::*;
use crate::{solve, von_mises, Load, Material, Problem};
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::TET_FACES;

fn never() -> bool {
    false
}

/// Values at sizes 1, 1/2, 1/4, ... with the size known at the place.
fn sequence(n: usize, f: impl Fn(f64) -> f64) -> Vec<(usize, Watched)> {
    (0..n)
        .map(|i| {
            let h = 0.5f64.powi(i as i32);
            let w = Watched {
                value: f(h),
                place: Some([1.0, 2.0, 3.0]),
                size: Some(h),
            };
            (1000 << i, w)
        })
        .collect()
}

#[test]
fn a_known_order_is_extrapolated_exactly() {
    for p in [1.0, 2.0, 3.5] {
        let s = sequence(3, |h| 5.0 - 0.7 * h.powf(p));
        let x = extrapolate(&s).unwrap();
        assert!((x.value - 5.0).abs() < 1e-9);
        assert!((x.order.unwrap() - p).abs() < 1e-6);
        // 1.25 times what is left to go.
        let left = 0.7 * 0.25f64.powf(p);
        assert!((x.uncertainty - 1.25 * left).abs() < 1e-9);
    }
    assert!(extrapolate(&sequence(2, |h| 5.0 - h)).is_none());
}

/// Without a local size the number of nodes stands for it: eight times the
/// nodes is half the size.
#[test]
fn nodes_stand_for_the_size() {
    let s: Vec<_> = [(1000, 0.1), (8000, 0.05), (64000, 0.025)]
        .map(|(n, h): (usize, f64)| {
            let w = Watched {
                value: 2.0 + h * h,
                place: None,
                size: None,
            };
            (n, w)
        })
        .to_vec();
    let x = extrapolate(&s).unwrap();
    assert!((x.value - 2.0).abs() < 1e-9 && (x.order.unwrap() - 2.0).abs() < 1e-6);
}

#[test]
fn a_swinging_value_gets_its_range() {
    let values = [3.0, 3.4, 3.2];
    let s = sequence(3, |h| values[(-h.log2()).round() as usize]);
    let x = extrapolate(&s).unwrap();
    assert_eq!((x.value, x.order), (3.2, None));
    assert!((x.uncertainty - 0.4).abs() < 1e-12);
}

#[test]
fn endless_growth_is_told_from_slow_convergence() {
    let of = |f: &dyn Fn(f64) -> f64, n: usize| behaviour(&sequence(n, f), 2.0);
    // Corner of 270 degrees: the stress goes with the distance to -0.456.
    match of(&|h| 10.0 * h.powf(-0.456), 3) {
        Behaviour::Unbounded { place, exponent } => {
            assert_eq!(place, Some([1.0, 2.0, 3.0]));
            assert!((exponent - 0.456).abs() < 1e-9);
        }
        other => panic!("{other:?}"),
    }
    // A pressing (negative) stress grows as well; so does a logarithm.
    let endless = |b: Behaviour| matches!(b, Behaviour::Unbounded { .. });
    assert!(endless(of(&|h| -10.0 * h.powf(-0.3), 3)));
    assert!(endless(of(&|h| 1.0 - h.ln(), 3)));
    assert!(extrapolate(&sequence(4, |h| h.powf(-0.456))).is_none());
    // Stress at a hole: first and second order.
    assert_eq!(of(&|h| 3.0 - h, 3), Behaviour::Changing);
    assert_eq!(of(&|h| 3.0 - h * h, 5), Behaviour::Settled);
    assert_eq!(of(&|_| 3.0, 3), Behaviour::Settled);
    assert_eq!(of(&|h| 3.0 - h, 1), Behaviour::Unknown);
    let text = of(&|h| h.powf(-0.5), 3).to_string();
    assert!(text.contains("without limit") && text.contains("(1.0000, 2.0000, 3.0000)"));
}

/// A made-up study: the mesh is its level, each level halves the size and
/// has eight times the nodes; the error starts at 16 % and halves.
fn study(
    limits: &Limits,
    cancelled: &dyn Fn() -> bool,
    fail_at: usize,
) -> Outcome<usize, (), f64, &'static str> {
    converge(
        0usize,
        limits,
        |level| 100 << (3 * level),
        |level| {
            if *level == fail_at {
                Err("no solution")
            } else {
                Ok(())
            }
        },
        |level, ()| {
            let h = 0.5f64.powi(*level as i32);
            let reading = Reading {
                elements: 500 << (3 * level),
                error_percent: 16.0 * h,
                watched: Watched {
                    value: 10.0 - h * h,
                    place: None,
                    size: Some(h),
                },
            };
            Ok((reading, reading.error_percent))
        },
        |level, error, goal| {
            assert!(goal < *error);
            Ok(level + 1)
        },
        cancelled,
    )
}

#[test]
fn the_driver_stops_at_the_target() {
    let out = study(&Limits::new(4.0, usize::MAX), &never, 99);
    assert_eq!(out.stop, Stop::TargetReached);
    assert_eq!(out.steps.len(), 3);
    assert!(out.converged());
    assert_eq!(out.last.as_ref().unwrap().mesh, 2);
    let nodes: Vec<usize> = out.steps.iter().map(|s| s.nodes).collect();
    assert_eq!(nodes, [100, 800, 6400]);
    assert!((out.extrapolated.unwrap().value - 10.0).abs() < 1e-9);
    // Good at once, but the value is still judged over three steps.
    let out = study(&Limits::new(50.0, usize::MAX), &never, 99);
    assert_eq!((out.steps.len(), out.stop), (3, Stop::TargetReached));
}

#[test]
fn the_driver_stops_at_its_limits_and_keeps_the_steps() {
    let mut limits = Limits::new(0.001, usize::MAX);
    limits.max_steps = 4;
    let out = study(&limits, &never, 99);
    assert_eq!((out.steps.len(), out.stop), (4, Stop::StepLimit));

    let out = study(&Limits::new(0.001, 5000), &never, 99);
    assert_eq!(out.stop, Stop::NodeLimit(6400));
    assert_eq!(out.steps.len(), 2);
    assert_eq!(out.last.unwrap().mesh, 1);

    let out = study(&Limits::new(0.001, usize::MAX), &never, 2);
    assert_eq!(out.stop, Stop::Failed("no solution"));
    assert_eq!(out.steps.len(), 2);
}

#[test]
fn cancel_keeps_what_is_finished() {
    let asked = std::cell::Cell::new(0);
    // Asked before a solution, after it and before the next mesh.
    let cancelled = || {
        asked.set(asked.get() + 1);
        asked.get() > 4
    };
    let out = study(&Limits::new(0.001, usize::MAX), &cancelled, 99);
    assert_eq!(out.stop, Stop::Cancelled);
    assert_eq!(out.steps.len(), 1);
    assert_eq!(out.behaviour, Behaviour::Unknown);
    assert!(!out.converged());
}

#[test]
fn a_mesh_that_no_longer_changes_ends_the_study() {
    let out = converge(
        (),
        &Limits::new(1.0, usize::MAX),
        |()| 100,
        |()| Ok::<_, ()>(()),
        |(), ()| {
            let watched = Watched {
                value: 1.0,
                place: None,
                size: None,
            };
            let reading = Reading {
                elements: 10,
                error_percent: 5.0,
                watched,
            };
            Ok((reading, ()))
        },
        |(), (), _| Ok(()),
        &never,
    );
    assert_eq!(out.stop, Stop::NoProgress);
    assert_eq!(out.steps.len(), 2);
}

/// Plane strain on a plate of one layer, held at `held`, pulled by
/// `traction` on the end at the largest x. Each step halves the elements;
/// the largest von Mises stress outside of `left_out` is watched.
fn plate(
    make: impl Fn(usize) -> Mesh,
    steps: usize,
    nu: f64,
    held: impl Fn([f64; 3]) -> bool,
    traction: [f64; 3],
    left_out: impl Fn([f64; 3]) -> bool,
) -> Outcome<(usize, Mesh), Vec<f64>, ErrorEstimate, EstimateError> {
    let material = Material { e: 1000.0, nu };
    let end = |m: &Mesh| m.nodes.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
    let limits = Limits {
        max_steps: steps,
        ..Limits::new(0.01, usize::MAX)
    };
    converge(
        (2, make(2)),
        &limits,
        |(_, m)| m.nodes.len(),
        |(_, m)| {
            let mut problem = Problem::new(material);
            for (i, p) in m.nodes.iter().enumerate() {
                for dof in 0..3u8 {
                    if dof == 2 || held(*p) {
                        problem.restraints.push(crate::Restraint {
                            node: i as u32,
                            dof,
                            value: 0.0,
                        });
                    }
                }
            }
            let x = end(m);
            for (element, face) in m.boundary_faces(0) {
                let c = m.blocks[0].element(element);
                if TET_FACES[face]
                    .iter()
                    .all(|&k| m.nodes[c[k] as usize][0] > x - 1e-9)
                {
                    problem.loads.push(Load::Traction {
                        element,
                        face,
                        traction,
                    });
                }
            }
            Ok(solve(m, &problem).expect("a held plate").displacement)
        },
        |(_, m), u| {
            let flux = stress_flux(m, u, |_| material.d_matrix())?;
            let dual = |_: usize, s: &[f64]| stress_energy(material.e, material.nu, s);
            let found = estimate(m, &flux, &[], dual, &never)?;
            let mises = |s: &[f64]| von_mises(&s.try_into().expect("six components"));
            let watched = average_flux(m, &flux, &[])?
                .peak(m, mises, |n| !left_out(m.nodes[n as usize]))
                .expect("some node counts");
            let reading = Reading {
                elements: m.element_count(),
                error_percent: found.percent(),
                watched,
            };
            Ok((reading, found))
        },
        |(n, m), found, goal| {
            let plan = plan_sizes(m, found, goal, &SizeLimits::new(1e-3, 1.0))?;
            assert!(found.percent() < limits.target_percent || !plan.sources.is_empty());
            Ok((2 * n, make(2 * n)))
        },
        &never,
    )
}

/// The planted singularity: an L held below and pulled at its right end. The
/// clamp is left out, so the peak stands at the inner corner.
fn singular_l(parabolic: bool, steps: usize) {
    let make = |n: usize| {
        let m = l_plate(n);
        if parabolic {
            m.to_tet10()
        } else {
            m
        }
    };
    let out = plate(
        make,
        steps,
        0.3,
        |p| p[1] < -1.0 + 1e-9,
        [0.0, -1.0, 0.0],
        |p| p[1] < -0.5,
    );
    assert_eq!(out.stop, Stop::StepLimit);
    assert!(!out.converged() && out.extrapolated.is_none());
    let Behaviour::Unbounded {
        place: Some(place),
        exponent,
    } = out.behaviour
    else {
        panic!("{:?}: {:?}", out.behaviour, out.steps);
    };
    assert!((0.2..0.7).contains(&exponent), "{exponent}");
    let last = out.last.unwrap();
    let size = out.steps.last().unwrap().reading.watched.size.unwrap();
    assert!(place[0].hypot(place[1]) < 1.5 * size, "{place:?}");
    let causes = causes_at(&last.mesh.1, place, 1.5 * size, &[], &[]).unwrap();
    assert_eq!(causes.len(), 1);
    assert!(matches!(causes[0], Cause::InnerCorner { .. }));
    // The overall error falls all the same: it cannot tell.
    let errors: Vec<f64> = out.steps.iter().map(|s| s.reading.error_percent).collect();
    assert!(errors.windows(2).all(|w| w[1] < 0.8 * w[0]), "{errors:?}");
}

#[test]
fn a_sharp_inner_corner_is_recognised_with_linear_elements() {
    singular_l(false, 4);
}

#[test]
fn a_sharp_inner_corner_is_recognised_with_parabolic_elements() {
    singular_l(true, 3);
}

fn strip(n: usize) -> Mesh {
    let y = linspace(0.0, 1.0, n);
    box_tet4(&linspace(0.0, 2.0, 2 * n), &y, &[0.0, 1.0 / n as f64])
}

/// A strip pulled along its length. A clamp that hinders the narrowing makes
/// the stress at its edge endless; without narrowing (Poisson's ratio zero)
/// the stress is the traction everywhere and the first mesh is exact.
#[test]
fn the_edge_of_a_clamp_is_recognised() {
    let clamp = |p: [f64; 3]| p[0] < 1e-9;
    let pull = [1.0, 0.0, 0.0];
    let out = plate(|n| strip(n).to_tet10(), 3, 0.3, clamp, pull, |_| false);
    let Behaviour::Unbounded {
        place: Some(place), ..
    } = out.behaviour
    else {
        panic!("{:?}: {:?}", out.behaviour, out.steps);
    };
    assert!(place[0] < 1e-9, "{place:?}");
    let held: Vec<u32> = (0..)
        .zip(&out.last.as_ref().unwrap().mesh.1.nodes)
        .filter_map(|(i, p)| clamp(*p).then_some(i))
        .collect();
    let causes = causes_at(&out.last.unwrap().mesh.1, place, 0.1, &held, &[]).unwrap();
    assert_eq!(causes, [Cause::SupportBorder]);

    let out = plate(strip, 3, 0.0, clamp, pull, |_| false);
    assert!(out.converged(), "{:?}", out.steps);
    for s in &out.steps {
        assert!((s.reading.watched.value - 1.0).abs() < 1e-9);
    }
    assert!((out.extrapolated.unwrap().value - 1.0).abs() < 1e-9);
}
