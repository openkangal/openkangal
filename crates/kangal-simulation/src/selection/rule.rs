// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rules that find the members of a selection, stored as data.
//! Design note: docs/design/analysis-conditions.md.
//!
//! The host answers a single [`Test`] from its geometry. How tests combine is
//! worked out in `resolve.rs`, the same way for every host.

use super::{EntityKind, EntityRef};
use serde::{Deserialize, Serialize};
use std::fmt;

/// The shape of a face, as far as rules and conditions care.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceShape {
    Plane,
    Cylinder,
    Cone,
    Sphere,
    Torus,
    Free,
}

impl SurfaceShape {
    pub fn word(self) -> &'static str {
        match self {
            SurfaceShape::Plane => "plane",
            SurfaceShape::Cylinder => "cylinder",
            SurfaceShape::Cone => "cone",
            SurfaceShape::Sphere => "sphere",
            SurfaceShape::Torus => "torus",
            SurfaceShape::Free => "free-form",
        }
    }
}

/// One question to the geometry. Lengths in mm, areas in mm², angles in
/// degrees, directions and points in the axes of the model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    /// Every entity of the wanted kind.
    All,
    /// Those lying on one of these bodies.
    OnBodies { bodies: Vec<EntityRef> },
    /// Faces of a shape.
    Shape { shape: SurfaceShape },
    /// Cylinder faces, or circular edges, of a radius. `hole`: only those with
    /// the material outside (true) or inside (false); absent: both. An edge is
    /// asked without `hole`.
    Radius {
        radius: f64,
        tolerance: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hole: Option<bool>,
    },
    /// Faces or edges reached from the seeds over tangent joints, the seeds
    /// included.
    TangentTo { seeds: Vec<EntityRef>, angle: f64 },
    /// Faces whose outward normal stays within `angle` of the direction.
    Facing { direction: [f64; 3], angle: f64 },
    /// Entities lying on the plane through `point`.
    OnPlane {
        point: [f64; 3],
        normal: [f64; 3],
        tolerance: f64,
    },
    /// Entities lying whole in the box.
    InBox { min: [f64; 3], max: [f64; 3] },
    /// Edges or vertices that bound one of these faces, or vertices of edges.
    BoundaryOf { of: Vec<EntityRef> },
    /// Faces by area, edges by length, bodies by volume (mm³). No `max`: no
    /// upper limit.
    Size {
        min: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
    },
    /// Cylinder faces with a radius from `min` to `max`. `hole` as for
    /// [`Test::Radius`].
    RadiusBetween {
        min: f64,
        max: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hole: Option<bool>,
    },
    /// On bodies of the material of this name.
    Material { name: String },
    /// Those whose own name, or that of their body, fits: `*` stands for any
    /// text, capitals do not count.
    Name { pattern: String },
    /// Faces that come as near as `gap` to another body whose name fits.
    Touching { body: String, gap: f64 },
    /// Entities lying whole between two radii about the line through `point`
    /// along `axis`, and from `from` to `to` along it.
    Within {
        point: [f64; 3],
        axis: [f64; 3],
        inner: f64,
        outer: f64,
        from: f64,
        to: f64,
    },
    /// Entities lying whole on the side of a plane its normal points to.
    Beyond { point: [f64; 3], normal: [f64; 3] },
    /// Members of another selection of the host, by its id there.
    InGroup { group: String },
    /// Faces no connection uses.
    Free,
}

/// Does `text` fit `pattern`, in which `*` stands for any text? Capitals do
/// not count.
pub fn fits(pattern: &str, text: &str) -> bool {
    let (pattern, text) = (pattern.trim().to_lowercase(), text.to_lowercase());
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let mut middle: Vec<&str> = parts.collect();
    let Some(last) = middle.pop() else {
        // No star at all.
        return rest.is_empty();
    };
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// A test, or tests combined.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    Test(Test),
    /// Members of every part.
    AllOf(Vec<Rule>),
    /// Members of at least one part.
    AnyOf(Vec<Rule>),
    /// Members of the first that are not in the second.
    Except(Box<Rule>, Box<Rule>),
}

/// Why a rule cannot be asked at all, whatever the geometry.
#[derive(Clone, Debug, PartialEq)]
pub enum RuleProblem {
    /// The test says nothing about this kind of entity.
    KindNotFound {
        test: &'static str,
        kind: EntityKind,
    },
    /// A number out of its range: the name of the field and what it must be.
    BadNumber {
        field: &'static str,
        must: &'static str,
    },
    /// No seed, body or part given.
    Empty { test: &'static str },
    /// A seed of a kind the test cannot start from.
    BadSeed { test: &'static str, seed: String },
}

impl fmt::Display for RuleProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RuleProblem::KindNotFound { test, kind } => {
                write!(f, "the rule \"{test}\" cannot find {}", kind.plural())
            }
            RuleProblem::BadNumber { field, must } => {
                write!(f, "the {field} of the rule must be {must}")
            }
            RuleProblem::Empty { test } => {
                write!(f, "the rule \"{test}\" has nothing to start from")
            }
            RuleProblem::BadSeed { test, seed } => {
                write!(f, "the rule \"{test}\" cannot start from {seed}")
            }
        }
    }
}

impl Test {
    /// A short name for messages.
    pub fn name(&self) -> &'static str {
        match self {
            Test::All => "all",
            Test::OnBodies { .. } => "on bodies",
            Test::Shape { .. } => "shape",
            Test::Radius { .. } => "radius",
            Test::TangentTo { .. } => "tangent to",
            Test::Facing { .. } => "facing",
            Test::OnPlane { .. } => "on a plane",
            Test::InBox { .. } => "in a box",
            Test::BoundaryOf { .. } => "boundary of",
            Test::Size { .. } => "size",
            Test::RadiusBetween { .. } => "radius between",
            Test::Material { .. } => "material",
            Test::Name { .. } => "name",
            Test::Touching { .. } => "touching",
            Test::Within { .. } => "within a cylinder",
            Test::Beyond { .. } => "beyond a plane",
            Test::InGroup { .. } => "in a group",
            Test::Free => "free",
        }
    }

    /// The kinds of entity the test can find.
    pub fn finds(&self) -> &'static [EntityKind] {
        use EntityKind::*;
        match self {
            Test::All
            | Test::InBox { .. }
            | Test::Material { .. }
            | Test::Name { .. }
            | Test::Within { .. }
            | Test::Beyond { .. }
            | Test::InGroup { .. } => &[Body, Face, Edge, Vertex],
            Test::OnBodies { .. } | Test::OnPlane { .. } => &[Face, Edge, Vertex],
            Test::Shape { .. }
            | Test::Facing { .. }
            | Test::RadiusBetween { .. }
            | Test::Touching { .. }
            | Test::Free => &[Face],
            Test::Radius { .. } | Test::TangentTo { .. } => &[Face, Edge],
            Test::BoundaryOf { .. } => &[Edge, Vertex],
            Test::Size { .. } => &[Body, Face, Edge],
        }
    }

    /// The entities the test starts from. They can be lost like members.
    pub fn seeds(&self) -> &[EntityRef] {
        match self {
            Test::OnBodies { bodies } => bodies,
            Test::TangentTo { seeds, .. } => seeds,
            Test::BoundaryOf { of } => of,
            _ => &[],
        }
    }

    /// The same test from other seeds.
    pub(super) fn with_seeds(&self, new: Vec<EntityRef>) -> Test {
        match self {
            Test::OnBodies { .. } => Test::OnBodies { bodies: new },
            Test::TangentTo { angle, .. } => Test::TangentTo {
                seeds: new,
                angle: *angle,
            },
            Test::BoundaryOf { .. } => Test::BoundaryOf { of: new },
            other => other.clone(),
        }
    }

    fn problem(&self, kind: EntityKind) -> Option<RuleProblem> {
        let test = self.name();
        if !self.finds().contains(&kind) {
            return Some(RuleProblem::KindNotFound { test, kind });
        }
        let bad = |field, must| Some(RuleProblem::BadNumber { field, must });
        let finite = |v: &[f64; 3]| v.iter().all(|c| c.is_finite());
        let direction = |v: &[f64; 3]| finite(v) && v.iter().any(|c| *c != 0.0);
        let not_negative = |x: f64| x.is_finite() && x >= 0.0;
        match self {
            Test::Radius {
                radius,
                tolerance,
                hole,
            } => {
                if !(radius.is_finite() && *radius > 0.0) {
                    return bad("radius", "positive");
                }
                if !not_negative(*tolerance) {
                    return bad("tolerance", "zero or positive");
                }
                if hole.is_some() && kind != EntityKind::Face {
                    return Some(RuleProblem::KindNotFound {
                        test: "hole of a radius",
                        kind,
                    });
                }
            }
            Test::TangentTo { angle, .. } if !(0.0..90.0).contains(angle) => {
                return bad("angle", "from 0 to below 90 degrees");
            }
            Test::Facing {
                direction: d,
                angle,
            } => {
                if !direction(d) {
                    return bad("direction", "longer than zero");
                }
                if !(0.0..=180.0).contains(angle) {
                    return bad("angle", "from 0 to 180 degrees");
                }
            }
            Test::OnPlane {
                point,
                normal,
                tolerance,
            } => {
                if !finite(point) {
                    return bad("point", "a finite place");
                }
                if !direction(normal) {
                    return bad("normal", "longer than zero");
                }
                if !not_negative(*tolerance) {
                    return bad("tolerance", "zero or positive");
                }
            }
            Test::InBox { min, max } => {
                if !(finite(min) && finite(max) && (0..3).all(|i| min[i] <= max[i])) {
                    return bad("box", "given from its smallest to its largest corner");
                }
            }
            Test::Size { min, max } => {
                if !(not_negative(*min) && max.map_or(true, |max| max.is_finite() && *min <= max)) {
                    return bad("size", "a range from zero or more upwards");
                }
            }
            Test::OnBodies { .. } | Test::TangentTo { .. } | Test::BoundaryOf { .. } => {
                if self.seeds().is_empty() {
                    return Some(RuleProblem::Empty { test });
                }
                if let Some(seed) = self
                    .seeds()
                    .iter()
                    .find(|s| !self.starts_from(s.kind, kind))
                {
                    return Some(RuleProblem::BadSeed {
                        test,
                        seed: seed.shown().to_string(),
                    });
                }
            }
            Test::RadiusBetween { min, max, .. } => {
                if !(not_negative(*min) && max.is_finite() && *max > 0.0 && min <= max) {
                    return bad("radius", "a range from zero or more upwards");
                }
            }
            Test::Touching { body, gap } => {
                if body.trim().is_empty() {
                    return Some(RuleProblem::Empty { test });
                }
                if !not_negative(*gap) {
                    return bad("gap", "zero or positive");
                }
            }
            Test::Within {
                point,
                axis,
                inner,
                outer,
                from,
                to,
            } => {
                if !finite(point) {
                    return bad("point", "a finite place");
                }
                if !direction(axis) {
                    return bad("axis", "longer than zero");
                }
                if !(not_negative(*inner) && outer.is_finite() && inner <= outer) {
                    return bad("radius", "a range from zero or more upwards");
                }
                if !(from.is_finite() && to.is_finite() && from <= to) {
                    return bad("length", "given from its smaller to its larger end");
                }
            }
            Test::Beyond { point, normal } => {
                if !finite(point) {
                    return bad("point", "a finite place");
                }
                if !direction(normal) {
                    return bad("normal", "longer than zero");
                }
            }
            Test::Material { name: text }
            | Test::Name { pattern: text }
            | Test::InGroup { group: text } => {
                if text.trim().is_empty() {
                    return Some(RuleProblem::Empty { test });
                }
            }
            Test::All | Test::Shape { .. } | Test::Free => {}
        }
        None
    }

    fn starts_from(&self, seed: EntityKind, wanted: EntityKind) -> bool {
        match self {
            Test::OnBodies { .. } => seed == EntityKind::Body,
            Test::TangentTo { .. } => seed == wanted,
            Test::BoundaryOf { .. } => {
                seed == EntityKind::Face
                    || (seed == EntityKind::Edge && wanted == EntityKind::Vertex)
            }
            _ => true,
        }
    }

    fn describe(&self, kind: EntityKind) -> String {
        let all = format!("all {}", kind.plural());
        let list = |refs: &[EntityRef]| {
            refs.iter()
                .map(EntityRef::shown)
                .collect::<Vec<_>>()
                .join(", ")
        };
        let v = |a: &[f64; 3]| format!("({}, {}, {})", a[0], a[1], a[2]);
        match self {
            Test::All => all,
            Test::OnBodies { bodies } => format!("{all} of {}", list(bodies)),
            Test::Shape { shape } => format!("all {} {}", shape.word(), kind.plural()),
            Test::Radius { radius, hole, .. } => match (kind, hole) {
                (EntityKind::Edge, _) => format!("all circular edges of radius {radius} mm"),
                (_, Some(true)) => format!("all holes of radius {radius} mm"),
                (_, Some(false)) => format!("all shafts of radius {radius} mm"),
                (_, None) => format!("all cylinder faces of radius {radius} mm"),
            },
            Test::TangentTo { seeds, .. } => format!("{all} tangent to {}", list(seeds)),
            Test::Facing { direction, angle } => {
                format!("{all} facing {} within {angle}°", v(direction))
            }
            Test::OnPlane { point, normal, .. } => {
                format!(
                    "{all} on the plane through {} normal to {}",
                    v(point),
                    v(normal)
                )
            }
            Test::InBox { min, max } => format!("{all} in the box {} to {}", v(min), v(max)),
            Test::BoundaryOf { of } => format!("{all} bounding {}", list(of)),
            Test::Size { min, max: None } => format!("{all} of size {min} and more"),
            Test::Size {
                min,
                max: Some(max),
            } => format!("{all} of size {min} to {max}"),
            Test::RadiusBetween { min, max, hole } => {
                let what = match hole {
                    Some(true) => "holes",
                    Some(false) => "shafts",
                    None => "cylinder faces",
                };
                format!("all {what} of radius {min} to {max} mm")
            }
            Test::Material { name } => format!("{all} of {name}"),
            Test::Name { pattern } => format!("{all} named {pattern}"),
            Test::Touching { body, gap } => {
                format!("{all} within {gap} mm of {body}")
            }
            Test::Within {
                point,
                axis,
                inner,
                outer,
                from,
                to,
            } => format!(
                "{all} between the radii {inner} and {outer} mm about {} along {}, from {from} \
                 to {to} mm",
                v(point),
                v(axis)
            ),
            Test::Beyond { point, normal } => {
                format!("{all} beyond {} towards {}", v(point), v(normal))
            }
            Test::InGroup { group } => format!("{all} of group {group}"),
            Test::Free => format!("{all} no connection uses"),
        }
    }
}

impl Rule {
    /// The first reason the rule cannot be asked for this kind of entity.
    pub fn problem(&self, kind: EntityKind) -> Option<RuleProblem> {
        match self {
            Rule::Test(t) => t.problem(kind),
            Rule::AllOf(parts) | Rule::AnyOf(parts) => {
                if parts.is_empty() {
                    return Some(RuleProblem::Empty {
                        test: "combination",
                    });
                }
                parts.iter().find_map(|p| p.problem(kind))
            }
            Rule::Except(from, without) => from.problem(kind).or_else(|| without.problem(kind)),
        }
    }

    /// The rule in words, for the tree and the report.
    pub fn describe(&self, kind: EntityKind) -> String {
        let join = |parts: &[Rule], word: &str| {
            let texts: Vec<String> = parts.iter().map(|p| p.nested(kind)).collect();
            texts.join(word)
        };
        match self {
            Rule::Test(t) => t.describe(kind),
            Rule::AllOf(parts) => join(parts, " and also "),
            Rule::AnyOf(parts) => join(parts, " or "),
            Rule::Except(from, without) => {
                format!("{} except {}", from.nested(kind), without.nested(kind))
            }
        }
    }

    fn nested(&self, kind: EntityKind) -> String {
        match self {
            Rule::Test(t) => t.describe(kind),
            _ => format!("({})", self.describe(kind)),
        }
    }
}
