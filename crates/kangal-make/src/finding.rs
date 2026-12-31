// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a check says: a place, a rule, the value against its limit, a change.

use crate::shop::Unit;
use glam::DVec3;
use kangal_kernel::brep::{EdgeId, FaceId};

/// How much a finding weighs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    /// Good to know.
    Note,
    /// It can be made, at a price.
    Costly,
    /// It cannot be made this way.
    Cannot,
}

macro_rules! rules {
    ($($name:ident $key:literal,)+) => {
        /// What is judged. [`Rule::key`] names its texts.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Rule { $($name),+ }

        impl Rule {
            pub const ALL: &'static [Rule] = &[$(Rule::$name),+];

            pub const fn key(self) -> &'static str {
                match self { $(Rule::$name => $key),+ }
            }
        }
    };
}

rules! {
    // Machining.
    Unreached "unreached",
    SharpCorner "sharp_corner",
    SmallCorner "small_corner",
    DeepCorner "deep_corner",
    NarrowGap "narrow_gap",
    ThinWall "thin_wall",
    ThinFloor "thin_floor",
    DeepHole "deep_hole",
    OddHole "odd_hole",
    SmallHole "small_hole",
    ManySetups "many_setups",
    Slender "slender",
    HolderMeets "holder_meets",
    NotHeld "not_held",
    PushedWall "pushed_wall",
    // Printing.
    Overhang "overhang",
    Bridge "bridge",
    SmallGap "small_gap",
    ClosedVoid "closed_void",
    Trapped "trapped",
    Cup "cup",
    TooLarge "too_large",
    // Sheet metal.
    BendRadius "bend_radius",
    HoleAtBend "hole_at_bend",
    HoleAtEdge "hole_at_edge",
    ShortFlange "short_flange",
    NoRelief "no_relief",
    FlatOverlap "flat_overlap",
    NotInFlat "not_in_flat",
    StampNear "stamp_near",
    DeepStamp "deep_stamp",
    MeetsPunch "meets_punch",
    MeetsBeam "meets_beam",
    MeetsDie "meets_die",
    MeetsWall "meets_wall",
    // Tubes.
    TightTube "tight_tube",
    NoDie "no_die",
    ManyDies "many_dies",
    ShortStraight "short_straight",
    ThinBend "thin_bend",
    // Moulding and casting.
    NoDraft "no_draft",
    Undercut "undercut",
    UnevenWall "uneven_wall",
    ThickSpot "thick_spot",
    ThickRib "thick_rib",
    HighRib "high_rib",
}

/// Where a finding is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub faces: Vec<FaceId>,
    pub edges: Vec<EdgeId>,
    /// A point to look at.
    pub at: DVec3,
}

impl Place {
    pub fn faces(faces: Vec<FaceId>, at: DVec3) -> Place {
        Place {
            faces,
            edges: Vec::new(),
            at,
        }
    }

    pub fn edges(edges: Vec<EdgeId>, at: DVec3) -> Place {
        Place {
            faces: Vec::new(),
            edges,
            at,
        }
    }
}

/// A change that settles a finding.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// Round the edges.
    Fillet { edges: Vec<EdgeId>, radius: f64 },
    /// Give rounds that are there another radius.
    Radius { faces: Vec<FaceId>, radius: f64 },
    /// Move the faces out by so much (in, when negative).
    Thicken { faces: Vec<FaceId>, by: f64 },
    /// Lean the faces, thinner along `pull`, held at the face `neutral`.
    Draft {
        faces: Vec<FaceId>,
        angle: f64,
        neutral: FaceId,
        pull: DVec3,
    },
    /// Another diameter of the holes.
    Diameter { faces: Vec<FaceId>, diameter: f64 },
    /// Another bend radius of the whole sheet.
    Bend { radius: f64 },
    /// Another direction up in the printer.
    Turn { up: DVec3 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub rule: Rule,
    pub weight: Weight,
    pub place: Place,
    pub value: f64,
    pub limit: f64,
    /// Of the value and the limit.
    pub unit: Unit,
    pub change: Option<Change>,
}

impl Finding {
    pub fn new(
        rule: Rule,
        weight: Weight,
        place: Place,
        [value, limit]: [f64; 2],
        unit: Unit,
    ) -> Finding {
        Finding {
            rule,
            weight,
            place,
            value,
            limit,
            unit,
            change: None,
        }
    }

    pub fn with(mut self, change: Change) -> Finding {
        self.change = Some(change);
        self
    }
}

/// The worst first, equal ones in the order they were found.
pub fn sorted(mut all: Vec<Finding>) -> Vec<Finding> {
    all.sort_by_key(|f| std::cmp::Reverse(f.weight));
    all
}
