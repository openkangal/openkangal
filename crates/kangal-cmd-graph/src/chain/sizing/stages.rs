// SPDX-License-Identifier: AGPL-3.0-or-later
//! An axial compressor of several stages, and the flow through one row from hub to tip
//! (docs/design/hub-to-tip.md).

use super::{
    add_machine, described, num, Asked, Described, Machine, Num, Sized, DEGREES, KELVIN, KG_M3, MM,
    PASCAL, PLAIN, RPM, WATT,
};
use kangal_loop::Blocks;
use kangal_turbo::sizing::axial_compressor::{self as axial, Held};
use kangal_turbo::sizing::{Gas, SizingError, Total};
use kangal_turbo::throughflow::single::{even, OneRow};
use kangal_turbo::throughflow::{Comes, LeavesRow, Medium, Refused, Row};

pub(super) fn add(blocks: &mut Blocks) {
    add_machine::<AxialCompressor>(blocks);
    add_machine::<HubToTip>(blocks);
}

pub(super) const ALL: &[Described] = &[described::<AxialCompressor>(), described::<HubToTip>()];

struct AxialCompressor;

impl Machine for AxialCompressor {
    const ID: &'static str = "sizing.axial_compressor@1";
    const TITLE: &'static str = "Axial Compressor Size";
    const SUMMARY: &'static str = "The stages of an axial compressor for a flow, a pressure ratio and a speed: rings, angles, blade numbers";
    const INPUTS: &'static [Num] = &[
        num("mass_flow", PLAIN, "kg/s"),
        num("pressure_ratio", PLAIN, "Total pressure behind it over that before it"),
        num("speed", RPM, "Speed of the shaft, 1/min"),
        num("temperature", KELVIN, "Total temperature at the inlet, K").usual(288.15),
        num("pressure", PASCAL, "Total pressure at the inlet, Pa").usual(101_325.0),
        num("blade_speed", PLAIN, "At the middle of the first stage, m/s").usual(320.0),
        num("flow_coefficient", PLAIN, "Axial over blade speed, 0.45 to 0.55 usual").usual(0.5),
        num("loading", PLAIN, "Work over the blade speed squared, at most; 0.35 is much").usual(0.35),
        num("reaction", PLAIN, "Part of the rise in the rotor").usual(0.5),
        num("small_step", PLAIN, "Efficiency of a small step, 0 to 1").usual(0.89),
        num("diffusion", PLAIN, "Diffusion factor the blades are made for, up to 0.45").usual(0.45),
        num("loss_rotor", PLAIN, "Total pressure the rotor loses over what the speed before it brings").usual(0.03),
        num("loss_stator", PLAIN, "The same of the stator").usual(0.03),
        num("shock_turning", DEGREES, "How far the back of a blade turns up to the shock, where the gas comes faster than sound").usual(8.0),
        num("aspect", PLAIN, "Height of a blade over its chord").usual(1.5),
        num("held", PLAIN, "The radius all stages share: 0 hub, 1 middle, 2 tip").usual(1.0),
        num("heat_capacity", PLAIN, "Of the gas at constant pressure, J/(kg·K)").usual(Gas::AIR.cp),
        num("gamma", PLAIN, "Ratio of the heat capacities of the gas").usual(Gas::AIR.gamma),
    ];
    const OUTPUTS: &'static [Num] = &[
        num("stages", PLAIN, "How many"),
        num("hub_diameter", MM, "Of each stage, before its rotor"),
        num("tip_diameter", MM, "Of each stage, before its rotor"),
        num("rotor_blades", PLAIN, "Of each stage"),
        num(
            "stator_blades",
            PLAIN,
            "Of each stage, without a common factor with its rotor, so that never several blades meet at once",
        ),
        num("rotor_chord", MM, "Of each stage"),
        num("stator_chord", MM, "Of each stage"),
        num(
            "rotor_front",
            DEGREES,
            "Flow before each rotor as it sees it, at the middle",
        ),
        num(
            "rotor_back",
            DEGREES,
            "Flow behind each rotor as it sees it",
        ),
        num("stator_front", DEGREES, "Flow before each stator"),
        num("stator_back", DEGREES, "Flow behind each stator"),
        num(
            "slowing",
            PLAIN,
            "Speed out over speed in of each rotor; below 0.72 the flow comes off",
        ),
        num(
            "tip_mach",
            PLAIN,
            "Mach number at the tip of each rotor as it sees it",
        ),
        num("stage_efficiency", PLAIN, "From the losses of the rows"),
        num(
            "efficiency",
            PLAIN,
            "Of the whole, from that of a small step",
        ),
        num("power", WATT, "Power at the shaft"),
        num(
            "outlet_temperature",
            KELVIN,
            "Total temperature behind it, K",
        ),
        num("outlet_pressure", PASCAL, "Total pressure behind it, Pa"),
    ];

    fn size(a: &Asked) -> Result<Sized, SizingError> {
        let duty = axial::Duty {
            gas: Gas {
                cp: a.at(16),
                gamma: a.at(17),
            },
            inlet: Total {
                t: a.at(3),
                p: a.at(4),
            },
            mass_flow: a.at(0),
            pressure_ratio: a.at(1),
            speed: a.at(2),
        };
        let choice = axial::Choice {
            blade_speed: a.at(5),
            flow: a.at(6),
            loading: a.at(7),
            reaction: a.at(8),
            small_step: a.at(9),
            diffusion: a.at(10),
            losses: [a.at(11), a.at(12)],
            shock_turning: a.at(13),
            aspect: a.at(14),
            held: match a.count(15) {
                0 => Held::Hub,
                1 => Held::Middle,
                2 => Held::Tip,
                _ => return Err(SizingError::BadInput("radius that is held")),
            },
        };
        let c = axial::design(&duty, &choice)?;
        let of = |read: fn(&axial::Stage) -> f64| c.stages.iter().map(read).collect();
        Ok(Sized {
            values: vec![
                vec![c.stages.len() as f64],
                of(|s| s.hub_diameter),
                of(|s| s.tip_diameter),
                of(|s| f64::from(s.rotor.blades)),
                of(|s| f64::from(s.stator.blades)),
                of(|s| s.rotor.chord),
                of(|s| s.stator.chord),
                of(|s| s.angles.rotor[0]),
                of(|s| s.angles.rotor[1]),
                of(|s| s.angles.outside[1]),
                of(|s| s.angles.outside[0]),
                of(|s| s.slows),
                of(|s| s.mach),
                of(|s| s.efficiency),
                vec![c.efficiency],
                vec![c.power],
                vec![c.outlet.t],
                vec![c.outlet.p],
            ],
            warnings: c.warnings,
        })
    }
}

struct HubToTip;

/// What a sizing says where the flow has no answer.
fn why(r: Refused) -> SizingError {
    match r {
        Refused::BadInput(what) => SizingError::BadInput(what),
        Refused::Choked(..) => SizingError::Choked,
        Refused::RunsBack(..) => {
            SizingError::BadInput("turning, for the flow would separate at the hub or the tip: it")
        }
        Refused::Unsettled(_) => SizingError::BadInput("length against the height of the ring"),
    }
}

impl Machine for HubToTip {
    const ID: &'static str = "sizing.hub_to_tip@1";
    const TITLE: &'static str = "Hub to Tip";
    const SUMMARY: &'static str = "The flow through one row of blades at the hub, half way and at the tip, as a mean round the turn: speeds, angles, work and how hard the blades are loaded";
    const INPUTS: &'static [Num] = &[
        num("mass_flow", PLAIN, "kg/s"),
        num("speed", RPM, "Of the row, 1/min; 0 for vanes that stand"),
        num("hub", MM, "Diameter of the hub before the row"),
        num("tip", MM, "Diameter of the casing before the row"),
        num("hub_behind", MM, "Diameter of the hub behind it; without it as before").optional(),
        num("tip_behind", MM, "Diameter of the casing behind it; without it as before").optional(),
        num("length", MM, "Of the row along the axis"),
        num("angle_hub", DEGREES, "The flow behind the row at the hub as the row sees it, from the axis against the turning"),
        num("angle_mean", DEGREES, "The same half way"),
        num("angle_tip", DEGREES, "The same at the tip"),
        num("swirl", PLAIN, "Radius times whirl that comes, m²/s, with the turning").usual(0.0),
        num("loss", PLAIN, "Total pressure lost over what the speed before the row brings").usual(0.0),
        num("density", KG_M3, "Of a liquid or a slow gas, kg/m³; without it air that is pressed together").optional(),
        num("temperature", KELVIN, "Total temperature that comes, K").usual(288.15),
        num("pressure", PASCAL, "Total pressure that comes, Pa").usual(101_325.0),
        num("blades", PLAIN, "How many, for the diffusion factor").usual(0.0),
        num("chord", MM, "Length of a blade along the flow, for the diffusion factor").usual(0.0),
    ];
    const OUTPUTS: &'static [Num] = &[
        num(
            "through_before",
            PLAIN,
            "Speed through before the row: hub, half way, tip, m/s",
        ),
        num("through_behind", PLAIN, "Speed through behind the row, m/s"),
        num(
            "meets",
            DEGREES,
            "Angle of the flow before the row as it sees it, against the turning",
        ),
        num(
            "leaves",
            DEGREES,
            "Angle of the flow behind the row as seen from outside, with the turning",
        ),
        num(
            "slowing",
            PLAIN,
            "Speed out over speed in as the row sees both",
        ),
        num(
            "diffusion",
            PLAIN,
            "Diffusion factor; 0 without blades and chord",
        ),
        num("work", PLAIN, "Into the fluid, J/kg"),
        num("power", WATT, "Into the fluid"),
        num(
            "rise",
            PASCAL,
            "Of the total pressure, mean over what passes, Pa",
        ),
        num(
            "angle_outside",
            DEGREES,
            "Behind the row, of the mean speeds",
        ),
    ];

    fn size(a: &Asked) -> Result<Sized, SizingError> {
        let radii = |i: usize, j: usize| [0.5 * a.at(i), 0.5 * a.at(j)];
        let before = radii(2, 3);
        let behind = [
            a.maybe(4).map_or(before[0], |d| 0.5 * d),
            a.maybe(5).map_or(before[1], |d| 0.5 * d),
        ];
        let medium = match a.maybe(12) {
            Some(d) => Medium::Liquid(d),
            None => Medium::Gas {
                cp: Gas::AIR.cp,
                gamma: Gas::AIR.gamma,
            },
        };
        let speed = a.at(1);
        let own = OneRow {
            medium,
            flow: a.at(0),
            comes: Comes {
                pressure: a.at(14),
                temperature: a.at(13),
                whirl: even(a.at(10)),
            },
            before,
            behind,
            length: a.at(6),
            row: Row {
                speed,
                leaves: LeavesRow::Angle([7, 8, 9].map(|i| -a.at(i))),
                loss: even(a.at(11)),
                blades: a.count(15),
                chord: a.at(16),
            },
        };
        let t = own.solve().map_err(why)?;
        let [front, back] = t.sides();
        let last = front.len() - 1;
        let three = [0, last / 2, last];
        Ok(Sized {
            values: vec![
                three.map(|j| front[j].through).to_vec(),
                three.map(|j| back[j].through).to_vec(),
                t.row.comes.map(|v| -v).to_vec(),
                three
                    .map(|j| back[j].around.atan2(back[j].through))
                    .to_vec(),
                t.row.slows.to_vec(),
                t.row.diffusion.unwrap_or([0.0; 3]).to_vec(),
                vec![t.row.work],
                vec![t.row.power],
                vec![t.around[1].total_pressure - t.around[0].total_pressure],
                vec![t.around[1].angle],
            ],
            warnings: Vec::new(),
        })
    }
}
