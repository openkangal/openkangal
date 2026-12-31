// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data of the sheet metal parameters and walls (docs/design/sheetmetal-core.md);
//! flanges, bends and cutouts are in `crate::sheet_metal`.

use super::{is_default, FeatureId};
use crate::naming::Meet;
use crate::workshop::{BendRow, Between};
use serde::{Deserialize, Serialize};

/// The K factor of the sheet metal parameters (sheetmetal-core.md §2): the
/// neutral fibre's place in the thickness, measured from the inner side of
/// a bend.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SmKFactor {
    /// The DIN rule, `log10(clamp(20·R/T, 1, 100)) / 4`, evaluated when
    /// used: a change of the thickness or the radius re-drives it.
    Din,
    /// A typed value in `0..=0.6` (parameter `KFactor`).
    Value(f64),
}

impl SmKFactor {
    /// The kernel's factor.
    pub fn kernel(self) -> kangal_kernel::sheet::KFactor {
        match self {
            SmKFactor::Din => kangal_kernel::sheet::KFactor::Din,
            SmKFactor::Value(k) => kangal_kernel::sheet::KFactor::Value(k),
        }
    }
}

/// How a bend ends at the two ends of its edge (Bend Extremities):
/// the relief beside a wall that stands on a part of its edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmExtremity {
    /// The bend is as long as the edge, with no relief.
    #[default]
    Minimum,
    /// Square relief: a slot `relief_l1` deep and `relief_l2` wide.
    Square,
    /// Round relief: the same slot with a round bottom.
    Round,
}

/// How the corner where two bends meet is relieved (the corner relief
/// of the sheet metal parameters, docs/design/sheetmetal-corners.md). The
/// bends are shortened to the corner and the support is notched there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmCornerRelief {
    /// No relief: the bends stop at the corner, the support is not cut.
    #[default]
    None,
    /// A square notch of side `corner_radius` at the corner.
    Square,
    /// A round notch of radius `corner_radius` centred on the corner.
    Round,
    /// A tear-drop notch: a circle of radius `corner_radius` tangent to
    /// both edges of the corner.
    TearDrop,
}

/// Sheet Metal Parameters (`Sheet Metal Parameter.1`,
/// sheetmetal-core.md §2): the thickness, bend radius and K factor every
/// wall and bend of the part uses. One per part, a part-level item above
/// the bodies; every value is a parameter, so formulas can drive it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetMetalParameters {
    /// `T`, mm, > 0 (parameter `Thickness`).
    pub thickness: f64,
    /// The default inner bend radius `R`, mm, > 0 (parameter `BendRadius`).
    pub bend_radius: f64,
    /// The least bend radius allowed, mm (parameter `MinimumBendRadius`). A
    /// bend radius below it is refused.
    pub min_bend_radius: f64,
    pub k_factor: SmKFactor,
    /// The relief lengths L1 (radial) and L2 (axial), mm (parameters
    /// `ReliefRadialLength`, `ReliefAxialLength`): how deep a bend relief
    /// reaches into the wall past the bend, and how wide it is.
    pub relief_l1: f64,
    pub relief_l2: f64,
    #[serde(default)]
    pub extremity: SmExtremity,
    /// The corner relief where two walls on edge meet.
    #[serde(default, skip_serializing_if = "is_default")]
    pub corner_relief: SmCornerRelief,
    /// The corner relief's size, mm (parameter `CornerReliefRadius`);
    /// `None` takes the default, `T + R`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<f64>,
    /// The bends the shop measured, copied from its table: they decide the K
    /// factor of every bend that has none of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bends: Option<SmBendTable>,
    /// A formula of the part's own for the K factor, of `R`, `T` and the
    /// angle `a` the sheet turns; it goes before `k_factor`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub k_formula: Option<String>,
}

/// What counts for a bend the rows of the shop say nothing of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmOutside {
    /// It is refused: the row is to be measured.
    #[default]
    Refuse,
    /// The K factor of the part.
    Part,
}

/// The rows of a shop's bend table that a part took over. It keeps them, so
/// it is the same wherever it is opened; a change in the shop comes in only
/// when it is asked for.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SmBendTable {
    /// The name of the shop.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub shop: String,
    /// The material the rows are of, as the shop calls it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub material: String,
    pub rows: Vec<BendRow>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub between: Between,
    #[serde(default, skip_serializing_if = "is_default")]
    pub outside: SmOutside,
}

impl SheetMetalParameters {
    /// The defaults (measured): T 2 mm, R 4 mm, DIN K factor, L1 1 mm,
    /// L2 2 mm.
    pub fn new() -> SheetMetalParameters {
        SheetMetalParameters {
            thickness: 2.0,
            bend_radius: 4.0,
            min_bend_radius: 0.0,
            k_factor: SmKFactor::Din,
            relief_l1: 1.0,
            relief_l2: 2.0,
            extremity: SmExtremity::Minimum,
            corner_relief: SmCornerRelief::None,
            corner_radius: None,
            bends: None,
            k_formula: None,
        }
    }

    /// The corner relief's size, mm: the typed one, else `T + R`.
    pub fn corner_size(&self) -> f64 {
        self.corner_radius
            .unwrap_or(self.thickness + self.bend_radius)
    }

    /// The kernel's parameters.
    pub fn sheet(&self) -> kangal_kernel::sheet::SheetParams {
        use kangal_kernel::sheet::CornerRelief;
        let size = self.corner_size();
        let corner = match self.corner_relief {
            SmCornerRelief::None => CornerRelief::None,
            SmCornerRelief::Square => CornerRelief::Square(size),
            SmCornerRelief::Round => CornerRelief::Round(size),
            SmCornerRelief::TearDrop => CornerRelief::TearDrop(size),
        };
        kangal_kernel::sheet::SheetParams::new(self.thickness, self.bend_radius)
            .with_k_factor(self.k_factor.kernel())
            .with_corner(corner)
    }

    /// The part's typed K factor or that of the DIN rule for a bend of inner
    /// radius `radius`. The rows of a shop and a formula go before it
    /// (`crate::sheet_metal::bend_k`).
    pub fn k(&self, radius: f64) -> f64 {
        self.k_factor.kernel().value(radius, self.thickness)
    }
}

impl Default for SheetMetalParameters {
    fn default() -> Self {
        SheetMetalParameters::new()
    }
}

/// Where a Wall's sketch lies in its thickness (the sketch position).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmSketchPosition {
    /// The sketch on one face of the plate, the thickness to one side.
    #[default]
    Extreme,
    /// The sketch in the middle of the thickness.
    Middle,
}

/// Wall (Sheet Metal): a plate of the
/// part's thickness from a closed sketch profile of one domain, or the walls
/// and bends of an open line. The first one of its body starts the sheet
/// (sheetmetal-core.md); a further one grows the wall in whose plane it lies or
/// is joined to the nearest edge by a bend (sheetmetal-walls.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmWall {
    /// The profile's sketch; `None` until one is picked.
    pub sketch: Option<FeatureId>,
    /// Invert Material Side: the thickness goes against the sketch plane's
    /// normal (an extreme sketch only).
    #[serde(default)]
    pub invert: bool,
    #[serde(default)]
    pub position: SmSketchPosition,
    /// Its good side: the flat pattern is laid so that it is up or down, as
    /// the cutting asks for.
    #[serde(default, skip_serializing_if = "is_default")]
    pub good: SmGoodSide,
    /// The walls of an open line; `None` for a closed profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<SmWallLine>,
    /// The inner radius of the bends the wall makes itself, in the sharp
    /// corners of a line or where it joins the sheet, mm (parameter
    /// `BendRadius`); `None` takes the part's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
}

/// The walls an open line of lines and arcs makes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmWallLine {
    /// How far they go along the sketch normal, mm (parameter `Length`).
    pub length: f64,
    /// And how far against it, mm (parameter `SecondLength`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub back: f64,
    /// The wall that stays where it is when the sheet is laid flat, from 1 on.
    #[serde(default = "first", skip_serializing_if = "is_first")]
    pub stays: u32,
}

impl Default for SmWallLine {
    fn default() -> Self {
        SmWallLine {
            length: 50.0,
            back: 0.0,
            stays: first(),
        }
    }
}

fn first() -> u32 {
    1
}

fn is_first(v: &u32) -> bool {
    *v == first()
}

/// The side of the sheet that is to be seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmGoodSide {
    /// Both are alike.
    #[default]
    None,
    /// The face of the first wall at the bottom of its thickness along the
    /// sketch normal (`StartCap`).
    Bottom,
    /// The other one (`EndCap`).
    Top,
}

impl SmWall {
    /// The values a new dialog starts with: no sketch, the thickness along
    /// the sketch normal from an extreme sketch, the values a new wall starts with.
    pub fn new() -> SmWall {
        SmWall {
            sketch: None,
            invert: false,
            position: SmSketchPosition::Extreme,
            good: SmGoodSide::None,
            line: None,
            radius: None,
        }
    }

    /// The kernel's material side.
    pub fn side(&self) -> kangal_kernel::sheet::MaterialSide {
        use kangal_kernel::sheet::MaterialSide;
        match (self.position, self.invert) {
            (SmSketchPosition::Middle, _) => MaterialSide::Symmetric,
            (SmSketchPosition::Extreme, false) => MaterialSide::Positive,
            (SmSketchPosition::Extreme, true) => MaterialSide::Negative,
        }
    }

    /// The features it reads: its sketch.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.sketch.into_iter()
    }
}

impl Default for SmWall {
    fn default() -> Self {
        SmWall::new()
    }
}

/// Where a Wall On Edge's height is measured from (the height types).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmHeightType {
    /// From the outer mould line, along the outer face (the default).
    #[default]
    OuterMould,
    /// From the inner mould line, along the inner face.
    InnerMould,
    /// The straight part of the wall only, from the bend's tangent line.
    Straight,
}

impl SmHeightType {
    /// The kernel's height type.
    pub fn kernel(self) -> kangal_kernel::sheet::HeightType {
        use kangal_kernel::sheet::HeightType;
        match self {
            SmHeightType::OuterMould => HeightType::OuterMould,
            SmHeightType::InnerMould => HeightType::InnerMould,
            SmHeightType::Straight => HeightType::Straight,
        }
    }
}

/// Wall On Edge (Automatic type, With Bend): a wall
/// standing on a straight edge of a wall of the body, joined to it by a
/// cylindrical bend of the part's radius (or its own).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmWallOnEdge {
    /// The edges, by name in the body before the feature: one wall and
    /// bend on each, made in list order (Multi Edge Input).
    pub edges: Vec<Meet>,
    /// The wall's height, mm, measured as `height_type` says (parameter
    /// `Height`).
    pub height: f64,
    /// Where the height is measured from.
    #[serde(default, skip_serializing_if = "is_default")]
    pub height_type: SmHeightType,
    /// Angle: the angle between the support wall and the new wall,
    /// radians in `(0, π)`, 90° by default (parameter `Angle`). The bend
    /// turns the sheet by `π − angle`.
    pub angle: f64,
    /// The clearance between the wall and the edge, mm, >= 0 (parameter
    /// `Clearance`): the wall's mould line moves back from the edge by it.
    pub clearance: f64,
    /// Reverse Position: the wall turns to the other side of the support.
    #[serde(default)]
    pub reverse: bool,
    /// Invert Material Side: the wall's thickness lies on the other side of
    /// its mould line (the wall moves back by the thickness).
    #[serde(default)]
    pub invert: bool,
    /// The bend's own inner radius, mm (parameter `BendRadius`); `None`
    /// takes the sheet metal parameters' radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// The bend's own K factor; `None` takes the parameters' factor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub k_factor: Option<SmKFactor>,
    /// The part of each edge it stands on; `None` takes the whole edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<crate::sheet_metal::SmLimits>,
    /// What lies at the edge.
    #[serde(default, skip_serializing_if = "is_default")]
    pub place: crate::sheet_metal::SmBendPlace,
    /// How far its ends lean; `None`: square to the edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<crate::sheet_metal::SmEnds>,
    /// It goes up to this face; `height` does not count then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to: Option<crate::sheet_metal::SmUpTo>,
    /// It takes its angle from this face; `angle` does not count then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle_by: Option<crate::sheet_metal::SmAngleBy>,
}

impl SmWallOnEdge {
    /// The values a new dialog starts with: a 20 mm wall square
    /// on its support.
    pub fn new() -> SmWallOnEdge {
        SmWallOnEdge {
            edges: Vec::new(),
            height: 20.0,
            height_type: SmHeightType::OuterMould,
            angle: 90.0_f64.to_radians(),
            clearance: 0.0,
            reverse: false,
            invert: false,
            radius: None,
            k_factor: None,
            limits: None,
            place: crate::sheet_metal::SmBendPlace::Mould,
            ends: None,
            up_to: None,
            angle_by: None,
        }
    }

    /// The angle the sheet turns at the bend, radians: `π − angle`.
    pub fn turn(&self) -> f64 {
        std::f64::consts::PI - self.angle
    }

    /// Features whose faces its edges name.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let edges = self.edges.iter().flat_map(|m| m.faces.iter());
        let up_to = self.up_to.iter().flat_map(|u| &u.face);
        let by = self.angle_by.iter().flat_map(|b| &b.face);
        edges
            .map(|n| n.feature)
            .chain(up_to.chain(by).flat_map(|r| r.features()))
    }
}

impl Default for SmWallOnEdge {
    fn default() -> Self {
        SmWallOnEdge::new()
    }
}
