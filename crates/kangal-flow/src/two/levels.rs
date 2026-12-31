// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ends at which the liquid goes on beyond the room to a known level
//! (`docs/design/flow-two-fluids.md`, "A level at an end"): what stands there presses, waves
//! come in, and those that go out are swallowed.

use super::case::{End, Level, TwoFluids, Wave};
use super::state::{Room, State};
use crate::{FlowError, Mesh, Place};
use glam::DVec3;
use std::f64::consts::TAU;

/// A cell just inside such an end.
struct Piece {
    /// Of the boundary.
    number: usize,
    /// Its middle along the way up, m, and half of its height.
    high: f64,
    half: f64,
}

struct Standing {
    level: Level,
    pieces: Vec<Piece>,
    /// The lowest place of the end.
    bottom: f64,
    /// Of the wave: turns in a second and over a metre, times 2π.
    turns: [f64; 2],
}

pub(super) struct Levels(Vec<Standing>);

/// How often a wave of `omega`, 1/s, turns over a metre in water `deep` m deep under the pull
/// `pull`: `omega² = pull k tanh(k deep)`.
pub fn wave_number(omega: f64, deep: f64, pull: f64) -> f64 {
    // Between that of deep and that of shallow water, whichever is longer.
    let [mut low, mut high] = [0.0, omega * omega / pull + omega / (pull * deep).sqrt()];
    for _ in 0..80 {
        let k = 0.5 * (low + high);
        if pull * k * (k * deep).tanh() < omega * omega {
            low = k;
        } else {
            high = k;
        }
    }
    0.5 * (low + high)
}

/// The mean depth below a level over a piece whose middle lies `deep` below it.
fn mean_depth(deep: f64, half: f64) -> f64 {
    if deep >= half {
        deep
    } else if deep <= -half {
        0.0
    } else {
        (deep + half).powi(2) / (4.0 * half)
    }
}

impl Levels {
    pub fn new(mesh: &Mesh, case: &TwoFluids, room: &Room) -> Result<Levels, FlowError> {
        let pull = case.pulls.weight.length();
        let one = |(place, end): &(Place, End)| {
            let End::Level(level) = end else { return None };
            let up = level.up.normalize();
            let pieces: Vec<Piece> = (mesh.bounds.iter().enumerate())
                .filter(|(_, b)| b.place == *place)
                .map(|(number, b)| {
                    let size = room.boxes.size[b.cell as usize];
                    // A piece that lies flat has no height.
                    let across = DVec3::ONE - b.area.normalize_or_zero().abs();
                    Piece {
                        number,
                        high: mesh.bound_centre(b).dot(up),
                        half: 0.5 * (size * across).dot(up.abs()).max(1e-9 * size.length()),
                    }
                })
                .collect();
            let low = pieces.iter().map(|p| p.high - p.half);
            let bottom = low.fold(f64::INFINITY, f64::min);
            let deep = (level.height - bottom).max(0.0);
            if level.wave.is_some() && deep <= 0.0 {
                let why = "the level lies below the opening its waves come in through";
                return Some(Err(FlowError::BadInput(why)));
            }
            let turns = match level.wave {
                Some(w) => {
                    let omega = TAU / w.period;
                    [omega, wave_number(omega, deep, pull)]
                }
                None => [0.0; 2],
            };
            Some(Ok(Standing {
                level: *level,
                pieces,
                bottom,
                turns,
            }))
        };
        let all: Result<Vec<_>, FlowError> = case.ends.iter().filter_map(one).collect();
        Ok(Levels(all?))
    }

    /// Writes what stands behind the ends at the time of `s`.
    pub fn stand(&self, room: &Room, s: &mut State) {
        let (liquid, gas) = (room.case.liquid.density, room.case.gas.density);
        for own in &self.0 {
            let up = own.level.up.normalize();
            let pull = -s.pull.dot(up);
            let deep = (own.level.height - own.bottom).max(0.0);
            let [omega, number] = own.turns;
            let rises = own.level.wave.map_or(0.0, |w| w.at(s.time));
            let runs = match omega > 0.0 {
                true => omega / number,
                false => (pull.max(0.0) * deep).sqrt(),
            };
            let top = own.level.height + rises;
            for p in &own.pieces {
                let k = p.number;
                let c = room.cells.bounds[k].cell as usize;
                // How much of it lies in the liquid behind.
                let wet = (0.5 * (top - p.high) / p.half + 0.5).clamp(0.0, 1.0);
                // A wave is felt less the deeper it is.
                let felt = match number > 0.0 {
                    true => {
                        let from = (p.high - own.bottom).clamp(0.0, deep);
                        (number * (from - deep)).exp() * (1.0 + (-2.0 * number * from).exp())
                            / (1.0 + (-2.0 * number * deep).exp())
                    }
                    false => 1.0,
                };
                let below = match &s.planes[c] {
                    None => mean_depth(top - p.high, p.half),
                    // Against its own surface, so that still water stays still.
                    Some(plane) => {
                        let at = room.level(Some(plane), c, DVec3::ZERO, s.pull);
                        let high = s.pull.dot(room.cells.centre[c] - room.zero);
                        let surface = room.cells.centre[c].dot(up) - (at - high) / pull;
                        let least = -s.share[c] * p.half;
                        (top - surface).max(least)
                    }
                };
                let back = if own.level.swallows { 2.0 } else { 1.0 };
                let lift = wet * (back * felt - 1.0) * rises;
                let mut stands = (liquid - gas) * pull * (below + lift);
                if let Some(plane) = &s.planes[c] {
                    // From the height of the piece to that of the surface in its cell.
                    let at = room.level(Some(plane), c, DVec3::ZERO, s.pull);
                    let offset = room.cells.bounds[k].offset;
                    let high = s.pull.dot(room.cells.centre[c] + offset - room.zero);
                    stands += (gas - s.density[c]) * (at - high);
                }
                s.stands[k] = stands;
                s.enters[k] = wet;
                s.resists[k] = match own.level.swallows {
                    true => wet * liquid * runs,
                    false => 0.0,
                };
            }
        }
    }
}

impl Wave {
    /// How high it lifts the level at a time, m: it grows over its first swing.
    pub(super) fn at(&self, time: f64) -> f64 {
        let part = (time / self.period).clamp(0.0, 1.0);
        self.height * part * (TAU * time / self.period).sin()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_waves_run_by_the_depth_and_short_ones_by_their_length() {
        // 0.5, 2 and 10 m of water: the root of the pull times the depth.
        for (deep, want) in [(0.5, 2.214_35), (2.0, 4.428_69), (10.0, 9.902_85)] {
            let omega = 1e-3;
            let runs = omega / wave_number(omega, deep, 9.806_65);
            assert!((runs / want - 1.0).abs() < 1e-5, "{runs} for {want}");
        }
        let short = wave_number(20.0, 5.0, 9.806_65);
        assert!((short / (400.0 / 9.806_65) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_piece_that_the_level_cuts_is_pressed_by_its_lower_part() {
        assert_eq!(mean_depth(2.0, 0.5), 2.0);
        assert_eq!(mean_depth(-1.0, 0.5), 0.0);
        // Half of it in the liquid: a quarter of the half height.
        assert_eq!(mean_depth(0.0, 0.5), 0.125);
    }
}
