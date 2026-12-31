// SPDX-License-Identifier: AGPL-3.0-or-later
//! Commands that go by a table over another command
//! (docs/design/kinematics.md "Laws"): the lift of a cam over its angle, with
//! no cam there.

use super::drive::most;
use super::machine::Machine;
use super::Mechanism;
use kangal_motion::Law;

/// A command whose value follows from that of another one.
#[derive(Clone, Debug)]
pub(super) struct Follower {
    /// The two by their numbers in `Machine::commands`.
    pub command: usize,
    pub lead: usize,
    /// Its value over the leading one.
    pub law: Law,
}

/// The pieces of a way are not made smaller than this many.
const FINEST: usize = 1 << 14;
/// A follower may be this far from its table and still count as on it.
const ON: f64 = 1e-9;

/// A way of a command from one value to another.
pub(super) type Way = (usize, f64, f64);

impl Machine {
    pub(super) fn find_followers(&mut self, m: &Mechanism) {
        for j in &m.joints {
            let lead = match m.lead_of(j) {
                Ok(None) => continue,
                Ok(Some(lead)) => lead.id,
                Err(why) => {
                    self.broken.push((j.id, why));
                    continue;
                }
            };
            let at = |id| self.commands.iter().position(|c| c.joint == id);
            let law = j.table.as_ref().and_then(|t| t.law().ok());
            if let (Some(command), Some(lead), Some(law)) = (at(j.id), at(lead), law) {
                self.followers.push(Follower { command, lead, law });
            }
        }
    }

    /// The command that moves command `i`: another one when `i` follows it.
    pub fn leader(&self, i: usize) -> usize {
        let mut all = self.followers.iter();
        all.find(|f| f.command == i).map_or(i, |f| f.lead)
    }

    /// The value the table gives `f` where its lead is at `x`.
    fn told(&self, f: &Follower, x: f64) -> f64 {
        let c = &self.commands[f.command];
        f.law.at(x)[0].max(c.lower).min(c.upper)
    }

    /// Whether the commands that follow command `i` are where their tables have
    /// them.
    pub(super) fn followed(&self, i: usize) -> bool {
        let mut own = self.followers.iter().filter(|f| f.lead == i);
        own.all(|f| {
            (self.told(f, self.commands[i].value) - self.commands[f.command].value).abs() < ON
        })
    }

    /// The value of every command at part `s` of `ways`, those that follow with
    /// them. One that was off its table is brought to it along the way.
    pub(super) fn on_way(&self, ways: &[Way], s: f64) -> Vec<(usize, f64)> {
        let at = |(i, from, to): &Way| (*i, if s < 1.0 { from + (to - from) * s } else { *to });
        let mut out: Vec<(usize, f64)> = ways.iter().map(at).collect();
        for f in &self.followers {
            let Some((i, from, _)) = ways.iter().find(|w| w.0 == f.lead) else {
                continue;
            };
            let x = out.iter().find(|v| v.0 == *i).map_or(*from, |v| v.1);
            let off = self.commands[f.command].value - self.told(f, *from);
            out.push((f.command, self.told(f, x) + off * (1.0 - s).max(0.0)));
        }
        out
    }

    /// `pieces` or as many more as the commands that follow need to go no
    /// further in one than a command may.
    pub(super) fn finer(&self, ways: &[Way], pieces: usize) -> usize {
        let mut n = pieces;
        let far = |n: usize| {
            let mut last = self.on_way(ways, 0.0);
            (1..=n).any(|k| {
                let now = self.on_way(ways, k as f64 / n as f64);
                let far = now.iter().zip(&last).any(|((i, v), (_, was))| {
                    (v - was).abs() > most(self.commands[*i].motion) * (1.0 + 1e-9)
                });
                last = now;
                far
            })
        };
        if self
            .followers
            .iter()
            .any(|f| ways.iter().any(|w| w.0 == f.lead))
        {
            while n < FINEST && far(n) {
                n *= 2;
            }
        }
        n
    }

    /// The relations of the solver that the commands `given`, each with its
    /// speed and acceleration, and those that follow them change, with theirs.
    pub(super) fn driven(&self, given: &[(usize, [f64; 2])]) -> Vec<(usize, [f64; 2])> {
        let mut out = Vec::new();
        for (i, [speed, more]) in given {
            let Some(c) = self.commands.get(*i) else {
                continue;
            };
            out.push((c.relation, [speed, more].map(|v| c.sign * v)));
            for f in self.followers.iter().filter(|f| f.lead == *i) {
                let own = &self.commands[f.command];
                let [value, slope, bend] = f.law.at(c.value);
                // Held at the end of its range it stands still.
                let goes = (value - own.value).abs() < 1e-6;
                let rates = [slope * speed, bend * speed * speed + slope * more];
                out.push((
                    own.relation,
                    rates.map(|v| if goes { own.sign * v } else { 0.0 }),
                ));
            }
        }
        out
    }
}
