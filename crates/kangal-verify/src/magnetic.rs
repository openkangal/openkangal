// SPDX-License-Identifier: AGPL-3.0-or-later
//! Problems of steady currents and magnets: the calls of
//! `kangal_analysis::electro` (docs/design/verification.md). Lengths are in mm,
//! flux densities in V·s/mm² (one is 10⁶ T), fields in A/mm.

use crate::assembly::on;
use crate::engine::unwatched;
use crate::geometry::Part;
use crate::{Run, VerifyError};
use kangal_analysis::electro::{
    compute_magnetic, Cut, MagneticBody, MagneticCase, MagneticExtra, MagneticGives, MagneticLaw,
    MagneticResult, MagneticSource, SpaceRoom, WallEdge,
};
use kangal_analysis::MeshSpec;
use kangal_kernel::brep::FaceId;

/// V s/(A mm).
pub const MU_0: f64 = 1.256_637_062_12e-9;
/// Ohm mm, about that of copper.
pub const COPPER: f64 = 1.72e-5;

/// Bodies in empty space, and the currents and magnets in them.
pub struct MagneticField<'a> {
    case: MagneticCase<'a>,
}

impl<'a> MagneticField<'a> {
    /// `cuts`: where the room ends flat; `flat`: what the field does there.
    pub fn new(cuts: [Cut; 3], flat: WallEdge) -> MagneticField<'a> {
        MagneticField {
            case: MagneticCase {
                bodies: Vec::new(),
                sources: Vec::new(),
                room: SpaceRoom {
                    cuts,
                    flat,
                    ..SpaceRoom::default()
                },
                around: 1.0,
                second_order: true,
                extra: MagneticExtra::default(),
            },
        }
    }

    /// Adds a body meshed with elements of `size`.
    pub fn body(&mut self, part: &'a Part, law: MagneticLaw, resistivity: Option<f64>, size: f64) {
        self.case.bodies.push(MagneticBody {
            name: format!("Body {}", self.case.bodies.len() + 1),
            solid: &part.solid,
            mesh: MeshSpec::of_size(size),
            law,
            resistivity,
            remanence: None,
            coercivity: None,
        });
    }

    pub fn give(&mut self, body: usize, face: FaceId, gives: MagneticGives) {
        self.case.sources.push(MagneticSource {
            name: format!("Source {}", self.case.sources.len() + 1),
            on: vec![on(body, face)],
            gives,
        });
    }

    /// The case as it is so far.
    pub fn into_case(self) -> MagneticCase<'a> {
        self.case
    }

    pub fn field(&self) -> Result<MagneticResult, VerifyError> {
        Ok(unwatched(|w| compute_magnetic(&self.case, w))?)
    }
}

pub fn run_of(r: &MagneticResult, values: Vec<f64>) -> Run {
    Run {
        elements: r.elements,
        nodes: r.mesh_nodes,
        values,
    }
}

/// The mean flux density along Z on the skin of a body.
pub fn mean_flux_z(r: &MagneticResult, body: usize) -> f64 {
    let own = r.bodies[body].nodes.clone();
    let count = own.len() as f64;
    own.map(|i| r.flux[i].z).sum::<f64>() / count
}
