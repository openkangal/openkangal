// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data of the Hole and Thread/Tap features and their threads
//! (docs/design/features.md).

use super::{FeatureId, HoleMore, HoleTolerance, Limit, LimitType, Reference};
use serde::{Deserialize, Serialize};

/// The hole types (the Type tab of the Hole Definition dialog).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HoleType {
    /// A plain cylinder.
    #[default]
    Simple,
    /// A cone narrowing with the depth (`Hole::taper`).
    Tapered,
    /// A wider cylinder at the top (`head_diameter`, `head_depth`).
    Counterbored,
    /// A cone at the top (`head_diameter`, `head_angle`).
    Countersunk,
    /// A wider cylinder at the top, then a cone down to the hole
    /// (`head_diameter`, `head_depth`, `head_angle`).
    Counterdrilled,
}

impl HoleType {
    pub const ALL: [HoleType; 5] = [
        HoleType::Simple,
        HoleType::Tapered,
        HoleType::Counterbored,
        HoleType::Countersunk,
        HoleType::Counterdrilled,
    ];

    /// Does the type have a head (a wider part at the top)?
    pub fn has_head_diameter(self) -> bool {
        matches!(
            self,
            HoleType::Counterbored | HoleType::Countersunk | HoleType::Counterdrilled
        )
    }

    pub fn has_head_depth(self) -> bool {
        matches!(self, HoleType::Counterbored | HoleType::Counterdrilled)
    }

    pub fn has_head_angle(self) -> bool {
        matches!(self, HoleType::Countersunk | HoleType::Counterdrilled)
    }
}

/// The bottom of a blind hole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HoleBottom {
    #[default]
    Flat,
    /// A cone of `Hole::bottom_angle` (a drill point) below the depth.
    V,
}

/// A thread definition, stored as data only (no geometry), as on a
/// Thread Definition tab.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thread {
    pub threaded: bool,
    /// The nominal (major) diameter of the thread.
    pub diameter: f64,
    /// How deep the thread goes from the top of the hole.
    pub depth: f64,
    pub pitch: f64,
    /// The table the size came from; editing the diameter or the pitch by hand
    /// makes it `Custom` again.
    #[serde(default)]
    pub standard: ThreadStandard,
    /// A left-hand thread; absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left_handed: bool,
}

/// Where a thread's values came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThreadStandard {
    /// Typed values, no table.
    #[default]
    Custom,
    /// A row of the ISO metric coarse table (`crate::thread::METRIC_COARSE`):
    /// the diameter and pitch are the row's.
    MetricCoarse,
    /// A row of the ISO metric fine table (`crate::thread::METRIC_FINE`,
    /// Metric Thin Pitch).
    MetricFine,
    /// Unified coarse, UNC (`kangal_standard::thread`).
    UnifiedCoarse,
    /// Unified fine, UNF.
    UnifiedFine,
    /// The parallel pipe thread G.
    PipeParallel,
    /// The pipe thread with a taper of 1 in 16, R outside and Rc inside: the
    /// diameter is that at the gauge plane.
    PipeTaper,
}

impl ThreadStandard {
    pub const ALL: [ThreadStandard; 7] = [
        ThreadStandard::Custom,
        ThreadStandard::MetricCoarse,
        ThreadStandard::MetricFine,
        ThreadStandard::UnifiedCoarse,
        ThreadStandard::UnifiedFine,
        ThreadStandard::PipeParallel,
        ThreadStandard::PipeTaper,
    ];

    /// A metric thread, whose sizes are those of the metric screws?
    pub fn is_metric(self) -> bool {
        matches!(
            self,
            ThreadStandard::MetricCoarse | ThreadStandard::MetricFine
        )
    }
}

impl Default for Thread {
    fn default() -> Self {
        Thread {
            threaded: false,
            diameter: 12.0,
            depth: 10.0,
            pitch: 1.75,
            standard: ThreadStandard::Custom,
            left_handed: false,
        }
    }
}

/// Thread/Tap (docs/design/thread_tap.md): a
/// thread on a shaft or a tap in a hole, stored as a specification on a
/// cylindrical face. The solid does not change; the thread is shown as a
/// cosmetic helix, listed, measured and kept with the part. Whether it is a
/// thread or a tap follows from the face (an outer cylinder or a hole).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadTap {
    /// The Thread Diameter (mm; parameter `Diameter`): the minor diameter
    /// of a thread on a shaft, the nominal diameter of a tap.
    pub diameter: f64,
    /// The Thread Depth from the limit face (mm; parameter `Depth`), used
    /// with the Dimension bottom type.
    pub depth: f64,
    /// The pitch (mm; parameter `Pitch`).
    pub pitch: f64,
    /// The Lateral Face: the cylindrical face that carries the thread.
    pub lateral: Option<Reference>,
    /// More faces with the same thread, each starting at its own flat end
    /// (docs/design/thread_tap.md, "Several faces").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<Reference>,
    /// The Limit Face: a planar face (or a plane) square to the axis at one
    /// end of the lateral face, where the thread starts.
    pub limit: Option<Reference>,
    /// The plane where the thread ends, for the Up-To-Plane bottom type.
    pub bottom_limit: Option<Reference>,
    /// Reverse Direction: the thread runs along the limit face's outward
    /// normal instead of against it.
    #[serde(default)]
    pub reversed: bool,
    /// Left-Threaded instead of Right-Threaded.
    #[serde(default)]
    pub left_handed: bool,
    /// The table the diameter and pitch were picked from (No Standard,
    /// Metric Thick Pitch, Metric Thin Pitch).
    #[serde(default)]
    pub standard: ThreadStandard,
    /// Where the thread ends.
    #[serde(default)]
    pub bottom: ThreadBottom,
}

/// Where a Thread/Tap ends (Bottom Type).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThreadBottom {
    /// At the Thread Depth from the limit face.
    #[default]
    Dimension,
    /// Over the whole height of the lateral face.
    SupportDepth,
    /// At the bottom plane (`ThreadTap::bottom_limit`).
    UpToPlane,
}

impl ThreadBottom {
    pub const ALL: [ThreadBottom; 3] = [
        ThreadBottom::Dimension,
        ThreadBottom::SupportDepth,
        ThreadBottom::UpToPlane,
    ];
}

impl ThreadTap {
    /// The values a new dialog starts with: no standard, a 10 mm thread
    /// 10 deep with a 1.5 pitch, right-handed.
    pub fn new() -> ThreadTap {
        ThreadTap {
            diameter: 10.0,
            depth: 10.0,
            pitch: 1.5,
            lateral: None,
            more: Vec::new(),
            limit: None,
            bottom_limit: None,
            reversed: false,
            left_handed: false,
            standard: ThreadStandard::Custom,
            bottom: ThreadBottom::Dimension,
        }
    }

    /// Features whose faces, edges or elements it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        std::iter::empty::<FeatureId>()
            .chain(self.lateral.iter().flat_map(|r| r.features()))
            .chain(self.more.iter().flat_map(|r| r.features()))
            .chain(self.limit.iter().flat_map(|r| r.features()))
            .chain(
                self.bottom_limit
                    .iter()
                    .filter(|_| self.bottom == ThreadBottom::UpToPlane)
                    .flat_map(|r| r.features()),
            )
    }
}

impl Default for ThreadTap {
    fn default() -> Self {
        ThreadTap::new()
    }
}

/// A hole: a revolved profile removed from the body, its axis normal to
/// the plane of its positioning sketch, through the sketch's point
/// (docs/design/features.md §8).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hole {
    /// The positioning sketch: on the face or plane the hole starts at; its
    /// first point element is the centre of the hole.
    pub sketch: FeatureId,
    pub kind: HoleType,
    pub diameter: f64,
    /// Extension: `Dimension` is Blind (`length` is the depth from
    /// the sketch plane to the end of the cylinder); the up-to types as for
    /// a pocket. `offset` applies to the up-to types.
    pub limit: Limit,
    /// The bottom of a blind hole, and of an up-to one with `own_bottom`.
    pub bottom: HoleBottom,
    /// The point angle of a V bottom (radians, full angle).
    pub bottom_angle: f64,
    /// Tapered: the angle between the wall and the axis (radians).
    pub taper: f64,
    /// Counterbored, countersunk, counterdrilled: the diameter at the top.
    pub head_diameter: f64,
    /// Counterbored, counterdrilled: the depth of the wider cylinder.
    pub head_depth: f64,
    /// Countersunk, counterdrilled: the full angle of the cone (radians).
    pub head_angle: f64,
    /// Reverse: the hole goes along the sketch normal instead of into the
    /// material (against it).
    pub reversed: bool,
    pub thread: Thread,
    /// Anchor Point Middle of a counterbore: the positioning point is
    /// at the floor of the counterbore, not at its top (Extreme), so the head
    /// stands out of the face; the depth is still measured from the top. Absent
    /// when false (Extreme).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub anchor_middle: bool,
    /// Direction: a line, a straight edge or a plane (its normal) the
    /// hole runs along instead of normal to the sketch plane; Reverse flips it.
    /// The hole is a full cylinder about the positioning point along it, its
    /// top disc normal to the axis. Absent: Normal to surface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    /// A hole at every point of the positioning sketch, not at its first one
    /// only; construction points are left out. Absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all_points: bool,
    /// The screw size that set the diameters ("M8"). It holds only while they
    /// are that size's (`screw_holes::of`). Absent: no size was chosen, or the
    /// file does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screw: Option<String>,
    /// An up-to hole ends with its `bottom` where its axis meets the limit.
    /// Absent when false: the limit trims it (Trimmed), and the bottom
    /// has the limit's shape.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_bottom: bool,
    /// Tapered: the diameter at the depth of the hole sets the taper instead of
    /// `taper`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_diameter: Option<f64>,
    /// The tolerance of the diameter, said and not modelled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<HoleTolerance>,
    /// A recess at the far end, the head under the face, ground cleared flat
    /// (docs/design/hole-extras.md).
    #[serde(default, skip_serializing_if = "HoleMore::is_plain")]
    pub more: HoleMore,
}

impl Hole {
    /// A simple blind hole of the default size (10 mm, 10 deep).
    pub fn new(sketch: FeatureId) -> Hole {
        Hole {
            sketch,
            kind: HoleType::Simple,
            diameter: 10.0,
            limit: Limit::dimension(10.0),
            bottom: HoleBottom::Flat,
            bottom_angle: 120f64.to_radians(),
            taper: 5f64.to_radians(),
            head_diameter: 16.0,
            head_depth: 5.0,
            head_angle: 90f64.to_radians(),
            reversed: false,
            thread: Thread::default(),
            anchor_middle: false,
            direction: None,
            all_points: false,
            screw: None,
            own_bottom: false,
            end_diameter: None,
            tolerance: None,
            more: HoleMore::default(),
        }
    }

    /// Picks row `row` of the thread's standard table: the thread takes the
    /// size and pitch, the hole the tap drill diameter.
    pub fn set_thread_size(&mut self, row: usize) {
        if let Some(size) = crate::thread::table(self.thread.standard).get(row) {
            self.thread.diameter = size.diameter;
            self.thread.pitch = size.pitch;
            self.diameter = size.tap_drill();
        }
    }

    /// The diameter of the head at the mouth, 0 without one.
    pub fn head_diameter_shown(&self) -> f64 {
        match self.kind.has_head_diameter() {
            true => self.head_diameter,
            false => 0.0,
        }
    }

    /// Does an up-to limit give the hole its bottom?
    pub fn trimmed(&self) -> bool {
        self.limit.kind != LimitType::Dimension && !self.own_bottom
    }

    /// The feature an up-to limit refers to.
    pub fn target(&self) -> Option<FeatureId> {
        self.limit
            .kind
            .has_target()
            .then_some(self.limit.target)
            .flatten()
            .map(|t| t.feature())
    }
}
