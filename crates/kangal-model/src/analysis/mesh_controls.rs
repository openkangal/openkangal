// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finer elements where they are wanted (docs/design/analysis-options.md,
//! "Mesh"): a size on faces and edges or in a region of space, a number of
//! elements along edges, thin layers along faces.

use crate::doc::FeatureId;
use glam::{DMat3, DVec3};
use serde::{Deserialize, Serialize};

/// An element size on faces and edges, or what stands in its place.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocalSize {
    /// mm.
    pub size: f64,
    /// On edges: so many elements along each instead of a size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divisions: Option<Divisions>,
    /// The size holds in this region, whatever lies in it; no supports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<Region>,
    /// On faces: thin layers instead of a size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<Layers>,
    /// On faces and edges: how the mesh treats details there, instead of a size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joined: Option<Join>,
    /// On one face: the body is filled with layers from there to the face across.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swept: Option<SweptLayers>,
    /// On the walls of holes: rings of ordered elements round them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rings: Option<HoleRings>,
}

/// Rings of ordered elements round a cylindrical hole (docs/design/mesh-rings.md).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HoleRings {
    /// Elements round the hole.
    pub around: u32,
    /// From the rim outwards, mm; absent: as wide as the radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// How many rings; absent: so many that the elements are nearly square.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
}

impl HoleRings {
    pub const AROUND_LIMITS: [u32; 2] = [8, 360];
    pub const MOST: u32 = 30;

    fn is_usable(&self) -> bool {
        let [least, most] = Self::AROUND_LIMITS;
        (least..=most).contains(&self.around)
            && self.width.is_none_or(|w| w.is_finite() && w > 0.0)
            && self.count.is_none_or(|n| (1..=Self::MOST).contains(&n))
    }
}

impl Default for HoleRings {
    fn default() -> Self {
        HoleRings {
            around: 24,
            width: None,
            count: None,
        }
    }
}

/// Layers of bricks and wedges from one face of a body to the one across from it
/// (docs/design/swept-mesh.md).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweptLayers {
    /// How many; absent: by the element size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// The thickest over the thinnest, 1 for even ones.
    pub ratio: f64,
    /// Where the thin ones are, seen from the face.
    pub short: ShortAt,
}

impl Default for SweptLayers {
    fn default() -> Self {
        SweptLayers {
            count: None,
            ratio: 1.0,
            short: ShortAt::default(),
        }
    }
}

/// What the mesh makes of the details on some faces and edges; the part keeps
/// them (docs/design/mesh-joined-faces.md).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Join {
    /// The faces are one for the mesh: slivers, short edges and thin ends among them
    /// go.
    Together,
    /// What is smaller than this is left out, mm.
    Below(f64),
    /// Every detail stays, whatever the rest of the mesh does.
    Kept,
}

/// Elements along an edge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Divisions {
    pub count: u32,
    /// The longest over the shortest, 1 for even ones.
    pub ratio: f64,
    /// Where the short ones are.
    pub short: ShortAt,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShortAt {
    #[default]
    BothEnds,
    Middle,
    Start,
    End,
}

impl ShortAt {
    pub const ALL: [ShortAt; 4] = [
        ShortAt::BothEnds,
        ShortAt::Middle,
        ShortAt::Start,
        ShortAt::End,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_short_ends",
        "ana_short_middle",
        "ana_short_start",
        "ana_short_end",
    ];
}

/// A region of the part's space, mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Region {
    Ball {
        center: [f64; 3],
        radius: f64,
    },
    /// Sides along X, Y and Z, then turned about its middle.
    Box {
        center: [f64; 3],
        sides: [f64; 3],
        /// About X, then Y, then Z, rad.
        #[serde(default, skip_serializing_if = "is_straight")]
        turned: [f64; 3],
    },
    /// Around the line between two points, as long as it.
    Cylinder {
        ends: [[f64; 3]; 2],
        radius: f64,
    },
    /// Inside another body, which stands there for this alone or is analysed
    /// too, and up to `beyond` around it.
    Body {
        /// The id it is shown under.
        body: FeatureId,
        #[serde(default, skip_serializing_if = "is_none_beyond")]
        beyond: f64,
    },
}

fn is_none_beyond(v: &f64) -> bool {
    *v == 0.0
}

fn is_straight(turned: &[f64; 3]) -> bool {
    *turned == [0.0; 3]
}

/// The sides of a box `turned` about X, then Y, then Z, as unit vectors.
pub fn turned_axes(turned: [f64; 3]) -> [DVec3; 3] {
    if is_straight(&turned) {
        return DVec3::AXES;
    }
    let [x, y, z] = turned;
    let all = DMat3::from_rotation_z(z) * DMat3::from_rotation_y(y) * DMat3::from_rotation_x(x);
    [all.x_axis, all.y_axis, all.z_axis]
}

/// Layers of thin elements, the thinnest at the face.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layers {
    /// The height of the first, mm.
    pub first: f64,
    /// How many times as high the next one is.
    pub growth: f64,
    pub count: u32,
}

impl Region {
    fn is_usable(&self) -> bool {
        let point = |p: &[f64; 3]| p.iter().all(|v| v.is_finite());
        let long = |v: f64| v.is_finite() && v > 0.0;
        match self {
            Region::Ball { center, radius } => point(center) && long(*radius),
            Region::Box {
                center,
                sides,
                turned,
            } => point(center) && sides.iter().all(|s| long(*s)) && point(turned),
            Region::Body { beyond, .. } => beyond.is_finite() && *beyond >= 0.0,
            Region::Cylinder { ends, radius } => {
                ends.iter().all(point) && ends[0] != ends[1] && long(*radius)
            }
        }
    }
}

impl Layers {
    pub const MOST: u32 = 30;
    pub const GROWTH_LIMITS: [f64; 2] = [1.0, 5.0];

    /// The height of all of them together, mm.
    pub fn thickness(&self) -> f64 {
        let heights = (0..self.count).map(|k| self.first * self.growth.powi(k as i32));
        heights.sum()
    }

    fn is_usable(&self) -> bool {
        let [least, most] = Self::GROWTH_LIMITS;
        self.first.is_finite()
            && self.first > 0.0
            && (least..=most).contains(&self.growth)
            && (1..=Self::MOST).contains(&self.count)
    }
}

impl LocalSize {
    /// The most elements along one edge.
    pub const MOST: u32 = 500;

    pub fn of(size: f64) -> LocalSize {
        LocalSize {
            size,
            divisions: None,
            region: None,
            layers: None,
            joined: None,
            swept: None,
            rings: None,
        }
    }

    /// Is it a size, on something or in a region, and no number of elements, layers or
    /// joined faces?
    pub fn is_size(&self) -> bool {
        self.divisions.is_none()
            && self.layers.is_none()
            && self.joined.is_none()
            && self.swept.is_none()
            && self.rings.is_none()
    }

    /// The command that makes it, which is also its icon.
    #[doc(hidden)]
    pub fn command(self) -> &'static str {
        match (self.region, self.layers) {
            _ if self.joined.is_some() => "ana_join_faces",
            _ if self.swept.is_some() => "ana_swept_layers",
            _ if self.rings.is_some() => "ana_hole_rings",
            (Some(_), _) => "ana_size_region",
            (_, Some(_)) => "ana_layers",
            _ => "ana_local_size",
        }
    }

    /// The base name of what it is: `Local Size.1`.
    #[doc(hidden)]
    pub fn base(self) -> &'static str {
        match (self.region, self.layers) {
            _ if self.joined.is_some() => "Joined Faces",
            _ if self.swept.is_some() => "Swept Layers",
            _ if self.rings.is_some() => "Hole Rings",
            (Some(_), _) => "Size Region",
            (_, Some(_)) => "Thin Layers",
            _ => "Local Size",
        }
    }

    pub(super) fn is_usable(&self) -> bool {
        let count =
            |d: Divisions| (1..=Self::MOST).contains(&d.count) && (1.0..=100.0).contains(&d.ratio);
        let swept = |s: SweptLayers| {
            s.count.is_none_or(|n| (1..=Self::MOST).contains(&n))
                && (1.0..=100.0).contains(&s.ratio)
        };
        // It is one of these things, not two.
        let kinds = [
            self.divisions.is_some(),
            self.region.is_some(),
            self.layers.is_some(),
            self.joined.is_some(),
            self.swept.is_some(),
            self.rings.is_some(),
        ];
        self.size.is_finite()
            && self.size > 0.0
            && self.divisions.is_none_or(count)
            && self.region.is_none_or(|r| r.is_usable())
            && self.layers.is_none_or(|l| l.is_usable())
            && self.swept.is_none_or(swept)
            && self.rings.is_none_or(|r| r.is_usable())
            && self.joined.is_none_or(|j| match j {
                Join::Below(length) => length.is_finite() && length > 0.0,
                Join::Together | Join::Kept => true,
            })
            && kinds.iter().filter(|k| **k).count() <= 1
    }
}
