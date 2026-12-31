// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a fill is made of and how it changes over the part: the minimal
//! surfaces, the beam lattices, the grades, what is kept solid.

use crate::doc::FeatureId;
use serde::{Deserialize, Serialize};
/// A triply periodic minimal surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tpms {
    #[default]
    Gyroid,
    SchwarzP,
    Diamond,
    /// Schoen's I-WP.
    Iwp,
    Neovius,
    /// Schoen's F-RD.
    Frd,
}

impl Tpms {
    pub const ALL: [Tpms; 6] = [
        Tpms::Gyroid,
        Tpms::SchwarzP,
        Tpms::Diamond,
        Tpms::Iwp,
        Tpms::Neovius,
        Tpms::Frd,
    ];

    /// The type name of a graded sheet (`tpms_graded@1`).
    pub fn name(self) -> &'static str {
        self.kind().name()
    }

    pub fn kind(self) -> kangal_implicit::TpmsKind {
        match self {
            Tpms::Gyroid => kangal_implicit::TpmsKind::Gyroid,
            Tpms::SchwarzP => kangal_implicit::TpmsKind::SchwarzP,
            Tpms::Diamond => kangal_implicit::TpmsKind::Diamond,
            Tpms::Iwp => kangal_implicit::TpmsKind::Iwp,
            Tpms::Neovius => kangal_implicit::TpmsKind::Neovius,
            Tpms::Frd => kangal_implicit::TpmsKind::Frd,
        }
    }

    /// The op of the expression (`gyroid@1`).
    pub fn op(self) -> &'static str {
        match self {
            Tpms::Gyroid => "gyroid@1",
            Tpms::SchwarzP => "schwarz_p@1",
            Tpms::Diamond => "diamond@1",
            Tpms::Iwp => "iwp@1",
            Tpms::Neovius => "neovius@1",
            Tpms::Frd => "frd@1",
        }
    }
}

/// The unit cell of a beam lattice (Lattice Fill).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lattice {
    /// Struts along the cell's edges.
    #[default]
    Cubic,
    /// Body-centred cubic: struts from the corners to the centre.
    Bcc,
    /// Face-centred cubic: struts along the face diagonals.
    Fcc,
    /// Octet truss: face diagonals and the links between face centres.
    Octet,
    /// Kelvin cell (truncated octahedron): its edges.
    Kelvin,
}

impl Lattice {
    pub const ALL: [Lattice; 5] = [
        Lattice::Cubic,
        Lattice::Bcc,
        Lattice::Fcc,
        Lattice::Octet,
        Lattice::Kelvin,
    ];

    /// The cell of the expression.
    pub fn kind(self) -> kangal_implicit::LatticeKind {
        use kangal_implicit::LatticeKind as K;
        match self {
            Lattice::Cubic => K::Cubic,
            Lattice::Bcc => K::Bcc,
            Lattice::Fcc => K::Fcc,
            Lattice::Octet => K::Octet,
            Lattice::Kelvin => K::Kelvin,
        }
    }
}

/// How a TPMS wall or a strut radius (the first number of a fill) changes
/// over the part (docs/design/implicit-core.md §12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Grade {
    /// The same everywhere.
    #[default]
    Constant,
    /// From the first value at the start of the input along the grading
    /// direction to the `...End` value at its end, linear between.
    Linear,
    /// The first value on the selected faces, the `...Far` value from
    /// `Range` away from them on, linear between (thicker near bores).
    Faces,
    /// The field kept as the feature's first grid (mm), held between the first
    /// value and the `...Most` value.
    Stored,
}

impl Grade {
    pub const ALL: [Grade; 4] = [Grade::Constant, Grade::Linear, Grade::Faces, Grade::Stored];
}

/// The grading of a fill: its wall (or strut radius) and its cell size.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Grading {
    /// How the wall or strut radius changes.
    #[serde(default)]
    pub thickness: Grade,
    /// How the cell size changes: `Constant` or `Linear` (a TPMS only: a
    /// lattice's cell stays, and a cell graded by faces has no smooth
    /// phase, see §12).
    #[serde(default)]
    pub cell: Grade,
    /// The grading direction (a plane's normal, a line, an axis); none:
    /// the part's Z.
    #[serde(default)]
    pub direction: Option<crate::doc::Reference>,
    /// The faces of the input body a `Faces` grade measures from.
    #[serde(default)]
    pub faces: Vec<crate::naming::FaceName>,
}

impl Grading {
    pub fn is_constant(&self) -> bool {
        *self == Grading::default()
    }

    /// Does the expression read the grading direction?
    pub fn is_linear(&self) -> bool {
        self.thickness == Grade::Linear || self.cell == Grade::Linear
    }
}

/// What a fill keeps solid: faces of the filled body (bolt bores, mating faces)
/// and other part bodies (bosses to drill later), each with a solid sleeve of
/// the parameter `Sleeve` around it inside the filled body. The lattice never
/// cuts inside a sleeve, and the sleeves join the skin where they meet it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeepOut {
    /// Faces of the input body (the band within `Sleeve` of them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<crate::naming::FaceName>,
    /// Part bodies (their solid grown by `Sleeve`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<FeatureId>,
    /// Faces of the input body without a skin: the fill shows there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open: Vec<crate::naming::FaceName>,
}

impl KeepOut {
    pub fn is_empty(&self) -> bool {
        !self.holds() && self.open.is_empty()
    }

    /// Does it keep anything solid?
    pub fn holds(&self) -> bool {
        !(self.faces.is_empty() && self.bodies.is_empty())
    }
}

/// The sleeve a keep-out zone gets when the feature has none yet, mm.
pub const DEFAULT_SLEEVE: f64 = 2.0;

/// A boolean of two fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldOp {
    #[default]
    Union,
    /// The first minus the second.
    Subtract,
    Intersect,
}

impl FieldOp {
    pub const ALL: [FieldOp; 3] = [FieldOp::Union, FieldOp::Subtract, FieldOp::Intersect];
}
