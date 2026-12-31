// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values of the connections that stand for a part of their own: welds,
//! joints of a mechanism, struts with a damper, layers of glue
//! (docs/design/analysis-bodies.md, "Welds and connectors in the window").
//! Units: mm, N, MPa, rad; turning stiffness in N·m/rad.

use super::bodies::{is_yes, yes};
use serde::{Deserialize, Serialize};

fn good(v: f64) -> bool {
    v.is_finite() && v >= 0.0
}

fn above(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

/// When a bolt or a weld breaks in a blow: when the squares of its shares of
/// these limits add up to 1. 0: not by this one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BreakValues {
    /// Along its axis, N. Of a seam the force on each mm of it, whichever way
    /// it goes, N/mm: the only limit it has.
    pub pull: f64,
    /// Across its axis, N.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub across: f64,
    /// N·m.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bending: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub twisting: f64,
    /// Taken while it lets go, J; of a seam J/m. 0: it is gone at once.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub energy: f64,
}

impl BreakValues {
    pub fn is_usable(&self) -> bool {
        let limits = [self.pull, self.across, self.bending, self.twisting];
        limits.into_iter().chain([self.energy]).all(good) && limits.into_iter().any(above)
    }
}

/// A weld between the faces of the two sides. Where it runs is found from
/// the edges of the faces, or given (`Connection::line`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeldValues {
    pub form: WeldForm,
    /// How often the loads come and go in the life of the part; absent: its
    /// life is not judged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeats: Option<f64>,
    /// Elements as small as the throat beside a seam, whatever the size of the
    /// mesh; absent: yes.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub fine: bool,
    /// The number of the weld of the product it stands for: the form is that
    /// one's, as last taken. Absent: typed here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seam: Option<u32>,
    /// Absent: it holds whatever comes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breaks: Option<BreakValues>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum WeldForm {
    /// In the corner between two faces: the height of its triangle, mm.
    Fillet { throat: f64 },
    /// Between the ends of two plates.
    Butt {
        /// mm; absent: as thick as the plate.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        throat: Option<f64>,
    },
    /// Round spots between two sheets, in a row beside an edge.
    Spots {
        /// Of the nugget, mm; absent: as usual for the thinner sheet.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diameter: Option<f64>,
        /// From spot to spot, and from the edge to the row, mm.
        pitch: f64,
        inset: f64,
    },
}

impl WeldForm {
    pub const KEYS: &'static [&'static str] =
        &["ana_weld_fillet", "ana_weld_butt", "ana_weld_spots"];

    pub fn index(self) -> usize {
        match self {
            WeldForm::Fillet { .. } => 0,
            WeldForm::Butt { .. } => 1,
            WeldForm::Spots { .. } => 2,
        }
    }

    /// The form of row `index`, with values to start from.
    pub fn of_index(index: usize) -> WeldForm {
        match index {
            1 => WeldForm::Butt { throat: None },
            2 => WeldForm::Spots {
                diameter: None,
                pitch: 30.0,
                inset: 10.0,
            },
            _ => WeldForm::Fillet { throat: 4.0 },
        }
    }
}

impl Default for WeldValues {
    fn default() -> WeldValues {
        WeldValues {
            form: WeldForm::of_index(0),
            repeats: None,
            fine: true,
            seam: None,
            breaks: None,
        }
    }
}

impl WeldValues {
    pub(super) fn is_usable(&self) -> bool {
        let sizes = match self.form {
            WeldForm::Fillet { throat } => above(throat),
            WeldForm::Butt { throat } => throat.is_none_or(above),
            WeldForm::Spots {
                diameter,
                pitch,
                inset,
            } => diameter.is_none_or(above) && above(pitch) && good(inset),
        };
        // A seam knows one limit only.
        let breaks = |b: BreakValues| {
            b.is_usable() && (matches!(self.form, WeldForm::Spots { .. }) || above(b.pull))
        };
        sizes && self.repeats.is_none_or(above) && self.breaks.is_none_or(breaks)
    }
}

/// What a joint does with one of its six motions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Motion {
    #[default]
    Free,
    Held,
    /// The second side is moved by this much against the first, mm or rad.
    Driven(f64),
    /// It gives way: N/mm or N·m/rad.
    Elastic(f64),
}

impl Motion {
    pub const KEYS: &'static [&'static str] = &[
        "ana_motion_free",
        "ana_motion_held",
        "ana_motion_driven",
        "ana_motion_elastic",
    ];

    pub fn index(self) -> usize {
        match self {
            Motion::Free => 0,
            Motion::Held => 1,
            Motion::Driven(_) => 2,
            Motion::Elastic(_) => 3,
        }
    }

    /// The one of row `index`, with a value to start from.
    pub fn of_index(index: usize) -> Motion {
        match index {
            1 => Motion::Held,
            2 => Motion::Driven(0.0),
            3 => Motion::Elastic(1000.0),
            _ => Motion::Free,
        }
    }
}

/// A joint of a mechanism or a bushing between the middles of the sides.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionValues {
    /// Along its axis and the two directions square to it, then about them.
    pub motions: [Motion; 6],
    /// The direction of its axis; absent: that of the first round face of
    /// its sides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<[f64; 3]>,
}

impl MotionValues {
    /// The kinds of joint that have a name; the last one: any other.
    pub const KEYS: &'static [&'static str] = &[
        "ana_joint_hinge",
        "ana_joint_ball",
        "ana_joint_slider",
        "ana_joint_sleeve",
        "ana_joint_bushing",
        "ana_joint_own",
    ];
    const OWN: usize = 5;

    /// The motions of row `index`; none for the last one.
    fn of_kind(index: usize) -> Option<[Motion; 6]> {
        let held = |held: [bool; 6]| {
            held.map(|h| match h {
                true => Motion::Held,
                false => Motion::Free,
            })
        };
        Some(match index {
            0 => held([true, true, true, false, true, true]),
            1 => held([true, true, true, false, false, false]),
            2 => held([false, true, true, true, true, true]),
            3 => held([false, true, true, false, true, true]),
            4 => {
                let [along, about] = [Motion::Elastic(1000.0), Motion::Elastic(100.0)];
                [along, along, along, about, about, about]
            }
            _ => return None,
        })
    }

    /// The row it belongs to by which motions are free, held or elastic.
    /// A motion that is driven counts as one that is free.
    pub fn kind(&self) -> usize {
        let like = |m: &Motion| match m {
            Motion::Driven(_) => 0,
            other => other.index(),
        };
        let own = self.motions.each_ref().map(like);
        let same = |i: &usize| {
            let named = Self::of_kind(*i).map(|m| m.each_ref().map(like));
            named == Some(own)
        };
        (0..Self::OWN).find(same).unwrap_or(Self::OWN)
    }

    /// Becomes the kind of row `index`; the last one keeps the motions.
    pub fn set_kind(&mut self, index: usize) {
        if let Some(motions) = Self::of_kind(index) {
            self.motions = motions;
        }
    }

    pub(super) fn is_usable(&self) -> bool {
        let motion = |m: &Motion| match m {
            Motion::Driven(by) => by.is_finite(),
            Motion::Elastic(k) => good(*k),
            Motion::Free | Motion::Held => true,
        };
        let length = |a: [f64; 3]| a.iter().map(|v| v * v).sum::<f64>();
        self.motions.iter().all(motion) && self.axis.is_none_or(|a| above(length(a)))
    }
}

impl Default for MotionValues {
    /// A hinge.
    fn default() -> MotionValues {
        MotionValues {
            motions: MotionValues::of_kind(0).unwrap_or_default(),
            axis: None,
        }
    }
}

/// A spring and a damper along the line between the middles of the sides.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrutValues {
    /// N/mm; 0: a damper only.
    pub stiffness: f64,
    /// How hard it pulls before any load acts, N; below zero it pushes.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tension: f64,
    /// The force for each speed between its ends, N·s/mm; it counts in
    /// studies of shaken parts.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub damping: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Default for StrutValues {
    fn default() -> StrutValues {
        StrutValues {
            stiffness: 1000.0,
            tension: 0.0,
            damping: 0.0,
        }
    }
}

impl StrutValues {
    pub(super) fn is_usable(&self) -> bool {
        good(self.stiffness) && good(self.damping) && self.tension.is_finite()
    }
}

/// A layer of glue between faces.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GlueValues {
    /// mm.
    pub thickness: f64,
    /// Of the glue, MPa.
    pub young: f64,
    pub poisson: f64,
    /// The pull and the shear it stands, MPa.
    pub strength: [f64; 2],
    /// The work to tear and to shear off each mm², N/mm; absent: it breaks
    /// at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toughness: Option<[f64; 2]>,
    /// The exponent of Benzeggagh and Kenane for pull and shear together; absent:
    /// their parts of the work add up to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix: Option<f64>,
    /// Friction where it let go.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub friction: f64,
}

impl Default for GlueValues {
    /// Numbers to start from, of the size of a stiff glue: those of the data
    /// sheet belong in their place, which the window says.
    fn default() -> GlueValues {
        GlueValues {
            thickness: 0.2,
            young: 2000.0,
            poisson: 0.35,
            strength: [20.0, 20.0],
            toughness: None,
            mix: None,
            friction: 0.0,
        }
    }
}

impl GlueValues {
    pub(super) fn is_usable(&self) -> bool {
        above(self.thickness)
            && above(self.young)
            && (0.0..0.5).contains(&self.poisson)
            && self.strength.into_iter().all(above)
            && self.toughness.iter().flatten().all(|v| above(*v))
            && self.mix.iter().all(|v| above(*v))
            && good(self.friction)
    }
}

/// How a bolt is tightened: how far its preload may be from the wanted one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tightened {
    /// With a torque wrench, friction estimated.
    #[default]
    Torque,
    /// With a torque wrench, friction measured or well known.
    TorqueMeasured,
    /// Until the bolt starts to yield.
    Yield,
    /// By the length the bolt gains.
    Length,
    /// With an impact wrench.
    Impact,
}

impl Tightened {
    pub const KEYS: &'static [&'static str] = &[
        "ana_tight_torque",
        "ana_tight_measured",
        "ana_tight_yield",
        "ana_tight_length",
        "ana_tight_impact",
    ];
    const ALL: [Tightened; 5] = [
        Tightened::Torque,
        Tightened::TorqueMeasured,
        Tightened::Yield,
        Tightened::Length,
        Tightened::Impact,
    ];

    pub fn is_usual(&self) -> bool {
        *self == Tightened::default()
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }

    pub fn of_index(index: usize) -> Tightened {
        Self::ALL.get(index).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_joint_is_named_by_its_motions() {
        let mut joint = MotionValues::default();
        for i in 0..MotionValues::OWN {
            joint.set_kind(i);
            assert_eq!(joint.kind(), i, "{}", MotionValues::KEYS[i]);
            assert!(joint.is_usable());
        }
        joint.set_kind(0);
        joint.motions[3] = Motion::Driven(0.5);
        assert_eq!(joint.kind(), 0, "a hinge that is turned is a hinge");
        joint.motions[3] = Motion::Elastic(3.0);
        assert_eq!(joint.kind(), MotionValues::OWN);
        let before = joint.motions;
        joint.set_kind(MotionValues::OWN);
        assert_eq!(joint.motions, before);
    }

    #[test]
    fn lists_and_values_go_together() {
        for i in 0..WeldForm::KEYS.len() {
            assert_eq!(WeldForm::of_index(i).index(), i);
        }
        for i in 0..Motion::KEYS.len() {
            assert_eq!(Motion::of_index(i).index(), i);
        }
        for i in 0..Tightened::KEYS.len() {
            assert_eq!(Tightened::of_index(i).index(), i);
        }
    }

    #[test]
    fn what_cannot_be_used_is_refused() {
        assert!(WeldValues::default().is_usable());
        let flat = WeldForm::Fillet { throat: 0.0 };
        let weld = WeldValues {
            form: flat,
            ..WeldValues::default()
        };
        assert!(!weld.is_usable());
        let nowhere = MotionValues {
            axis: Some([0.0; 3]),
            ..Default::default()
        };
        assert!(!nowhere.is_usable());
        let rubber = GlueValues {
            poisson: 0.5,
            ..Default::default()
        };
        assert!(GlueValues::default().is_usable() && !rubber.is_usable());
    }
}
