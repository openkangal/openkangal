// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values of a shop that belong together: those of one kind of printer,
//! those of moulding or casting, those of a material that is cut.

use super::{Limit, Shop};

impl Limit {
    /// The bend radii a shop has dies for; 0: none in this place.
    pub const TUBE_DIES: [Limit; 6] = [
        Limit::TubeDie1,
        Limit::TubeDie2,
        Limit::TubeDie3,
        Limit::TubeDie4,
        Limit::TubeDie5,
        Limit::TubeDie6,
    ];
}

/// A way of building in layers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Printing {
    #[default]
    Filament,
    Resin,
    Powder,
}

impl Printing {
    pub const ALL: [Printing; 3] = [Printing::Filament, Printing::Resin, Printing::Powder];
}

/// The values of one kind of printer; angles in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintLimits {
    /// The flattest underside that needs no support, from the horizontal; 0:
    /// what is built lies in its powder and needs none.
    pub overhang: f64,
    pub bridge: f64,
    pub wall: f64,
    pub gap: f64,
    pub hole: f64,
    /// The opening powder or resin gets out through; 0: none is left inside.
    pub escape: f64,
    /// The largest cup that may hold resin, mm³; 0: no matter.
    pub cup: f64,
    pub size: [f64; 3],
    /// cm³ in an hour.
    pub speed: f64,
    /// mm in an hour.
    pub rise: f64,
    pub density: f64,
    /// How much of the room under an overhang is filled, 0 to 1.
    pub support: f64,
    pub setup: f64,
}

impl PrintLimits {
    /// Where its values are in the table, in the order of the fields.
    pub fn limits(kind: Printing) -> [Limit; 17] {
        use Limit::*;
        match kind {
            Printing::Filament => [
                FilamentOverhang,
                FilamentBridge,
                FilamentWall,
                FilamentGap,
                FilamentHole,
                FilamentEscape,
                FilamentCup,
                FilamentSizeX,
                FilamentSizeY,
                FilamentSizeZ,
                FilamentSpeed,
                FilamentRise,
                FilamentRate,
                FilamentPrice,
                FilamentDensity,
                FilamentSupport,
                FilamentSetup,
            ],
            Printing::Resin => [
                ResinOverhang,
                ResinBridge,
                ResinWall,
                ResinGap,
                ResinHole,
                ResinEscape,
                ResinCup,
                ResinSizeX,
                ResinSizeY,
                ResinSizeZ,
                ResinSpeed,
                ResinRise,
                ResinRate,
                ResinPrice,
                ResinDensity,
                ResinSupport,
                ResinSetup,
            ],
            Printing::Powder => [
                PowderOverhang,
                PowderBridge,
                PowderWall,
                PowderGap,
                PowderHole,
                PowderEscape,
                PowderCup,
                PowderSizeX,
                PowderSizeY,
                PowderSizeZ,
                PowderSpeed,
                PowderRise,
                PowderRate,
                PowderPrice,
                PowderDensity,
                PowderSupport,
                PowderSetup,
            ],
        }
    }

    pub fn of(shop: &Shop, kind: Printing) -> PrintLimits {
        let v = PrintLimits::limits(kind).map(|l| shop.get(l));
        PrintLimits {
            overhang: v[0].to_radians(),
            bridge: v[1],
            wall: v[2],
            gap: v[3],
            hole: v[4],
            escape: v[5],
            cup: v[6],
            size: [v[7], v[8], v[9]],
            speed: v[10],
            rise: v[11],
            density: v[14],
            support: v[15] / 100.0,
            setup: v[16],
        }
    }
}

/// A way of filling a mould.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Moulding {
    /// Plastic pressed into a cooled mould.
    #[default]
    Plastic,
    /// Metal pressed into a steel die.
    Metal,
}

/// The values of moulding or casting; angles in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MouldLimits {
    pub draft: f64,
    pub wall: [f64; 2],
    /// How far a wall may be from the usual one, 0 to 1.
    pub spread: f64,
    /// The largest ball that fits, against the usual wall.
    pub spot: f64,
    pub rib: f64,
    pub rib_height: f64,
    /// Seconds for each mm² of wall squared.
    pub cooling: f64,
    /// On the projected area, N/mm².
    pub pressure: f64,
    pub handling: f64,
}

impl MouldLimits {
    pub fn limits(kind: Moulding) -> [Limit; 14] {
        use Limit::*;
        match kind {
            Moulding::Plastic => [
                MouldingDraft,
                MouldingWallLeast,
                MouldingWallMost,
                MouldingSpread,
                MouldingSpot,
                MouldingRib,
                MouldingRibHeight,
                MouldingCooling,
                MouldingPressure,
                MouldingHandling,
                MouldingTool,
                MouldingToolSlide,
                MouldingRate,
                MouldingPrice,
            ],
            Moulding::Metal => [
                CastingDraft,
                CastingWallLeast,
                CastingWallMost,
                CastingSpread,
                CastingSpot,
                CastingRib,
                CastingRibHeight,
                CastingCooling,
                CastingPressure,
                CastingHandling,
                CastingTool,
                CastingToolSlide,
                CastingRate,
                CastingPrice,
            ],
        }
    }

    pub fn of(shop: &Shop, kind: Moulding) -> MouldLimits {
        let v = MouldLimits::limits(kind).map(|l| shop.get(l));
        MouldLimits {
            draft: v[0].to_radians(),
            wall: [v[1], v[2]],
            spread: v[3] / 100.0,
            spot: v[4],
            rib: v[5],
            rib_height: v[6],
            cooling: v[7],
            pressure: v[8],
            handling: v[9],
        }
    }
}

/// How a material is cut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stuff {
    /// Aluminium, magnesium and the like.
    #[default]
    LightMetal,
    Steel,
    Plastic,
}

impl Stuff {
    pub const ALL: [Stuff; 3] = [Stuff::LightMetal, Stuff::Steel, Stuff::Plastic];

    /// The thinnest wall, the roughing rate and the price by weight.
    pub fn limits(self) -> [Limit; 3] {
        match self {
            Stuff::LightMetal => [Limit::WallMetal, Limit::RoughLight, Limit::PriceLight],
            Stuff::Steel => [Limit::WallMetal, Limit::RoughSteel, Limit::PriceSteel],
            Stuff::Plastic => [Limit::WallPlastic, Limit::RoughPlastic, Limit::PricePlastic],
        }
    }
}
