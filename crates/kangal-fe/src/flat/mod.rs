// SPDX-License-Identifier: AGPL-3.0-or-later
//! Strength of a slice: a plane cut through a long body, or half the section
//! of a body that is round about an axis, under loads that are round too. The
//! mesh is a [`FlatMesh`] of triangles with six nodes. Design:
//! `docs/design/slices.md`.
//!
//! The slice lies in the plane of `x` and `y`; of a round body `x` is the
//! distance from the axis and `y` the place along it. Strains and stresses
//! have four parts in the order `xx yy zz xy` with engineering shear; `zz` is
//! across the plane, in a round body the hoop direction.
//!
//! Forces are those of the whole body: over its thickness, its depth, or all
//! the way round. Units are whatever the caller uses, as long as they are
//! consistent.

mod cell;
mod check;
mod fault;
mod law;
mod loads;
mod recover;
mod solve;

pub use fault::FlatError;
pub use kangal_field::flat::{FlatFault, FlatMesh, P2};
pub use law::FlatLaw;
pub use recover::{mises, Balance, FlatSolution};
pub use solve::solve;

use kangal_field::flat::Extent;

/// The parts `xx yy zz xy` of a strain or stress.
pub type V4 = [f64; 4];

/// What the slice stands for.
#[derive(Clone, Debug, PartialEq)]
pub enum Slice {
    /// A thin plate, free to grow thicker or thinner: no stress across. The
    /// thickness of each body.
    FlatStress { thickness: Vec<f64> },
    /// A long body whose ends are held: no strain across. Forces are for this
    /// length of it.
    FlatStrain { depth: f64 },
    /// A long body whose ends stay flat but may move and tilt.
    FlatEnds { depth: f64, ends: Ends },
    /// Half the section of a round body, all the way round.
    Round,
}

impl Slice {
    /// How long the piece of a long body is that the forces in its plane are for. Those
    /// on its ends are the same for every length.
    pub(super) fn long(&self) -> f64 {
        match self {
            Slice::FlatStrain { depth } | Slice::FlatEnds { depth, .. } => *depth,
            _ => 1.0,
        }
    }

    /// How far the slice of a mesh with so many bodies reaches across its
    /// plane.
    pub(crate) fn extent(&self, bodies: usize) -> Extent {
        match self {
            Slice::FlatStress { thickness } => Extent::Thick(thickness.clone()),
            Slice::FlatStrain { depth } | Slice::FlatEnds { depth, .. } => {
                Extent::Thick(vec![*depth; bodies])
            }
            Slice::Round => Extent::Round,
        }
    }
}

/// How flat ends move. The strain across is `stretch + tilt[0] (x - x0) +
/// tilt[1] (y - y0)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Ends {
    /// The place `(x0, y0)` the tilts and their moments are about.
    pub about: P2,
    /// `Loaded`: the force that pulls the ends.
    pub stretch: End,
    /// `Loaded`: the sum of the stress across times `x - x0` and `y - y0`.
    pub tilt: [End; 2],
}

impl Ends {
    /// Free ends: no force and no moment.
    pub fn free(about: P2) -> Ends {
        Ends {
            about,
            stretch: End::Loaded(0.0),
            tilt: [End::Loaded(0.0); 2],
        }
    }

    pub(crate) fn all(&self) -> [End; 3] {
        [self.stretch, self.tilt[0], self.tilt[1]]
    }
}

/// One motion of the ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    /// It is this.
    Held(f64),
    /// It follows from this force or moment.
    Loaded(f64),
}

/// What a body is made of.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatBody {
    pub law: FlatLaw,
    /// The strain for each kelvin of [`Warmth`]; 0 without.
    pub expansion: V4,
    /// Only loads by [`FlatLoad::Turning`] and [`FlatLoad::Weight`] need it.
    pub density: Option<f64>,
}

impl FlatBody {
    pub fn new(law: FlatLaw) -> FlatBody {
        FlatBody {
            law,
            expansion: [0.0; 4],
            density: None,
        }
    }
}

/// Where a hold is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum At {
    /// A named line of the mesh.
    Line(String),
    Node(u32),
}

/// Displacements that are given, along `x` and `y`; `None`: free. Where two
/// holds meet the later one counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Hold {
    pub at: At,
    pub moves: [Option<f64>; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub enum FlatLoad {
    /// Force per area on a line.
    Traction { line: String, force: P2 },
    /// Pressure on a line, against the outward normal.
    Pressure { line: String, pressure: f64 },
    /// A force in all, even over the area of a line. On a round body only
    /// along the axis: a force outwards all round has no sum.
    Force { line: String, force: P2 },
    /// A force at a node; on a round body as for `Force`.
    Point { node: u32, force: P2 },
    /// Everything turns with `speed` (radians per time) about the place
    /// `about`, a round body about its axis: `about` is then `[0, 0]`.
    Turning { about: P2, speed: f64 },
    /// Force per mass, as gravity gives it; on a round body only along the
    /// axis.
    Weight(P2),
}

/// Temperatures that stretch the bodies.
#[derive(Clone, Debug, PartialEq)]
pub struct Warmth {
    /// At each node.
    pub nodes: Vec<f64>,
    /// The temperature without stress.
    pub start: f64,
}

/// A slice with all that acts on it.
#[derive(Clone, Debug)]
pub struct FlatCase<'a> {
    pub mesh: &'a FlatMesh,
    pub slice: Slice,
    /// In the numbers of the bodies of the mesh.
    pub bodies: Vec<FlatBody>,
    pub holds: Vec<Hold>,
    pub loads: Vec<FlatLoad>,
    pub warmth: Option<Warmth>,
    /// The strain each body wants to take in every direction, at the six nodes
    /// of each triangle: for bodies that grow in their own ways, so that it
    /// jumps between them. It adds to that of the warmth.
    pub grown: Option<Vec<[f64; 6]>>,
}

impl<'a> FlatCase<'a> {
    pub fn new(mesh: &'a FlatMesh, slice: Slice, bodies: Vec<FlatBody>) -> FlatCase<'a> {
        FlatCase {
            mesh,
            slice,
            bodies,
            holds: Vec::new(),
            loads: Vec::new(),
            warmth: None,
            grown: None,
        }
    }

    /// Holds a named line along `x`, `y` or both at 0.
    pub fn hold(&mut self, line: &str, axes: [bool; 2]) {
        self.holds.push(Hold {
            at: At::Line(line.to_string()),
            moves: axes.map(|on| on.then_some(0.0)),
        });
    }
}
