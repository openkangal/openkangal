// SPDX-License-Identifier: AGPL-3.0-or-later
//! Identities on random placements and near-degenerate sweeps
//! (docs/design/booleans.md §10).

use super::tests::{bx, valid};
use super::*;
use crate::curve::tests::Lcg;
use crate::geom::Frame;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};
use glam::DVec3;
use std::f64::consts::PI;

/// A random solid with its exact volume.
pub(crate) fn shape(rng: &mut Lcg, kinds: &[u32]) -> (Solid, f64, &'static str) {
    let (x, y) = rng.axes();
    let frame = Frame {
        origin: rng.vec(1.5),
        x,
        y,
        z: x.cross(y),
    };
    let kind = kinds[(rng.next() * kinds.len() as f64) as usize % kinds.len()];
    match kind {
        0 => {
            let d = [
                rng.range(1.0, 3.0),
                rng.range(1.0, 3.0),
                rng.range(1.0, 3.0),
            ];
            (
                make_box(&frame, d[0], d[1], d[2]).unwrap(),
                d[0] * d[1] * d[2],
                "box",
            )
        }
        1 => {
            let (r, h) = (rng.range(0.5, 1.5), rng.range(1.0, 3.0));
            (
                make_cylinder(&frame, r, h).unwrap(),
                PI * r * r * h,
                "cylinder",
            )
        }
        2 => {
            let r = rng.range(0.5, 1.5);
            (
                make_sphere(&frame, r).unwrap(),
                4.0 / 3.0 * PI * r * r * r,
                "sphere",
            )
        }
        3 => {
            // A truncated cone, or a pointed one (apex) one time in four.
            let (r0, h) = (rng.range(0.5, 1.5), rng.range(1.0, 3.0));
            let r1 = if rng.next() < 0.25 {
                0.0
            } else {
                rng.range(0.1, 0.8) * r0
            };
            (
                make_cone(&frame, r0, r1, h).unwrap(),
                PI * h * (r0 * r0 + r0 * r1 + r1 * r1) / 3.0,
                "cone",
            )
        }
        _ => {
            let major = rng.range(1.0, 1.5);
            let minor = rng.range(0.2, 0.6) * major;
            (
                make_torus(&frame, major, minor).unwrap(),
                2.0 * PI * PI * major * minor * minor,
                "torus",
            )
        }
    }
}

fn vol(r: &BooleanResult) -> f64 {
    r.solid()
        .map_or(0.0, |s| crate::tess::tessellate_with(s, 128).volume())
}

#[derive(Default, Debug)]
struct Stats {
    ok: usize,
    unsupported: usize,
    errors: Vec<String>,
    volume: Vec<String>,
}

/// Runs the identities on `n` random pairs of the given kinds; returns the
/// statistics. Every returned solid is checked by [`valid`].
fn identities(seed: u64, n: usize, kinds: &[u32], rel: f64) -> Stats {
    let mut rng = Lcg(seed);
    let mut st = Stats::default();
    macro_rules! expect {
        ($c:expr, $($m:tt)*) => {
            if $c {} else {
                st.volume.push(format!($($m)*));
            }
        };
    }
    for case in 0..n {
        let (a, va, ka) = shape(&mut rng, kinds);
        let (b, vb, kb) = shape(&mut rng, kinds);
        let run = |op, x: &Solid, y: &Solid| boolean(op, x, y);
        let all = (|| -> Result<_, BooleanError> {
            let u = run(Operation::Unite, &a, &b)?;
            let i = run(Operation::Intersect, &a, &b)?;
            let s = run(Operation::Subtract, &a, &b)?;
            let u2 = run(Operation::Unite, &b, &a)?;
            let i2 = run(Operation::Intersect, &b, &a)?;
            Ok((u, i, s, u2, i2))
        })();
        let (u, i, s, u2, i2) = match all {
            Ok(r) => r,
            Err(BooleanError::Unsupported { .. }) => {
                st.unsupported += 1;
                continue;
            }
            Err(e) => {
                st.errors.push(format!("case {case} ({ka} / {kb}): {e}"));
                continue;
            }
        };
        for (r, x, y) in [
            (&u, &a, &b),
            (&i, &a, &b),
            (&s, &a, &b),
            (&u2, &b, &a),
            (&i2, &b, &a),
        ] {
            valid(r, x, y);
        }
        let tol = rel * (va + vb);
        let (vu, vi, vs) = (vol(&u), vol(&i), vol(&s));
        expect!(
            (vu + vi - va - vb).abs() <= tol,
            "case {case} ({ka}/{kb}): ∪ + ∩ = {} vs {}",
            vu + vi,
            va + vb
        );
        expect!(
            (vs - (va - vi)).abs() <= tol,
            "case {case} ({ka}/{kb}): − {vs} vs {}",
            va - vi
        );
        expect!(
            (vol(&u2) - vu).abs() <= tol,
            "case {case}: ∪ not commutative"
        );
        expect!(
            (vol(&i2) - vi).abs() <= tol,
            "case {case}: ∩ not commutative"
        );
        // (A − B) ∪ (A ∩ B) = A.
        if let (Some(x), Some(y)) = (s.solid(), i.solid()) {
            match boolean(Operation::Unite, x, y) {
                Ok(r) => {
                    valid(&r, x, y);
                    expect!(
                        (vol(&r) - va).abs() <= tol,
                        "case {case}: (A−B)∪(A∩B) = {} vs {va}",
                        vol(&r)
                    );
                }
                Err(BooleanError::Unsupported { .. }) => st.unsupported += 1,
                Err(e) => st
                    .errors
                    .push(format!("case {case} recombine ({ka} / {kb}): {e}")),
            }
        }
        st.ok += 1;
    }
    st
}

#[test]
fn random_boxes() {
    let st = identities(7, 60, &[0], 1e-9);
    assert!(st.errors.is_empty() && st.volume.is_empty(), "{st:#?}");
    assert_eq!(st.unsupported, 0);
}

#[test]
fn random_box_cylinder_sphere() {
    let st = identities(11, 60, &[0, 1, 2], 2e-3);
    eprintln!("{st:#?}");
    assert!(st.errors.is_empty(), "{st:#?}");
    assert!(st.volume.is_empty(), "{st:#?}");
    // Pairs with marched intersection curves (cylinder / cylinder, cylinder /
    // sphere in general position) are supported.
    assert_eq!(st.unsupported, 0, "{st:#?}");
}

/// Every quadric pair in general position, cones (truncated and pointed) and
/// ring tori included: the identities hold and nothing is refused.
#[test]
fn random_quadric_pairs() {
    let st = identities(17, 40, &[1, 2, 3, 4], 2e-3);
    eprintln!("{st:#?}");
    assert!(st.errors.is_empty(), "{st:#?}");
    assert!(st.volume.is_empty(), "{st:#?}");
    assert_eq!(st.unsupported, 0, "{st:#?}");
}

/// The long run (about a minute): 400 random pairs per seed. Run with
/// `cargo test -p kangal-kernel random_many -- --ignored --nocapture`.
#[test]
#[ignore = "long fuzz run; run by hand"]
fn random_many() {
    for (seed, kinds) in [
        (101, &[0u32][..]),
        (202, &[0, 1, 2][..]),
        (303, &[0, 2][..]),
        (404, &[0, 1, 2, 3, 4][..]),
    ] {
        let t = std::time::Instant::now();
        let st = identities(seed, 400, kinds, 2e-3);
        eprintln!(
            "seed {seed} kinds {kinds:?}: ok {} unsupported {} errors {} volume {} in {:?}",
            st.ok,
            st.unsupported,
            st.errors.len(),
            st.volume.len(),
            t.elapsed()
        );
        for e in st.errors.iter().chain(&st.volume) {
            eprintln!("  {e}");
        }
    }
}

#[test]
fn sphere_minus_cylinder_rim_sliver() {
    // A cylinder's bottom rim cuts a long narrow lens out of a sphere. The
    // sphere face with that hole needs a chart whose centre lies away from the
    // lens: just outside it, the sparse samples (64 per turn in the assembly)
    // project to a ring that crosses itself (booleans.md §11, fuzz seed 202
    // case 239).
    let mut rng = Lcg(2157588811022446030);
    let (a, va, ka) = shape(&mut rng, &[0, 1, 2]);
    let (b, _, kb) = shape(&mut rng, &[0, 1, 2]);
    assert_eq!((ka, kb), ("sphere", "cylinder"));
    let i = boolean(Operation::Intersect, &a, &b).unwrap();
    valid(&i, &a, &b);
    let vi = vol(&i);
    assert!(vi > 0.0 && vi < 1e-3, "a sliver: {vi}");
    let s = boolean(Operation::Subtract, &a, &b).unwrap();
    valid(&s, &a, &b);
    let solid = s.solid().unwrap();
    assert_eq!(solid.faces.len(), 3, "sphere, plane cap, cylinder piece");
    assert!(
        (vol(&s) - (va - vi)).abs() <= 2e-3 * va,
        "{} vs {}",
        vol(&s),
        va - vi
    );
    // The coarse tessellation the assembly uses keeps the sphere face.
    let coarse = crate::tess::tessellate_with(solid, 64).volume();
    assert!(
        (coarse - (va - vi)).abs() <= 1e-2 * va,
        "{coarse} vs {}",
        va - vi
    );
}

#[test]
fn invalid_input_is_refused() {
    let f = Frame::new(DVec3::new(-3.0, 0.0, 0.0), DVec3::X, DVec3::Y).unwrap();
    let a = make_cylinder(&f, 1.0, 6.0).unwrap();
    let mut broken = bx([0.0; 3], [1.0; 3]);
    broken.faces.pop();
    assert!(matches!(
        boolean(Operation::Unite, &broken, &a),
        Err(BooleanError::InvalidInput {
            operand: Operand::A,
            ..
        })
    ));
}

/// Slide a unit box along `dir` across the coincident position with `a`.
fn sweep(a: &Solid, make: impl Fn(f64) -> Solid, exact: impl Fn(f64) -> [f64; 3]) {
    let steps = [
        -1e-2, -1e-4, -3e-6, -1.5e-6, -1e-6, -5e-7, -1e-7, 0.0, 1e-7, 5e-7, 1e-6, 1.5e-6, 3e-6,
        1e-4, 1e-2,
    ];
    for &d in &steps {
        let b = make(d);
        let [eu, ei, es] = exact(d);
        for (op, e) in [
            (Operation::Unite, eu),
            (Operation::Intersect, ei),
            (Operation::Subtract, es),
        ] {
            let r = boolean(op, a, &b)
                .unwrap_or_else(|err| panic!("offset {d:e} {op:?}: {err} {err:?}"));
            valid(&r, a, &b);
            let v = vol(&r);
            assert!(
                (v - e).abs() <= 1e-5,
                "offset {d:e} {op:?}: volume {v} expected {e}"
            );
        }
    }
}

#[test]
fn sweep_face_contact() {
    // B slides across the right face of A (x = 1): from a slight overlap
    // to a slight gap.
    let a = bx([0.0; 3], [1.0; 3]);
    sweep(
        &a,
        |d| bx([1.0 + d, 0.2, 0.3], [1.0, 0.5, 0.4]),
        |d| {
            let ov = (-d).max(0.0) * 0.5 * 0.4;
            [1.2 - ov, ov, 1.0 - ov]
        },
    );
}

#[test]
fn sweep_flush_top() {
    // B's top slides across A's top (z = 1) while B pokes into A.
    let a = bx([0.0; 3], [1.0; 3]);
    sweep(
        &a,
        |d| bx([0.2, 0.3, 0.5], [0.5, 0.4, 0.5 + d]),
        |d| {
            let h = 0.5 + d;
            let inside = h.min(0.5) * 0.2;
            [1.0 + 0.2 * h - inside, inside, 1.0 - inside]
        },
    );
}

#[test]
fn tiny_rotations() {
    let a = bx([0.0; 3], [1.0; 3]);
    for ang in [0.0, 1e-12, 1e-10, 1e-9, 1e-8, 1e-6, 1e-4] {
        // B shares A's top plane up to a rotation about the x axis through
        // the top face's centre line.
        let (s, c) = f64::sin_cos(ang);
        let f = Frame {
            origin: DVec3::new(0.25, 0.5 - 0.25 * c + 0.5 * s, 1.0 - 0.25 * s - 0.5 * c),
            x: DVec3::X,
            y: DVec3::new(0.0, c, s),
            z: DVec3::new(0.0, -s, c),
        };
        let b = make_box(&f, 0.5, 0.5, 0.5).unwrap();
        for op in [Operation::Unite, Operation::Intersect, Operation::Subtract] {
            match boolean(op, &a, &b) {
                Ok(r) => {
                    valid(&r, &a, &b);
                    let v = vol(&r);
                    let e = match op {
                        Operation::Unite => 1.0,
                        Operation::Intersect => 0.125,
                        Operation::Subtract => 0.875,
                    };
                    assert!((v - e).abs() <= 1e-4, "angle {ang:e} {op:?}: {v} vs {e}");
                }
                Err(err) => panic!("angle {ang:e} {op:?}: {err} {err:?}"),
            }
        }
    }
}
