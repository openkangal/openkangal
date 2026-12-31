// SPDX-License-Identifier: AGPL-3.0-or-later
//! What all walls get, over the time between two samples, from the time
//! measured from, and in the hardest moment.

use super::{Hit, Motion, Pose, Scores, Tally, Wall};
use glam::DVec3;

#[derive(Clone, Debug)]
pub(crate) struct Ledger<'a> {
    walls: &'a [Wall],
    measured_from: f64,
    /// Since the last sample.
    now: Vec<Tally>,
    whole: Vec<Tally>,
    hardest: Vec<Scores>,
}

/// The point moments of a wall are told about.
fn about(wall: &Wall) -> DVec3 {
    match wall.motion {
        Motion::Turns { point, .. } => point,
        Motion::Swings(h) => h.point,
        _ => DVec3::ZERO,
    }
}

impl<'a> Ledger<'a> {
    pub fn new(walls: &'a [Wall], measured_from: f64) -> Ledger<'a> {
        let tallies =
            |from: f64| -> Vec<Tally> { walls.iter().map(|w| Tally::new(w, from)).collect() };
        Ledger {
            walls,
            measured_from,
            now: tallies(0.0),
            whole: tallies(measured_from),
            hardest: vec![Scores::default(); walls.len()],
        }
    }

    /// The walls are at `poses` during `dt`.
    pub fn add(&mut self, hit: &Hit, poses: &[Pose], dt: f64) {
        let w = usize::from(hit.wall);
        self.now[w].add(hit, &poses[w], about(&self.walls[w]), dt);
    }

    pub fn pass(&mut self, dt: f64) {
        self.now.iter_mut().for_each(|t| t.pass(dt));
    }

    /// Ends the time of a sample: the mean force and moment on each wall in
    /// it, N and N·m.
    pub fn sample(&mut self, time: f64) -> Vec<[DVec3; 2]> {
        let mut out = Vec::with_capacity(self.walls.len());
        for (w, wall) in self.walls.iter().enumerate() {
            let old = std::mem::replace(&mut self.now[w], Tally::new(wall, time));
            out.push(old.mean());
            // The first one is only the first step.
            if time == 0.0 {
                continue;
            }
            let force = |s: &Scores| s.triangles.iter().map(|t| t.force).sum::<DVec3>();
            let (own, hardest) = (old.scores(wall), &mut self.hardest[w]);
            if hardest.triangles.is_empty() || force(&own).length() > force(hardest).length() {
                *hardest = own;
            }
            if time > self.measured_from {
                self.whole[w].join(&old);
            }
        }
        out
    }

    /// The mean from the time measured from, and the hardest moment.
    pub fn close(self) -> [Vec<Scores>; 2] {
        let mean = self.walls.iter().zip(&self.whole);
        [mean.map(|(w, t)| t.scores(w)).collect(), self.hardest]
    }
}
