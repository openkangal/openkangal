// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values of a shop: name, key, where it is used, unit, default, range
//! and source. A default without a page that was read for it says so
//! ([`Source::ToCheck`]). Prices have none: the column stands empty (0) and
//! nothing reads it ([`Limit::is_price`]).

use super::{About, Area, Source, Unit};

/// Pages the defaults were read from on 2026-12-26.
const HUBS: Source =
    Source::Read("https://www.hubs.com/knowledge-base/how-design-parts-cnc-machining/");
const CORE: Source =
    Source::Read("https://www.core77.com/posts/74401/Design-Rules-for-3D-Printing");
const GEOMIQ: Source = Source::Read("https://geomiq.com/sheet-metal-design-guide/");
const CASTING: Source = Source::Read("https://en.wikipedia.org/wiki/Die_casting");
const PLASTIC: Source = Source::Read("https://en.wikipedia.org/wiki/Design_of_plastic_components");
const CUTTING: Source = Source::Read("https://en.wikipedia.org/wiki/Cutting_force_(machining)");
const CHECK: Source = Source::ToCheck;
/// No price is given with the program: each is asked of the user.
const ASKED: Source = Source::Asked;

macro_rules! limits {
    ($($name:ident $key:literal $area:ident $unit:ident $default:literal [$lo:literal, $hi:literal] $source:ident;)+) => {
        /// A value of a shop.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Limit { $($name),+ }

        impl Limit {
            pub const ALL: &'static [Limit] = &[$(Limit::$name),+];

            pub const fn about(self) -> About {
                match self {
                    $(Limit::$name => About {
                        limit: self,
                        key: $key,
                        area: Area::$area,
                        unit: Unit::$unit,
                        default: $default,
                        range: [$lo, $hi],
                        source: $source,
                    }),+
                }
            }
        }
    };
}

limits! {
    MillSmallest "mill_smallest" Machining Length 2.5 [0.05, 50.0] HUBS;
    MillDepth "mill_depth" Machining Ratio 4.0 [1.0, 100.0] HUBS;
    MillDeepest "mill_deepest" Machining Ratio 30.0 [1.0, 100.0] HUBS;
    WallMetal "wall_metal" Machining Length 0.8 [0.01, 50.0] HUBS;
    WallPlastic "wall_plastic" Machining Length 1.5 [0.01, 50.0] HUBS;
    DrillDepth "drill_depth" Machining Ratio 10.0 [1.0, 200.0] HUBS;
    DrillDeepest "drill_deepest" Machining Ratio 40.0 [1.0, 400.0] HUBS;
    DrillSmallest "drill_smallest" Machining Length 1.0 [0.01, 20.0] HUBS;
    DrillLargest "drill_largest" Machining Length 20.0 [1.0, 200.0] HUBS;
    DrillStep "drill_step" Machining Length 0.1 [0.01, 5.0] CHECK;
    DrillStepLarge "drill_step_large" Machining Length 0.5 [0.01, 10.0] CHECK;
    DrillStepTo "drill_step_to" Machining Length 13.0 [1.0, 100.0] CHECK;
    SetupsMost "setups_most" Machining Count 3.0 [1.0, 50.0] CHECK;
    TableTilt "table_tilt" Machining Angle 90.0 [0.0, 180.0] CHECK;
    StockExtra "stock_extra" Machining Length 2.0 [0.0, 100.0] CHECK;
    RoughLight "rough_light" Machining VolumeRate 60.0 [0.01, 100000.0] CHECK;
    RoughSteel "rough_steel" Machining VolumeRate 15.0 [0.01, 100000.0] CHECK;
    RoughPlastic "rough_plastic" Machining VolumeRate 100.0 [0.01, 100000.0] CHECK;
    FinishRate "finish_rate" Machining AreaRate 20.0 [0.01, 100000.0] CHECK;
    DrillFeed "drill_feed" Machining Feed 150.0 [0.1, 100000.0] CHECK;
    SetupTime "setup_time" Machining Minutes 20.0 [0.0, 10000.0] CHECK;
    LoadTime "load_time" Machining Minutes 3.0 [0.0, 10000.0] CHECK;
    TapTime "tap_time" Machining Seconds 20.0 [0.0, 100000.0] CHECK;
    FitTime "fit_time" Machining Seconds 40.0 [0.0, 100000.0] CHECK;
    FitWidth "fit_width" Machining Length 0.06 [0.0, 10.0] CHECK;
    BarSlender "bar_slender" Machining Ratio 3.0 [0.1, 1000.0] CHECK;
    SawWidth "saw_width" Machining Length 3.0 [0.0, 50.0] CHECK;
    SawRate "saw_rate" Machining AreaRate 40.0 [0.01, 100000.0] CHECK;
    SawSetup "saw_setup" Machining Minutes 5.0 [0.0, 10000.0] CHECK;
    SawHour "saw_hour" Machining MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    MillRate "mill_rate" Machining MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    MillRateTilt "mill_rate_tilt" Machining MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    PriceLight "price_light" Machining MoneyPerKilogram 0.0 [0.0, 1000000.0] ASKED;
    PriceSteel "price_steel" Machining MoneyPerKilogram 0.0 [0.0, 1000000.0] ASKED;
    PricePlastic "price_plastic" Machining MoneyPerKilogram 0.0 [0.0, 1000000.0] ASKED;
    ViceOpening "vice_opening" Machining Length 150.0 [1.0, 10000.0] CHECK;
    ViceDepth "vice_depth" Machining Length 5.0 [0.1, 500.0] CHECK;
    ViceWidth "vice_width" Machining Length 125.0 [1.0, 5000.0] CHECK;
    ViceJaw "vice_jaw" Machining Length 30.0 [1.0, 1000.0] CHECK;
    ClampPlace "clamp_place" Machining Length 15.0 [1.0, 1000.0] CHECK;
    ClampHeight "clamp_height" Machining Length 40.0 [1.0, 1000.0] CHECK;
    ChuckGrip "chuck_grip" Machining Ratio 0.7 [0.05, 10.0] CHECK;
    CutNumberLight "cut_number_light" Machining Pressure 350.0 [10.0, 20000.0] CUTTING;
    CutNumberSteel "cut_number_steel" Machining Pressure 1700.0 [10.0, 20000.0] CUTTING;
    CutWidth "cut_width" Machining Length 1.0 [0.001, 500.0] CHECK;
    CutChip "cut_chip" Machining Length 0.05 [0.0001, 10.0] CHECK;
    CutWorn "cut_worn" Machining Ratio 1.3 [1.0, 5.0] CHECK;
    CutShare "cut_share" Machining Percent 50.0 [1.0, 200.0] CHECK;
    CutGives "cut_gives" Machining Length 0.05 [0.0001, 50.0] CHECK;
    MillYoung "mill_young" Machining Pressure 600000.0 [1000.0, 1200000.0] CHECK;
    TurnNose "turn_nose" Turning Length 0.4 [0.0, 10.0] CHECK;
    TurnSlender "turn_slender" Turning Ratio 4.0 [0.5, 100.0] CHECK;
    TurnRough "turn_rough" Turning VolumeRate 40.0 [0.01, 100000.0] CHECK;
    TurnRate "turn_rate" Turning MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    FilamentOverhang "filament_overhang" Filament Angle 45.0 [0.0, 90.0] CORE;
    FilamentBridge "filament_bridge" Filament Length 10.0 [0.0, 1000.0] CHECK;
    FilamentWall "filament_wall" Filament Length 1.0 [0.01, 100.0] CORE;
    FilamentGap "filament_gap" Filament Length 0.5 [0.001, 100.0] CHECK;
    FilamentHole "filament_hole" Filament Length 2.0 [0.01, 100.0] CHECK;
    FilamentEscape "filament_escape" Filament Length 0.0 [0.0, 500.0] CHECK;
    FilamentCup "filament_cup" Filament Volume 0.0 [0.0, 1000000000.0] CHECK;
    FilamentSizeX "filament_size_x" Filament Length 220.0 [1.0, 100000.0] CHECK;
    FilamentSizeY "filament_size_y" Filament Length 220.0 [1.0, 100000.0] CHECK;
    FilamentSizeZ "filament_size_z" Filament Length 250.0 [1.0, 100000.0] CHECK;
    FilamentSpeed "filament_speed" Filament SlowVolumeRate 15.0 [0.001, 1000000.0] CHECK;
    FilamentRise "filament_rise" Filament Rise 40.0 [0.001, 1000000.0] CHECK;
    FilamentRate "filament_rate" Filament MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    FilamentPrice "filament_price" Filament MoneyPerKilogram 0.0 [0.0, 1000000.0] ASKED;
    FilamentDensity "filament_density" Filament Density 1240.0 [1.0, 30000.0] CHECK;
    FilamentSupport "filament_support" Filament Percent 20.0 [0.0, 100.0] CHECK;
    FilamentSetup "filament_setup" Filament Minutes 15.0 [0.0, 10000.0] CHECK;
    ResinOverhang "resin_overhang" Resin Angle 45.0 [0.0, 90.0] CORE;
    ResinBridge "resin_bridge" Resin Length 5.0 [0.0, 1000.0] CHECK;
    ResinWall "resin_wall" Resin Length 0.5 [0.01, 100.0] CORE;
    ResinGap "resin_gap" Resin Length 0.5 [0.001, 100.0] CHECK;
    ResinHole "resin_hole" Resin Length 0.5 [0.01, 100.0] CHECK;
    ResinEscape "resin_escape" Resin Length 3.5 [0.0, 500.0] CHECK;
    ResinCup "resin_cup" Resin Volume 1000.0 [0.0, 1000000000.0] CHECK;
    ResinSizeX "resin_size_x" Resin Length 145.0 [1.0, 100000.0] CHECK;
    ResinSizeY "resin_size_y" Resin Length 145.0 [1.0, 100000.0] CHECK;
    ResinSizeZ "resin_size_z" Resin Length 185.0 [1.0, 100000.0] CHECK;
    ResinSpeed "resin_speed" Resin SlowVolumeRate 40.0 [0.001, 1000000.0] CHECK;
    ResinRise "resin_rise" Resin Rise 20.0 [0.001, 1000000.0] CHECK;
    ResinRate "resin_rate" Resin MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    ResinPrice "resin_price" Resin MoneyPerKilogram 0.0 [0.0, 1000000.0] ASKED;
    ResinDensity "resin_density" Resin Density 1150.0 [1.0, 30000.0] CHECK;
    ResinSupport "resin_support" Resin Percent 15.0 [0.0, 100.0] CHECK;
    ResinSetup "resin_setup" Resin Minutes 25.0 [0.0, 10000.0] CHECK;
    PowderOverhang "powder_overhang" Powder Angle 0.0 [0.0, 90.0] CHECK;
    PowderBridge "powder_bridge" Powder Length 1000.0 [0.0, 1000.0] CHECK;
    PowderWall "powder_wall" Powder Length 0.7 [0.01, 100.0] CORE;
    PowderGap "powder_gap" Powder Length 0.3 [0.001, 100.0] CORE;
    PowderHole "powder_hole" Powder Length 1.5 [0.01, 100.0] CORE;
    PowderEscape "powder_escape" Powder Length 3.5 [0.0, 500.0] CHECK;
    PowderCup "powder_cup" Powder Volume 0.0 [0.0, 1000000000.0] CHECK;
    PowderSizeX "powder_size_x" Powder Length 330.0 [1.0, 100000.0] CHECK;
    PowderSizeY "powder_size_y" Powder Length 330.0 [1.0, 100000.0] CHECK;
    PowderSizeZ "powder_size_z" Powder Length 300.0 [1.0, 100000.0] CHECK;
    PowderSpeed "powder_speed" Powder SlowVolumeRate 80.0 [0.001, 1000000.0] CHECK;
    PowderRise "powder_rise" Powder Rise 12.0 [0.001, 1000000.0] CHECK;
    PowderRate "powder_rate" Powder MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    PowderPrice "powder_price" Powder MoneyPerKilogram 0.0 [0.0, 1000000.0] ASKED;
    PowderDensity "powder_density" Powder Density 1010.0 [1.0, 30000.0] CHECK;
    PowderSupport "powder_support" Powder Percent 0.0 [0.0, 100.0] CHECK;
    PowderSetup "powder_setup" Powder Minutes 60.0 [0.0, 10000.0] CHECK;
    SheetRadius "sheet_radius" Sheet Ratio 1.0 [0.0, 50.0] GEOMIQ;
    SheetHoleBend "sheet_hole_bend" Sheet Ratio 2.5 [0.0, 50.0] GEOMIQ;
    SheetHoleEdge "sheet_hole_edge" Sheet Ratio 2.0 [0.0, 50.0] GEOMIQ;
    SheetHole "sheet_hole" Sheet Ratio 1.0 [0.0, 50.0] GEOMIQ;
    SheetFlange "sheet_flange" Sheet Ratio 4.0 [0.0, 100.0] GEOMIQ;
    SheetDie "sheet_die" Sheet Ratio 8.0 [2.0, 50.0] CHECK;
    PunchThick "punch_thick" Sheet Length 20.0 [0.5, 500.0] CHECK;
    PunchHeight "punch_height" Sheet Length 100.0 [1.0, 2000.0] CHECK;
    PunchPiece "punch_piece" Sheet Length 20.0 [0.0, 10000.0] CHECK;
    PressBeam "press_beam" Sheet Length 120.0 [1.0, 5000.0] CHECK;
    SheetCut "sheet_cut" Sheet Feed 3000.0 [1.0, 1000000.0] CHECK;
    SheetPierce "sheet_pierce" Sheet Seconds 1.0 [0.0, 10000.0] CHECK;
    SheetBend "sheet_bend" Sheet Seconds 20.0 [0.0, 100000.0] CHECK;
    SheetSetup "sheet_setup" Sheet Minutes 20.0 [0.0, 10000.0] CHECK;
    SheetStampRoom "sheet_stamp_room" Sheet Ratio 0.0 [0.0, 50.0] CHECK;
    SheetStretch "sheet_stretch" Sheet Percent 0.0 [0.0, 1000.0] CHECK;
    SheetNest "sheet_nest" Sheet Percent 70.0 [1.0, 100.0] CHECK;
    SheetCutRate "sheet_cut_rate" Sheet MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    SheetBendRate "sheet_bend_rate" Sheet MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    SheetPrice "sheet_price" Sheet MoneyPerKilogram 0.0 [0.0, 1000000.0] ASKED;
    TubeRadius "tube_radius" Tube Ratio 1.5 [0.1, 100.0] CHECK;
    TubeClamp "tube_clamp" Tube Ratio 2.0 [0.0, 100.0] CHECK;
    TubeThin "tube_thin" Tube Percent 20.0 [0.0, 100.0] CHECK;
    TubeSpring "tube_spring" Tube Percent 0.0 [0.0, 50.0] CHECK;
    TubeDie1 "tube_die_1" Tube Length 0.0 [0.0, 100000.0] CHECK;
    TubeDie2 "tube_die_2" Tube Length 0.0 [0.0, 100000.0] CHECK;
    TubeDie3 "tube_die_3" Tube Length 0.0 [0.0, 100000.0] CHECK;
    TubeDie4 "tube_die_4" Tube Length 0.0 [0.0, 100000.0] CHECK;
    TubeDie5 "tube_die_5" Tube Length 0.0 [0.0, 100000.0] CHECK;
    TubeDie6 "tube_die_6" Tube Length 0.0 [0.0, 100000.0] CHECK;
    TubeWaste "tube_waste" Tube Length 5.0 [0.0, 10000.0] CHECK;
    TubeCut "tube_cut" Tube Seconds 30.0 [0.0, 100000.0] CHECK;
    TubeBend "tube_bend" Tube Seconds 20.0 [0.0, 100000.0] CHECK;
    TubeSetup "tube_setup" Tube Minutes 30.0 [0.0, 10000.0] CHECK;
    TubeRate "tube_rate" Tube MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    TubePrice "tube_price" Tube MoneyPerKilogram 0.0 [0.0, 1000000.0] ASKED;
    MouldingDraft "moulding_draft" Moulding Angle 1.0 [0.0, 45.0] PLASTIC;
    MouldingWallLeast "moulding_wall_least" Moulding Length 1.0 [0.01, 100.0] CHECK;
    MouldingWallMost "moulding_wall_most" Moulding Length 3.0 [0.01, 1000.0] PLASTIC;
    MouldingSpread "moulding_spread" Moulding Percent 25.0 [0.0, 1000.0] CHECK;
    MouldingSpot "moulding_spot" Moulding Ratio 1.4 [1.0, 20.0] CHECK;
    MouldingRib "moulding_rib" Moulding Ratio 0.6 [0.05, 5.0] PLASTIC;
    MouldingRibHeight "moulding_rib_height" Moulding Ratio 3.0 [0.1, 100.0] PLASTIC;
    MouldingCooling "moulding_cooling" Moulding Cooling 2.5 [0.0, 1000.0] CHECK;
    MouldingPressure "moulding_pressure" Moulding Pressure 30.0 [0.0, 1000.0] CHECK;
    MouldingHandling "moulding_handling" Moulding Seconds 8.0 [0.0, 100000.0] CHECK;
    MouldingTool "moulding_tool" Moulding Money 0.0 [0.0, 1000000000.0] ASKED;
    MouldingToolSlide "moulding_tool_slide" Moulding Money 0.0 [0.0, 1000000000.0] ASKED;
    MouldingRate "moulding_rate" Moulding MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    MouldingPrice "moulding_price" Moulding MoneyPerKilogram 0.0 [0.0, 1000000.0] ASKED;
    CastingDraft "casting_draft" Casting Angle 0.6 [0.0, 45.0] CASTING;
    CastingWallLeast "casting_wall_least" Casting Length 0.89 [0.01, 100.0] CASTING;
    CastingWallMost "casting_wall_most" Casting Length 13.0 [0.01, 1000.0] CASTING;
    CastingSpread "casting_spread" Casting Percent 30.0 [0.0, 1000.0] CHECK;
    CastingSpot "casting_spot" Casting Ratio 1.5 [1.0, 20.0] CHECK;
    CastingRib "casting_rib" Casting Ratio 1.0 [0.05, 5.0] CHECK;
    CastingRibHeight "casting_rib_height" Casting Ratio 5.0 [0.1, 100.0] CHECK;
    CastingCooling "casting_cooling" Casting Cooling 1.0 [0.0, 1000.0] CHECK;
    CastingPressure "casting_pressure" Casting Pressure 60.0 [0.0, 1000.0] CHECK;
    CastingHandling "casting_handling" Casting Seconds 20.0 [0.0, 100000.0] CHECK;
    CastingTool "casting_tool" Casting Money 0.0 [0.0, 1000000000.0] ASKED;
    CastingToolSlide "casting_tool_slide" Casting Money 0.0 [0.0, 1000000000.0] ASKED;
    CastingRate "casting_rate" Casting MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    CastingPrice "casting_price" Casting MoneyPerKilogram 0.0 [0.0, 1000000.0] ASKED;
    HandTime "hand_time" Finishing Minutes 0.0 [0.0, 100000.0] CHECK;
    HandRate "hand_rate" Finishing MoneyPerHour 0.0 [0.0, 1000000.0] ASKED;
    CoatPrice "coat_price" Finishing MoneyPerArea 0.0 [0.0, 1000000.0] ASKED;
    PartPrice "part_price" Bought Money 0.0 [0.0, 1000000000.0] ASKED;
    Pieces "pieces" Batch Count 10.0 [1.0, 100000000.0] CHECK;
}
