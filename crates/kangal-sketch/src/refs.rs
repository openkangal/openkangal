// SPDX-License-Identifier: AGPL-3.0-or-later
//! How features, and geometry of a part, are named by others: the id of a
//! feature, the parts of an axis system, a stored reference
//! (docs/design/features.md §9, §18), and the references of a positioned
//! sketch (docs/design/sketch-positioning.md).

use crate::naming::SubName;
use crate::sketch::ElementId;
use kangal_kernel::geom::Plane;
use serde::{Deserialize, Deserializer, Serialize};
use std::cell::RefCell;
use std::rc::Rc;

/// Identifies a feature within its document; never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct FeatureId(pub u64);

type ReadId = Rc<dyn Fn(u64) -> u64>;

thread_local! {
    static READ_ID: RefCell<Option<ReadId>> = const { RefCell::new(None) };
}

/// Runs `f`; every feature id read in it (from JSON) is what `ids` makes of
/// the one written. Names of faces and references hold ids at many places:
/// this reaches all of them (a macro of another document, journal.md).
pub fn reading_ids<T>(ids: impl Fn(u64) -> u64 + 'static, f: impl FnOnce() -> T) -> T {
    struct Back(Option<ReadId>);
    impl Drop for Back {
        fn drop(&mut self) {
            let before = self.0.take();
            READ_ID.with(|r| *r.borrow_mut() = before);
        }
    }
    let _back = Back(READ_ID.with(|r| r.borrow_mut().replace(Rc::new(ids))));
    f()
}

impl<'de> Deserialize<'de> for FeatureId {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let id = u64::deserialize(from)?;
        let ids = READ_ID.with(|r| r.borrow().clone());
        Ok(FeatureId(ids.map_or(id, |ids| ids(id))))
    }
}

/// Geometry a transformation of a body refers to (docs/design/features.md
/// §9): stored by persistent name, resolved again at every update.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reference {
    /// A plane feature.
    Plane(FeatureId),
    /// A face, edge or vertex of the body, by topological name, as the body
    /// is just before the feature that refers to it.
    Sub(SubName),
    /// An element of a sketch: a line or a point.
    Element {
        sketch: FeatureId,
        element: ElementId,
    },
    /// A part of an axis system, or an arrow of the part origin (features.md
    /// §18): a point, an axis or a plane.
    Frame(FrameRef),
}

impl Reference {
    /// The features the reference depends on.
    pub fn features(&self) -> Vec<FeatureId> {
        match self {
            Reference::Plane(id) => vec![*id],
            Reference::Sub(SubName::Face(f)) => vec![f.feature],
            Reference::Sub(SubName::Edge(fs) | SubName::Vertex(fs)) => {
                let mut ids: Vec<FeatureId> = fs.iter().map(|f| f.feature).collect();
                ids.sort();
                ids.dedup();
                ids
            }
            Reference::Element { sketch, .. } => vec![*sketch],
            Reference::Frame(frame) => frame.system.into_iter().collect(),
        }
    }
}

/// A part of an axis system that a command can pick (features.md §18): its
/// origin point, one of its three axes, or one of its three planes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FramePart {
    Origin,
    X,
    Y,
    Z,
    /// The plane of X and Y (normal Z).
    Xy,
    /// The plane of Y and Z (normal X).
    Yz,
    /// The plane of Z and X (normal Y).
    Zx,
}

impl FramePart {
    pub const ALL: [FramePart; 7] = [
        FramePart::Origin,
        FramePart::X,
        FramePart::Y,
        FramePart::Z,
        FramePart::Xy,
        FramePart::Yz,
        FramePart::Zx,
    ];
    /// The children rows of an axis system in the tree, in their order there.
    pub const TREE: [FramePart; 6] = [
        FramePart::X,
        FramePart::Y,
        FramePart::Z,
        FramePart::Xy,
        FramePart::Yz,
        FramePart::Zx,
    ];

    pub fn is_axis(self) -> bool {
        matches!(self, FramePart::X | FramePart::Y | FramePart::Z)
    }

    pub fn is_plane(self) -> bool {
        matches!(self, FramePart::Xy | FramePart::Yz | FramePart::Zx)
    }

    /// The i18n key of its name (`X Axis`, `xy plane`, `Origin`).
    pub fn name_key(self) -> &'static str {
        match self {
            FramePart::Origin => "frame_origin",
            FramePart::X => "frame_x_axis",
            FramePart::Y => "frame_y_axis",
            FramePart::Z => "frame_z_axis",
            FramePart::Xy => "frame_xy_plane",
            FramePart::Yz => "frame_yz_plane",
            FramePart::Zx => "frame_zx_plane",
        }
    }

    /// Its stable name in MCP (`x`, `xy`, `origin`).
    pub fn code(self) -> &'static str {
        match self {
            FramePart::Origin => "origin",
            FramePart::X => "x",
            FramePart::Y => "y",
            FramePart::Z => "z",
            FramePart::Xy => "xy",
            FramePart::Yz => "yz",
            FramePart::Zx => "zx",
        }
    }
}

/// A part of an axis system feature, or of the part origin's axis system
/// (`system: None`: the origin point and the X, Y, Z arrows of the part;
/// its planes are the origin plane features). One vocabulary for both, so
/// that every box that takes a point, a direction, an axis or a plane takes
/// them the same way (features.md §18).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FrameRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<FeatureId>,
    pub part: FramePart,
}

impl FrameRef {
    /// An arrow (or the origin point) of the part origin.
    pub fn origin(part: FramePart) -> FrameRef {
        FrameRef { system: None, part }
    }

    pub fn of(system: FeatureId, part: FramePart) -> FrameRef {
        FrameRef {
            system: Some(system),
            part,
        }
    }
}

/// What a positioned sketch says about its frame, applied to the implicit
/// frame of its support.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Positioning {
    /// A point (projected onto the support) or a line (where it pierces the
    /// support); absent: the implicit origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Reference>,
    /// A line, edge or axis H (or V, `along_v`) runs along, projected onto
    /// the support; absent: the implicit orientation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<Reference>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub along_v: bool,
    /// The origin at the middle of `origin` (an edge, line or arc) instead of
    /// where a line pierces the support.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub origin_middle: bool,
    /// The origin where this line crosses `origin`, both seen square to the
    /// support.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_cross: Option<Reference>,
    /// `along` is a plane and gives the line it cuts the support in, instead
    /// of its normal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub along_trace: bool,
    /// The origin at the centre of area of the face `origin` names.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub origin_centre: bool,
    /// `along` is a face and gives its normal where it is nearest the origin,
    /// instead of its axis.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub along_normal: bool,
    /// An isolated sketch: its origin, H and V in the part, following nothing;
    /// every other member is without effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<[[f64; 3]; 3]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub swap: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse_h: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse_v: bool,
}

impl Positioning {
    /// A sketch that stays at `plane` whatever changes.
    pub fn isolated(plane: Plane) -> Self {
        Positioning {
            fixed: Some([plane.origin, plane.x, plane.y].map(|v| v.to_array())),
            ..Default::default()
        }
    }

    pub fn references(&self) -> impl Iterator<Item = &Reference> {
        self.origin
            .iter()
            .chain(&self.origin_cross)
            .chain(&self.along)
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.origin
            .iter_mut()
            .chain(&mut self.origin_cross)
            .chain(&mut self.along)
    }

    /// The features the frame follows.
    pub fn features(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.references().flat_map(|r| r.features())
    }
}

/// The bit of the id that stands for a product or a drawing itself.
pub const ROOT_BIT: u64 = 1 << 60;

/// What a selection holds for the product itself (the tree's top row): a
/// target of New Part, New Product, New Component and Existing Component.
pub fn root_item() -> FeatureId {
    FeatureId(ROOT_BIT)
}
