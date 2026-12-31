// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data of the chamfer and the edge, variable radius and tritangent fillets
//! (docs/design/features.md).

use super::fillet_options::{FilletLimit, FilletOptions};
use super::{Between, FeatureId};
use crate::naming::{FaceName, Meet, SubName};
use serde::{Deserialize, Serialize};

/// How a chamfer is dimensioned (the Mode list).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChamferMode {
    /// Length 1 on one face, and the angle between the chamfer face and it.
    #[default]
    LengthAngle,
    /// Length 1 on one face, length 2 on the other.
    TwoLengths,
    /// The width of the chamfer face, from face to face, and the angle.
    ChordAngle,
    /// The distance from the edge straight down to the chamfer face, and the
    /// angle.
    HeightAngle,
}

impl ChamferMode {
    /// In the order of the dialog's list.
    pub const ALL: [ChamferMode; 4] = [
        ChamferMode::LengthAngle,
        ChamferMode::TwoLengths,
        ChamferMode::ChordAngle,
        ChamferMode::HeightAngle,
    ];
}

/// Which edges a chamfer takes besides the selected ones (the
/// Propagation list).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Propagation {
    /// Edges that continue a selected edge tangentially are chamfered too.
    #[default]
    Tangency,
    /// Only the selected edges.
    Minimal,
}

impl Propagation {
    /// Whether this is the default, tangency (left out of a fillet's file).
    pub fn is_tangency(&self) -> bool {
        *self == Propagation::Tangency
    }
}

/// What a chamfer is applied to, by topological name in the body as it is
/// before the chamfer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChamferObject {
    /// An edge, named by the faces that meet there (sorted), numbered when
    /// several edges lie between them (`Meet::k`).
    Edge(Meet),
    /// A face: all its edges.
    Face(FaceName),
    /// All the edges between two features.
    Between(Between),
    /// Every edge at which the body has a crease, found anew at each update;
    /// not those of the faces rounds and chamfers left.
    All,
    /// Not this edge, whichever other object it belongs to. It holds for the
    /// edge's whole tangent chain.
    Except(Meet),
}

impl ChamferObject {
    /// The object as a face or edge name; `None`: it is a question that
    /// each update answers anew.
    pub fn sub_name(&self) -> Option<SubName> {
        match self {
            ChamferObject::Edge(faces) => Some(SubName::Edge(faces.clone())),
            ChamferObject::Face(face) => Some(SubName::Face(*face)),
            // Shown in its own box, not among what is rounded.
            ChamferObject::Between(_) | ChamferObject::All | ChamferObject::Except(_) => None,
        }
    }

    /// The object a face or edge name stands for (`None` for a vertex).
    pub fn from_sub(name: &SubName) -> Option<ChamferObject> {
        match name {
            SubName::Edge(faces) => Some(ChamferObject::Edge(faces.clone())),
            SubName::Face(face) => Some(ChamferObject::Face(*face)),
            SubName::Vertex(_) => None,
        }
    }

    /// The features whose faces name the object.
    pub fn features(&self) -> Vec<FeatureId> {
        match self {
            ChamferObject::Edge(faces) | ChamferObject::Except(faces) => {
                faces.iter().map(|f| f.feature).collect()
            }
            ChamferObject::Face(face) => vec![face.feature],
            ChamferObject::Between(pair) => pair.features().to_vec(),
            ChamferObject::All => Vec::new(),
        }
    }
}

/// A chamfer: edges of the body cut back (convex) or filled (concave) by a
/// planar or conical face (docs/design/chamfer.md, features.md §7).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chamfer {
    /// The edges and faces to chamfer, in the order they were selected.
    pub objects: Vec<ChamferObject>,
    pub mode: ChamferMode,
    /// Length 1 (mm), on the face the chamfer is measured from; the chord or
    /// the height in the modes that have one.
    pub length1: f64,
    /// `LengthAngle`: the angle (radians) between the chamfer face and the
    /// face carrying length 1. Kept in the other mode.
    pub angle: f64,
    /// `TwoLengths`: length 2 (mm), on the other face. Kept in the other mode.
    pub length2: f64,
    /// Reverse: length 1 goes on the other face.
    pub reversed: bool,
    pub propagation: Propagation,
    /// Version 79: edges whose chain is reversed on its own, on top of
    /// `reversed` (the arrow on each edge), in the order they were
    /// picked. Empty: none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flipped: Vec<ChamferObject>,
    /// Version 94: elements the chamfer ends on, as an edge fillet's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<FilletLimit>,
    /// On a face too narrow for it the chamfer ends at the far edge, with
    /// this kept. Absent: such a chamfer does not fit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<ChamferHold>,
}

/// What stays of a chamfer that ends at the far edge of a narrow face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChamferHold {
    /// The length on the other face; the angle changes.
    OtherLength,
    /// The angle; the length on the other face changes.
    Angle,
}

impl Chamfer {
    /// The defaults: 1 mm at 45 degrees, tangency propagation.
    pub fn new(objects: Vec<ChamferObject>) -> Chamfer {
        Chamfer {
            objects,
            mode: ChamferMode::LengthAngle,
            length1: 1.0,
            angle: std::f64::consts::FRAC_PI_4,
            length2: 1.0,
            reversed: false,
            propagation: Propagation::Tangency,
            flipped: Vec::new(),
            limits: Vec::new(),
            hold: None,
        }
    }

    /// Features whose faces the objects (and the flipped edges) are named
    /// by.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.objects
            .iter()
            .chain(&self.flipped)
            .flat_map(|o| o.features())
            .chain(self.limits.iter().flat_map(|l| l.element.features()))
    }
}

/// An edge fillet of constant radius (Edge Fillet): edges of the
/// body rounded by a ball rolling along them, convex edges cut back, concave
/// ones filled (docs/design/fillet.md, features.md §10).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EdgeFillet {
    /// The edges and faces to fillet, in the order they were selected (the
    /// same objects as a chamfer's).
    pub objects: Vec<ChamferObject>,
    /// The radius (mm).
    pub radius: f64,
    /// Which edges are filleted besides the objects: Minimal fillets only them,
    /// stopping with a step face at a vertex where the edge goes on
    /// tangentially.
    #[serde(default, skip_serializing_if = "Propagation::is_tangency")]
    pub propagation: Propagation,
    /// A variable radius (Variable Radius Fillet): the
    /// radius at vertices of the edges and how it varies between them;
    /// `radius` is that of the chain ends no point is given for. `None`: a
    /// constant radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable: Option<VariableRadii>,
    /// The section's shape and what the size measures; a
    /// variable radius takes neither. Absent: a circular section of
    /// `radius`.
    #[serde(default, skip_serializing_if = "FilletOptions::is_default")]
    pub options: FilletOptions,
}

impl EdgeFillet {
    /// The defaults: 5 mm, tangency propagation.
    pub fn new(objects: Vec<ChamferObject>) -> EdgeFillet {
        EdgeFillet {
            objects,
            radius: 5.0,
            propagation: Propagation::Tangency,
            variable: None,
            options: FilletOptions::default(),
        }
    }

    /// A variable radius fillet with the defaults: 5 mm at the chain
    /// ends, cubic variation, no points yet.
    pub fn variable(objects: Vec<ChamferObject>) -> EdgeFillet {
        EdgeFillet {
            variable: Some(VariableRadii::default()),
            ..EdgeFillet::new(objects)
        }
    }
}

/// The radii of a variable radius fillet (docs/design/fillet-variable.md).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VariableRadii {
    /// Vertices of the filleted edges with their radius, in the order they
    /// were picked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<RadiusAt>,
    /// How the radius varies between them.
    #[serde(default, skip_serializing_if = "Variation::is_cubic")]
    pub variation: Variation,
}

/// A radius imposed at a vertex, or at a point of an edge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RadiusAt {
    /// The vertex; with `at`, the edge the point lies on.
    pub vertex: Meet,
    pub radius: f64,
    /// A point on the edge `vertex` names: where it was picked, projected onto
    /// the edge at every rebuild. Absent: the radius is at the vertex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<glam::DVec3>,
}

/// How a variable radius varies between its points (Variation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Variation {
    /// Smoothly, without a slope at the chain's ends.
    #[default]
    Cubic,
    /// Linearly.
    Linear,
}

impl Variation {
    pub fn is_cubic(&self) -> bool {
        *self == Variation::Cubic
    }
}

/// Tritangent Fillet (DU2): a face of the body
/// removed and replaced by a round tangent to it and to two faces to fillet; the
/// radius follows from the faces (docs/design/fillet-tritangent.md).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TritangentFillet {
    /// The two faces the round touches (the sides of a rib), by name in
    /// the body before the feature.
    pub faces: Vec<FaceName>,
    /// The face to remove (the rib's top); one.
    pub removed: Vec<FaceName>,
}

impl TritangentFillet {
    /// Features whose faces it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.faces.iter().chain(&self.removed).map(|n| n.feature)
    }
}
