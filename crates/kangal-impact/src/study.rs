// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an impact is made of. Design: `docs/design/impact.md`.

use crate::bar::{Bar, Meet};
use crate::friction::Sliding;
use crate::rooms::Room;
use crate::vec3::V3;
use crate::wall::Wall;
use kangal_fe::coupling::Glue;
use kangal_fe::nonlinear::Law;
use kangal_field::Mesh;
use kangal_response::Curve;
use std::ops::Range;

/// When an element breaks and is taken out. Its mass stays with its nodes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Failure {
    /// The equivalent plastic strain, mean over the element. The value of a
    /// tensile test holds for one size of element: smaller ones reach it
    /// sooner.
    pub plastic_strain: Option<f64>,
    /// The largest pulling true stress, for brittle materials.
    pub pull: Option<f64>,
    /// The step it allows, as a part of the first step of the study: an
    /// element folded so far holds everything else up.
    pub step: Option<f64>,
}

/// A turning, right-handed about its direction; its length is rad/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spin {
    pub point: V3,
    pub speed: V3,
}

/// A body of elements of any shape, linear or parabolic.
#[derive(Clone, Debug)]
pub struct Body {
    pub name: String,
    pub mesh: Mesh,
    pub law: Law,
    pub density: f64,
    pub failure: Failure,
    /// At the start.
    pub velocity: V3,
    pub spin: Option<Spin>,
    /// The displacement of every node at the start, three values each, such
    /// as that of a static result; empty: none.
    pub displacement: Vec<f64>,
}

impl Body {
    /// At rest, without a limit of failure.
    pub fn new(name: &str, mesh: Mesh, law: Law, density: f64) -> Body {
        Body {
            name: name.into(),
            mesh,
            law,
            density,
            failure: Failure::default(),
            velocity: [0.0; 3],
            spin: None,
            displacement: Vec::new(),
        }
    }

    pub fn moving(mut self, velocity: V3) -> Body {
        self.velocity = velocity;
        self
    }
}

/// A flat rigid floor or wall without end that does not move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor {
    pub point: V3,
    /// Out of the floor, any length.
    pub normal: V3,
    /// Coulomb's coefficient.
    pub friction: f64,
}

/// Faces of two bodies that stay together: the nodes of the first follow the
/// faces of the second they lie on.
#[derive(Clone, Debug, PartialEq)]
pub struct Bond {
    /// The number of a body and element faces of it: element and side.
    pub first: (usize, Vec<(u32, u8)>),
    pub second: (usize, Vec<(u32, u8)>),
    /// Nodes further away than this stay free.
    pub reach: f64,
}

/// Faces of two bodies with glue between them, which lets go where it is led
/// too far: a spring at every node of the first to the face of the second it
/// lies on.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// As of a [`Bond`].
    pub first: (usize, Vec<(u32, u8)>),
    pub second: (usize, Vec<(u32, u8)>),
    /// Nodes further away than this stay free.
    pub reach: f64,
    /// The friction in it is not read: that of the study counts.
    pub glue: Glue,
}

/// Some nodes of a body that a link holds on to; three at least, not all on
/// one line.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkEnd {
    pub body: usize,
    pub nodes: Vec<u32>,
}

/// What a link does.
#[derive(Clone, Debug, PartialEq)]
pub enum LinkLaw {
    /// A spring along the line between its two places, which pulls with
    /// `tension` at the start and turns at both ends.
    Line { stiffness: f64, tension: f64 },
    /// Resists moving along three axes and turning about them, which go along
    /// with the first end. Its two places are the same. A stiffness without
    /// limit stands for something rigid: as stiff as the steps allow.
    Point {
        /// Square to each other, of length 1.
        axes: [V3; 3],
        stiffness: [f64; 6],
    },
}

/// The limits of a link with axes. It breaks when the squares of its shares
/// of them add up to 1; then it lets go while `energy` is spent. An endless
/// limit does not count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinkBreak {
    /// Force along the first axis, when it pulls, and across it.
    pub pull: f64,
    pub across: f64,
    /// Moments across the first axis and about it.
    pub bending: f64,
    pub twisting: f64,
    /// 0: it is gone at once.
    pub energy: f64,
    /// A push along the first axis counts as a pull does.
    pub either_way: bool,
}

impl LinkBreak {
    pub const NEVER: LinkBreak = LinkBreak {
        pull: f64::INFINITY,
        across: f64::INFINITY,
        bending: f64::INFINITY,
        twisting: f64::INFINITY,
        energy: 0.0,
        either_way: false,
    };
}

/// A bolt, a spring or a joint of a mechanism that has no elements.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub from: LinkEnd,
    /// `None`: the ground.
    pub to: Option<LinkEnd>,
    /// The places of both ends on the undeformed bodies.
    pub at: [V3; 2],
    pub law: LinkLaw,
    /// Of a point: it pulls with this along its first axis at the start, as a
    /// tightened bolt does; `None`: with what the start lengthened it by.
    pub tension: Option<f64>,
    /// Of a point; `None`: it holds whatever comes.
    pub breaks: Option<LinkBreak>,
}

/// A node that is fixed to three of another body or wall, or of its own: the rim
/// of a wall that ends on another one, or a wall laid on another. It keeps its
/// place to their triangle, at the way from it that was drawn. Where a side of a
/// wall is fixed at both ends and its triangle stands off, the joint hands on
/// turning too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follow {
    pub node: NodeRef,
    /// The body of the three, their numbers and how they share its mass; that adds
    /// up to 1.
    pub body: usize,
    pub of: [u32; 3],
    pub shares: V3,
}

/// A direction in which a node cannot move freely.
#[derive(Clone, Debug, PartialEq)]
pub struct Hold {
    pub body: usize,
    pub node: u32,
    /// Any length.
    pub direction: V3,
    /// The number of a curve in [`Study::curves`]: its speed along the
    /// direction; `None`: at rest.
    pub speed: Option<usize>,
}

/// A load that changes with a curve over time.
#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    /// Three values for each node of a body, at the value 1 of the curve.
    Forces {
        body: usize,
        values: Vec<f64>,
        curve: usize,
    },
    /// Pushes against element faces, square to them as they are now.
    Pressure {
        body: usize,
        /// Element and side. A triangle of a wall has the sides 0, from which
        /// its corners go round anticlockwise, and 1.
        faces: Vec<(u32, u8)>,
        /// At the value 1 of the curve.
        value: f64,
        curve: usize,
    },
}

/// When the study ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    /// s.
    Time(f64),
    /// When nothing has touched a floor for `after`, once something did; at
    /// `most` in any case.
    Left { most: f64, after: f64 },
}

impl End {
    /// The latest end.
    pub fn most(&self) -> f64 {
        match *self {
            End::Time(t) => t,
            End::Left { most, .. } => most,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub end: End,
    /// A step is this part of the longest stable one.
    pub safety: f64,
    /// Smooths the front of a wave over a few elements: a part linear and a
    /// part quadratic in the speed of compression.
    /// Walls have none.
    pub viscosity: [f64; 2],
    /// Slows every motion by this rate, 1/s: to let something come to rest.
    /// Usually 0.
    pub damping: f64,
    /// Small elements may be made heavier, for longer steps, until a body has
    /// this part of its mass more; 0: none.
    pub added: f64,
    /// Points of the history, evenly over the time.
    pub samples: usize,
    /// Kept states, evenly over the time.
    pub frames: usize,
    /// `None`: as many as pay.
    pub threads: Option<usize>,
}

impl Settings {
    pub fn until(time: f64) -> Settings {
        Settings {
            end: End::Time(time),
            safety: 0.9,
            viscosity: [0.06, 1.2],
            damping: 0.0,
            added: 0.0,
            samples: 200,
            frames: 20,
            threads: None,
        }
    }
}

/// A node of a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeRef {
    pub body: usize,
    pub node: u32,
}

/// Bodies on their way.
#[derive(Clone, Debug)]
pub struct Study {
    pub bodies: Vec<Body>,
    /// Thin bodies. Wherever a body is named by its number they come after
    /// `bodies`: the first wall has the number `bodies.len()`.
    pub walls: Vec<Wall>,
    /// Long thin ones. They come after the walls in the same way.
    pub bars: Vec<Bar>,
    /// Where bars are joined to each other.
    pub meets: Vec<Meet>,
    pub floors: Vec<Floor>,
    /// Coulomb's coefficient between all bodies.
    pub friction: f64,
    /// All friction, also that of the floors, is less while faces slide.
    pub sliding: Option<Sliding>,
    /// The numbers of the bodies that do not bend. Two of them that are bonded
    /// are one body.
    pub rigid: Vec<usize>,
    /// A body touches itself where it folds; else it goes through itself.
    pub itself: bool,
    /// Pairs of bodies that never touch, by their numbers.
    pub apart: Vec<[usize; 2]>,
    pub bonds: Vec<Bond>,
    /// Single nodes that go along with others; one that is held does not.
    pub follows: Vec<Follow>,
    pub layers: Vec<Layer>,
    pub links: Vec<Link>,
    /// Links that are one thing, such as the pieces of a weld: what each
    /// carried is told for the moment when all of the row carried most.
    pub rows: Vec<Range<usize>>,
    pub holds: Vec<Hold>,
    pub loads: Vec<Load>,
    /// Closed rooms full of a gas or a liquid.
    pub rooms: Vec<Room>,
    /// Over time, s. A step ends at every point of them.
    pub curves: Vec<Curve>,
    /// The numbers of those that are ways, mm: a hold with one of them goes that
    /// way, not with that speed.
    pub ways: Vec<usize>,
    /// The way everything falls, an acceleration.
    pub gravity: V3,
    pub settings: Settings,
    /// The nodes whose way the history tells.
    pub watched: Vec<NodeRef>,
}

impl Study {
    pub fn new(bodies: Vec<Body>, settings: Settings) -> Study {
        Study {
            bodies,
            walls: Vec::new(),
            bars: Vec::new(),
            meets: Vec::new(),
            floors: Vec::new(),
            friction: 0.0,
            sliding: None,
            rigid: Vec::new(),
            itself: false,
            apart: Vec::new(),
            bonds: Vec::new(),
            follows: Vec::new(),
            layers: Vec::new(),
            links: Vec::new(),
            rows: Vec::new(),
            holds: Vec::new(),
            loads: Vec::new(),
            rooms: Vec::new(),
            curves: Vec::new(),
            ways: Vec::new(),
            gravity: [0.0; 3],
            settings,
            watched: Vec::new(),
        }
    }

    /// How many nodes a body, a wall or a bar has; 0 for one that is not there.
    pub(crate) fn nodes_of(&self, body: usize) -> usize {
        match body.checked_sub(self.bodies.len()) {
            None => self.bodies[body].mesh.nodes.len(),
            Some(wall) => match wall.checked_sub(self.walls.len()) {
                None => self.walls[wall].points.len(),
                Some(bar) => self.bars.get(bar).map_or(0, |b| b.points.len()),
            },
        }
    }

    /// Holds the chosen directions of the nodes of a set at rest.
    pub fn hold_set(&mut self, body: usize, set: &str, on: [bool; 3]) -> bool {
        let Some(nodes) = self.bodies[body].mesh.node_sets.get(set) else {
            return false;
        };
        for &node in nodes {
            for k in (0..3).filter(|&k| on[k]) {
                let mut direction = [0.0; 3];
                direction[k] = 1.0;
                self.holds.push(Hold {
                    body,
                    node,
                    direction,
                    speed: None,
                });
            }
        }
        true
    }
}

/// Where the computation stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    /// s.
    pub time: f64,
    pub end: f64,
    pub steps: usize,
    /// The present step, s.
    pub step: f64,
}

/// Who follows the computation and may end it; what is done is kept.
pub struct Watch<'a> {
    /// Asked at every point of the history; `false` ends it.
    pub progress: &'a mut dyn FnMut(&Progress) -> bool,
    /// Asked often.
    pub stopped: &'a dyn Fn() -> bool,
}
