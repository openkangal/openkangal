// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a silencer keeps back: the transmission loss, from the wave that comes
//! in at one end and the wave that leaves at the other. Design:
//! `docs/design/sound.md`, "Silencers".

use crate::room::{Border, Faces, Moving, Room, Source};
use crate::{SoundError, Space, Wall};
use kangal_field::vec3::{norm, sub};
use kangal_linsolve::c64;

/// The two ends of a silencer.
#[derive(Clone, Debug)]
pub struct Ends {
    pub inlet: Faces,
    pub outlet: Faces,
}

/// The silencer over the frequency.
#[derive(Clone, Debug)]
pub struct Transmission {
    /// Energy that comes in over energy that gets out, dB.
    pub loss: Vec<f64>,
    /// The part of the incoming energy that is thrown back.
    pub thrown_back: Vec<f64>,
    /// Up to this frequency only plane waves run in both pipes, which is what
    /// the ends are made for.
    pub plane_up_to: f64,
}

impl Ends {
    /// Adds a wave of pressure 1 at the inlet and an endless pipe at the
    /// outlet to a room.
    pub fn join(&self, room: &mut Room) {
        room.sources = vec![Source::steady(Moving::Wave {
            faces: self.inlet.clone(),
            pressure: c64::new(1.0, 0.0),
        })];
        room.borders.push(Border {
            faces: self.outlet.clone(),
            wall: Wall::Endless,
        });
    }

    /// The transmission of `room`, whose sources are replaced.
    pub fn transmission(
        &self,
        space: &Space,
        mut room: Room,
        frequencies: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<(Transmission, crate::Sound), SoundError> {
        self.join(&mut room);
        let sound = room.solve(space, frequencies, stopped)?;
        let (inlet, inside) = mean(space, &self.inlet);
        let (outlet, outside) = mean(space, &self.outlet);
        let (met, passed) = (sound.read(&inlet), sound.read(&outlet));
        let one = c64::new(1.0, 0.0);
        let speed = space.medium.speed;
        let widest = width(space, &self.inlet).max(width(space, &self.outlet));
        let transmission = Transmission {
            loss: (passed.iter())
                .map(|p| -10.0 * (p.norm_sqr() * outside / inside).log10())
                .collect(),
            thrown_back: met.iter().map(|p| (*p - one).norm_sqr()).collect(),
            plane_up_to: 0.5 * speed / widest,
        };
        Ok((transmission, sound))
    }
}

/// The nodes on faces with their weights in the mean pressure, and the area.
fn mean(space: &Space, faces: &Faces) -> (Vec<(u32, f64)>, f64) {
    let weights = space.weights(faces);
    let area: f64 = weights.iter().sum();
    let own = weights.iter().enumerate().filter(|w| *w.1 != 0.0);
    (own.map(|(n, w)| (n as u32, w / area)).collect(), area)
}

/// The largest extent of faces: half a wave across it is the first that is
/// not plane. (In a round pipe that comes at 0.586 of the speed over the
/// diameter, a little later.)
fn width(space: &Space, faces: &Faces) -> f64 {
    let nodes = space.nodes_on(faces);
    let at = |n: &u32| space.mesh.nodes[*n as usize];
    let mut most = 0.0f64;
    for (i, a) in nodes.iter().enumerate() {
        for b in &nodes[..i] {
            most = most.max(norm(sub(at(a), at(b))));
        }
    }
    most
}

#[cfg(test)]
#[path = "silencer_tests.rs"]
mod tests;
