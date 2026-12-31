// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data of the sketch based features: limits, thin profiles, pads and pockets,
//! shafts and grooves (docs/design/features.md).

use super::{FeatureId, ProfileSource, Reference};
use crate::sketch::{ElementId, Support};
use serde::{Deserialize, Serialize};

/// How far a pad or pocket goes on one side of its sketch (the limit
/// Type list).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LimitType {
    /// A length from the sketch plane.
    #[default]
    Dimension,
    /// Up to the next face of the body the extrusion meets.
    UpToNext,
    /// Up to the last face of the body the extrusion meets (through all).
    UpToLast,
    /// Up to a plane or a planar face, extended without bounds.
    UpToPlane,
    /// Up to a face, extended without bounds: planar, cylindrical, conical,
    /// spherical or toroidal (docs/design/up-to-surface.md).
    UpToSurface,
    /// To the height of a point: the end stays parallel to the sketch. The
    /// point is `ExtrudeEnds::points`. Pads and pockets only.
    UpToPoint,
}

impl LimitType {
    pub const ALL: [LimitType; 6] = [
        LimitType::Dimension,
        LimitType::UpToNext,
        LimitType::UpToLast,
        LimitType::UpToPlane,
        LimitType::UpToSurface,
        LimitType::UpToPoint,
    ];

    /// Does this type take a plane or a face (`Limit::target`)?
    pub fn has_target(self) -> bool {
        matches!(self, LimitType::UpToPlane | LimitType::UpToSurface)
    }
}

/// One limit of a pad or pocket.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    pub kind: LimitType,
    /// `Dimension`: the distance from the sketch plane (may be negative for
    /// the second limit, or for the first when the second is longer).
    pub length: f64,
    /// `UpToPlane` / `UpToSurface`: the plane feature or face.
    pub target: Option<Support>,
    /// Up-to types: how far beyond the limit face the extrusion ends,
    /// measured along the extrusion direction.
    pub offset: f64,
}

impl Limit {
    pub fn dimension(length: f64) -> Limit {
        Limit {
            kind: LimitType::Dimension,
            length,
            target: None,
            offset: 0.0,
        }
    }
}

/// A pad or a pocket: a sketch's profile extruded between two limits
/// (docs/design/features.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Extrusion {
    pub sketch: FeatureId,
    /// Along the extrusion direction.
    pub first: Limit,
    /// Against the extrusion direction (Second Limit).
    pub second: Limit,
    /// Reverse Direction: a pad goes along the sketch normal, a pocket
    /// against it; this flips that.
    pub reversed: bool,
    /// Mirrored extent: the first limit on both sides (Dimension only).
    pub mirrored: bool,
    /// Reverse Side of an open profile: the material is taken on the other side
    /// of the profile. A closed profile ignores it, as is usual. Absent when
    /// false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse_side: bool,
    /// Direction with Normal to profile cleared: a line, a straight
    /// edge or a plane (its normal) the profile is extruded along, its lengths
    /// measured along it (an oblique prism; docs/design/features.md §1).
    /// Absent: along the sketch normal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    /// Multi-Pad / Multi-Pocket: a length pair for some
    /// regions of the profile, each region by the element that names its caps
    /// (the smallest element id of its outer loop). A region not listed takes
    /// `first` and `second`. Dimension limits only, along the sketch normal.
    /// Absent: one length for the whole profile.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub domains: Vec<Domain>,
    /// Some outlines of the sketch, a planar face or a planar curve as the
    /// profile; absent: the whole sketch. With a face or a curve `sketch` is
    /// the feature that made it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<ProfileSource>,
    /// Thick Profile (Thin Pad and Thin Pocket): the profile's curves
    /// are thickened, so an open profile becomes a wall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thin: Option<ThinProfile>,
    /// The draft of the side faces (radians): positive, the extrusion narrows
    /// away from the sketch plane, on both sides of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<f64>,
    /// Where it begins, and the ends beyond a length and a face
    /// (docs/design/extrude-ends.md).
    #[serde(default, skip_serializing_if = "ExtrudeEnds::is_plain")]
    pub ends: ExtrudeEnds,
}

/// The choices about the ends and the outline of a pad or pocket that most
/// leave alone (docs/design/extrude-ends.md).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExtrudeEnds {
    /// With `Extrusion::mirrored`: the first length is that of both sides
    /// together, half of it on each. Without: it is the length of each side.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
    /// How far from the sketch plane, along the extrusion direction, the
    /// extrusion begins; both limits are measured from there. Negative:
    /// behind the sketch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub begin: Option<f64>,
    /// The points of the first and the second limit (`UpToPoint`): a vertex, a
    /// point, a sketch point, an origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point2: Option<Reference>,
    /// A pocket with a closed outline takes away what is outside the outline
    /// between its two ends, and leaves what is inside.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outside: bool,
    /// More planar faces extruded in the same way as the face that is the
    /// profile, each along its own normal unless there is a direction.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<Reference>,
}

impl ExtrudeEnds {
    pub fn is_plain(&self) -> bool {
        *self == ExtrudeEnds::default()
    }

    /// What it names: the points and the faces.
    pub fn references(&self) -> impl Iterator<Item = &Reference> {
        self.point.iter().chain(&self.point2).chain(&self.faces)
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.point
            .iter_mut()
            .chain(&mut self.point2)
            .chain(&mut self.faces)
    }
}

/// One region of a Multi-Pad / Multi-Pocket profile and its lengths.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Domain {
    /// The element naming the region's caps.
    pub region: ElementId,
    /// The first limit's length (along the extrusion direction).
    pub first: f64,
    /// The second limit's length (behind the sketch).
    #[serde(default)]
    pub second: f64,
}

/// The data of a Pad (and of a Pocket).
pub type Pad = Extrusion;

impl Extrusion {
    /// A one-sided extrusion of `length`.
    pub fn new(sketch: FeatureId, length: f64) -> Extrusion {
        Extrusion {
            sketch,
            first: Limit::dimension(length),
            second: Limit::dimension(0.0),
            reversed: false,
            mirrored: false,
            reverse_side: false,
            direction: None,
            domains: Vec::new(),
            profile: None,
            thin: None,
            draft: None,
            ends: ExtrudeEnds::default(),
        }
    }

    /// Is the profile taken from `sketch` (not from a face or a curve)?
    pub fn profile_in_sketch(&self) -> bool {
        super::profile_source::in_sketch(&self.profile)
    }

    /// Is this a Multi-Pad / Multi-Pocket (lengths per region)?
    pub fn is_multi(&self) -> bool {
        !self.domains.is_empty()
    }

    /// One length on both sides?
    fn both_sides(&self) -> bool {
        self.mirrored && self.first.kind == LimitType::Dimension
    }

    /// The first limit as it applies: half the length when that is the one
    /// of both sides together.
    pub fn first_limit(&self) -> Limit {
        let mut first = self.first;
        if self.both_sides() && self.ends.whole {
            first.length /= 2.0;
        }
        first
    }

    /// The second limit as it applies: the mirror of the first when the
    /// extent is mirrored.
    pub fn second_limit(&self) -> Limit {
        if self.both_sides() {
            self.first_limit()
        } else {
            self.second
        }
    }

    /// Features the limits refer to.
    pub fn targets(&self) -> impl Iterator<Item = FeatureId> + '_ {
        [self.first, self.second_limit()]
            .into_iter()
            .filter(|l| l.kind.has_target())
            .filter_map(|l| l.target.map(|t| t.feature()))
    }
}

/// The Thick Profile of a shaft or a groove (Thin Shaft and Thin
/// Groove, docs/design/revolve.md §7): the profile's curves are thickened
/// before they are revolved, so an open profile becomes a wall.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThinProfile {
    /// The thickness on the first side, to the left of the profile's travel
    /// (mm; parameter `Thickness1`); with `neutral`, the whole thickness.
    pub thickness1: f64,
    /// The thickness on the second side (mm; parameter `Thickness2`);
    /// unused with `neutral`.
    pub thickness2: f64,
    /// Neutral Fiber: the thickness is symmetric about the profile.
    pub neutral: bool,
    /// Merge ends: the open ends of the wall are carried on along their
    /// tangents in the sketch plane up to the material (a shaft) or out of
    /// it (a groove).
    pub merge_ends: bool,
}

impl ThinProfile {
    /// The starting values: Thickness1 1 mm, Thickness2 0 mm.
    pub fn new() -> ThinProfile {
        ThinProfile {
            thickness1: 1.0,
            thickness2: 0.0,
            neutral: false,
            merge_ends: false,
        }
    }

    /// The thicknesses to the left and to the right of the profile's travel.
    pub fn sides(&self) -> (f64, f64) {
        crate::thin_profile::sides(self.thickness1, self.thickness2, self.neutral)
    }
}

impl Default for ThinProfile {
    fn default() -> Self {
        ThinProfile::new()
    }
}

/// A shaft or a groove: a sketch's profile revolved about a line of the
/// same sketch (docs/design/revolve.md §5, features.md §6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Revolution {
    pub sketch: FeatureId,
    /// The axis: a line element of the sketch (its Axis element by
    /// default); its direction runs from the line's start to its end.
    pub axis: ElementId,
    /// The First angle (radians), turning right-handed about the axis
    /// direction (the other way when `reversed`).
    pub first: f64,
    /// The Second angle (radians), to the other side of the sketch
    /// plane. `first + second` is in (0, 2 pi].
    pub second: f64,
    /// Reverse Direction: swaps the sides the two angles turn to.
    pub reversed: bool,
    /// A reference line used as the axis instead of the sketch element
    /// `axis` (features.md §16): it must lie in the sketch plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_line: Option<FeatureId>,
    /// An axis of an axis system or of the part origin used as the axis
    /// (features.md §18); it must lie in the sketch plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_frame: Option<crate::reference::FrameRef>,
    /// A straight edge of the body, or a cylindrical or conical face (its
    /// axis), used as the axis (revolve.md §6): by topological name, in the
    /// body as it is before the feature; it must lie in the sketch plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_ref: Option<Reference>,
    /// Thick Profile; `None`: the closed profile is revolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thin: Option<ThinProfile>,
    /// Some outlines of the sketch, a planar face or a planar curve as the
    /// profile, as for a pad. A face or a curve has no axis of its own: the
    /// axis is then a line, an edge or a face's axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<ProfileSource>,
    /// The first side turns up to this instead of by `first`, which is kept
    /// unused (revolve.md §8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_stop: Option<super::TurnStop>,
    /// The same for the second side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_stop: Option<super::TurnStop>,
    /// Reverse Side of a groove's open profile (revolve.md §5): the material
    /// away from the axis goes instead of that toward it. A closed profile and
    /// a shaft ignore it. Absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse_side: bool,
}

impl Revolution {
    /// A full turn of `sketch`'s profile about its element `axis`.
    pub fn new(sketch: FeatureId, axis: ElementId) -> Revolution {
        Revolution {
            sketch,
            axis,
            first: std::f64::consts::TAU,
            second: 0.0,
            reversed: false,
            axis_line: None,
            axis_frame: None,
            axis_ref: None,
            thin: None,
            profile: None,
            first_stop: None,
            second_stop: None,
            reverse_side: false,
        }
    }

    /// Is the profile taken from `sketch` (not from a face or a curve)?
    pub fn profile_in_sketch(&self) -> bool {
        super::profile_source::in_sketch(&self.profile)
    }

    /// The features the axis depends on (a reference line, an axis system,
    /// the feature that made an edge or face).
    pub fn axis_features(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.axis_line
            .into_iter()
            .chain(self.axis_frame.and_then(|f| f.system))
            .chain(self.axis_ref.iter().flat_map(|r| r.features()))
    }

    /// Is the axis something other than a line of the profile's sketch?
    pub fn axis_outside_sketch(&self) -> bool {
        self.axis_line.is_some() || self.axis_frame.is_some() || self.axis_ref.is_some()
    }
}
