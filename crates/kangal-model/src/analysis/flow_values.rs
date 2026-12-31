// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a flow as the document keeps them (docs/design/flow-case.md).
//! SI units; temperatures in °C.

use super::flow_air_values::AirValues;
use super::{FlowCourse, ItemId};
use serde::{Deserialize, Serialize};

/// What passes an inlet or an opening.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowEnd {
    /// The load.
    pub item: ItemId,
    /// m².
    pub area: f64,
    /// Into the region, m³/s; negative: out of it.
    pub volume: f64,
    /// The same, kg/s.
    pub mass: f64,
    /// Mean over the area, Pa.
    pub pressure: f64,
    /// With that of the motion, mean over what passes, Pa.
    pub total_pressure: f64,
    /// Mean over what passes; absent without heat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    /// Of the substance the flow carries, or of the stream of fuel: the mean, and how far it is off that on
    /// the average.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<[f64; 2]>,
    /// Of each gas mixed in, as parts of the mass, the mean.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gases: Option<[f64; 3]>,
}

/// Of a stream: how large its force is beside its speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StreamForce {
    /// The area that stands in its way, m².
    pub seen: f64,
    /// Along the stream and the most square to it, over the pressure of the
    /// motion and that area.
    pub drag: f64,
    pub lift: f64,
}

/// How far the numbers can be trusted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowGrade {
    Good,
    #[default]
    Usable,
    Doubtful,
}

impl FlowGrade {
    pub fn key(self) -> &'static str {
        match self {
            FlowGrade::Good => "ana_flow_good",
            FlowGrade::Usable => "ana_flow_usable",
            FlowGrade::Doubtful => "ana_flow_doubtful",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowQualityValues {
    pub grade: FlowGrade,
    /// The rounds ended by themselves.
    pub settled: bool,
    /// How many there were.
    pub rounds: u32,
    /// What does not balance over what passes: of mass, forces and heat.
    pub mass: f64,
    pub momentum: f64,
    pub heat: f64,
    /// Mean distance of the first cells from the walls in wall units.
    pub y_plus: f64,
}

/// Where the grains in a flow went, as parts of all.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GrainValues {
    pub caught: f64,
    pub left: f64,
    pub lingers: f64,
    /// Drops that dried away.
    #[serde(default, skip_serializing_if = "is_none_of_them")]
    pub dried: f64,
    /// Of a stream: those that meet the bodies over those that fly towards them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hits: Option<f64>,
    /// Mean time from start to end of those that left, s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stay: Option<f64>,
    /// How often one came back from a wall, on the average; absent where all stay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounces: Option<f64>,
    /// Of grains that differ in size, the smallest first: groups of the same mass.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub by_size: Vec<GrainGroup>,
    /// What they did beside flying; absent where it was not asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<GrainsDone>,
}

fn is_none_of_them(part: &f64) -> bool {
    *part == 0.0
}

/// What the grains or drops of a flow do, for each second of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GrainsDone {
    /// kg/s that fly in.
    pub amount: f64,
    /// On the flow: N, W, and kg/s of vapour.
    pub push: [f64; 3],
    pub heat: f64,
    pub vapour: f64,
    /// Those that leave have together the volume and the skin of drops this large, µm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_left: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worn: Option<GrainWorn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub film: Option<DropFilm>,
}

/// What they eat off the walls in 1000 hours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GrainWorn {
    /// mm³.
    pub volume: f64,
    /// Where it is worst, mm, and that place, mm.
    pub deepest: f64,
    pub at: [f64; 3],
    /// Of the wall, GPa: the numbers mean nothing without it.
    pub hardness: f64,
}

/// The film drops leave on the walls that are wetted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DropFilm {
    /// kg/s that land, and that gather where no way leads on.
    pub lands: f64,
    pub gathers: f64,
    /// mm, m/s.
    pub thickest: f64,
    pub fastest: f64,
}

/// The ice a cloud leaves on the bodies of a stream, in the whole time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct IceValues {
    /// kg: water that strikes, ice, what dries, and what comes to places it does not leave.
    pub lands: f64,
    pub ice: f64,
    pub dries: f64,
    pub stays: f64,
    /// Of the clean bodies: what strikes over what flies towards them, and the largest share of a
    /// place.
    pub share: f64,
    pub largest_share: f64,
    /// Where the ice is thickest, mm, and that place, mm.
    pub thickest: f64,
    pub at: [f64; 3],
    /// Of the heated faces, W, and their coldest place, °C.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heat: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coldest: Option<f64>,
    /// The force on the bodies with the ice of all shots but the last, N.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force: Option<[f64; 3]>,
}

/// Grains of nearly the same size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GrainGroup {
    /// The smallest and the largest, µm.
    pub sizes: [f64; 2],
    /// Parts of the group.
    pub caught: f64,
    pub left: f64,
}

/// Of a fuel that burns in a flow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FireValues {
    /// The heat of the fuel that enters, W, and what burning gives of it.
    pub fed: f64,
    pub power: f64,
    /// The fuel that leaves, as a part of that which enters.
    pub unburnt: f64,
    /// Of what leaves: carbon monoxide and oxygen as parts of the dry gas.
    pub monoxide: f64,
    pub oxygen: f64,
    /// The hottest gas, and the hottest that leaves.
    pub hottest: f64,
    pub hottest_out: f64,
    /// How far what leaves is off its mean temperature on the average, K.
    pub uneven: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowValues {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ends: Vec<FlowEnd>,
    /// Of a stream around the bodies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<StreamForce>,
    /// Of the fluid on all walls, N, and what of it is friction.
    pub force: [f64; 3],
    pub friction: [f64; 3],
    /// About the zero of the part, N·m.
    pub moment: [f64; 3],
    /// The largest speed over that of sound, of a gas that is pressed together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mach: Option<f64>,
    /// m/s, and where, mm.
    pub fastest: f64,
    pub fastest_at: [f64; 3],
    /// The lowest and the highest pressure on the walls, Pa.
    pub pressures: [f64; 2],
    /// From the walls into the fluid, W; absent without heat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heat: Option<f64>,
    /// The coldest and the warmest place of the walls.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperatures: Option<[f64; 2]>,
    /// The bodies those two are on, by name; empty for a single one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub temperatures_on: Vec<String>,
    /// The density it was computed with, kg/m³, and the viscosity, Pa·s.
    pub density: f64,
    pub viscosity: f64,
    pub reynolds: f64,
    pub turbulent: bool,
    pub quality: FlowQualityValues,
    /// What did not balance after some of the rounds, evenly picked: mass,
    /// forces, heat.
    pub rounds: Vec<[f64; 3]>,
    /// Over time; the other numbers are those of its end, but drag and lift are of
    /// the mean force.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<FlowCourse>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grains: Option<GrainValues>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire: Option<FireValues>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ice: Option<IceValues>,
    /// Of the air of a room, where it was asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub air: Option<AirValues>,
}

impl FlowValues {
    /// The most total pressure that is lost between an opening where fluid
    /// enters and one where it leaves, Pa.
    pub fn loss(&self) -> Option<f64> {
        let of = |enters: bool| {
            let own = self.ends.iter().filter(move |e| (e.volume > 0.0) == enters);
            own.map(|e| e.total_pressure)
        };
        let highest = of(true).max_by(f64::total_cmp)?;
        Some(highest - of(false).min_by(f64::total_cmp)?)
    }

    /// All that enters, m³/s.
    pub fn rate(&self) -> f64 {
        self.ends.iter().map(|e| e.volume.max(0.0)).sum()
    }

    /// The same, kg/s.
    pub fn mass_rate(&self) -> f64 {
        self.ends.iter().map(|e| e.mass.max(0.0)).sum()
    }

    /// How often the force that swings the most does so, Hz.
    pub fn beats(&self) -> Option<f64> {
        let force = self.course.as_ref()?.force;
        let most = force.iter().max_by(|a, b| a.half.total_cmp(&b.half))?;
        most.beats
    }

    /// How badly a substance is mixed where the fluid leaves: how far it is off its
    /// mean, over that mean; the worst of the ends.
    pub fn unevenness(&self) -> Option<f64> {
        let leaves = self.ends.iter().filter(|e| e.volume < 0.0);
        let shares = leaves.filter_map(|e| e.share);
        let uneven = shares.filter(|s| s[0] > 0.0).map(|s| s[1] / s[0]);
        uneven.max_by(f64::total_cmp)
    }

    /// The size of the force, N.
    pub fn push(&self) -> f64 {
        self.force.iter().map(|f| f * f).sum::<f64>().sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loss_is_from_the_highest_in_to_the_lowest_out() {
        let end = |volume, total_pressure| FlowEnd {
            volume,
            total_pressure,
            ..FlowEnd::default()
        };
        let mut v = FlowValues {
            ends: vec![
                end(2.0, 90.0),
                end(1.0, 120.0),
                end(-1.0, 40.0),
                end(-2.0, 30.0),
            ],
            force: [0.0, 3.0, -4.0],
            ..FlowValues::default()
        };
        assert_eq!(v.loss(), Some(90.0));
        assert_eq!(v.rate(), 3.0);
        assert_eq!(v.push(), 5.0);
        v.ends[2].share = Some([0.5, 0.1]);
        v.ends[3].share = Some([0.5, 0.2]);
        assert_eq!(v.unevenness(), Some(0.4));
        v.ends.clear();
        assert_eq!(v.loss(), None);
    }
}
