// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Control Points feature stores: its edits, their laws, the rows they
//! hold (docs/design/freeform-core.md §3, §12). How they move the net:
//! `freeform_moves.rs`.

use crate::doc::{FeatureId, Reference};
use serde::{Deserialize, Serialize};

/// How a Control Points edit moves its points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CpMode {
    /// Along each point's normal by a distance (the compass normal).
    #[default]
    Normal,
    /// By a vector (in the compass plane).
    Plane,
    /// Along the mesh lines through each point: `x` along the first
    /// direction, `y` along the second, `z` along the normal.
    MeshLines,
    /// The row of points along the first direction laid onto the line
    /// between its ends.
    StraightU,
    /// The same along the second direction.
    StraightV,
    /// Turned by `angle` about the axis `about` through the middle of the
    /// picked points.
    Turn,
    /// Drawn apart or together from the middle of the picked points by
    /// `factors` along the model's axes.
    Scale,
    /// Laid onto the mean plane of the picked points, along its normal.
    Flatten,
    /// The picked points smoothed `rounds` times, all others held.
    Smooth,
    /// The picked box laid as the patch between the points around it.
    Between,
}

impl CpMode {
    pub const ALL: [CpMode; 10] = [
        CpMode::Normal,
        CpMode::Plane,
        CpMode::MeshLines,
        CpMode::StraightU,
        CpMode::StraightV,
        CpMode::Turn,
        CpMode::Scale,
        CpMode::Flatten,
        CpMode::Smooth,
        CpMode::Between,
    ];
    pub const LABELS: &'static [&'static str] = &[
        "opt_ff_mode_normal",
        "opt_ff_mode_plane",
        "opt_ff_mode_mesh",
        "opt_ff_mode_straight_u",
        "opt_ff_mode_straight_v",
        "opt_ff_mode_turn",
        "opt_ff_mode_scale",
        "opt_ff_mode_flatten",
        "opt_ff_mode_smooth",
        "opt_ff_mode_between",
    ];

    /// Does it lay a row of points onto a line, with no length to give?
    pub fn straightens(self) -> bool {
        matches!(self, CpMode::StraightU | CpMode::StraightV)
    }

    /// Does it move points round the picked ones too, by the law?
    pub fn reaches(self) -> bool {
        !matches!(self, CpMode::Smooth | CpMode::Between)
    }
}

/// The axis a set of control points is turned about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CpAxis {
    /// The normal at the middle of the picked points.
    #[default]
    Normal,
    X,
    Y,
    Z,
}

impl CpAxis {
    pub const ALL: [CpAxis; 4] = [CpAxis::Normal, CpAxis::X, CpAxis::Y, CpAxis::Z];
    pub const LABELS: &'static [&'static str] = &[
        "opt_ff_about_normal",
        "opt_ff_about_x",
        "opt_ff_about_y",
        "opt_ff_about_z",
    ];
}

/// How a Control Points edit falls off from its point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CpLaw {
    #[default]
    Constant,
    Linear,
    Concave,
    Convex,
    Bell,
}

impl CpLaw {
    pub const ALL: [CpLaw; 5] = [
        CpLaw::Constant,
        CpLaw::Linear,
        CpLaw::Concave,
        CpLaw::Convex,
        CpLaw::Bell,
    ];
    pub const LABELS: &'static [&'static str] = &[
        "opt_ff_law_constant",
        "opt_ff_law_linear",
        "opt_ff_law_concave",
        "opt_ff_law_convex",
        "opt_ff_law_bell",
    ];

    /// The share of the move a point `s` of the way out to the reach gets (`s`
    /// in `0..1`, 0 at the edited point). Every law is exactly 0 at the reach
    /// and beyond (`s >= 1`): the ring at the reach never moves, so a reach
    /// that ends on an open boundary leaves it in place. `NaN` counts as
    /// beyond.
    pub fn weight(self, s: f64) -> f64 {
        if s.is_nan() || s >= 1.0 {
            return 0.0;
        }
        let s = s.max(0.0);
        match self {
            CpLaw::Constant => 1.0,
            CpLaw::Linear => 1.0 - s,
            CpLaw::Concave => (1.0 - s) * (1.0 - s),
            CpLaw::Convex => 1.0 - s * s,
            CpLaw::Bell => 0.5 * (1.0 + (std::f64::consts::PI * s).cos()),
        }
    }
}

/// The most rows of a border an edit can hold: its place, its tangent plane
/// and its bend.
pub const MOST_HELD: u32 = 3;

/// A box of the net: every point from one corner to the other, both with it.
/// One point, a row or a column are boxes too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CpBox {
    pub from: [u32; 2],
    pub to: [u32; 2],
}

impl CpBox {
    pub fn point(at: [u32; 2]) -> CpBox {
        CpBox { from: at, to: at }
    }

    /// The box with corners `a` and `b`, in any order.
    pub fn over(a: [u32; 2], b: [u32; 2]) -> CpBox {
        CpBox {
            from: [a[0].min(b[0]), a[1].min(b[1])],
            to: [a[0].max(b[0]), a[1].max(b[1])],
        }
    }

    pub fn holds(&self, at: [u32; 2]) -> bool {
        (0..2).all(|d| self.from[d] <= at[d] && at[d] <= self.to[d])
    }

    /// How many points `at` is off the box in each direction.
    pub fn away(&self, at: [u32; 2]) -> [u32; 2] {
        [0, 1].map(|d| {
            let low = self.from[d].saturating_sub(at[d]);
            low.max(at[d].saturating_sub(self.to[d]))
        })
    }
}

/// The reach of an edit in the second direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CpReach {
    /// In points, as [`CpEdit::radius`]; parameter `Edit.<n>\RadiusV`.
    #[serde(default)]
    pub radius: u32,
    #[serde(default)]
    pub law: CpLaw,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn ones() -> [f64; 3] {
    [1.0; 3]
}

fn are_ones(v: &[f64; 3]) -> bool {
    *v == ones()
}

fn ten() -> u32 {
    10
}

fn is_ten(v: &u32) -> bool {
    *v == 10
}

fn none_held(v: &[u32; 4]) -> bool {
    *v == [0; 4]
}

/// One edit of a Control Points feature.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CpEdit {
    /// The edited point `(i, j)`; a curve's `j` is 0.
    pub index: [u32; 2],
    #[serde(default)]
    pub mode: CpMode,
    #[serde(default)]
    pub law: CpLaw,
    /// Where the move has died out, in index units (parameter
    /// `Edit.<n>\Radius`): points nearer than it (in rings round the
    /// edited point) move by the law, the ring at the reach and beyond
    /// stay. 0 and 1 move the edited point alone.
    #[serde(default)]
    pub radius: u32,
    /// The move along the normal in `Normal` mode, mm (`Edit.<n>\Distance`).
    #[serde(default)]
    pub distance: f64,
    /// The move in the other modes, mm (`Edit.<n>\X`, `Y`, `Z`).
    #[serde(default)]
    pub vector: [f64; 3],
    /// More picked points: they all move in full, and a point the law reaches
    /// from several goes by the largest share, never by their sum.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<CpBox>,
    /// The two directions fade out each by its own law and the shares are
    /// multiplied; else one law of the larger of the two distances.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub apart: bool,
    /// With `apart`: the reach in the second direction; `None`: as in the
    /// first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub across: Option<CpReach>,
    /// Rows that stay as they are, from the first and the last row of the
    /// first direction and then of the second: 1 keeps a border's place, 2 its
    /// tangent plane too, 3 its bend.
    #[serde(default, skip_serializing_if = "none_held")]
    pub held: [u32; 4],
    /// `Turn`: radians (`Edit.<n>\Angle`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: f64,
    #[serde(default, skip_serializing_if = "is_normal")]
    pub about: CpAxis,
    /// `Scale`: along the model's axes (`Edit.<n>\FactorX`, `FactorY`,
    /// `FactorZ`).
    #[serde(default = "ones", skip_serializing_if = "are_ones")]
    pub factors: [f64; 3],
    /// `Smooth`: how often (`Edit.<n>\Rounds`).
    #[serde(default = "ten", skip_serializing_if = "is_ten")]
    pub rounds: u32,
}

fn is_normal(v: &CpAxis) -> bool {
    *v == CpAxis::Normal
}

impl Default for CpEdit {
    fn default() -> CpEdit {
        CpEdit {
            index: [0, 0],
            mode: CpMode::default(),
            law: CpLaw::default(),
            radius: 0,
            distance: 0.0,
            vector: [0.0; 3],
            also: Vec::new(),
            apart: false,
            across: None,
            held: [0; 4],
            angle: 0.0,
            about: CpAxis::default(),
            factors: ones(),
            rounds: ten(),
        }
    }
}

impl CpEdit {
    /// Does the edit move anything?
    pub fn moves(&self) -> bool {
        match self.mode {
            CpMode::Normal => self.distance != 0.0,
            CpMode::StraightU | CpMode::StraightV => true,
            CpMode::Flatten | CpMode::Between => true,
            CpMode::Turn => self.angle != 0.0,
            CpMode::Scale => !are_ones(&self.factors),
            CpMode::Smooth => self.rounds > 0,
            CpMode::Plane | CpMode::MeshLines => self.vector.iter().any(|v| *v != 0.0),
        }
    }

    /// The picked points, as boxes.
    pub fn picks(&self) -> impl Iterator<Item = CpBox> + '_ {
        std::iter::once(CpBox::point(self.index)).chain(self.also.iter().copied())
    }

    /// Is the point one of the picked?
    pub fn takes(&self, at: [u32; 2]) -> bool {
        self.picks().any(|b| b.holds(at))
    }

    /// Is all it picks inside a net of `net` points?
    pub fn within(&self, net: [u32; 2]) -> bool {
        (self.picks()).all(|b| {
            b.from.iter().zip(&b.to).all(|(a, z)| a <= z) && b.to[0] < net[0] && b.to[1] < net[1]
        })
    }

    /// The same edit made anew at `index`: its way of moving, its laws and the
    /// held rows, but no move and no other picked points.
    pub fn anew(&self, index: [u32; 2]) -> CpEdit {
        CpEdit {
            index,
            also: Vec::new(),
            distance: 0.0,
            vector: [0.0; 3],
            angle: 0.0,
            factors: ones(),
            ..self.clone()
        }
    }

    /// Does it keep the point of a net of `net` points where it is?
    pub fn keeps(&self, at: [u32; 2], net: [u32; 2]) -> bool {
        let [a, b, c, d] = self.held;
        at[0] < a || at[1] < c || at[0] + b >= net[0] || at[1] + d >= net[1]
    }
}

/// Control Points: edits of a curve's or untrimmed surface's control net, keyed
/// by index.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ControlPoints {
    /// The curve or untrimmed surface whose net is edited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<Reference>,
    /// The net counts the edits were keyed to (a curve's second is 1).
    #[serde(default)]
    pub net: [u32; 2],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<CpEdit>,
    /// A plane the edits are mirrored in: what moves on one side moves on
    /// the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symmetry: Option<Reference>,
    /// The net is one half of a shape alike on both sides of a plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub half: Option<CpHalf>,
    /// Edits made on coarser nets before, each with what made the next net;
    /// `net` and `edits` are those of the last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stages: Vec<crate::freeform::CpStage>,
}

/// The plane a half ends on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CpHalf {
    pub plane: Reference,
    /// The row beside the border is laid so that the half and its image run
    /// into each other without a kink.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub smooth: bool,
}

impl ControlPoints {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let all = self.element.iter().chain(&self.symmetry);
        let all = all.chain(self.half.iter().map(|h| &h.plane));
        all.flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        let all = self.element.iter_mut().chain(&mut self.symmetry);
        all.chain(self.half.iter_mut().map(|h| &mut h.plane))
    }
}
