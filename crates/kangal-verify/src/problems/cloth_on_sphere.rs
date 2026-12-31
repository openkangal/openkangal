// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cloth laid on a sphere from one point.
//!
//! Its threads do not stretch, so the angle `w` between them follows from the
//! curvature: with the lengths u and v along the threads over the radius,
//! `s w'' + w' + sin w = 0` in `s = u v` (Howell, Ockendon, Ockendon, Draping
//! woven sheets, equation 49).

use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_kernel::body::surface_patch;
use kangal_kernel::geom::Frame;
use kangal_kernel::surface::{Sphere, Surface};
use kangal_layup::hand::angle_on_sphere;
use kangal_layup::{Area, Drape, LayupError, Loop, Net, Skin};
use std::f64::consts::FRAC_PI_2;

const RADIUS: f64 = 100.0;
/// Along both threads.
const LENGTH: f64 = 60.0;

pub fn problem() -> Problem {
    let angle = angle_on_sphere((LENGTH / RADIUS).powi(2)).to_degrees();
    Problem {
        id: "cloth-on-sphere",
        title: "Cloth laid on a sphere",
        physics: Physics::Form,
        about:
            "Threads that do not stretch are laid from one point; they shear as the sphere curves.",
        source: Source::ClosedForm("Chebyshev net on a sphere"),
        inputs: vec![
            Input::new("radius", RADIUS, "mm"),
            Input::new("length along both threads", LENGTH, "mm"),
        ],
        checks: vec![Check::exact("angle between the threads", "°", angle, 0.005)],
        status: Status::Solved(Method {
            sizes: &[10.0, 5.0, 2.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(mesh: f64) -> Result<Run, VerifyError> {
    let failed = |e: LayupError| VerifyError::Engine(e.to_string());
    let sphere = Surface::Sphere(Sphere {
        frame: Frame::WORLD,
        radius: RADIUS,
    });
    let sheet = surface_patch(&sphere, [-FRAC_PI_2, FRAC_PI_2], [-1.3, 1.3])
        .map_err(|e| VerifyError::Engine(format!("{e:?}")))?;
    let skin = Skin::new(&sheet, false).map_err(failed)?;
    let corner = |y: f64, z: f64| DVec3::new((RADIUS * RADIUS - y * y - z * z).sqrt(), y, z);
    let corners = [
        corner(-60.0, -60.0),
        corner(60.0, -60.0),
        corner(60.0, 60.0),
        corner(-60.0, 60.0),
    ];
    let around = Loop::through(&skin, &corners, 5.0).map_err(failed)?;
    let area = Area::new(&skin, vec![around]).map_err(failed)?;
    let how = Drape {
        seed: DVec3::new(RADIUS, 0.0, 0.0),
        along: DVec3::Y,
        mesh,
    };
    let net = Net::drape(&skin, &area, &how).map_err(failed)?;
    // The mean of the four meshes around the crossing there.
    let n = (LENGTH / mesh).round() as i32;
    let around = [[n - 1, n - 1], [n, n - 1], [n, n], [n - 1, n]];
    let mut angle = 0.0;
    for at in around {
        let cell = net.cell(at);
        let cell = cell.ok_or_else(|| VerifyError::Engine("the cloth does not reach".into()))?;
        angle += 0.25 * (cell.shear + 90.0);
    }
    let cells = net.cells().len();
    Ok(Run {
        elements: cells,
        nodes: cells,
        values: vec![angle],
    })
}
