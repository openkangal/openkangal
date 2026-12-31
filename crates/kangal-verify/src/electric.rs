// SPDX-License-Identifier: AGPL-3.0-or-later
//! Problems of charges at rest: the calls of `kangal_analysis::electro`
//! (docs/design/verification.md). Lengths are in mm, fields in V/mm.

use crate::assembly::on;
use crate::engine::unwatched;
use crate::geometry::Part;
use crate::{Run, VerifyError};
use kangal_analysis::electro::{
    compute_electric, Cut, ElectricBody, ElectricCase, ElectricResult, ElectricSource, Gives,
    Insulator, MadeOf, SpaceRoom, Stands,
};
use kangal_analysis::MeshSpec;
use kangal_kernel::brep::FaceId;

/// As/(V mm).
pub const EPSILON_0: f64 = 8.854_187_812_8e-15;

pub fn insulator(permittivity: f64) -> Insulator {
    Insulator {
        permittivity,
        ..Insulator::default()
    }
}

/// Bodies in empty space, and what charges them.
pub struct FieldCase<'a> {
    case: ElectricCase<'a>,
}

impl<'a> FieldCase<'a> {
    /// `cuts`: where the room ends flat, with the field along the ends.
    pub fn new(cuts: [Cut; 3]) -> FieldCase<'a> {
        FieldCase {
            case: ElectricCase {
                bodies: Vec::new(),
                sources: Vec::new(),
                room: SpaceRoom {
                    cuts,
                    ..SpaceRoom::default()
                },
                around: insulator(1.0),
                gas: None,
                second_order: true,
                stands: Stands::AtOnce,
            },
        }
    }

    /// Adds a body meshed with elements of `size`.
    pub fn body(&mut self, part: &'a Part, made_of: MadeOf, size: f64) {
        self.case.bodies.push(ElectricBody {
            name: format!("Body {}", self.case.bodies.len() + 1),
            solid: &part.solid,
            mesh: MeshSpec::of_size(size),
            made_of,
        });
    }

    pub fn charge(&mut self, body: usize, face: FaceId, gives: Gives) {
        self.case.sources.push(ElectricSource {
            ahead: 0.0,
            name: format!("Source {}", self.case.sources.len() + 1),
            on: vec![on(body, face)],
            gives,
        });
    }

    pub fn field(&self) -> Result<ElectricResult, VerifyError> {
        Ok(unwatched(|w| compute_electric(&self.case, w))?)
    }
}

pub fn run_of(r: &ElectricResult, values: Vec<f64>) -> Run {
    Run {
        elements: r.elements,
        nodes: r.mesh_nodes,
        values,
    }
}

/// The mean of `of` over the nodes of the skin of a body for which `at` holds.
pub fn mean_on(
    r: &ElectricResult,
    body: usize,
    place: &'static str,
    at: impl Fn(glam::DVec3) -> bool,
    of: impl Fn(usize) -> f64,
) -> Result<f64, VerifyError> {
    let own = r.bodies[body].nodes.clone().filter(|i| at(r.nodes[*i]));
    let (sum, count) = own.fold((0.0, 0usize), |(s, n), i| (s + of(i), n + 1));
    match count {
        0 => Err(VerifyError::NothingToMeasure(place)),
        n => Ok(sum / n as f64),
    }
}
