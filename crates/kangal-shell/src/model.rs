// SPDX-License-Identifier: AGPL-3.0-or-later
//! A structure of shells, beams and solids: what a caller builds.

use crate::beam::{Bar, Warp};
use crate::element::Element;
use crate::hinge::Hinge;
use crate::layers::Layers;
use crate::parts::Parts;
use crate::quad::quad;
use crate::springs::Spring;
use crate::straight::{Row, Straight, RATE, UNKNOWNS};
use crate::tri::tri;
use glam::DVec3;
use kangal_field::Mesh;
use kangal_linsolve::SolveError;
use std::fmt;

/// The unknowns of a point: displacements, then turns about the axes.
pub const X: usize = 0;
pub const Y: usize = 1;
pub const Z: usize = 2;
pub const TURN_X: usize = 3;
pub const TURN_Y: usize = 4;
pub const TURN_Z: usize = 5;

/// A shell element. Its normal follows from the order of the corners
/// (anticlockwise seen from the top).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shell {
    corners: [u32; 4],
    /// In [`Model::layers`].
    pub layers: usize,
    /// The direction of the material: laid into the surface it is the first
    /// axis of the element, from which the layers count their angles.
    pub along: DVec3,
}

impl Shell {
    pub fn new(corners: &[u32], layers: usize, along: DVec3) -> Result<Shell, ShellError> {
        let corners = match *corners {
            [a, b, c] => [a, b, c, u32::MAX],
            [a, b, c, d] => [a, b, c, d],
            _ => return Err(ShellError::Shape),
        };
        Ok(Shell {
            corners,
            layers,
            along,
        })
    }

    /// The same with the numbers of its points raised.
    pub(crate) fn with_points_from(mut self, first: u32) -> Shell {
        let count = self.corners().len();
        self.corners[..count].iter_mut().for_each(|c| *c += first);
        self
    }

    pub fn corners(&self) -> &[u32] {
        let three = self.corners[3] == u32::MAX;
        &self.corners[..if three { 3 } else { 4 }]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    pub ends: [u32; 2],
    /// In [`Model::bars`].
    pub bar: usize,
    /// The direction of the section's height `z`.
    pub up: DVec3,
    /// The centroid from the line of the ends, along the section's `y`, `z`.
    pub offset: [f64; 2],
    /// What both ends do to the warping of the section.
    pub warp: [Warp; 2],
}

/// A body of tetrahedra (block 0 of the mesh, linear or parabolic).
#[derive(Clone, Debug)]
pub struct Solid {
    pub mesh: Mesh,
    pub material: kangal_fe::Material,
    pub density: f64,
    /// The strain that heat gives it in every direction when nothing holds it. It
    /// acts through [`Load::Free`].
    pub free: f64,
}

/// A point of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Place {
    /// Of [`Model::points`], with displacement and turn.
    Point(u32),
    /// A node of a solid, with displacement only.
    Solid { body: u32, node: u32 },
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Place::Point(n) => write!(f, "point {n}"),
            Place::Solid { body, node } => write!(f, "node {node} of solid {body}"),
        }
    }
}

/// What ties points to others.
#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    /// The place moves as if it were fixed to the points of the list, each with
    /// its share (the sum is 1): stiff.
    Follow { place: Place, of: Vec<(u32, f64)> },
    /// The point moves with the mean of the places: it passes its forces to
    /// them and does not stiffen them.
    Mean { point: u32, of: Vec<(Place, f64)> },
}

/// An unknown with a value it is held at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    pub place: Place,
    /// One of [`X`] to [`TURN_Z`].
    pub unknown: usize,
    pub value: f64,
}

/// A displacement or a turn held along a direction of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rail {
    pub place: Place,
    /// The turn about the direction, not the displacement along it.
    pub turn: bool,
    pub direction: DVec3,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    Force {
        place: Place,
        force: DVec3,
        /// Zero for the node of a solid.
        moment: DVec3,
    },
    /// Pressure on the lower side of a shell element: along its normal.
    Pressure { shell: usize, pressure: f64 },
    /// Force per area of a shell element.
    OnShell { shell: usize, force: DVec3 },
    /// Force per length on a side of a shell element, from one of its corners
    /// to the next one; it goes evenly from the first value to the second. More
    /// than the forces at the corners: the sides of elements with three corners
    /// bow, and an even pull along them asks for moments too.
    OnEdge {
        shell: usize,
        ends: [u32; 2],
        force: [DVec3; 2],
    },
    /// Force per length of a beam, through its centroids.
    OnBeam { beam: usize, force: DVec3 },
    /// Every mass pulled with this acceleration.
    Gravity(DVec3),
    /// The free strains of the layers of all shells, of all bars and of all
    /// solids, times this.
    Free(f64),
}

#[derive(Clone, Debug, Default)]
pub struct Model {
    pub points: Vec<DVec3>,
    pub layers: Vec<Layers>,
    pub shells: Vec<Shell>,
    pub bars: Vec<Bar>,
    pub beams: Vec<Beam>,
    pub solids: Vec<Solid>,
    pub links: Vec<Link>,
    pub hinges: Vec<Hinge>,
    pub holds: Vec<Hold>,
    pub rails: Vec<Rail>,
    pub springs: Vec<Spring>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ShellError {
    /// An element without area, or folded; with its number when it is known.
    Shape,
    BadShell(usize),
    BadBeam(usize),
    BadSolid(usize),
    Material,
    /// The sizes of a profile do not make a section.
    Section,
    /// A number of a point, element, material or body that is not there.
    Reference(&'static str),
    /// A place is held or tied twice, or ties run in a circle.
    TiedTwice(Place),
    /// The places a point moves with lie in one line, so its turn is open.
    MeanTurn(u32),
    /// Loads on something nothing carries.
    Loose(Place),
    /// The structure can move without resistance.
    NotHeld,
    /// No place is near enough to be joined.
    NothingNear,
    /// Nothing to solve.
    Empty,
    Solve(SolveError),
}

impl fmt::Display for ShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShellError::Shape => write!(f, "an element has no area or is folded"),
            ShellError::BadShell(n) => write!(f, "shell element {n} has no area or is folded"),
            ShellError::BadBeam(n) => write!(f, "beam {n} has no length"),
            ShellError::BadSolid(n) => write!(f, "solid {n} has a bad element"),
            ShellError::Material => write!(f, "a layer needs a thickness and a stiff material"),
            ShellError::Section => write!(f, "the sizes of the profile do not fit together"),
            ShellError::Reference(what) => write!(f, "a {what} that is named is not there"),
            ShellError::TiedTwice(p) => write!(f, "{p} is tied or held twice"),
            ShellError::MeanTurn(p) => {
                write!(f, "the places point {p} moves with lie in one line")
            }
            ShellError::Loose(p) => write!(f, "a load acts on {p}, which nothing carries"),
            ShellError::NotHeld => write!(f, "the structure is not held: it can move freely"),
            ShellError::NothingNear => write!(f, "nothing lies near enough to be joined"),
            ShellError::Empty => write!(f, "there is nothing to solve"),
            ShellError::Solve(e) => write!(f, "the equations were not solved: {e}"),
        }
    }
}

impl std::error::Error for ShellError {}

impl From<SolveError> for ShellError {
    fn from(e: SolveError) -> Self {
        match e {
            SolveError::NotPositiveDefinite | SolveError::BadDiagonal => ShellError::NotHeld,
            e => ShellError::Solve(e),
        }
    }
}

impl Model {
    /// How many unknowns the whole model has: six for each point, three for each
    /// node of the solids, then the rate of twist at both ends of each beam.
    pub fn unknowns(&self) -> usize {
        self.first_rate() + 2 * self.beams.len()
    }

    /// The first rate of twist.
    pub(crate) fn first_rate(&self) -> usize {
        let nodes: usize = self.solids.iter().map(|s| s.mesh.nodes.len()).sum();
        6 * self.points.len() + 3 * nodes
    }

    /// What the values of the whole model are for a beam.
    pub(crate) fn of_beam(&self, n: usize, values: &[f64]) -> Row {
        let mut out = [0.0; UNKNOWNS];
        for (own, end) in out.chunks_exact_mut(6).zip(self.beams[n].ends) {
            own.copy_from_slice(&values[6 * end as usize..6 * end as usize + 6]);
        }
        let first = self.first_rate() + 2 * n;
        out[RATE..].copy_from_slice(&values[first..first + 2]);
        out
    }

    /// Holds unknowns of a point at zero.
    pub fn hold(&mut self, point: u32, unknowns: &[usize]) {
        for &unknown in unknowns {
            self.holds.push(Hold {
                place: Place::Point(point),
                unknown,
                value: 0.0,
            });
        }
    }

    /// Holds unknowns of all points where `at` says so.
    pub fn hold_where(&mut self, at: impl Fn(DVec3) -> bool, unknowns: &[usize]) {
        for n in 0..self.points.len() {
            if at(self.points[n]) {
                self.hold(n as u32, unknowns);
            }
        }
    }

    pub(crate) fn element(&self, n: usize, parts: &Parts) -> Result<Element, ShellError> {
        let shell = &self.shells[n];
        let corners = shell.corners();
        let mut x = [DVec3::ZERO; 4];
        for (x, c) in x.iter_mut().zip(corners) {
            let point = self.points.get(*c as usize);
            *x = *point.ok_or(ShellError::Reference("point"))?;
        }
        let c = parts.stiffness.get(shell.layers);
        let c = c.ok_or(ShellError::Reference("set of layers"))?;
        let made = match corners.len() {
            3 => tri(&x[..3], shell.along, c, parts.leads[n]),
            _ => quad(&x, shell.along, c),
        };
        made.map_err(|_| ShellError::BadShell(n))
    }

    pub(crate) fn straight(&self, n: usize) -> Result<(Straight, &Bar), ShellError> {
        let beam = &self.beams[n];
        let point = |p: u32| {
            let own = self.points.get(p as usize).copied();
            own.ok_or(ShellError::Reference("point"))
        };
        let bar = self.bars.get(beam.bar);
        let bar = bar.ok_or(ShellError::Reference("bar"))?;
        let ends = [point(beam.ends[0])?, point(beam.ends[1])?];
        let own = Straight::new(ends, beam.up, beam.offset, bar);
        Ok((own.map_err(|_| ShellError::BadBeam(n))?, bar))
    }

    /// Where a place is.
    pub fn at(&self, place: Place) -> Result<DVec3, ShellError> {
        match place {
            Place::Point(p) => self.points.get(p as usize).copied(),
            Place::Solid { body, node } => self
                .solids
                .get(body as usize)
                .and_then(|s| s.mesh.nodes.get(node as usize))
                .map(|x| DVec3::from_array(*x)),
        }
        .ok_or(ShellError::Reference("place"))
    }
}
