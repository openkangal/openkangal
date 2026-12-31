// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thick body of a cylinder, a cone and a ball with a temperature that
//! rises along the radius and the axis: the published benchmark NAFEMS LE11.
//!
//! In metres: inside a ball of radius 1 up to 45°, then a cylinder; outside
//! a ball of radius 1.4 up to the same height, a cone over 0.69 to the radius
//! 1, and a cylinder of 0.4. The temperature is `r + z`, the expansion
//! 2.3e-4 1/K; both ends keep their height. The stress along the axis at the
//! inside of the lower end is to be -105 MPa.

use super::with_steel;
use crate::assembly::{on, Assembly, STEEL};
use crate::engine::{unwatched, with_fields};
use crate::geometry::{line, Part};
use crate::sample::{mean, radius};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec2;
use kangal_analysis::structure::{compute_structure_on, mesh_structure, Load};
use kangal_analysis::Hold;
use kangal_kernel::profile::Curve2;
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

const INNER: f64 = 1000.0;
const OUTER: f64 = 1400.0;
const CONE: f64 = 690.0;
const TOP: f64 = 400.0;
const EXPANSION: f64 = 2.3e-4;

pub fn problem() -> Problem {
    Problem {
        id: "nafems-le11",
        title: "Heated cylinder, cone and sphere",
        physics: Physics::ThermalStress,
        about: "NAFEMS LE11: a solid of a cylinder, a cone and a sphere with a temperature that varies along the radius and the axis.",
        source: Source::Benchmark("NAFEMS LE11"),
        inputs: with_steel(vec![Input::new("expansion", EXPANSION, "1/K")]),
        checks: vec![Check::theory("stress zz at point A", "MPa", -105.0, 0.03)],
        status: Status::Solved(Method {
            sizes: &[200.0, 120.0, 80.0],
            judged_from: 1,
            solve,
        }),
    }
}

/// The section; curves: 0 the lower end, 1 the outer ball, 2 the cone, 3 the
/// outer cylinder, 4 the upper end, 5 the inner cylinder, 6 the inner ball.
fn section() -> Vec<Curve2> {
    let low = INNER * std::f64::consts::FRAC_1_SQRT_2;
    let p = [
        [INNER, 0.0],
        [OUTER, 0.0],
        [(OUTER * OUTER - low * low).sqrt(), low],
        [INNER, low + CONE],
        [INNER, low + CONE + TOP],
        [low, low + CONE + TOP],
        [low, low],
    ]
    .map(DVec2::from);
    let arc = |start, end| Curve2::Arc {
        center: DVec2::ZERO,
        start,
        end,
    };
    vec![
        line(p[0], p[1]),
        arc(p[1], p[2]),
        line(p[2], p[3]),
        line(p[3], p[4]),
        line(p[4], p[5]),
        line(p[5], p[6]),
        arc(p[0], p[6]),
    ]
}

/// A quarter of the body.
fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::turned(&section(), FRAC_PI_2)?;
    let mut a = Assembly::default();
    a.body("Body", &part, STEEL, size);
    let flat = [part.side(0)?, part.side(4)?, part.start()?, part.end()?];
    a.hold(Hold::Slide, flat.map(|f| on(0, f)).to_vec());
    let r = unwatched(|w| {
        let meshes = mesh_structure(&a.inner, w)?;
        let warm = |p: glam::DVec3| EXPANSION * 1e-3 * (radius(p) + p.z);
        let strain = meshes
            .iter()
            .map(|m| m.places().into_iter().map(warm).collect());
        let load = Load::Warmed {
            strain: Arc::new(strain.collect()),
        };
        compute_structure_on(&a.inner, &meshes.iter().collect::<Vec<_>>(), &[load], w)
    })?;
    let (_, f) = with_fields(r.field);
    let at = |p: glam::DVec3| p.z.abs() < 1e-6 && (radius(p) - INNER).abs() < 1e-6;
    let stress = mean(&f, "the inner edge of the lower end", at, |i| {
        f.stress[i][2]
    })?;
    Ok(f.run(vec![stress]))
}
