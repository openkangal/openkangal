// SPDX-License-Identifier: AGPL-3.0-or-later
//! Assembly constraints (docs/design/assembly.md "Constraints"): what a
//! product stores (kind, the elements by component and stable name, the
//! value), the geometry those elements stand for, and the 3D solve that
//! Update runs (kangal_solve::rigid).
//!
//! The unknowns are the placements of the components at the top of the
//! product (a sub-product is rigid); a component held by an active Fix (on
//! it or on one below it) does not move. An element is found again by its
//! name in what the view shows of its component: a name that no longer
//! resolves makes the constraint broken, never another element.

use crate::asm_datum::ElementName;
use crate::asm_flexible::{grounded, inner_of, AsBuilt};
use crate::asm_limits::{self, Tangent};
pub use crate::asm_relations::{measure, suits, suits_as};
use crate::asm_relations::{planar, relations};
use crate::build::Shape;
use crate::command::SelItem;
use crate::naming::SubRef;
use crate::product::{component_of, part_of, ComponentId, Product};
use glam::{DMat3, DVec3};
use kangal_kernel::curve::Curve;
use kangal_kernel::surface::Surface;
use kangal_kernel::transform::Transform;
use kangal_solve::rigid::{Pose, Relation, Rigid, RigidOptions};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The id of a constraint: from the product's `next_id`, as components.
pub type ConstraintId = u64;

/// How two planes face each other (the constraint's Orientation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Orientation {
    /// Whichever is nearer when Update solves.
    #[default]
    Undefined,
    Same,
    Opposite,
}

impl Orientation {
    pub const KEYS: &'static [&'static str] = &[
        "asm_orient_undefined",
        "asm_orient_same",
        "asm_orient_opposite",
    ];

    pub fn sign(self) -> Option<f64> {
        match self {
            Orientation::Undefined => None,
            Orientation::Same => Some(1.0),
            Orientation::Opposite => Some(-1.0),
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Orientation {
        match i {
            1 => Orientation::Same,
            2 => Orientation::Opposite,
            _ => Orientation::Undefined,
        }
    }
}

/// The sub-modes of Angle Constraint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AngleMode {
    #[default]
    Angle,
    Parallel,
    Perpendicular,
    /// About an axis (a third element), signed (a planar angle).
    Planar,
}

impl AngleMode {
    pub const KEYS: &'static [&'static str] = &[
        "asm_angle_angle",
        "asm_angle_parallel",
        "asm_angle_perpendicular",
        "asm_angle_planar",
    ];

    /// Does the mode take a value?
    pub fn valued(self) -> bool {
        matches!(self, AngleMode::Angle | AngleMode::Planar)
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> AngleMode {
        match i {
            1 => AngleMode::Parallel,
            2 => AngleMode::Perpendicular,
            3 => AngleMode::Planar,
            _ => AngleMode::Angle,
        }
    }
}

/// What a constraint asks.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ConstraintKind {
    /// Axis / axis, plane / plane, point / point, point / line, line /
    /// plane: the elements coincide.
    Coincidence {
        #[serde(default)]
        orientation: Orientation,
    },
    /// Plane / plane (facing each other), cylinder / plane (tangent),
    /// sphere / plane, cylinder / cylinder of equal radius.
    Contact,
    /// Plane / plane or point / plane at a signed distance, mm.
    Offset {
        distance: f64,
        #[serde(default)]
        orientation: Orientation,
    },
    /// Between the normals of planes or the directions of lines: an angle
    /// (radians), parallel or perpendicular.
    Angle {
        #[serde(default)]
        mode: AngleMode,
        #[serde(default)]
        angle: f64,
        /// The angular sector (0 to 3): which of the four regions the
        /// elements make `angle` is measured in. The same geometry shows as
        /// a, a + 180, 180 - a and 360 - a degrees (see [`geometric`]).
        #[serde(default, skip_serializing_if = "is_zero")]
        sector: u8,
    },
    /// An element of one component lies halfway between two planar faces of
    /// another (docs/design/quick-joining.md). Its elements: the first one,
    /// the two faces, and if the first component gives a middle too, the
    /// other face of that one.
    Middle {
        #[serde(default)]
        orientation: Orientation,
    },
    /// An axis system on an axis system: nothing is left free.
    Frame,
    /// The component keeps its place. With `at` (Fix in space, the
    /// default), the placement in the product's
    /// frame it had when fixed: a move may take it away, and the next
    /// Update puts it back there. Without (relative), it stays wherever it
    /// is and the others follow.
    Fix {
        component: ComponentId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<crate::product::Placement>,
    },
    /// Fix Together: the components of [`Constraint::members`] keep the places
    /// they had relative to each other when the constraint was made, and move
    /// as one.
    FixTogether,
}

impl ConstraintKind {
    /// The base of its name (`Coincidence.1`).
    pub fn name(&self) -> &'static str {
        match self {
            ConstraintKind::Coincidence { .. } => "Coincidence",
            ConstraintKind::Contact => "Contact",
            ConstraintKind::Offset { .. } => "Offset",
            ConstraintKind::Angle { .. } => "Angle",
            ConstraintKind::Middle { .. } => "Middle",
            ConstraintKind::Frame => "Frame",
            ConstraintKind::Fix { .. } => "Fix",
            ConstraintKind::FixTogether => "Fix Together",
        }
    }

    /// The command that makes it (and names its icon).
    pub fn command(&self) -> &'static str {
        match self {
            ConstraintKind::Coincidence { .. } => "asm_coincidence",
            ConstraintKind::Contact => "asm_contact",
            ConstraintKind::Offset { .. } => "asm_offset",
            ConstraintKind::Angle { .. } => "asm_angle",
            ConstraintKind::Middle { .. } => "asm_middle",
            ConstraintKind::Frame => "asm_frame",
            ConstraintKind::Fix { .. } => "asm_fix",
            ConstraintKind::FixTogether => "asm_fix_together",
        }
    }

    /// How many elements it takes.
    pub fn elements(&self) -> usize {
        match self {
            ConstraintKind::Fix { .. } | ConstraintKind::FixTogether => 0,
            ConstraintKind::Angle {
                mode: AngleMode::Planar,
                ..
            } => 3,
            ConstraintKind::Middle { .. } => 3,
            _ => 2,
        }
    }

    /// Can it stand on `n` elements?
    pub fn takes(&self, n: usize) -> bool {
        n == self.elements() || (n == 4 && matches!(self, ConstraintKind::Middle { .. }))
    }
}

/// An element of a component: the component of the product (the one the
/// view shows it under), which of its parts when it is a sub-product
/// document, and the element's stable name in that part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ElementRef {
    pub component: ComponentId,
    /// The component ids that lead from the document of `component` down
    /// to the part: which of two instances of one part
    /// in a sub-product it is, whatever their order. Empty for a component
    /// that is a part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<ComponentId>,
    pub name: ElementName,
}

/// An assembly constraint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Constraint {
    pub id: ConstraintId,
    /// `Coincidence.1`, unique in the product.
    pub name: String,
    pub kind: ConstraintKind,
    /// The two elements (none for Fix).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<ElementRef>,
    /// A deactivated constraint is kept but not applied.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub active: bool,
    /// The sub-product (a component of the product's own) it belongs to:
    /// the product that was active when it was made. It moves the
    /// components just below that one. `None`: the product at the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<ComponentId>,
    /// The components a Fix Together holds together, each with where it was (in
    /// the frame of the product at the top) when it was made or last edited.
    /// Empty for the other kinds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Member>,
    /// Offset, Angle: the least and greatest value it lets the elements have,
    /// in place of the one value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<[f64; 2]>,
    /// Contact: round faces touch along a line, outside or inside each other.
    /// Absent: they fit into each other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tangent: Option<Tangent>,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// A component of a Fix Together and its placement when it was made: the
/// places of the members relative to each other are what it keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub component: ComponentId,
    pub at: crate::product::Placement,
}

fn yes() -> bool {
    true
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

/// The angle of sector 0 a value shown in `sector` stands for (radians):
/// sector 1 shows it plus a half turn, sector 2 a half turn less it,
/// sector 3 a full turn less it.
pub fn geometric(shown: f64, sector: u8) -> f64 {
    use std::f64::consts::PI;
    match sector {
        1 => shown - PI,
        2 => PI - shown,
        3 => 2.0 * PI - shown,
        _ => shown,
    }
}

/// The value `sector` shows for the angle `theta` of sector 0.
pub fn shown_in(theta: f64, sector: u8) -> f64 {
    use std::f64::consts::PI;
    match sector {
        1 => theta + PI,
        2 => PI - theta,
        3 => 2.0 * PI - theta,
        _ => theta,
    }
}

/// The keys of the four sectors, for the dialog.
pub const SECTOR_KEYS: &[&str] = &[
    "asm_sector_0",
    "asm_sector_1",
    "asm_sector_2",
    "asm_sector_3",
];

fn is_true(b: &bool) -> bool {
    *b
}

impl Constraint {
    /// The components it involves.
    pub fn components(&self) -> Vec<ComponentId> {
        match self.kind {
            ConstraintKind::Fix { component, .. } => vec![component],
            ConstraintKind::FixTogether => self.members.iter().map(|m| m.component).collect(),
            _ => self.elements.iter().map(|e| e.component).collect(),
        }
    }

    /// Its value, if it has one the user edits (mm or radians).
    pub fn value(&self) -> Option<f64> {
        match self.kind {
            ConstraintKind::Offset { distance, .. } => Some(distance),
            ConstraintKind::Angle { mode, angle, .. } if mode.valued() => Some(angle),
            _ => None,
        }
    }

    /// Its value as a parameter: the path (`Offset`,
    /// `Angle`, e.g. `Constraints\Offset.1\Offset`), the kind and the
    /// value. `None` for a constraint without a value.
    pub fn param(&self) -> Option<(&'static str, crate::params::ParamKind, f64)> {
        use crate::params::ParamKind;
        match self.kind {
            ConstraintKind::Offset { distance, .. } => {
                Some((PARAM_OFFSET, ParamKind::Length, distance))
            }
            ConstraintKind::Angle { mode, angle, .. } if mode.valued() => {
                Some((PARAM_ANGLE, ParamKind::Angle, angle))
            }
            _ => None,
        }
    }

    /// Writes the value at `path` (see [`Self::param`]); false when the
    /// constraint has no such value.
    pub fn set_param(&mut self, path: &str, v: f64) -> bool {
        match &mut self.kind {
            ConstraintKind::Offset { distance, .. } if path == PARAM_OFFSET => *distance = v,
            ConstraintKind::Angle { mode, angle, .. } if mode.valued() && path == PARAM_ANGLE => {
                *angle = v
            }
            _ => return false,
        }
        true
    }
}

/// The parameter path of an Offset constraint's distance.
pub const PARAM_OFFSET: &str = "Offset";
/// The parameter path of an Angle constraint's angle.
pub const PARAM_ANGLE: &str = "Angle";

// ---- geometry ----------------------------------------------------------------------------

/// What an element stands for in space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Element {
    Point(DVec3),
    /// A straight edge or the axis of a circle.
    Line {
        origin: DVec3,
        dir: DVec3,
    },
    /// A planar face; the normal points out of the material.
    Plane {
        origin: DVec3,
        normal: DVec3,
    },
    Cylinder {
        origin: DVec3,
        dir: DVec3,
        radius: f64,
    },
    Sphere {
        center: DVec3,
        radius: f64,
    },
    /// A conical face: its tip, the way it opens, and between which
    /// distances from the tip the face lies.
    Cone {
        tip: DVec3,
        dir: DVec3,
        half_angle: f64,
        reach: [f64; 2],
    },
    /// An axis system of a part, or its origin.
    Frame {
        origin: DVec3,
        x: DVec3,
        z: DVec3,
    },
}

impl Element {
    #[doc(hidden)]
    pub fn moved(&self, t: &Transform) -> Element {
        match *self {
            Element::Point(p) => Element::Point(t.point(p)),
            Element::Line { origin, dir } => Element::Line {
                origin: t.point(origin),
                dir: t.direction(dir),
            },
            Element::Plane { origin, normal } => Element::Plane {
                origin: t.point(origin),
                normal: t.direction(normal),
            },
            Element::Cylinder {
                origin,
                dir,
                radius,
            } => Element::Cylinder {
                origin: t.point(origin),
                dir: t.direction(dir),
                radius,
            },
            Element::Sphere { center, radius } => Element::Sphere {
                center: t.point(center),
                radius,
            },
            Element::Cone {
                tip,
                dir,
                half_angle,
                reach,
            } => Element::Cone {
                tip: t.point(tip),
                dir: t.direction(dir),
                half_angle,
                reach,
            },
            Element::Frame { origin, x, z } => Element::Frame {
                origin: t.point(origin),
                x: t.direction(x),
                z: t.direction(z),
            },
        }
    }

    /// The axis of a straight edge, a circle or a round face.
    pub fn axis(&self) -> Option<(DVec3, DVec3)> {
        match *self {
            Element::Line { origin, dir } | Element::Cylinder { origin, dir, .. } => {
                Some((origin, dir))
            }
            Element::Cone { tip, dir, .. } => Some((tip, dir)),
            _ => None,
        }
    }

    /// A cone as its axis; the others as they are.
    pub(crate) fn no_cone(self) -> Element {
        match self {
            Element::Cone { tip, dir, .. } => Element::Line { origin: tip, dir },
            e => e,
        }
    }

    /// As coincidence sees it: a round face is its axis, a sphere its centre.
    pub(crate) fn simple(self) -> Element {
        match self.no_cone() {
            Element::Cylinder { origin, dir, .. } => Element::Line { origin, dir },
            Element::Sphere { center, .. } => Element::Point(center),
            e => e,
        }
    }

    /// The direction an angle measures: a plane's normal, a line's or
    /// axis's direction.
    pub fn direction(&self) -> Option<DVec3> {
        match *self {
            Element::Plane { normal, .. } => Some(normal),
            Element::Line { dir, .. }
            | Element::Cylinder { dir, .. }
            | Element::Cone { dir, .. } => Some(dir),
            _ => None,
        }
    }
}

/// The element of solid `shape` at `sub`, in the shape's space.
pub fn element_of_sub(shape: &Shape, sub: SubRef) -> Option<Element> {
    let solid = &shape.solid;
    match sub {
        SubRef::Vertex(v) => solid.vertices.get(v).map(|&p| Element::Point(p)),
        SubRef::Edge(e) => {
            let e = solid.edges.get(e)?;
            match &e.curve {
                Curve::Line(_) => {
                    let (a, b) = (e.eval(e.t0), e.eval(e.t1));
                    Some(Element::Line {
                        origin: a,
                        dir: (b - a).try_normalize()?,
                    })
                }
                Curve::Circle(c) => Some(Element::Line {
                    origin: c.center,
                    dir: c.normal().try_normalize()?,
                }),
                _ => None,
            }
        }
        SubRef::Face(f) => {
            let face = solid.faces.get(f)?;
            match face.surface {
                Surface::Plane(_) => face.plane().map(|p| Element::Plane {
                    origin: p.origin,
                    normal: p.normal(),
                }),
                Surface::Cylinder(c) => Some(Element::Cylinder {
                    origin: c.frame.origin,
                    dir: c.frame.z,
                    radius: c.radius,
                }),
                Surface::Cone(c) => {
                    let mesh = shape.mesh.lent();
                    let own = mesh.tris.iter().filter(|t| t.face as usize == f);
                    crate::asm_seats::cone(&c, own.flat_map(|t| t.p))
                }
                Surface::Sphere(s) => Some(Element::Sphere {
                    center: s.frame.origin,
                    radius: s.radius,
                }),
                _ => None,
            }
        }
    }
}

/// Whether vertex `v` of `shape` is a point of the design: a corner where edges
/// end, or a lone point. The vertex where a full circle (or another closed
/// edge) starts is not: its place on the curve is where the kernel began it
/// (the seam of the cylinder behind it), not a place the user made. In a
/// zoomed-out view such a vertex lies within the vertex pick radius of the
/// whole small circle, so a click meant for a hole's edge took it, and a
/// Coincidence put the axis through the rim, a radius off the hole's axis. The
/// pick passes on to the edge.
#[doc(hidden)]
pub fn is_corner(shape: &Shape, v: usize) -> bool {
    let mut touching = shape
        .solid
        .edges
        .iter()
        .filter(|e| !e.seam && (e.start == v || e.end == v))
        .peekable();
    touching.peek().is_none() || !touching.all(|e| e.is_closed())
}

/// A pick in the view as a constraint element: its reference and geometry.
/// A vertex that is no corner ([`is_corner`]) is not one.
pub fn element_of_item(
    p: &Product,
    shapes: &[Shape],
    paths: &crate::asm_flexible::Paths,
    item: &SelItem,
) -> Option<(ElementRef, Element)> {
    let SelItem::Sub { feature, name } = item else {
        return None;
    };
    // A constraint row, the product or a context shape is no element of a
    // component, though its low bits may be a component's id (review R10).
    crate::product::component_at(p, *feature)?;
    let component = component_of(*feature);
    let shape = shapes.iter().find(|s| s.feature == *feature)?;
    let sub = shape.resolve(name).ok()?;
    if let SubRef::Vertex(v) = sub {
        if !is_corner(shape, v) {
            return None;
        }
    }
    let element = element_of_sub(shape, sub)?;
    Some((
        ElementRef {
            component,
            path: paths.path(part_of(*feature)).to_vec(),
            name: name.clone().into(),
        },
        element,
    ))
}

// ---- the solve ---------------------------------------------------------------------------

pub fn v3(v: DVec3) -> [f64; 3] {
    v.to_array()
}

pub(crate) fn pose_of(t: &Transform) -> Pose {
    let m = t.rot;
    Pose {
        rot: [
            [m.x_axis.x, m.y_axis.x, m.z_axis.x],
            [m.x_axis.y, m.y_axis.y, m.z_axis.y],
            [m.x_axis.z, m.y_axis.z, m.z_axis.z],
        ],
        t: v3(t.translation),
    }
}

pub(crate) fn transform_of(p: &Pose) -> Transform {
    let r = p.rot;
    Transform {
        rot: DMat3::from_cols(
            DVec3::new(r[0][0], r[1][0], r[2][0]),
            DVec3::new(r[0][1], r[1][1], r[2][1]),
            DVec3::new(r[0][2], r[1][2], r[2][2]),
        ),
        translation: DVec3::from_array(p.t),
    }
}

/// How a constraint stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// It holds.
    Satisfied,
    /// It does not hold yet: Update applies it.
    NotSatisfied,
    /// Update could not make it hold with the others (over-constrained).
    Conflicting,
    /// One of its elements is gone or does not suit it: the i18n key of why.
    Broken(&'static str),
    /// Deactivated.
    Inactive,
}

impl State {
    pub fn key(&self) -> &'static str {
        match self {
            State::Satisfied => "satisfied",
            State::NotSatisfied => "not_satisfied",
            State::Conflicting => "conflicting",
            State::Broken(_) => "broken",
            State::Inactive => "inactive",
        }
    }
}

/// The constraints of a product as the view stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub states: Vec<(ConstraintId, State)>,
    /// The freedom of each component at the top (fixed ones 0).
    pub dof: Vec<(ComponentId, usize)>,
    /// Some active constraint does not hold.
    pub needs_update: bool,
    /// The residual of each constraint the solver weighs: the norm of what
    /// its equations miss by (mm for places, the sine or cosine for
    /// directions).
    pub residuals: Vec<(ConstraintId, f64)>,
    /// How the rows and twins stand (asm_follow/): not satisfied where Update
    /// has something to place, make or take away.
    pub features: Vec<(crate::asm_follow::RowId, State)>,
}

impl Status {
    pub fn state(&self, id: ConstraintId) -> Option<&State> {
        self.states.iter().find(|(c, _)| *c == id).map(|(_, s)| s)
    }

    pub fn dof(&self, c: ComponentId) -> Option<usize> {
        self.dof.iter().find(|(k, _)| *k == c).map(|(_, d)| *d)
    }

    pub fn residual(&self, id: ConstraintId) -> Option<f64> {
        self.residuals
            .iter()
            .find(|(c, _)| *c == id)
            .map(|(_, r)| *r)
    }
}

/// The solver's model of a product.
pub struct Model {
    pub rigid: Rigid,
    /// The component of each body.
    pub bodies: Vec<ComponentId>,
    /// The constraints that gave relations (their tags index this).
    pub tagged: Vec<ConstraintId>,
    /// Those that did not: inactive, Fix, broken.
    pub states: Vec<(ConstraintId, State)>,
    /// Whether each body is the first pick of a constraint applied (that
    /// body is the one moved).
    first: Vec<bool>,
    /// The constraints with limits, with their elements: whether each
    /// holds is seen again once the bodies moved (asm_limits.rs).
    pub(crate) limited: Vec<asm_limits::Limited>,
}

/// What the dialog of a constraint does once it made one (the
/// constraint creation modes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Creation {
    /// It closes.
    #[default]
    Default,
    /// The second element is the first of the next constraint.
    Chain,
    /// The first element stays the first of the next constraint.
    Stack,
}

impl Creation {
    pub const KEYS: &'static [&'static str] = &[
        "asm_creation_default",
        "asm_creation_chain",
        "asm_creation_stack",
    ];

    pub fn from_index(k: usize) -> Creation {
        [Creation::Default, Creation::Chain, Creation::Stack][k.min(2)]
    }
}

const SATISFIED: f64 = 1e-6;

pub fn options() -> RigidOptions {
    RigidOptions {
        tolerance: 1e-10,
        max_iterations: 200,
        length: 100.0,
    }
}

/// The model of the constraints of product `owner` (the product at the
/// top for `None`, else a sub-product of `p`'s own) at the placements of
/// `p` now, from the view `built`. Its bodies are the components just
/// below `owner`: a sub-product among them moves as one, a flexible one
/// through its own components (asm_flexible.rs), held to each other by the
/// constraints of its document.
fn model(p: &Product, built: &AsBuilt, owner: Option<ComponentId>) -> Model {
    model_of(p, built, owner, &|_| true)
}

/// [`model`] with the constraints with limits free, but those of `held` at
/// the value given.
fn model_at(
    p: &Product,
    built: &AsBuilt,
    owner: Option<ComponentId>,
    held: &[(ConstraintId, f64)],
) -> Model {
    model_with(p, built, owner, &|_| true, Some(held))
}

/// [`model`] with only the constraints of `owner` that `taken` says (a
/// mechanism's joints, kinematics/).
pub(crate) fn model_of(
    p: &Product,
    built: &AsBuilt,
    owner: Option<ComponentId>,
    taken: &dyn Fn(&Constraint) -> bool,
) -> Model {
    model_with(p, built, owner, taken, None)
}

fn model_with(
    p: &Product,
    built: &AsBuilt,
    owner: Option<ComponentId>,
    taken: &dyn Fn(&Constraint) -> bool,
    held: Option<&[(ConstraintId, f64)]>,
) -> Model {
    let mut rigid = Rigid::new();
    let all = p.bodies(owner);
    // The copies of a row are one body with their original.
    let copy = |c: &ComponentId| {
        let leader = p.leader(*c);
        leader != *c && all.contains(&leader)
    };
    let bodies: Vec<ComponentId> = all.iter().copied().filter(|c| !copy(c)).collect();
    for &c in &bodies {
        let pose = p.world(c).unwrap_or_default();
        let fixed = match inner_of(c) {
            // Of a held flexible instance, what its document keeps in place.
            Some((holder, child)) => {
                p.fixed_in(owner, holder)
                    && built
                        .inner
                        .get(&holder)
                        .is_some_and(|d| grounded(d).contains(&child))
            }
            // An image stands where its original puts it; an original is as
            // fixed as its copies.
            None => {
                let copies = all.iter().filter(|k| copy(k) && p.leader(**k) == c);
                p.fixed_in(owner, c)
                    || p.is_image(c)
                    || copies.copied().any(|k| p.fixed_in(owner, k))
            }
        };
        rigid.body(pose_of(&pose), fixed);
    }
    let body_of = |c: ComponentId| crate::asm_sides::body_of(p, owner, &bodies, c);
    let mut asked: Vec<Constraint> = p
        .constraints
        .iter()
        .filter(|k| k.owner == owner && taken(k))
        .cloned()
        .collect();
    let mut holders: Vec<ComponentId> = bodies
        .iter()
        .filter_map(|&b| inner_of(b).map(|(h, _)| h))
        .collect();
    holders.dedup();
    for h in holders {
        asked.extend(built.inner_constraints(p, h));
    }
    let mut tagged = Vec::new();
    let mut states = Vec::new();
    let mut first = vec![false; bodies.len()];
    let mut limited = Vec::new();
    for k in &asked {
        if !k.active || p.rests(k) {
            states.push((k.id, State::Inactive));
            continue;
        }
        if let ConstraintKind::Fix { component, .. } = k.kind {
            // A Fix in space moved away waits for Update to put it back.
            let state = if p.fix_moved(component).is_some() {
                State::NotSatisfied
            } else {
                State::Satisfied
            };
            states.push((k.id, state));
            continue;
        }
        if k.kind == ConstraintKind::FixTogether {
            match weld(p, k, &bodies, &body_of) {
                Some(list) => {
                    let tag = tagged.len() as u32;
                    tagged.push(k.id);
                    for r in list {
                        rigid.relate(r, tag);
                    }
                }
                None => states.push((k.id, State::Broken("asm_broken_member"))),
            }
            continue;
        }
        let mut sides = Vec::new();
        for e in &k.elements {
            let side = crate::asm_sides::Side::of(p, built, owner, &bodies, e);
            let Some((side, world)) = side.zip(built.element(e)) else {
                break;
            };
            sides.push((side.body, world.moved(&side.to_body)));
        }
        if !k.kind.takes(sides.len()) {
            let rests = k.elements.iter().any(|e| built.switched_off(e));
            let why = State::Broken("asm_broken_element");
            states.push((k.id, if rests { State::Inactive } else { why }));
            continue;
        }
        if matches!(k.kind, ConstraintKind::Middle { .. }) {
            match crate::asm_seats::middle_sides(&sides) {
                Ok(two) => sides = two,
                Err(key) => {
                    states.push((k.id, State::Broken(key)));
                    continue;
                }
            }
        }
        if sides[0].0 == sides[1].0 {
            states.push((k.id, State::Broken("err_asm_same_component")));
            continue;
        }
        // Between its limits the value is free; past one it is that one.
        let mut kind = k.kind;
        let mut free = false;
        if let Some(limits) = k.limits {
            let l = asm_limits::Limited {
                id: k.id,
                kind,
                limits,
                sides: sides.clone(),
            };
            let at = match held {
                Some(held) => held.iter().find(|(id, _)| *id == k.id).map(|(_, v)| *v),
                None => l.past(&|b| p.world(bodies[b])),
            };
            match at {
                Some(v) => kind = asm_limits::with_value(kind, v),
                None => free = true,
            }
            limited.push(l);
        }
        let made = relations(
            &kind, k.tangent, sides[0].0, sides[0].1, sides[1].0, sides[1].1,
        )
        .and_then(|list| match sides.get(2) {
            Some(&(body, axis)) => planar(&kind, sides[0], sides[1], (body, axis)),
            None => Ok(list),
        })
        .map(|list| {
            if free {
                asm_limits::without_value(list)
            } else {
                list
            }
        });
        match made {
            Ok(list) => {
                let tag = tagged.len() as u32;
                tagged.push(k.id);
                first[sides[0].0] = true;
                for r in list {
                    rigid.relate(r, tag);
                }
            }
            Err(key) => states.push((k.id, State::Broken(key))),
        }
    }
    Model {
        rigid,
        bodies,
        tagged,
        states,
        first,
        limited,
    }
}

/// The relations of a Fix Together: every member's body welded to the
/// first member's at the places the members had when it was made (three
/// points each, the redundancy is harmless to the solver). `None`: a
/// member is gone or outside the product it belongs to.
fn weld(
    p: &Product,
    k: &Constraint,
    bodies: &[ComponentId],
    body_of: &dyn Fn(ComponentId) -> Option<usize>,
) -> Option<Vec<Relation>> {
    if k.members.len() < 2 {
        return None;
    }
    // A point q of the space the members were placed in when the
    // constraint was made, in the coordinates of member m's body now.
    let local = |m: &Member, q: DVec3| -> Option<(usize, [f64; 3])> {
        let body = body_of(m.component)?;
        let at = m.at.transform()?;
        let to_body = at
            .inverse()
            .then(&p.world(m.component)?)
            .then(&p.world(bodies[body])?.inverse());
        Some((body, to_body.point(q).to_array()))
    };
    // What is switched off is held by nothing.
    let there = |m: &&Member| p.component(m.component).is_none() || p.state_of(m.component).on;
    let members: Vec<&Member> = k.members.iter().filter(there).collect();
    let base = members.first()?;
    let origin = base.at.transform()?.translation;
    let mut out = Vec::new();
    for m in &members[1..] {
        for q in [DVec3::ZERO, DVec3::X * 100.0, DVec3::Y * 100.0] {
            let a = local(m, origin + q)?;
            let b = local(base, origin + q)?;
            if a.0 != b.0 {
                out.push(Relation::PointPoint { a, b });
            }
        }
    }
    Some(out)
}

/// The components just below product `owner` that move as one with `c`
/// (itself one of them): those an active Fix Together of `owner` holds
/// with it, directly or through others. Just `c` when none does.
pub fn together(p: &Product, owner: Option<ComponentId>, c: ComponentId) -> Vec<ComponentId> {
    let mut group = vec![c];
    let mut grew = true;
    while grew {
        grew = false;
        for k in p
            .constraints
            .iter()
            .filter(|k| k.active && k.owner == owner && k.kind == ConstraintKind::FixTogether)
        {
            let tops: Vec<ComponentId> = k
                .members
                .iter()
                .filter(|m| p.state_of(m.component).on)
                .filter_map(|m| p.child_in(owner, m.component))
                .collect();
            if tops.iter().any(|t| group.contains(t)) {
                for t in tops {
                    if !group.contains(&t) {
                        group.push(t);
                        grew = true;
                    }
                }
            }
        }
    }
    group
}

/// How the constraints of `p` stand at its placements now, without moving
/// anything. `conflicts`: the constraints the last Update could not apply.
pub fn status(p: &Product, built: &AsBuilt, conflicts: &[ConstraintId]) -> Status {
    let mut states = Vec::new();
    let mut dof = Vec::new();
    let mut residuals = Vec::new();
    for owner in p.owners() {
        let (s, d, r) = status_of(p, built, conflicts, owner);
        states.extend(s);
        dof.extend(d);
        residuals.extend(r);
    }
    // Those of flexible instances' documents are shown in their documents.
    states.retain(|(id, _)| inner_of(*id).is_none());
    // In the product's order.
    states.sort_by_key(|(id, _)| p.constraints.iter().position(|c| c.id == *id));
    let needs_update = states
        .iter()
        .any(|(_, s)| matches!(s, State::NotSatisfied | State::Conflicting));
    Status {
        dof,
        states,
        needs_update,
        residuals,
        features: Vec::new(),
    }
}

/// The states of the constraints of product `owner`, the freedom of the
/// components just below it and the residual of each constraint solved.
#[allow(clippy::type_complexity)]
fn status_of(
    p: &Product,
    built: &AsBuilt,
    conflicts: &[ConstraintId],
    owner: Option<ComponentId>,
) -> (
    Vec<(ConstraintId, State)>,
    Vec<(ComponentId, usize)>,
    Vec<(ConstraintId, f64)>,
) {
    let m = model(p, built, owner);
    let report = m.rigid.analyse(&options());
    // By tag, not by position: a tag past the number of relations keeps
    // its residual (the list form cuts it off).
    let residuals = m.rigid.tag_residuals();
    let norms = m.rigid.tag_norms();
    let mut states = m.states.clone();
    let mut gaps = Vec::new();
    for (tag, id) in m.tagged.iter().enumerate() {
        let r = u32::try_from(tag)
            .ok()
            .and_then(|t| residuals.get(&t).copied())
            .unwrap_or(0.0);
        // Named by the last Update: conflicting even where it holds now
        // (nothing moved, so the one it disagrees with may be the one
        // that does not hold).
        let state = if conflicts.contains(id) {
            State::Conflicting
        } else if r <= SATISFIED {
            State::Satisfied
        } else {
            State::NotSatisfied
        };
        states.push((*id, state));
        let norm = u32::try_from(tag)
            .ok()
            .and_then(|t| norms.get(&t).copied())
            .unwrap_or(r);
        gaps.push((*id, norm));
    }
    // A copy of a row has no freedom of its own.
    let copies = p.bodies(owner).into_iter();
    let copies = copies.filter(|c| !m.bodies.contains(c)).map(|c| (c, 0));
    let dof = m.bodies.iter().copied().zip(report.dof);
    (states, dof.chain(copies).collect(), gaps)
}

/// Update of the constraints of product `owner`: the placements (in the
/// frame of the product at the top) of the components just below it that
/// the constraints move, or the constraints that cannot all hold. With
/// `only`, that component alone moves, from the placement given (a drag
/// with respect to constraints).
pub fn solve(
    p: &Product,
    built: &AsBuilt,
    only: Option<(ComponentId, Transform)>,
    owner: Option<ComponentId>,
) -> Result<Vec<(ComponentId, Transform)>, Vec<ConstraintId>> {
    // A value between its limits is free until the others push it past
    // one: then it is held there and all is solved again. Each round holds
    // one more, so it ends.
    let mut held: Vec<(ConstraintId, f64)> = Vec::new();
    loop {
        let m = model_at(p, built, owner, &held);
        let limited = m.limited.clone();
        let bodies = m.bodies.clone();
        let moved = solve_once(m, p, only, owner)?;
        let at = |b: usize| {
            let c = bodies[b];
            let to = moved.iter().find(|(k, _)| *k == c).map(|(_, t)| *t);
            to.or_else(|| p.world(c))
        };
        let past: Vec<(ConstraintId, f64)> = limited
            .iter()
            .filter(|l| !held.iter().any(|(id, _)| *id == l.id))
            .filter_map(|l| Some((l.id, l.past(&at)?)))
            .collect();
        if past.is_empty() {
            return Ok(p.with_copies(moved));
        }
        held.extend(past);
    }
}

fn solve_once(
    mut m: Model,
    p: &Product,
    only: Option<(ComponentId, Transform)>,
    owner: Option<ComponentId>,
) -> Result<Vec<(ComponentId, Transform)>, Vec<ConstraintId>> {
    if let Some((c, start)) = only {
        // The components fixed together with it go along, from where the
        // same motion takes them.
        let group = together(p, owner, c);
        let motion = p.world(c).map(|now| now.inverse().then(&start));
        for (i, b) in m.bodies.iter().enumerate() {
            if *b == c {
                // Even a fixed one: the drag moves it (a Fix in space puts
                // it back at the next Update).
                m.rigid.bodies[i].pose = pose_of(&start);
                m.rigid.bodies[i].fixed = false;
            } else if let (true, Some(motion), Some(now)) =
                (group.contains(b), motion.as_ref(), p.world(*b))
            {
                m.rigid.bodies[i].pose = pose_of(&now.then(motion));
                m.rigid.bodies[i].fixed = false;
            } else {
                m.rigid.bodies[i].fixed = true;
            }
        }
    }
    // The first pick's component moves, the other stays where
    // it can. Try with the components that are never a first pick held;
    // when that cannot hold, every free one moves (the least it can).
    if only.is_none() {
        let mut held = m.rigid.clone();
        let mut any = false;
        for (b, first) in held.bodies.iter_mut().zip(&m.first) {
            if !b.fixed && !first {
                b.fixed = true;
                any = true;
            }
        }
        if any && held.solve(&options()).converged {
            return Ok(m
                .bodies
                .iter()
                .zip(&held.bodies)
                .zip(&m.first)
                .filter(|((_, b), first)| !b.fixed && **first)
                .map(|((c, b), _)| (*c, transform_of(&b.pose)))
                .collect());
        }
    }
    let report = m.rigid.solve(&options());
    if !report.converged {
        let mut ids: Vec<ConstraintId> = report
            .conflicting
            .iter()
            .filter_map(|&t| m.tagged.get(t as usize).copied())
            .collect();
        ids.dedup();
        return Err(ids);
    }
    Ok(m.bodies
        .iter()
        .zip(&m.rigid.bodies)
        .filter(|(_, b)| !b.fixed)
        .map(|(c, b)| (*c, transform_of(&b.pose)))
        .collect())
}

// ---- in the session ----------------------------------------------------------------------

/// What a product session knows of its constraints (`Cx::constraints`).
#[derive(Clone, Debug, Default)]
pub struct Live {
    /// The product as its view's shapes were placed (the last sync).
    pub placed: Option<Product>,
    pub status: Status,
    /// The creation mode of the constraint dialogs, as last chosen.
    pub creation: Creation,
    /// The parts below its sub-product instances and the documents of its
    /// flexible ones, as the last sync found them.
    pub paths: crate::asm_flexible::Paths,
    pub inner: crate::asm_flexible::Inner,
    /// The planes, axes and points of the parts shown (asm_datum.rs).
    pub data: crate::asm_datum::Data,
    /// The threads of the parts shown, and what a rule of a clash check can
    /// ask of them (clash/).
    pub threads: crate::clash::Threads,
    pub parts: crate::clash::rules::Parts,
    /// The parts that weigh nothing or what was typed (component_state.rs).
    pub weights: crate::component_state::Weights,
    /// What of the product is not here, or not as it should be (absent.rs),
    /// as the last sync found it.
    pub absent: Vec<crate::absent::Absent>,
    /// The constraints the last Update could not apply.
    pub conflicts: Vec<ConstraintId>,
    /// The constraints as they were at that Update: once they change (an
    /// edit, a deactivation, a deletion, undo), the conflict is old news.
    pub conflicts_of: Vec<Constraint>,
    /// The active product: a sub-product of the product's own, or `None`
    /// for the product at the top (the default). New constraints
    /// belong to it; moves and constraints act on the components just
    /// below it.
    pub active: Option<ComponentId>,
    /// Clash detection, steps and snapping while dragging, as last set in
    /// Manipulation: compass drags use them too (a setting of the session,
    /// not of the product).
    pub drag: crate::compass::DragRules,
    /// The part numbers in use in the products this document belongs to
    /// (the workspace keeps it current): what Properties and Rename check
    /// a new part number against.
    pub part_numbers: Vec<crate::part_number::Known>,
    /// Part number changes for the workspace to make (in this or another
    /// document) and the answer of the Part Number Conflict panel.
    pub part_number_edits: Vec<crate::part_number::Edit>,
    /// The conflict the Part Number Conflict panel is about.
    pub part_number_conflict: Option<crate::part_number::Conflict>,
    /// Replace Component waiting for the chosen file: the components whose
    /// document it replaces (the workspace does it when the file comes,
    /// `Workspace::component_files`).
    pub replace: Option<Vec<ComponentId>>,
    /// The patterns and own planes that rows and twins follow, as the last
    /// sync found them (`workspace_asm_follow.rs`).
    pub followed: crate::asm_follow::Followed,
    /// Flexible/Rigid Sub-Assembly asked for on these components: the
    /// workspace does it (it needs their documents, workspace_flexible.rs).
    pub flexible: Option<Vec<ComponentId>>,
    /// Loaded Components asked for: the workspace opens and closes the
    /// documents (workspace_unloaded.rs).
    pub loading: Option<crate::unloaded::Loading>,
    /// Stand-In made: the workspace makes its part (workspace_stand_in.rs).
    pub stand_in: Option<crate::stand_in::StandIn>,
    /// Reuse Pattern asked for: the workspace places the instances (it
    /// needs the part's document, `workspace_asm_tools.rs`).
    pub reuse: Option<crate::asm_requests::ReuseRequest>,
    /// Standard Parts asked for: the workspace makes their documents and
    /// places them (`workspace_standard.rs`).
    pub standard: Option<crate::asm_requests::StandardRequest>,
    /// The parts shown, without the holes drilled in this product
    /// (product_cuts/), and what is to be said of these holes: the cut, the
    /// part and an i18n key.
    pub here: Vec<crate::product_cuts::PartHere>,
    pub cut_notes: Vec<(crate::product_cuts::CutId, String, &'static str)>,
    /// The welds as the view stands (welds/run.rs).
    pub seams: Vec<crate::welds::Now>,
    /// Where the metal that weighs is, of these and of the welds of the products
    /// in this one (`workspace_weld_metal.rs`).
    pub metal: Vec<crate::welds::Metal>,
    /// A cut that is to become holes in the files of its parts
    /// (`workspace_cuts_into_files.rs`).
    pub cut_into_files: Option<crate::product_cuts::CutId>,
    /// Symmetry asked for: the workspace makes the mirrored parts
    /// (`workspace_asm_mirror.rs`).
    pub mirror: Option<crate::asm_mirror::MirrorRequest>,
    /// Insert at a Position waiting for the files chosen, and what the Bill
    /// of Material lists (`workspace_bill.rs`).
    pub insertion: Option<crate::asm_requests::Insertion>,
    /// New Part at a Place asked for: where its origin and axes are in the
    /// product (`workspace_new_part_at.rs`).
    pub new_part: Option<kangal_kernel::transform::Transform>,
    pub structure: Vec<crate::bill::Node>,
    /// A version or a size was chosen: the workspace runs the constraints once
    /// the view has the new shapes (`workspace_variants.rs`).
    pub settle: bool,
    /// The rows and versions the documents of the components offer, by the id
    /// of the document.
    pub choices: std::collections::BTreeMap<String, std::sync::Arc<Vec<crate::variant::Which>>>,
    /// What the product weighs in all, those its list leaves out included.
    pub weighed: kangal_base::price::Sum,
}

/// The active constraints (other than a Fix) that do not hold as the
/// view stands, with their residual: `Coincidence.1 (5.000)`, one
/// after the other; empty when all hold.
#[doc(hidden)]
pub fn unsatisfied(cx: &dyn crate::command::ModelCx) -> String {
    let Some(p) = cx.doc().product() else {
        return String::new();
    };
    let status = &cx.constraints().status;
    status
        .states
        .iter()
        .filter(|(_, s)| *s == State::NotSatisfied)
        .filter_map(|(id, _)| {
            let k = p.constraint(*id)?;
            if matches!(k.kind, ConstraintKind::Fix { .. }) {
                return None;
            }
            let r = status.residual(*id).unwrap_or(f64::NAN);
            Some(format!("{} ({r:.6})", k.name))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Where component `c` (just below the active product) may be when a
/// drag asks for `wanted`: the placement nearest it that keeps the
/// constraints with the other components where they are (`None`: none
/// can).
pub fn within_freedom(
    cx: &dyn crate::command::ModelCx,
    c: ComponentId,
    wanted: &Transform,
) -> Option<Transform> {
    let (p, built) = (cx.doc().product()?, AsBuilt::of(cx)?);
    let owner = cx.constraints().active;
    let list = solve(p, &built, Some((c, *wanted)), owner).ok()?;
    Some(
        list.into_iter()
            .find(|(k, _)| *k == c)
            .map_or(*wanted, |(_, t)| t),
    )
}

/// The motions component `c` (just below product `owner`) keeps with the
/// other components held where they are: Analyze > Degrees of Freedom.
/// `None` when `c` is not below `owner`.
pub fn freedoms(
    p: &Product,
    built: &AsBuilt,
    owner: Option<ComponentId>,
    c: ComponentId,
) -> Option<Vec<kangal_solve::rigid::Freedom>> {
    let m = model(p, built, owner);
    let top = p.child_in(owner, c)?;
    let i = m.bodies.iter().position(|&b| b == top)?;
    Some(m.rigid.freedoms(i, &options()))
}

/// Snap and Smart Move: where the component just below product `owner`
/// that holds element `a` goes so that `a` meets `b` as `kind` asks (the
/// least move), the other components staying where they are. Returns that
/// component and its new placement in the frame of the product at the
/// top, or the i18n key of why it cannot.
pub fn snapped(
    p: &Product,
    built: &AsBuilt,
    owner: Option<ComponentId>,
    a: &ElementRef,
    b: &ElementRef,
    kind: &ConstraintKind,
) -> Result<(ComponentId, Transform), &'static str> {
    let (Some(ca), Some(cb)) = (p.child_in(owner, p.seat(a)), p.child_in(owner, p.seat(b))) else {
        return Err("asm_broken_element");
    };
    if ca == cb {
        return Err("err_asm_same_component");
    }
    // Into the coordinates of the body that holds it, as `model` does.
    let local = |e: &ElementRef, body: ComponentId| -> Option<Element> {
        let world = built.element(e)?;
        let seat = p.seat(e);
        let built_at = built.placed.world(seat).unwrap_or_default();
        let to_body = built_at
            .inverse()
            .then(&p.world(seat)?)
            .then(&p.world(body)?.inverse());
        Some(world.moved(&to_body))
    };
    let (Some(ea), Some(eb)) = (local(a, ca), local(b, cb)) else {
        return Err("asm_broken_element");
    };
    let (Some(wa), Some(wb)) = (p.world(ca), p.world(cb)) else {
        return Err("asm_broken_element");
    };
    let mut rigid = Rigid::new();
    rigid.body(pose_of(&wa), false);
    rigid.body(pose_of(&wb), true);
    for r in relations(kind, None, 0, ea, 1, eb)? {
        rigid.relate(r, 0);
    }
    if !rigid.solve(&options()).converged {
        return Err("err_asm_snap_failed");
    }
    Ok((ca, transform_of(&rigid.bodies[0].pose)))
}
