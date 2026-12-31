// SPDX-License-Identifier: AGPL-3.0-or-later
//! Linear elastic solid mechanics on Tet4 and Tet10 meshes.
//!
//! The engine takes a [`Mesh`] from `kangal-field` and a neutral [`Problem`]
//! (material, restraints, loads on nodes and element faces). It knows nothing
//! about B-rep geometry or documents.
//!
//! [`shapes`] has the elements of all shapes, one by one. [`flat`] computes slices: a cut through a long body, or half the
//! section of a round one.
//!
//! Units are whatever the caller uses, as long as they are consistent.
//! Stress and strain use Voigt order `xx yy zz yz xz xy` with engineering
//! shear strain, matching [`kangal_field::FieldKind::Tensor`].
//!
//! Restraints are applied by elimination, so the matrix stays symmetric
//! positive definite. [`solve`] factorises it; [`solve_with`] and [`modes`]
//! change to an iteration on large meshes. Design:
//! `docs/design/simulation-core.md`.

pub mod adjoint;
mod assembly;
mod coarse;
pub mod conditions;
pub mod coupling;
pub mod directions;
mod element;
mod elements;
pub mod error;
mod face_shape;
pub mod flat;
mod geometric;
pub mod loaded;
mod mass;
mod modal;
mod node_forces;
pub mod nonlinear;
pub mod rooms;
pub mod shapes;
pub mod skins;
mod slide;
mod statics;
mod strain_energy;
mod system;
mod together;
mod turning;
mod volume;

use kangal_field::{FieldKind, FieldLocation, Mesh};
use kangal_linsolve::SolveError;
use std::sync::Arc;

pub use element::{
    node_strains, stiffness as element_stiffness, stiffnesses as element_stiffnesses, von_mises,
};
pub use geometric::{element_geometrics, largest_strain, Prestress};
pub use mass::element_mass;
pub use modal::{modes, Modes, Vibration};
pub use node_forces::{spread, NodeForces, Spread};
pub use statics::{solve, solve_and, solve_with, Follows, Solution};
pub use strain_energy::strain_energy;
pub use system::{corner_nodes, SolveOptions};
pub use turning::turning_shares;
pub use volume::keeps_volume;

/// Isotropic linear elastic material.
#[derive(Clone, Copy, Debug)]
pub struct Material {
    /// Young's modulus.
    pub e: f64,
    /// Poisson's ratio, in `(-1, 0.5)`.
    pub nu: f64,
}

impl Material {
    /// [`Material::d_matrix`] of a material that has one: refuses a stiffness
    /// that is not above zero and a ratio outside `(-1, 0.5)`.
    pub fn elastic(&self) -> Result<[[f64; 6]; 6], FeError> {
        let sound = self.e > 0.0 && self.e.is_finite() && self.nu > -1.0 && self.nu < 0.5;
        if sound {
            Ok(self.d_matrix())
        } else {
            Err(FeError::BadMaterial)
        }
    }

    /// 6x6 constitutive matrix (row-major), stress = D * strain.
    pub fn d_matrix(&self) -> [[f64; 6]; 6] {
        let lam = self.e * self.nu / ((1.0 + self.nu) * (1.0 - 2.0 * self.nu));
        let mu = self.e / (2.0 * (1.0 + self.nu));
        let mut d = [[0.0; 6]; 6];
        for i in 0..3 {
            for j in 0..3 {
                d[i][j] = lam;
            }
            d[i][i] = lam + 2.0 * mu;
            d[i + 3][i + 3] = mu;
        }
        d
    }
}

/// Prescribed displacement of one degree of freedom (`dof` is 0, 1 or 2).
#[derive(Clone, Copy, Debug)]
pub struct Restraint {
    pub node: u32,
    pub dof: u8,
    pub value: f64,
}

/// A load. Elements count over all blocks, faces are numbered as in
/// [`kangal_field::ElementType::faces`].
#[derive(Clone, Copy, Debug)]
pub enum Load {
    /// Force at a node.
    Nodal { node: u32, force: [f64; 3] },
    /// Force per area on a face of element `element`.
    Traction {
        element: usize,
        face: usize,
        traction: [f64; 3],
    },
    /// Pressure on a face, pushing against the outward normal.
    Pressure {
        element: usize,
        face: usize,
        pressure: f64,
    },
}

/// Material, restraints and loads of one linear static analysis.
#[derive(Clone, Debug)]
pub struct Problem {
    /// Of a body with a law of its own (`placed`) about as stiff as it: the
    /// measure of weak springs and shifts.
    pub material: Material,
    /// Elastic constants that change with the place, and the strain the body
    /// takes without stress; `None`: `material` everywhere. Its strain is
    /// taken off the stresses; as a load the caller adds
    /// [`directions::Placed::free_load`].
    pub placed: Option<Arc<directions::Placed>>,
    pub restraints: Vec<Restraint>,
    /// Nodes that cannot move along a direction (any non-zero vector) but
    /// slide across it: a surface slider, on any face.
    pub slides: Vec<(u32, [f64; 3])>,
    pub loads: Vec<Load>,
}

impl Problem {
    pub fn new(material: Material) -> Self {
        Problem {
            material,
            placed: None,
            restraints: Vec::new(),
            slides: Vec::new(),
            loads: Vec::new(),
        }
    }

    /// Restrain the chosen directions of every node of the named node set to
    /// `value` (usually zero). `dofs[i]` selects direction `i`.
    pub fn restrain_set(
        &mut self,
        mesh: &Mesh,
        set: &str,
        dofs: [bool; 3],
        value: f64,
    ) -> Result<(), FeError> {
        let nodes = mesh
            .node_sets
            .get(set)
            .ok_or_else(|| FeError::UnknownSet(set.to_string()))?;
        for &node in nodes {
            for (d, on) in dofs.iter().enumerate() {
                if *on {
                    self.restraints.push(Restraint {
                        node,
                        dof: d as u8,
                        value,
                    });
                }
            }
        }
        Ok(())
    }

    /// Apply a traction on every boundary face for which `select` returns
    /// true; `select` receives the face's corner positions.
    pub fn traction_on_faces(
        &mut self,
        mesh: &Mesh,
        traction: [f64; 3],
        select: impl Fn(&[[f64; 3]]) -> bool,
    ) {
        for (element, face) in mesh.outer_faces() {
            let (element, face) = (element as usize, face as usize);
            let (ty, conn) = (mesh.element_type(element), mesh.element(element));
            let corners = ty.faces()[face].iter();
            let pts: Vec<[f64; 3]> = corners.map(|c| mesh.nodes[conn[*c] as usize]).collect();
            if select(&pts) {
                self.loads.push(Load::Traction {
                    element,
                    face,
                    traction,
                });
            }
        }
    }
}

impl Problem {
    /// Apply a pressure (pushing against the outward normal) on every face
    /// of the named side set.
    pub fn pressure_on_side_set(
        &mut self,
        mesh: &Mesh,
        set: &str,
        pressure: f64,
    ) -> Result<(), FeError> {
        let sides = mesh
            .side_sets
            .get(set)
            .ok_or_else(|| FeError::UnknownSet(set.to_string()))?;
        for &(element, face) in sides {
            self.loads.push(Load::Pressure {
                element: element as usize,
                face: face as usize,
                pressure,
            });
        }
        Ok(())
    }

    /// Apply a traction (force per area) on every face of the named side
    /// set.
    pub fn traction_on_side_set(
        &mut self,
        mesh: &Mesh,
        set: &str,
        traction: [f64; 3],
    ) -> Result<(), FeError> {
        let sides = mesh
            .side_sets
            .get(set)
            .ok_or_else(|| FeError::UnknownSet(set.to_string()))?;
        for &(element, face) in sides {
            self.loads.push(Load::Traction {
                element: element as usize,
                face: face as usize,
                traction,
            });
        }
        Ok(())
    }
}

impl Problem {
    /// Spread the total `force` over the faces of the named side set, as a
    /// constant traction over their area.
    pub fn force_on_side_set(
        &mut self,
        mesh: &Mesh,
        set: &str,
        force: [f64; 3],
    ) -> Result<(), FeError> {
        let area = side_set_area(mesh, set)?;
        if area <= 0.0 {
            return Err(FeError::UnknownSet(set.to_string()));
        }
        self.traction_on_side_set(mesh, set, force.map(|x| x / area))
    }
}

/// The area of the faces of a side set, by the quadrature of the loads (so
/// a force divided by it has exactly that resultant).
pub fn side_set_area(mesh: &Mesh, set: &str) -> Result<f64, FeError> {
    let sides = mesh
        .side_sets
        .get(set)
        .ok_or_else(|| FeError::UnknownSet(set.to_string()))?;
    let mut f = vec![0.0; 3 * mesh.nodes.len()];
    for &(element, face) in sides {
        let unit = element::FaceValue::Traction([1.0, 0.0, 0.0]);
        face_load(mesh, element as usize, face as usize, unit, &mut f)?;
    }
    Ok(f.iter().step_by(3).sum())
}

/// Errors of the engine.
#[derive(Debug, PartialEq)]
pub enum FeError {
    /// The mesh has no elements, or shapes this computation does not know.
    Unsupported,
    /// The elastic constants belong to no material.
    BadMaterial,
    /// Element has a non-positive Jacobian (inverted or degenerate).
    BadElement(usize),
    /// A frequency case with a support that gives way.
    ElasticSupport,
    /// A restraint or load names a missing node, element or face.
    BadReference,
    UnknownSet(String),
    Solve(SolveError),
}

impl std::fmt::Display for FeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FeError::Unsupported => write!(
                f,
                "this computation takes a mesh of tetrahedra of one kind only; mesh the body \
                 without bricks, wedges and pyramids"
            ),
            FeError::ElasticSupport => write!(
                f,
                "an elastic support does not count in a frequency case: take it out or hold the \
                 faces"
            ),
            FeError::BadMaterial => {
                write!(f, "the elastic constants of the material cannot be used")
            }
            FeError::BadElement(n) => write!(f, "element {n} is degenerate"),
            FeError::BadReference => write!(f, "a node, element or face is not in the mesh"),
            FeError::UnknownSet(s) => write!(f, "the mesh has no set {s}"),
            FeError::Solve(e) => write!(f, "the equations could not be solved: {e}"),
        }
    }
}

impl From<SolveError> for FeError {
    fn from(e: SolveError) -> Self {
        FeError::Solve(e)
    }
}

/// The nodal forces of the loads (3 per node, global axes): what the
/// strain energy `1/2 f . u` and the resultant of the loads are made of.
pub fn load_vector(mesh: &Mesh, problem: &Problem) -> Result<Vec<f64>, FeError> {
    let mut f = vec![0.0; 3 * mesh.nodes.len()];
    for load in &problem.loads {
        match *load {
            Load::Nodal { node, force } => {
                if node as usize >= mesh.nodes.len() {
                    return Err(FeError::BadReference);
                }
                for i in 0..3 {
                    f[3 * node as usize + i] += force[i];
                }
            }
            Load::Traction {
                element,
                face,
                traction,
            } => face_load(
                mesh,
                element,
                face,
                element::FaceValue::Traction(traction),
                &mut f,
            )?,
            Load::Pressure {
                element,
                face,
                pressure,
            } => face_load(
                mesh,
                element,
                face,
                element::FaceValue::Pressure(pressure),
                &mut f,
            )?,
        }
    }
    Ok(f)
}

/// Add the consistent nodal forces of a face load to `f`.
fn face_load(
    mesh: &Mesh,
    element: usize,
    face: usize,
    value: element::FaceValue,
    f: &mut [f64],
) -> Result<(), FeError> {
    let (ty, conn) = mesh.find_element(element).ok_or(FeError::BadReference)?;
    if face >= ty.faces().len() || conn.iter().any(|n| *n as usize >= mesh.nodes.len()) {
        return Err(FeError::BadReference);
    }
    element::face_force(ty, &mesh.nodes, conn, face, value, f);
    Ok(())
}

/// Nodal stress and displacement results written into mesh fields.
#[derive(Clone, Debug)]
pub struct Stresses {
    /// Voigt stress per node, averaged over the elements sharing the node.
    pub nodal: Vec<[f64; 6]>,
    /// Voigt strain per node, averaged likewise.
    pub nodal_strain: Vec<[f64; 6]>,
}

/// Recover strain and stress at the nodes: each element evaluates its own
/// field at its own nodes, and shared nodes average the contributions.
pub fn recover(mesh: &Mesh, problem: &Problem, sol: &Solution) -> Result<Stresses, FeError> {
    recover_with(mesh, problem, sol, &kangal_linsolve::never)
}

/// [`recover`], which ends with `SolveError::Stopped` soon after `stopped`
/// says so.
pub fn recover_with(
    mesh: &Mesh,
    problem: &Problem,
    sol: &Solution,
    stopped: &dyn Fn() -> bool,
) -> Result<Stresses, FeError> {
    let block = elements::solids(mesh)?;
    let laws = problem.laws(mesh)?;
    let n = mesh.nodes.len();
    if sol.displacement.len() != 3 * n {
        return Err(FeError::BadReference);
    }
    let mut sig = vec![[0.0; 6]; n];
    let mut eps = vec![[0.0; 6]; n];
    let mut count = vec![0u32; n];
    let mut means = Vec::with_capacity(block.len());
    for (e, ty, conn) in block.all() {
        assembly::poll(e, stopped)?;
        let own = laws.of(mesh, e);
        let pts = element::node_strains(ty, &mesh.nodes, conn, &own.d, &sol.displacement)
            .ok_or(FeError::BadElement(e))?;
        let (mut mean, corners) = (0.0, ty.corner_count());
        for (a, st) in pts.iter().enumerate() {
            let id = conn[a] as usize;
            let s = own.times(own.carrying_at_node(*st, a));
            if a < corners {
                mean += (s[0] + s[1] + s[2]) / (3 * corners) as f64;
            }
            for i in 0..6 {
                sig[id][i] += s[i];
                eps[id][i] += st[i];
            }
            count[id] += 1;
        }
        means.push((mean, volume::is_shared(ty, &own.d)));
    }
    for i in 0..n {
        let c = count[i].max(1) as f64;
        for k in 0..6 {
            sig[i][k] /= c;
            eps[i][k] /= c;
        }
    }
    volume::smooth_mean(mesh, &means, &mut sig);
    Ok(Stresses {
        nodal: sig,
        nodal_strain: eps,
    })
}

/// Store `displacement`, `strain`, `stress` and `von_mises` as node fields.
pub fn write_fields(mesh: &mut Mesh, sol: &Solution, st: &Stresses) {
    let flat = |v: &[[f64; 6]]| v.iter().flatten().copied().collect::<Vec<_>>();
    let vm = st.nodal.iter().map(von_mises).collect::<Vec<_>>();
    let sets = [
        ("displacement", FieldKind::Vector, sol.displacement.clone()),
        ("strain", FieldKind::Tensor, flat(&st.nodal_strain)),
        ("stress", FieldKind::Tensor, flat(&st.nodal)),
        ("von_mises", FieldKind::Scalar, vm),
    ];
    for (name, kind, data) in sets {
        mesh.set_field(name, FieldLocation::Node, kind, data)
            .expect("field sizes follow from the node count");
    }
}
