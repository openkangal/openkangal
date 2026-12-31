// SPDX-License-Identifier: AGPL-3.0-or-later
//! Topological naming v2 (docs/design/naming.md, docs/design/features.md).
//!
//! Faces are named by how they were made: the feature, the role the face plays
//! for that feature, and the sketch element it comes from. A face that later
//! booleans split into several pieces keeps that name plus a piece number in a
//! geometric order. Edges and vertices are named by the faces that meet there
//! ([`Meet`]), numbered when several lie between the same faces.
//! Names survive upstream edits that keep the element, and resolve to an
//! error, never to another element, when the element is gone.

use crate::refs::FeatureId;
pub use crate::seen::{Seen, SeenKind};
use crate::sketch::ElementId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Role {
    /// The cap at the second limit of a pad or pocket (on the sketch, for a
    /// one-sided extrusion).
    StartCap,
    /// The cap at the first limit: a pad's top, a pocket's floor.
    EndCap,
    /// A face swept by a sketch element.
    Side,
    /// The chamfer face of an edge. `element` is 1 + the index of the
    /// chamfer's object (edge or face) the edge was selected through; 0 for
    /// an edge added by tangency propagation.
    Chamfer,
    /// The triangle where three chamfered edges meet, or the step where a
    /// chamfer with minimal propagation stops at a tangent edge (`element`
    /// 0, told apart by `piece`).
    Corner,
    /// The fillet face (cylinder or torus) of an edge. `element` as for
    /// `Chamfer`: 1 + the index of the fillet's object the edge was selected
    /// through, 0 for an edge added by tangency propagation.
    Fillet,
    /// The sphere patch where three filleted edges meet (`element` 0, told
    /// apart by `piece`).
    FilletCorner,
    /// A face swept by the second thickness side of a sketch element (a
    /// stiffener From Top; the first side is `Side`).
    OtherSide,
    /// A face of an Extract's sheet, a curve of its wire or one of its
    /// points: `element` is 1 + the index of the Extract's element it
    /// copies (extract.rs).
    Extracted,
    /// A face of an imported datum solid: `element` is 1 + the index of the
    /// face in the stored solid, which never changes (import/stored.rs).
    Imported,
    /// A face of a sheet metal bend (sheetmetal-core.md): `element` 1 is
    /// its inner face, 2 its outer face, 3 and 4 its flat ends at the start
    /// and end of its edge.
    Bend,
    /// A planar face of a Convert to Solid made of mesh triangles (no B-rep
    /// face behind it): `element` is 1 + its index among the solid's facets,
    /// in the order of their first triangle.
    Facet,
}

/// Names compare, order and hash without what the face was when it was picked
/// ([`FaceName::seen`]): that is where to look, not which face it is.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct FaceName {
    pub feature: FeatureId,
    pub role: Role,
    /// For a side, the element that swept it; for a cap, the smallest element id
    /// of its region's outer boundary (which keeps caps of separate regions apart).
    pub element: ElementId,
    /// Which piece of the face this is, when booleans split it: the pieces of
    /// one face are numbered 0, 1, ... in a geometric order (build/,
    /// `number_pieces`). 0 for a face that is whole.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub piece: u32,
    /// For a face of a copy made by a pattern or a mirror (`feature` is
    /// then the pattern): which feature made the original face and the
    /// number of the copy (docs/design/features.md §13). `None` for every
    /// other face.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<Instance>,
    /// Of a picked face: what it was then. The faces of a body have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<Seen>,
}

impl FaceName {
    #[allow(clippy::type_complexity)]
    fn key(&self) -> (FeatureId, Role, ElementId, u32, Option<Instance>) {
        (
            self.feature,
            self.role,
            self.element,
            self.piece,
            self.instance,
        )
    }

    /// The name alone, as a body has it.
    pub fn plain(self) -> FaceName {
        FaceName { seen: None, ..self }
    }

    /// Do the two differ in a number at most? The facets of a converted mesh
    /// are numbered by their element.
    pub fn is_kin(&self, other: &FaceName) -> bool {
        let facets = self.role == Role::Facet && other.role == Role::Facet;
        let same_maker = self.feature == other.feature && self.instance == other.instance;
        self.whole() == other.whole() || (facets && same_maker)
    }

    /// Did the feature that made the other face make this one, with the same
    /// role and on the same copy?
    pub fn is_of_one_make(&self, other: &FaceName) -> bool {
        self.feature == other.feature && self.role == other.role && self.instance == other.instance
    }

    /// Was it whole when it was picked, and has a name that no other had?
    pub fn was_whole(&self) -> bool {
        !self.is_only_numbered() && self.seen.is_some_and(|s| s.of == 1)
    }

    /// Does nothing but its number tell the face from the others its feature
    /// gave: one of the faces a graph gave the part, or of a converted mesh?
    pub fn is_only_numbered(&self) -> bool {
        self.role == Role::Facet || self.element.0 >> 30 == 1
    }
}

/// As derived, but for a description that is not there: the results of features
/// are known by this text.
impl std::fmt::Debug for FaceName {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let mut out = f.debug_struct("FaceName");
        out.field("feature", &self.feature)
            .field("role", &self.role)
            .field("element", &self.element)
            .field("piece", &self.piece)
            .field("instance", &self.instance);
        if let Some(seen) = &self.seen {
            out.field("seen", seen);
        }
        out.finish()
    }
}

impl PartialEq for FaceName {
    fn eq(&self, other: &FaceName) -> bool {
        self.key() == other.key()
    }
}

impl Eq for FaceName {}

impl PartialOrd for FaceName {
    fn partial_cmp(&self, other: &FaceName) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FaceName {
    fn cmp(&self, other: &FaceName) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

impl std::hash::Hash for FaceName {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.key().hash(h);
    }
}

/// What a face of a pattern's copy was copied from (`FaceName::instance`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Instance {
    /// The feature that made the original face.
    pub of: FeatureId,
    /// The instance number: 2, 3, ... (1 is the original, which keeps its
    /// names).
    pub number: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl FaceName {
    /// The name of the whole face, before any split.
    pub fn whole(self) -> FaceName {
        FaceName {
            piece: 0,
            seen: None,
            ..self
        }
    }

    /// A face made by `feature` (no pattern copy).
    pub fn new(feature: FeatureId, role: Role, element: ElementId, piece: u32) -> FaceName {
        FaceName {
            feature,
            role,
            element,
            piece,
            instance: None,
            seen: None,
        }
    }

    /// The name of this face on copy `number` of the pattern `pattern`.
    pub fn copied(self, pattern: FeatureId, number: u32) -> FaceName {
        FaceName {
            feature: pattern,
            piece: 0,
            instance: Some(Instance {
                of: self.feature,
                number,
            }),
            seen: None,
            ..self
        }
    }
}

/// The role as written in a topological name: `Side`, `EndCap`, ...
pub fn role_text(role: Role) -> &'static str {
    match role {
        Role::StartCap => "StartCap",
        Role::EndCap => "EndCap",
        Role::Side => "Side",
        Role::Chamfer => "Chamfer",
        Role::Corner => "Corner",
        Role::Fillet => "Fillet",
        Role::FilletCorner => "FilletCorner",
        Role::OtherSide => "OtherSide",
        Role::Extracted => "Extracted",
        Role::Imported => "Imported",
        Role::Bend => "Bend",
        Role::Facet => "Facet",
    }
}

/// `Pad.1:Side.2`: the feature that made the face and its role, whichever
/// feature the list is of (a name never leaves out its owner). A
/// split face carries its piece: `Pad.1:Side.2[1]`; a face of a pattern's
/// copy the feature of the original and the instance:
/// `CircPattern.1:Side.2<Pocket.1#3>`. `owner: Some` leaves the feature out
/// of the faces it made: the short form an agent may still give.
/// `feature_name` gives a feature's name as the document has it now.
pub fn face_text(
    f: &FaceName,
    owner: Option<FeatureId>,
    feature_name: &dyn Fn(FeatureId) -> String,
) -> String {
    let mut base = format!("{}.{}", role_text(f.role), f.element.0);
    if f.piece > 0 {
        base += &format!("[{}]", f.piece);
    }
    if let Some(i) = f.instance {
        base += &format!("<{}#{}>", feature_name(i.of), i.number);
    }
    if Some(f.feature) == owner {
        base
    } else {
        format!("{}:{base}", feature_name(f.feature))
    }
}

/// The topological name of a face, edge or vertex as text, each face with
/// the feature that made it: `Face(Pad.1:Side.2)`,
/// `Edge(Pad.1:EndCap.1,Pad.1:Side.2)`; one of several edges (vertices)
/// between the same faces carries its number: `Edge(...)#2`. The one
/// writer of names: MCP replies, the update's failure log and bug reports
/// use it (docs/design/mcp.md §4, diagnostics.md).
pub fn sub_text(
    name: &SubName,
    owner: Option<FeatureId>,
    feature_name: &dyn Fn(FeatureId) -> String,
) -> String {
    let list = |meet: &Meet| {
        let faces = meet
            .iter()
            .map(|f| face_text(f, owner, feature_name))
            .collect::<Vec<_>>()
            .join(",");
        match meet.k {
            0 => format!("({faces})"),
            k => format!("({faces})#{k}"),
        }
    };
    match name {
        SubName::Face(f) => format!("Face({})", face_text(f, owner, feature_name)),
        SubName::Edge(m) => format!("Edge{}", list(m)),
        SubName::Vertex(m) => format!("Vertex{}", list(m)),
    }
}

/// The name of a face, edge or vertex. Edge and vertex names list the names of
/// the faces that meet there, sorted (a seam edge lists its face twice).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SubName {
    Face(FaceName),
    Edge(Meet),
    Vertex(Meet),
}

/// The name of an edge or vertex: the names of the faces that meet there,
/// sorted, and which of several such elements it is.
///
/// Two edges can lie between the same faces: a circle split at its seam, an arc
/// cut in two by a groove. `k` tells them apart: 0 when no other edge (vertex)
/// has the same faces, otherwise 1, 2, ... in a geometric order
/// (`body::rank_meets`), the way `FaceName::piece` numbers the pieces of a
/// split face (docs/design/naming.md). A name with `k` 0 is written as the
/// plain list of faces.
///
/// An edge's name also carries its **ends**: at each of its two vertices,
/// the other faces that meet there (sorted; the two lists sorted). They
/// say where the edge stops, so an edge that a later cut splits is found
/// again as all its pieces between the same ends, and edges between the
/// same faces are told apart by where they stop rather than by their order
/// (naming.md "Edges that split"). Empty for a vertex,
/// a closed edge or a name typed by an agent.
/// Names compare, order and hash without their ends: the ends are where
/// to look, not who the edge is.
#[derive(Clone, Default)]
pub struct Meet {
    pub faces: Vec<FaceName>,
    pub k: u32,
    pub ends: Vec<Vec<FaceName>>,
    /// Of a picked one: what it was then. Not compared, as `ends`.
    pub seen: Option<Seen>,
}

impl PartialEq for Meet {
    fn eq(&self, other: &Meet) -> bool {
        self.faces == other.faces && self.k == other.k
    }
}

impl Eq for Meet {}

impl PartialOrd for Meet {
    fn partial_cmp(&self, other: &Meet) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Meet {
    fn cmp(&self, other: &Meet) -> std::cmp::Ordering {
        (&self.faces, self.k).cmp(&(&other.faces, other.k))
    }
}

impl std::hash::Hash for Meet {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.faces.hash(h);
        self.k.hash(h);
    }
}

impl Meet {
    /// The name of the only element between `faces`.
    pub fn new(faces: Vec<FaceName>) -> Meet {
        Meet {
            faces,
            k: 0,
            ends: Vec::new(),
            seen: None,
        }
    }

    /// The name of element `k` (1, 2, ...) of several between `faces`.
    pub fn nth(faces: Vec<FaceName>, k: u32) -> Meet {
        Meet {
            faces,
            k,
            ends: Vec::new(),
            seen: None,
        }
    }

    /// Changes every face name it holds, its ends' too (feature ids
    /// remapped), and sorts them again.
    pub fn each_face(&mut self, change: &mut dyn FnMut(&mut FaceName)) {
        for f in self.faces.iter_mut().chain(self.ends.iter_mut().flatten()) {
            change(f);
        }
        self.faces.sort();
        for end in &mut self.ends {
            end.sort();
        }
        self.ends.sort();
    }

    /// What it was, when a number had to tell it from others around it: then
    /// it is found by that ([`Seen`]); else its faces say which it is.
    pub fn seen_by_number(&self) -> Option<Seen> {
        self.seen.filter(|s| s.of > 1 || self.is_only_numbered())
    }

    /// Does nothing but numbers tell it from the others around it?
    pub fn is_only_numbered(&self) -> bool {
        self.faces.iter().any(FaceName::is_only_numbered)
    }

    /// The same name with the faces at its two ends ([`Meet::ends`]).
    pub fn with_ends(mut self, ends: Vec<Vec<FaceName>>) -> Meet {
        self.ends = ends;
        self
    }
}

impl From<Vec<FaceName>> for Meet {
    fn from(faces: Vec<FaceName>) -> Meet {
        Meet::new(faces)
    }
}

impl std::ops::Deref for Meet {
    type Target = Vec<FaceName>;
    fn deref(&self) -> &Vec<FaceName> {
        &self.faces
    }
}

impl std::ops::DerefMut for Meet {
    fn deref_mut(&mut self) -> &mut Vec<FaceName> {
        &mut self.faces
    }
}

impl Meet {
    /// The name alone, without what it was when it was picked.
    pub fn plain(&self) -> Meet {
        Meet {
            seen: None,
            ..self.clone()
        }
    }

    /// Do the two differ in numbers at most?
    pub fn is_kin(&self, other: &Meet) -> bool {
        let mut faces = self.faces.iter().zip(&other.faces);
        self.faces.len() == other.faces.len() && faces.all(|(a, b)| a.is_kin(b))
    }
}

/// As [`FaceName`]'s.
impl std::fmt::Debug for Meet {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let mut out = f.debug_struct("Meet");
        out.field("faces", &self.faces)
            .field("k", &self.k)
            .field("ends", &self.ends);
        if let Some(seen) = &self.seen {
            out.field("seen", seen);
        }
        out.finish()
    }
}

impl SubName {
    /// What the element was when it was picked, if its name says so.
    pub fn seen(&self) -> Option<&Seen> {
        match self {
            SubName::Face(f) => f.seen.as_ref(),
            SubName::Edge(m) | SubName::Vertex(m) => m.seen.as_ref(),
        }
    }

    pub fn set_seen(&mut self, seen: Option<Seen>) {
        match self {
            SubName::Face(f) => f.seen = seen,
            SubName::Edge(m) | SubName::Vertex(m) => m.seen = seen,
        }
    }

    /// Does nothing but a number tell it from the others?
    pub fn is_only_numbered(&self) -> bool {
        match self {
            SubName::Face(f) => f.is_only_numbered(),
            SubName::Edge(m) | SubName::Vertex(m) => m.is_only_numbered(),
        }
    }

    /// Were there others that differed in a number alone, when it was picked?
    pub fn rests_on_number(&self) -> bool {
        self.is_only_numbered() || self.seen().is_some_and(|s| s.of > 1)
    }

    /// Do the two differ in numbers at most?
    pub fn is_kin(&self, other: &SubName) -> bool {
        match (self, other) {
            (SubName::Face(a), SubName::Face(b)) => a.is_kin(b),
            (SubName::Edge(a), SubName::Edge(b)) => a.is_kin(b),
            (SubName::Vertex(a), SubName::Vertex(b)) => a.is_kin(b),
            _ => false,
        }
    }
}

/// How a [`Meet`] is stored: the list of faces alone when `k` is 0 and it
/// has no ends, else faces, `k` (when not 0) and ends.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum MeetText {
    Faces(Vec<FaceName>),
    Numbered {
        faces: Vec<FaceName>,
        #[serde(default, skip_serializing_if = "is_zero")]
        k: u32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ends: Vec<Vec<FaceName>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seen: Option<Seen>,
    },
}

impl Serialize for Meet {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.k == 0 && self.ends.is_empty() && self.seen.is_none() {
            self.faces.serialize(s)
        } else {
            MeetText::Numbered {
                faces: self.faces.clone(),
                k: self.k,
                ends: self.ends.clone(),
                seen: self.seen,
            }
            .serialize(s)
        }
    }
}

impl<'de> Deserialize<'de> for Meet {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Meet, D::Error> {
        Ok(match MeetText::deserialize(d)? {
            MeetText::Faces(faces) => Meet::new(faces),
            MeetText::Numbered {
                faces,
                k,
                ends,
                seen,
            } => Meet {
                faces,
                k,
                ends,
                seen,
            },
        })
    }
}

/// A face, edge or vertex of a shape, by index into its solid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SubRef {
    Face(usize),
    Edge(usize),
    Vertex(usize),
}
