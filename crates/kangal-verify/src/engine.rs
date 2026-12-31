// SPDX-License-Identifier: AGPL-3.0-or-later
//! The one place that calls the solvers for a single part: every problem goes
//! through one of the two ways here (those of several bodies through
//! `assembly.rs`), so a change of their interface is met once.
//!
//! * [`Case`]: `kangal-analysis`, loads and supports on faces, as the program
//!   itself computes.
//! * [`mesh`] and [`solve`]: `kangal-fe` on a mesh of `kangal-volmesh`, for
//!   supports the analysis does not have yet (a prescribed motion).

use crate::geometry::Part;
use crate::{Run, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::crack::{compute_crack_on, CrackAt, CrackResult};
use kangal_analysis::structure::{self, Body, BodyFace, Structure};
use kangal_analysis::{
    compute, compute_on, Action, Hold, Load, MeshSpec, Meshed, Restraint, StaticCase, StaticResult,
    Watch, SAG_OF_SIZE,
};
use kangal_crack::front::RINGS;
use kangal_crack::Contour;
use kangal_fe::Problem;
use kangal_field::Mesh;
use kangal_kernel::brep::FaceId;
use kangal_volmesh::{mesh_solid, MeshOptions, Order};
use std::f64::consts::FRAC_PI_4;

/// The material of the problems.
pub const YOUNG: f64 = 210_000.0;
pub const POISSON: f64 = 0.3;
/// Steel, in t/mm³, which goes with N, mm and MPa.
pub const DENSITY: f64 = 7.85e-9;
/// kg/m³ in a t/mm³.
pub const KG_PER_M3: f64 = 1e12;

/// What is known at the nodes after a solution.
pub struct Fields {
    pub nodes: Vec<DVec3>,
    pub displacement: Vec<DVec3>,
    /// xx yy zz yz xz xy, averaged over the elements at the node.
    pub stress: Vec<[f64; 6]>,
    pub elements: usize,
}

impl Fields {
    pub fn run(&self, values: Vec<f64>) -> Run {
        Run {
            elements: self.elements,
            nodes: self.nodes.len(),
            values,
        }
    }
}

/// A static case on the faces of a part.
pub struct Case<'a> {
    inner: StaticCase<'a>,
}

impl<'a> Case<'a> {
    pub fn new(part: &'a Part, size: f64) -> Case<'a> {
        Case {
            inner: StaticCase {
                solid: &part.solid,
                material: kangal_analysis::Material {
                    young: YOUNG,
                    poisson: POISSON,
                },
                mesh: MeshSpec::of_size(size),
                restraints: Vec::new(),
                loads: Vec::new(),
            },
        }
    }

    pub fn material(mut self, young: f64, poisson: f64) -> Self {
        self.inner.material = kangal_analysis::Material { young, poisson };
        self
    }

    /// A smaller element size on a face.
    pub fn finer(mut self, face: FaceId, size: f64) -> Self {
        self.inner.mesh.local_sizes.push((face, size));
        self
    }

    pub fn clamp(mut self, faces: &[FaceId]) -> Self {
        self.inner.restraints.push(Restraint {
            hold: Hold::Clamp,
            faces: faces.to_vec(),
            narrow: Vec::new(),
        });
        self
    }

    /// The faces may move only along themselves: planes of symmetry.
    pub fn slide(mut self, faces: &[FaceId]) -> Self {
        self.inner.restraints.push(Restraint {
            hold: Hold::Slide,
            faces: faces.to_vec(),
            narrow: Vec::new(),
        });
        self
    }

    /// MPa, pushing into the part; negative pulls.
    pub fn pressure(self, face: FaceId, value: f64) -> Self {
        self.load(Action::Pressure(value), face)
    }

    /// The total force on a face, N.
    pub fn force(self, face: FaceId, value: DVec3) -> Self {
        self.load(Action::Force(value), face)
    }

    /// A pin in a round hole, pushing with `force`, N; `point` is on its
    /// axis, which runs along z.
    pub fn pin(self, face: FaceId, force: DVec3, point: DVec3) -> Self {
        let direction = DVec3::Z;
        let pushes = Action::Bearing {
            force,
            point,
            direction,
        };
        self.load(pushes, face)
    }

    /// The part's own weight, or another even pull, mm/s².
    pub fn weight(self, pull: DVec3) -> Self {
        let density = DENSITY * KG_PER_M3;
        self.on_body(Action::Gravity { pull, density })
    }

    /// The part turns about a line, `speed` in rad/s.
    pub fn spin(self, point: DVec3, direction: DVec3, speed: f64) -> Self {
        self.on_body(Action::Spin {
            point,
            direction,
            speed,
            spin_up: 0.0,
            density: DENSITY * KG_PER_M3,
        })
    }

    /// The part is `rise` K warmer than without stress.
    pub fn heat(self, rise: f64, expansion: f64) -> Self {
        self.on_body(Action::Heat { rise, expansion })
    }

    fn on_body(mut self, action: Action) -> Self {
        let faces = Vec::new();
        self.inner.loads.push(Load { action, faces });
        self
    }

    fn load(mut self, action: Action, face: FaceId) -> Self {
        self.inner.loads.push(Load {
            action,
            faces: vec![face],
        });
        self
    }

    pub fn solve(&self) -> Result<(StaticResult, Fields), VerifyError> {
        Ok(with_fields(unwatched(|w| compute(&self.inner, w))?))
    }

    /// The mesh of this study, for others on the same part and size.
    pub fn mesh(&self) -> Result<Meshed, VerifyError> {
        Ok(unwatched(|w| {
            kangal_analysis::mesh(self.inner.solid, &self.inner.mesh, w)
        })?)
    }

    /// This case with a crack put into its mesh.
    pub fn crack(&self, contour: Contour, front: f64) -> Result<CrackResult, VerifyError> {
        self.opened(contour, front, 0.0)
    }

    /// The same with `pressure`, MPa, on the faces of the crack.
    pub fn opened(
        &self,
        contour: Contour,
        front: f64,
        pressure: f64,
    ) -> Result<CrackResult, VerifyError> {
        let of = |faces: &[FaceId]| -> Vec<BodyFace> {
            faces
                .iter()
                .map(|f| BodyFace { body: 0, face: *f })
                .collect()
        };
        let restraints = self.inner.restraints.iter().map(|r| structure::Restraint {
            hold: r.hold,
            faces: of(&r.faces),
            narrow: r.narrow.iter().map(|n| (0, *n)).collect(),
        });
        let loads = self.inner.loads.iter().map(|l| structure::Load::Faces {
            action: l.action,
            faces: of(&l.faces),
        });
        let loads: Vec<_> = loads.collect();
        let structure = Structure {
            bodies: vec![Body {
                name: "the part".into(),
                solid: self.inner.solid,
                material: self.inner.material,
                by_place: None,
                density: None,
                expansion: None,
                mesh: self.inner.mesh.clone(),
            }],
            restraints: restraints.collect(),
            ..Structure::default()
        };
        let at = CrackAt {
            body: 0,
            contour,
            size: front,
            rings: RINGS,
            pressure,
        };
        let mesh = self.mesh()?;
        Ok(unwatched(|w| {
            compute_crack_on(&structure, &[&mesh], &loads, &at, w)
        })?)
    }

    pub fn solve_on(&self, mesh: &Meshed) -> Result<(StaticResult, Fields), VerifyError> {
        Ok(with_fields(unwatched(|w| {
            compute_on(mesh, &self.inner, w)
        })?))
    }
}

pub fn unwatched<T>(run: impl FnOnce(&mut Watch) -> T) -> T {
    run(&mut Watch {
        stage: &mut |_| true,
        stopped: || false,
    })
}

pub fn with_fields(r: StaticResult) -> (StaticResult, Fields) {
    let fields = Fields {
        nodes: r.nodes.clone(),
        displacement: r.displacement.clone(),
        stress: r.stress.clone(),
        elements: r.elements,
    };
    (r, fields)
}

/// Meshes a part with parabolic elements and the limits `kangal-analysis`
/// uses: 0.16 of the size as sag, eight elements around a circle.
pub fn mesh(part: &Part, size: f64) -> Result<Mesh, VerifyError> {
    let mut o = MeshOptions::new(size);
    o.sag = Some(SAG_OF_SIZE * size);
    o.min_size = Some(size / 8.0);
    o.max_turn = FRAC_PI_4;
    o.order = Order::Quadratic;
    Ok(mesh_solid(&part.solid, &o)?.mesh)
}

/// The name of a face's sets in a mesh made by [`mesh`].
pub fn set(face: FaceId) -> String {
    format!("face:{face}")
}

/// Solves with `kangal-fe`; gives the forces of the supports beside the fields.
pub fn solve(mesh: &Mesh, problem: &Problem) -> Result<(Fields, Vec<DVec3>), VerifyError> {
    let solution = kangal_fe::solve(mesh, problem)?;
    let stress = kangal_fe::recover(mesh, problem, &solution)?.nodal;
    let fields = Fields {
        nodes: mesh.nodes.iter().copied().map(DVec3::from).collect(),
        displacement: vectors(&solution.displacement),
        stress,
        elements: mesh.element_count(),
    };
    Ok((fields, vectors(&solution.reaction)))
}

pub fn vectors(flat: &[f64]) -> Vec<DVec3> {
    flat.chunks_exact(3).map(DVec3::from_slice).collect()
}
