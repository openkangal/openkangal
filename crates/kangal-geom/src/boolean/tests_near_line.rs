// SPDX-License-Identifier: AGPL-3.0-or-later
//! Planes 1 µm to 1 mm from a line where two faces meet tangentially (the
//! smooth edge between a flat side and a rounded end). Section planes and cuts
//! placed by dimensions land there: next to the tangent edge, across it,
//! parallel to the flat face just inside it, and tilted.

use super::tests::{volume, CURVED};
use super::*;
use crate::geom::{Frame, Plane};
use crate::measure::solid_properties;
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use glam::{DVec2, DVec3};

/// A link plate 60 x 10 x 6 with rounded ends r 5 (centres at x = 0 and
/// x = 50): its flat sides meet the half-cylinders tangentially along the
/// lines x = 0 and x = 50, y = ±5.
fn link() -> Solid {
    let v = DVec2::new;
    let c = [
        Curve2::Line {
            a: v(0.0, -5.0),
            b: v(50.0, -5.0),
        },
        Curve2::Arc {
            center: v(50.0, 0.0),
            start: v(50.0, -5.0),
            end: v(50.0, 5.0),
        },
        Curve2::Line {
            a: v(50.0, 5.0),
            b: v(0.0, 5.0),
        },
        Curve2::Arc {
            center: v(0.0, 0.0),
            start: v(0.0, 5.0),
            end: v(0.0, -5.0),
        },
    ];
    let regs = regions(&find_loops(&c, 1e-6));
    prism(&Plane::XY, &regs, 0.0, 6.0).0
}

/// The half-space beyond the plane through `o` with normal `n` (a big
/// box), as a section or a cut removes it.
fn beyond(o: DVec3, n: DVec3) -> Solid {
    let f = Frame::new(o, n, if n.x.abs() < 0.9 { DVec3::X } else { DVec3::Y }).unwrap();
    let a = 400.0;
    let base = Frame {
        origin: f.origin - f.x * (0.5 * a) - f.y * (0.5 * a),
        ..f
    };
    crate::primitive::make_box(&base, a, a, a).unwrap()
}

/// The link's volume up to the plane `x = x0` (the part with x < x0).
fn below_x(x0: f64) -> f64 {
    let seg = |x: f64| {
        // Area of the stadium's section up to x (the left half-disc, the
        // middle strip, the right half-disc).
        let disc = |t: f64| {
            // Area of the disc r 5 left of the line at distance t from its
            // centre (t in [-5, 5]).
            let r = 5.0f64;
            let t = t.clamp(-r, r);
            r * r * (-t / r).acos() + t * (r * r - t * t).sqrt()
        };
        let half = 0.5 * std::f64::consts::PI * 25.0;
        if x <= 0.0 {
            disc(x)
        } else if x <= 50.0 {
            half + 10.0 * x
        } else {
            half + 500.0 + disc(x - 50.0) - half
        }
    };
    6.0 * seg(x0)
}

fn check(name: &str, a: &Solid, b: &Solid) -> (f64, f64) {
    let total = solid_properties(a).unwrap().volume;
    let mut out = [0.0; 2];
    for (k, op) in [Operation::Subtract, Operation::Intersect]
        .into_iter()
        .enumerate()
    {
        let r = boolean(op, a, b).unwrap_or_else(|e| panic!("{name} {op:?}: {e}"));
        let s = super::tests::valid(&r, a, b).unwrap_or_else(|| panic!("{name} {op:?}: empty"));
        assert_eq!(crate::check::check_solid_deep(&s), Ok(()), "{name} {op:?}");
        let exact = solid_properties(&s).unwrap().volume;
        let mesh = volume(&s);
        assert!(
            (mesh - exact).abs() <= CURVED * total,
            "{name} {op:?}: mesh {mesh}, exact {exact}"
        );
        out[k] = exact;
    }
    // Within the merge distance (gaps of about `LINEAR`) the cut may snap
    // onto the tangent edge: a strip `LINEAR` wide across the section.
    assert!(
        (out[0] + out[1] - total).abs() <= SNAP,
        "{name}: {} + {} vs {total}",
        out[0],
        out[1]
    );
    (out[0], out[1])
}

const GAPS: [f64; 5] = [1e-6, 1e-5, 1e-4, 1e-3, 3e-6];

/// Volume of a strip ten tolerances wide across the link's section
/// (10 x 6): what snapping a cut within the merge distance may move.
const SNAP: f64 = 60.0 * 10.0 * crate::tol::LINEAR;

#[test]
#[ignore = "not solved yet: the plane x = 1 um, just inside the flat sides next to the left rounded end, fails with an inconsistent classification (an intersection snapped onto the tangent edge leaves it clean)"]
fn section_across_the_tangent_line_of_a_rounded_end() {
    // Planes x = 50 ± d: just past the tangent line (a strip of the
    // rounded end d wide stays) and just before it (a strip of the flat
    // sides d wide stays with the whole rounded end cut away).
    for d in GAPS {
        for x0 in [50.0 + d, 50.0 - d, d, -d] {
            let name = format!("x = {x0}");
            let (kept, _) = check(&name, &link(), &beyond(DVec3::new(x0, 0.0, 0.0), DVec3::X));
            // Within the merge distance the cut may snap onto the tangent
            // line (as at a 1 um resolution): allow the strip.
            let want = below_x(x0);
            let allowed = if d <= 10.0 * crate::tol::LINEAR {
                SNAP
            } else {
                1e-9 * want
            };
            assert!((kept - want).abs() <= allowed, "{name}: {kept} vs {want}");
        }
    }
}

#[test]
fn section_parallel_to_a_flat_side_just_inside_it() {
    // Planes y = 5 - d: the flat side goes, the rounded ends are cut along
    // lines sqrt(10 d) from the tangent lines, meeting the plane at a
    // shallow angle.
    for d in GAPS {
        let name = format!("y = 5 - {d}");
        check(
            &name,
            &link(),
            &beyond(DVec3::new(0.0, 5.0 - d, 0.0), DVec3::Y),
        );
        // And just outside it: the plane touches nothing.
        let r = subtract(&link(), &beyond(DVec3::new(0.0, 5.0 + d, 0.0), DVec3::Y)).unwrap();
        let s = r.solid().expect("the link stays");
        let v = solid_properties(s).unwrap().volume;
        assert!(
            (v - below_x(100.0)).abs() <= 1e-9 * v,
            "{name} outside: {v}"
        );
    }
}

#[test]
fn tilted_section_near_the_tangent_line() {
    // A plane through a point d from the tangent line (50, 5), tilted 30
    // degrees about z, and one tilted about the line itself.
    for d in GAPS {
        for (o, n) in [
            (DVec3::new(50.0 + d, 5.0, 0.0), DVec3::new(1.0, 0.577, 0.0)),
            (DVec3::new(50.0 - d, 5.0, 0.0), DVec3::new(1.0, -0.577, 0.0)),
            (DVec3::new(50.0, 5.0 - d, 3.0), DVec3::new(0.0, 1.0, 0.2)),
            (DVec3::new(50.0 + d, 5.0, 3.0), DVec3::new(1.0, 0.0, 0.3)),
        ] {
            let name = format!("{o} {n}");
            check(&name, &link(), &beyond(o, n.normalize()));
        }
    }
}
