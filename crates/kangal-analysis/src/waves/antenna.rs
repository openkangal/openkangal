// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies in a room without end, and what they send out far away.

use super::antenna_rows::AntennaRows;
use super::emission::EmissionAsked;
use super::mesh::{whole, WaveSpace};
use super::near::{Near, NearPoint};
use super::{wave_error, WaveCase};
use crate::AnalysisError;
use glam::DVec3;
use kangal_volmesh::space::Room;
use kangal_waves::far::{
    cut, directions, pattern, Beam, FarField, Lattice, Mirror, Pattern, PhaseCentre, Split,
};
use kangal_waves::{c64, Metal, Open, Wall, WallKind, WaveModel, Waves};
use std::f64::consts::{FRAC_PI_2, TAU};

/// The depth of the layer waves die out in, in the longest wave lengths.
const LAYER: f64 = 0.3;
/// Steps from pole to pole for the whole pattern, and around in a cut.
const ROWS: usize = 60;
const AROUND: usize = 360;

/// What stands at the low end of the bodies along an axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    /// The room goes on.
    #[default]
    Open,
    /// A plane of symmetry the electric field runs along; the other half
    /// sends as well.
    MirrorAlong,
    /// A plane of symmetry the electric field stands on.
    MirrorAcross,
    /// A real plane of metal without end.
    Ground,
}

/// The room around an antenna.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AntennaRoom {
    /// From the bodies to the layer in which waves die out, in the longest
    /// wave lengths.
    pub distance: f64,
    /// At the low ends of the bodies along X, Y and Z.
    pub low: [Side; 3],
}

/// What is looked at of the pattern beside the three planes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AntennaWanted {
    /// rad from X: a further plane through Z in which the pattern is cut.
    pub plane: f64,
    /// There, taken apart into two fields.
    pub split: Option<Split>,
    /// Many of them in rows.
    pub rows: Option<Lattice>,
    /// rad: the place the waves seem to come from, within this angle of the
    /// strongest direction.
    pub cone: Option<f64>,
    /// The field near it.
    pub near: Option<Near>,
    /// What it sends at a distance over the frequency.
    pub emission: Option<EmissionAsked>,
    /// kg: what bodies take in by mass, as a mean over cubes of this.
    pub tissue: Option<f64>,
}

/// The gain of both parts of the field by angle from Z, rad, and how far the
/// second is below the first in the strongest direction, as a part.
#[derive(Clone, Debug, PartialEq)]
pub struct SplitCut {
    pub cuts: [Vec<[f64; 2]>; 2],
    pub unwanted: f64,
}

/// What is sent out far away.
#[derive(Clone, Debug, PartialEq)]
pub struct AntennaResult {
    /// W, of the whole antenna with its mirrored parts.
    pub sent: f64,
    /// How many times more goes into the strongest direction than from one
    /// that sends the same power evenly everywhere: what is sent
    /// (directivity), what the antenna takes in (gain), and what comes to it
    /// (realised gain).
    pub directivity: f64,
    pub gain: f64,
    pub realised: f64,
    /// Sent over taken in.
    pub efficiency: f64,
    /// The strongest direction: from Z, and from X towards Y, rad.
    pub strongest: [f64; 2],
    /// rad, in the plane through Z and the strongest direction.
    pub width: Option<f64>,
    /// Of the strongest over what goes the opposite way.
    pub front_to_back: Option<f64>,
    /// 1: the field runs round; without end: straight.
    pub axial_ratio: f64,
    /// Gain by angle (rad) in the planes X-Z and Y-Z, from Z, and X-Y, from
    /// X.
    pub cuts: [Vec<[f64; 2]>; 3],
    /// In the plane asked for, when that is another one than the first two.
    pub plane: Vec<[f64; 2]>,
    pub split: Option<SplitCut>,
    pub rows: Option<AntennaRows>,
    /// Its place in the space of the bodies.
    pub centre: Option<PhaseCentre>,
    pub near: Vec<NearPoint>,
    /// From where those places are told, in the space of the bodies.
    pub near_middle: Option<[f64; 3]>,
    /// Places asked for that lie too near for [`AntennaResult::near`].
    pub too_near: usize,
}

/// The room of a case.
pub(super) struct Laid {
    pub room: Room,
    open: Open,
    low: [Side; 3],
}

impl AntennaRoom {
    /// Around the bodies of `case`; `longest`: a wave in empty space, mm.
    pub(super) fn around(&self, case: &WaveCase, longest: f64) -> Result<Laid, AnalysisError> {
        if !(self.distance > 0.0 && self.distance.is_finite()) {
            return Err(AnalysisError::BadInput("the size of the room"));
        }
        let [low, high] = whole(case)?;
        let mut centre = 0.5 * (low + high);
        let mut walls = [None; 6];
        for axis in 0..3 {
            if self.low[axis] != Side::Open {
                (walls[2 * axis], centre[axis]) = (Some(low[axis]), low[axis]);
            }
        }
        let reach = (high - centre).max(centre - low).length();
        let longest = longest / case.around.index();
        let inner = reach + self.distance * longest;
        let outer = inner + LAYER * longest;
        Ok(Laid {
            room: Room {
                centre,
                radius: outer,
                walls,
            },
            open: Open {
                centre: centre.to_array(),
                inner,
                outer,
                free: [true; 3],
            },
            low: self.low,
        })
    }
}

impl Laid {
    /// Puts the outside on `model`.
    pub fn close(&self, space: &WaveSpace, model: &mut WaveModel) {
        model.rest = WallKind::Absorbing;
        model.open = Some(self.open);
        for (axis, side) in self.low.into_iter().enumerate() {
            let kind = match side {
                Side::Open => continue,
                Side::MirrorAlong => WallKind::Mirror,
                Side::MirrorAcross | Side::Ground => WallKind::Metal(Metal::Perfect),
            };
            // What is said of single faces on it comes later and counts.
            let faces = space.on_side(2 * axis as u8);
            model.walls.insert(0, Wall { faces, kind });
        }
    }

    /// What is asked for beside the pattern and needs the whole antenna in
    /// one piece.
    pub fn takes(&self, wanted: &AntennaWanted) -> Result<(), AnalysisError> {
        let halved = |s: &Side| matches!(s, Side::MirrorAlong | Side::MirrorAcross);
        let asks = wanted.tissue.is_some() || wanted.emission.is_some();
        if asks && self.low.iter().any(halved) {
            let why = "power by mass and what is sent at a distance need the whole antenna: take \
                       its planes of symmetry away";
            return Err(AnalysisError::Condition(why.into()));
        }
        Ok(())
    }

    fn mirrors(&self) -> Vec<Mirror> {
        let own = self.low.into_iter().enumerate();
        own.filter(|(_, side)| *side != Side::Open)
            .map(|(axis, side)| Mirror {
                axis,
                at: self.open.centre[axis],
                side: 1.0,
                metal: side != Side::MirrorAlong,
            })
            .collect()
    }

    /// How many such pieces the whole antenna has.
    fn pieces(&self) -> f64 {
        let halved = |s: &&Side| matches!(s, Side::MirrorAlong | Side::MirrorAcross);
        2f64.powi(self.low.iter().filter(halved).count() as i32)
    }

    /// Rows need the whole antenna in one piece, and room beside it.
    fn takes_rows(&self, lattice: &Lattice) -> Result<(), AnalysisError> {
        let refuse = |why: &str| Err(AnalysisError::Condition(why.into()));
        for (axis, side) in self.low.into_iter().enumerate() {
            let has_row = lattice.rows.iter().any(|r| r.axis == axis && r.count > 1);
            match side {
                Side::MirrorAlong | Side::MirrorAcross => {
                    return refuse(
                        "rows of antennas need the whole antenna: take its planes of symmetry away",
                    );
                }
                Side::Ground if has_row => {
                    return refuse("a row of antennas cannot run through the plane of metal");
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn far(&self, waves: &Waves, x: &[c64], k: f64) -> Result<FarField, AnalysisError> {
        waves.far_field(x, k, &self.mirrors()).map_err(wave_error)
    }

    /// What the field `x` sends when `power` W come to it and it takes in
    /// `taken` of them.
    pub fn sent(
        &self,
        waves: &Waves,
        x: &[c64],
        k: f64,
        power: f64,
        taken: f64,
        wanted: &AntennaWanted,
    ) -> Result<(AntennaResult, FarField, Pattern), AnalysisError> {
        let far = self.far(waves, x, k)?;
        let whole = pattern(&far, ROWS);
        let pieces = self.pieces();
        let beam = Beam::of(&far, &whole);
        let gain = |u: f64| 2.0 * TAU * u / (pieces * taken);
        let plane = |phi: f64| -> Vec<[f64; 2]> {
            let all = cut(&far, phi, AROUND).into_iter();
            all.map(|[angle, u]| [angle, gain(u)]).collect()
        };
        let around = (0..=AROUND).map(|i| {
            let phi = TAU * i as f64 / AROUND as f64 - TAU / 2.0;
            [phi, gain(far.intensity(directions(FRAC_PI_2, phi)[0]))]
        });
        let is_new = wanted.plane.rem_euclid(FRAC_PI_2) > 1e-9;
        let rows = match &wanted.rows {
            Some(lattice) => {
                self.takes_rows(lattice)?;
                let efficiency = whole.power / taken;
                Some(AntennaRows::of(&far, &whole, lattice, efficiency))
            }
            None => None,
        };
        let split = wanted.split.map(|split| {
            let parts = |angle: f64| {
                let side = if angle < 0.0 { TAU / 2.0 } else { 0.0 };
                far.parts(angle.abs(), wanted.plane + side, split)
            };
            let line = |i: usize| -> Vec<[f64; 2]> {
                let angles = (0..=AROUND).map(|n| TAU * n as f64 / AROUND as f64 - TAU / 2.0);
                angles.map(|a| [a, gain(parts(a)[i])]).collect()
            };
            let [first, second] = far.parts(whole.peak[0], whole.peak[1], split);
            SplitCut {
                cuts: [line(0), line(1)],
                unwanted: second / first,
            }
        });
        let centre = wanted.cone.and_then(|cone| {
            let mut own = far.phase_centre(whole.peak, cone)?;
            (0..3).for_each(|i| own.at[i] += far.centre[i]);
            Some(own)
        });
        let (near, too_near) = wanted.near.map_or((Vec::new(), 0), |n| n.seen(&far));
        let out = AntennaResult {
            centre,
            near,
            near_middle: wanted.near.map(|_| far.centre),
            too_near,
            sent: pieces * whole.power,
            directivity: whole.over_even(pieces * whole.power),
            gain: whole.over_even(pieces * taken),
            realised: whole.over_even(pieces * power),
            efficiency: whole.power / taken,
            strongest: whole.peak,
            width: beam.width,
            front_to_back: beam.back.filter(|b| *b > 0.0).map(|b| 1.0 / b),
            axial_ratio: far.axial_ratio(whole.peak[0], whole.peak[1]),
            cuts: [plane(0.0), plane(FRAC_PI_2), around.collect()],
            plane: match is_new {
                true => plane(wanted.plane),
                false => Vec::new(),
            },
            split,
            rows,
        };
        Ok((out, far, whole))
    }
}

impl AntennaResult {
    /// The strongest direction as a vector.
    pub fn towards(&self) -> DVec3 {
        DVec3::from(directions(self.strongest[0], self.strongest[1])[0])
    }
}
