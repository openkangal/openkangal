// SPDX-License-Identifier: AGPL-3.0-or-later
//! The usual obstacle course for shell elements (MacNeal and Harder, "A
//! proposed standard set of problems to test finite element accuracy", 1985;
//! Belytschko and others, "Stress projection for membrane and shear locking",
//! 1985), in the units of the papers. The models are `kangal_shell::cases`.
//!
//! The reference values are converged computations and series of others. For the
//! roof and the hemisphere several are in use; Krysl and Chen, "Benchmarking
//! Computational Shell Models", 2022 (doi 10.1007/s11831-022-09798-5) followed
//! them back. The problem's comment says which one is taken and why. The first
//! papers themselves were not at hand: what they say is quoted from later ones.
//! The accepted errors were set before the first computation.

use super::failed;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_shell::cases::{self, Case};
use kangal_shell::grid::Cells;
use kangal_shell::ShellError;

fn checks(reference: f64, part: f64) -> Vec<Check> {
    vec![
        Check::theory("displacement, four-sided elements", "", reference, part),
        Check::theory("displacement, three-sided elements", "", reference, part),
    ]
}

/// The displacement with both kinds of elements, `n` cells along each side.
fn both(
    n: usize,
    make: impl Fn(usize, Cells) -> Result<Case, ShellError>,
) -> Result<Run, VerifyError> {
    let mut run = Run {
        elements: 0,
        nodes: 0,
        values: Vec::new(),
    };
    for cells in [Cells::Quads, Cells::Triangles] {
        let case = make(n, cells).map_err(failed)?;
        run.values.push(case.solve().map_err(failed)?);
        run.elements = case.model.shells.len();
        run.nodes = case.model.points.len();
    }
    Ok(run)
}

/// Vertical displacement of the middle of the free edge.
///
/// * 0.3086: theory of shallow shells, about 2 % too much for this deep one;
///   nobody knows its first source.
/// * 0.3024: MacNeal and Harder, without a derivation, and most papers since.
/// * 0.3020: limit of fine meshes with shear through the thickness; Krysl and
///   Chen find 0.30200 to 0.30204 with several elements.
/// * 0.3006: the same without that shear. Elements of the kind used here end at
///   0.3007 as well (arXiv 1906.06136).
///
/// These elements have the shear, so 0.3020 is taken.
pub fn roof() -> Problem {
    Problem {
        id: "shell-roof",
        title: "Cylindrical roof under its weight",
        physics: Physics::Static,
        about: "A part of a cylinder, 80 degrees wide, on stiff end walls, with free long edges. \
                Values from 0.3006 to 0.3086 are in use; 0.3020 is that of shells with shear.",
        source: Source::Benchmark("Scordelis-Lo roof"),
        inputs: vec![
            Input::new("radius", 25.0, ""),
            Input::new("length", 50.0, ""),
            Input::new("thickness", 0.25, ""),
            Input::new("weight per area", 90.0, ""),
            Input::new("Young's modulus", 4.32e8, ""),
        ],
        checks: checks(0.3020, 0.03),
        status: Status::Solved(Method {
            sizes: &[6.25, 3.125, 1.5625, 0.78125],
            judged_from: 2,
            solve: |size| both((25.0 / size).round() as usize, cases::roof),
        }),
    }
}

/// Displacement under the force, along it.
///
/// 1.8248e-5 is the series for thin shells without shear (Lindberg, Olson and
/// Cowper, 1969, after Fluegge). With shear the displacement under a force at
/// one point has no limit: it grows slowly once the elements are smaller than
/// about `sqrt(R t)`, 30 here. Fine meshes of the kind of element used here
/// reach 1.853e-5 (arXiv 1906.06136), others 0.7 % above the series
/// (arXiv 2612.19918). So this is a check at the sizes given, not of a limit.
pub fn pinched_cylinder() -> Problem {
    Problem {
        id: "pinched-cylinder",
        title: "Pinched cylinder with end walls",
        physics: Physics::Static,
        about: "A thin cylinder on stiff end walls, pressed by two opposite forces in its middle. \
                The reference is the series without shear; with it fine meshes go 1 to 2 % beyond.",
        source: Source::Benchmark("Pinched cylinder with diaphragms"),
        inputs: vec![
            Input::new("radius", 300.0, ""),
            Input::new("length", 600.0, ""),
            Input::new("thickness", 3.0, ""),
            Input::new("force", 1.0, ""),
            Input::new("Young's modulus", 3e6, ""),
            Input::new("Poisson's ratio", 0.3, ""),
        ],
        checks: checks(1.8248e-5, 0.03),
        status: Status::Solved(Method {
            sizes: &[75.0, 37.5, 18.75, 9.375],
            judged_from: 3,
            solve: |size| both((300.0 / size).round() as usize, cases::pinched_cylinder),
        }),
    }
}

/// Displacement under a force, along it.
///
/// * 0.0924: the half ball *without* a hole, another problem (Krysl and Chen
///   compute 0.092469 for it).
/// * 0.0940: MacNeal and Harder for the hole of 18 degrees, without a reason.
/// * 0.093: Simo and others, from a private message.
/// * 0.0936: Krysl and Chen, the limit of a series of meshes (0.093597).
///   A mesh of 64 elements along each side in arXiv 2612.19918 gives 0.0935.
///
/// Judged on 32 cells along each side, one step finer than the others: flat
/// triangles hinder the bending of a wall this thin until they are small (0.50 of
/// the reference with 8 cells, 0.93 with 16, 0.99 with 32). The accepted error
/// is the one set before.
///
/// Only the last one is a computation that can be repeated, so it is taken. The
/// forces act at points here too: see [`pinched_cylinder`].
pub fn holed_hemisphere() -> Problem {
    Problem {
        id: "holed-hemisphere",
        title: "Hemisphere with a hole",
        physics: Physics::Static,
        about: "A thin half ball with a hole at the top, pulled and pressed at its free rim. \
                Values from 0.093 to 0.0940 are in use; 0.0936 is the limit of fine meshes.",
        source: Source::Benchmark("Hemispherical shell with an 18 degree hole"),
        inputs: vec![
            Input::new("radius", 10.0, ""),
            Input::new("thickness", 0.04, ""),
            Input::new("force", 2.0, ""),
            Input::new("Young's modulus", 6.825e7, ""),
            Input::new("Poisson's ratio", 0.3, ""),
        ],
        checks: checks(0.0936, 0.03),
        status: Status::Solved(Method {
            sizes: &[2.5, 1.25, 0.625, 0.3125],
            judged_from: 3,
            solve: |size| both((10.0 / size).round() as usize, cases::holed_hemisphere),
        }),
    }
}

/// Displacement of the middle of the free end along the force there.
///
/// 5.424e-3 along the width of the end and 1.754e-3 along its thickness:
/// MacNeal and Harder, from beam theory without details. Fine meshes of shells
/// lie within 0.5 % (5.399e-3 to 5.427e-3 and 1.751e-3 to 1.759e-3, Krysl and
/// Chen; 5.417e-3 and 1.752e-3, arXiv 1906.06136). Which of both is "in the
/// plane" is told differently; the width decides.
pub fn twisted_strip() -> Problem {
    let [thick, wide] = [1.754e-3, 5.424e-3];
    Problem {
        id: "twisted-strip",
        title: "Twisted strip",
        physics: Physics::Static,
        about: "A strip twisted by a quarter turn, held at one end and bent at the other. \
                Other shell elements lie within 0.5 % of both values.",
        source: Source::Benchmark("Twisted beam of MacNeal and Harder"),
        inputs: vec![
            Input::new("length", 12.0, ""),
            Input::new("width", 1.1, ""),
            Input::new("thickness", 0.32, ""),
            Input::new("force", 1.0, ""),
            Input::new("Young's modulus", 29e6, ""),
            Input::new("Poisson's ratio", 0.22, ""),
        ],
        checks: vec![
            Check::theory("force along the thickness", "", thick, 0.02),
            Check::theory("force along the thickness, three-sided", "", thick, 0.02),
            Check::theory("force along the width", "", wide, 0.02),
            Check::theory("force along the width, three-sided", "", wide, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[1.0, 0.5, 0.25],
            judged_from: 1,
            solve: |size| {
                let n = (6.0 / size).round() as usize;
                let mut run = both(n, |n, c| cases::twisted_strip(n, c, true))?;
                run.values
                    .extend(both(n, |n, c| cases::twisted_strip(n, c, false))?.values);
                Ok(run)
            },
        }),
    }
}
