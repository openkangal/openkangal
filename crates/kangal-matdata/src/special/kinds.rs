// SPDX-License-Identifier: AGPL-3.0-or-later
//! The special laws with everything they ask for. `kangal-laws` holds what
//! they compute; the keys here are the names of its numbers.

use super::breaking::*;
use super::Allowed::{self, *};
use super::{CurveOf, NumberOf};
use serde::{Deserialize, Serialize};

/// Which special law a material follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LawKind {
    /// Metal whose yield surface moves under cycles of load.
    #[default]
    DriftingYield,
    /// Metal that yields earlier in one direction than in another.
    YieldByDirection,
    /// Creep with a first, an even and a last stage.
    CreepInStages,
    /// Solder: it always flows a little, the faster the more it carries.
    FlowBySpeed,
    /// An alloy that takes a large strain and gives it back.
    ReturningAlloy,
    /// A seal sheet by its measured curves.
    SealSheet,
    /// Foam by the curve of a pressed block.
    CrushingFoam,
    /// Foam by a surface that sees pressure from all sides.
    FoamAllRound,
    /// Honeycomb and the like: each stress by a curve of its own.
    CurvesByDirection,
    /// Soil, sand, rock.
    Ground,
    /// Concrete, stone: it cracks pulled and crushes pressed.
    Concrete,
    /// Cast iron with flakes.
    CastIron,
    /// Glass: elastic, judged by its chance to break.
    Glass,
    /// Metal that warms itself when it is strained fast.
    HeatedMetal,
    /// Metal that tears by its holes.
    GrowingHoles,
    /// Not laws but how a metal breaks: points over the state of stress.
    BreaksByPoints,
    BreaksByFormula,
    BreaksByPlane,
}

pub(super) const fn needed(
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    allowed: Allowed,
    says: &'static str,
) -> NumberOf {
    NumberOf {
        key,
        label,
        unit,
        allowed,
        usual: None,
        says,
    }
}

pub(super) const fn usual(value: f64, of: NumberOf) -> NumberOf {
    NumberOf {
        usual: Some(value),
        ..of
    }
}

const TURN_SAYS: &str =
    "The axes of the material turned from those of the part: about z first, then y, then x";
pub(super) const TURN_Z: NumberOf = usual(
    0.0,
    needed("turn_z", "Turned about z", "\u{b0}", Any, TURN_SAYS),
);
pub(super) const TURN_Y: NumberOf = usual(
    0.0,
    needed("turn_y", "Turned about y", "\u{b0}", Any, TURN_SAYS),
);
pub(super) const TURN_X: NumberOf = usual(
    0.0,
    needed("turn_x", "Turned about x", "\u{b0}", Any, TURN_SAYS),
);

const DRIFTING: &[NumberOf] = &[
    needed(
        "first",
        "First yield stress",
        "MPa",
        AboveZero,
        "Half the width of the elastic range at the start",
    ),
    usual(
        0.0,
        needed(
            "gain",
            "Width gained",
            "MPa",
            FromZero,
            "How much the half width grows in the end",
        ),
    ),
    usual(
        0.0,
        needed(
            "speed",
            "Speed of that gain",
            "",
            FromZero,
            "It is gained by 1 - exp(-speed times plastic strain)",
        ),
    ),
    needed(
        "stiffness1",
        "Part 1, stiffness",
        "MPa",
        FromZero,
        "How fast this part of the middle moves with the plastic strain",
    ),
    needed(
        "forgets1",
        "Part 1, forgetting",
        "",
        FromZero,
        "It ends at stiffness over forgetting; 0: it never ends and does not drift",
    ),
    usual(
        0.0,
        needed(
            "stiffness2",
            "Part 2, stiffness",
            "MPa",
            FromZero,
            "A second part, for larger strains",
        ),
    ),
    usual(
        0.0,
        needed(
            "forgets2",
            "Part 2, forgetting",
            "",
            FromZero,
            "Smaller than that of part 1",
        ),
    ),
    usual(
        0.0,
        needed(
            "stiffness3",
            "Part 3, stiffness",
            "MPa",
            FromZero,
            "A third part",
        ),
    ),
    usual(
        0.0,
        needed(
            "forgets3",
            "Part 3, forgetting",
            "",
            FromZero,
            "The smallest one rules how far it drifts: from a test with a mean stress",
        ),
    ),
];

const RATIO: &str = "Yield stress along this axis over that of the stress-strain curve";
const RATIO_SHEAR: &str =
    "Yield stress in this shear times 1.732 over that of the stress-strain curve";
const DIRECTION: &[NumberOf] = &[
    usual(1.0, needed("ratio_x", "Yield ratio, x", "", AboveZero, RATIO)),
    usual(1.0, needed("ratio_y", "Yield ratio, y", "", AboveZero, RATIO)),
    usual(1.0, needed("ratio_z", "Yield ratio, z", "", AboveZero, RATIO)),
    usual(1.0, needed("ratio_yz", "Yield ratio, shear yz", "", AboveZero, RATIO_SHEAR)),
    usual(1.0, needed("ratio_xz", "Yield ratio, shear xz", "", AboveZero, RATIO_SHEAR)),
    usual(1.0, needed("ratio_xy", "Yield ratio, shear xy", "", AboveZero, RATIO_SHEAR)),
    usual(0.0, needed("narrows_x", "Narrowing, along x", "", FromZero, "Of a sheet in x and y: strain across over strain through the thickness. With all three given they count instead of the ratios")),
    usual(0.0, needed("narrows_45", "Narrowing, at 45\u{b0}", "", FromZero, "The same for a strip cut at 45\u{b0}")),
    usual(0.0, needed("narrows_y", "Narrowing, along y", "", FromZero, "The same for a strip cut along y")),
    TURN_Z,
    TURN_Y,
    TURN_X,
];

const CREEP: &[NumberOf] = &[
    needed(
        "reference",
        "Stress of the values",
        "MPa",
        AboveZero,
        "All strains, speeds and the life below are those under this stress",
    ),
    needed(
        "celsius",
        "Temperature of the values",
        "\u{b0}C",
        Any,
        "And at this temperature",
    ),
    usual(
        0.0,
        needed(
            "activation",
            "Activation energy",
            "kJ/mol",
            FromZero,
            "How much faster it creeps when it is hotter; 0: the same at every temperature",
        ),
    ),
    usual(
        0.0,
        needed(
            "first",
            "First stage, strain",
            "",
            FromZero,
            "The strain the first stage ends at",
        ),
    ),
    usual(
        1.0,
        needed(
            "first_exponent",
            "First stage, exponent of the strain",
            "",
            FromZero,
            "It goes with the stress to this power",
        ),
    ),
    usual(
        0.0,
        needed(
            "settles",
            "First stage, speed",
            "1/h",
            FromZero,
            "It gets there by 1 - exp(-speed times hours)",
        ),
    ),
    usual(
        1.0,
        needed(
            "settles_exponent",
            "First stage, exponent of the speed",
            "",
            FromZero,
            "The speed goes with the stress to this power",
        ),
    ),
    needed(
        "even",
        "Even stage, speed",
        "1/h",
        FromZero,
        "Strain by the hour",
    ),
    needed(
        "even_exponent",
        "Even stage, exponent",
        "",
        FromZero,
        "The speed goes with the stress to this power, 1 or more",
    ),
    usual(
        0.0,
        needed(
            "life",
            "Life until it breaks",
            "h",
            FromZero,
            "Damage grows until then and speeds the even stage up; 0: no damage",
        ),
    ),
    usual(
        5.0,
        needed(
            "life_exponent",
            "Life, exponent",
            "",
            AboveZero,
            "The life falls with the stress to this power",
        ),
    ),
];

const SPEED: &[NumberOf] = &[
    needed(
        "factor",
        "A",
        "1/s",
        AboveZero,
        "Speed of flow = A exp(-Q / RT) sinh(x stress / resistance)^(1 / m)",
    ),
    needed(
        "energy",
        "Q / R",
        "K",
        FromZero,
        "Activation energy over the gas constant",
    ),
    needed("multiplier", "x", "", AboveZero, "Of the stress"),
    needed(
        "sensitivity",
        "m",
        "",
        AboveZero,
        "How the stress goes with the speed",
    ),
    needed(
        "ends_at",
        "Resistance it ends at",
        "MPa",
        AboveZero,
        "For a speed of A exp(-Q / RT)",
    ),
    needed(
        "end_exponent",
        "n",
        "",
        FromZero,
        "How that end goes with the speed",
    ),
    needed(
        "hardening",
        "h0",
        "MPa",
        FromZero,
        "How fast the resistance goes to its end",
    ),
    needed(
        "hardening_exponent",
        "a",
        "",
        AboveZero,
        "How it slows down near its end, 1 or more",
    ),
    needed(
        "starts_at",
        "Resistance at the start",
        "MPa",
        AboveZero,
        "Before it flowed",
    ),
];

const ALLOY: &[NumberOf] = &[
    needed(
        "largest",
        "Largest strain that returns",
        "",
        AboveZero,
        "The strain when all of it changed its phase",
    ),
    needed(
        "by_kelvin",
        "Stress by temperature",
        "MPa/K",
        AboveZero,
        "All four stresses of the loop rise by it",
    ),
    needed(
        "second_begins",
        "Second phase begins",
        "\u{b0}C",
        Any,
        "On cooling without a load",
    ),
    needed(
        "second_ends",
        "Second phase complete",
        "\u{b0}C",
        Any,
        "On cooling without a load",
    ),
    needed(
        "first_begins",
        "First phase begins to come back",
        "\u{b0}C",
        Any,
        "On warming without a load",
    ),
    needed(
        "first_ends",
        "First phase complete",
        "\u{b0}C",
        Any,
        "On warming without a load; it returns by itself only above it",
    ),
];

const SEAL: &[NumberOf] = &[
    needed(
        "shear",
        "Shear modulus",
        "MPa",
        AboveZero,
        "Against being shifted, and stretched along the sheet",
    ),
    TURN_Z,
    TURN_Y,
    TURN_X,
];
const CLOSING: [&str; 2] = ["Closing over the thickness", "Pressure, MPa"];
const BACK_SAYS: &str =
    "From no pressure to the closing it was let go at; a point of the curve above";
const SEAL_CURVES: &[CurveOf] = &[
    CurveOf {
        key: "up",
        label: "Pressed the first time",
        axes: CLOSING,
        needed: true,
        says: "From 0 0 on, across z of the material",
    },
    CurveOf {
        key: "back1",
        label: "Let go, curve 1",
        axes: CLOSING,
        needed: false,
        says: BACK_SAYS,
    },
    CurveOf {
        key: "back2",
        label: "Let go, curve 2",
        axes: CLOSING,
        needed: false,
        says: BACK_SAYS,
    },
    CurveOf {
        key: "back3",
        label: "Let go, curve 3",
        axes: CLOSING,
        needed: false,
        says: BACK_SAYS,
    },
];

impl LawKind {
    pub const ALL: [LawKind; 15] = [
        LawKind::DriftingYield,
        LawKind::YieldByDirection,
        LawKind::CreepInStages,
        LawKind::FlowBySpeed,
        LawKind::ReturningAlloy,
        LawKind::SealSheet,
        LawKind::CrushingFoam,
        LawKind::FoamAllRound,
        LawKind::CurvesByDirection,
        LawKind::Ground,
        LawKind::Concrete,
        LawKind::CastIron,
        LawKind::Glass,
        LawKind::HeatedMetal,
        LawKind::GrowingHoles,
    ];

    /// How a metal can break by the state of stress.
    pub const BREAKING: [LawKind; 3] = [
        LawKind::BreaksByPoints,
        LawKind::BreaksByFormula,
        LawKind::BreaksByPlane,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LawKind::DriftingYield => "Metal under cycles, its yield drifts",
            LawKind::YieldByDirection => "Metal that yields by direction",
            LawKind::CreepInStages => "Creep in three stages",
            LawKind::FlowBySpeed => "Solder, flows by speed",
            LawKind::ReturningAlloy => "Alloy that returns",
            LawKind::SealSheet => "Seal sheet",
            LawKind::CrushingFoam => "Foam that crushes",
            LawKind::FoamAllRound => "Foam pressed from all sides",
            LawKind::CurvesByDirection => "Honeycomb, a curve for each direction",
            LawKind::Ground => "Ground: soil, sand, rock",
            LawKind::Concrete => "Concrete and stone, cracks",
            LawKind::CastIron => "Cast iron, weaker pulled than pressed",
            LawKind::Glass => "Glass, by its chance to break",
            LawKind::HeatedMetal => "Metal that warms when strained fast",
            LawKind::GrowingHoles => "Metal with growing holes",
            LawKind::BreaksByPoints => "Points over the state of stress",
            LawKind::BreaksByFormula => "Formula by state, speed and heat",
            LawKind::BreaksByPlane => "Shear and pull on the worst plane",
        }
    }

    /// The numbers it asks for, in the order of a window.
    pub fn numbers(self) -> &'static [NumberOf] {
        match self {
            LawKind::DriftingYield => DRIFTING,
            LawKind::YieldByDirection => DIRECTION,
            LawKind::CreepInStages => CREEP,
            LawKind::FlowBySpeed => SPEED,
            LawKind::ReturningAlloy => ALLOY,
            LawKind::SealSheet => SEAL,
            LawKind::CrushingFoam => FOAM,
            LawKind::FoamAllRound => FOAM_ALL_ROUND,
            LawKind::CurvesByDirection => APART,
            LawKind::Ground => GROUND,
            LawKind::Concrete => CONCRETE,
            LawKind::CastIron => &[],
            LawKind::Glass => GLASS,
            LawKind::HeatedMetal => HEATED,
            LawKind::GrowingHoles => HOLES,
            LawKind::BreaksByPoints => BY_POINTS,
            LawKind::BreaksByFormula => BY_FORMULA,
            LawKind::BreaksByPlane => BY_PLANE,
        }
    }

    pub fn curves(self) -> &'static [CurveOf] {
        match self {
            LawKind::SealSheet => SEAL_CURVES,
            LawKind::CrushingFoam => FOAM_CURVES,
            LawKind::CurvesByDirection => APART_CURVES,
            LawKind::CastIron => IRON_CURVES,
            LawKind::BreaksByPoints => BY_POINTS_CURVES,
            _ => &[],
        }
    }

    /// Does it yield, crack or crush, and is it elastic where a study lets
    /// nothing yield?
    pub fn yields(self) -> bool {
        use LawKind::*;
        matches!(
            self,
            DriftingYield
                | YieldByDirection
                | Ground
                | Concrete
                | CastIron
                | HeatedMetal
                | GrowingHoles
        ) || self.crushes()
    }

    /// Does it lose room when it is pressed? What it gathers then is no
    /// plastic strain that a metal breaks at.
    pub fn crushes(self) -> bool {
        use LawKind::*;
        matches!(self, CrushingFoam | FoamAllRound | CurvesByDirection)
    }

    /// Does it tell nothing while a load has no duration?
    pub fn needs_time(self) -> bool {
        matches!(self, LawKind::CreepInStages | LawKind::FlowBySpeed)
    }
}
