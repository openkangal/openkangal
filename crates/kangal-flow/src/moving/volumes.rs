// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room of the fluid while walls move through it: what they sweep, and that as much
//! leaves as the room shrinks by.

use crate::scheme::Cells;
use crate::solve::{Edges, Meets};
use crate::{FlowError, Mesh, Place};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// What the walls sweep is brought to what the cells lost or won as long as the two
/// differ by no more than this part of it. More is no error of the cells but a room that
/// was cut off or opened.
const EVENED: f64 = 0.25;

/// A room without an opening that is smaller than this part of all the fluid is what a valve
/// traps as it closes: its walls push nothing, which counts as lost. A larger one is refused.
const TRAPPED: f64 = 0.01;

/// What becomes of the difference between what the walls sweep and what the cells lose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sweeps<'a> {
    /// The walls sweep what the cells lose: for cells that stand where the walls are. In a
    /// room without an opening they sweep nothing on the whole, either way.
    AsCells,
    /// The walls sweep what their velocity says: for cells made where the walls were
    /// expected.
    AsTold,
    /// The walls sweep on the whole what these pieces of them do, as they are drawn. Where a
    /// wall that moves runs along one that stands the cells cut the corner in every step in
    /// another way; by the volume of the cells, or by their pieces of the wall, the speed would
    /// jump with that, and the push with how fast the speed changes.
    AsDrawn(&'a [DrawnSweep]),
}

/// What a piece of a wall as it is drawn sweeps, m³/s, out of the fluid.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DrawnSweep {
    /// The cell at it.
    pub cell: u32,
    /// By its speed.
    pub by: f64,
    /// By its places at the last steps, with the weights the volume of the cells is taken by:
    /// what the cells grow by beyond this is an error of theirs.
    pub makes: f64,
}

/// Volumes over all steps so far, m³.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Volumes {
    /// Swept by walls, to and fro.
    pub swept: f64,
    /// What the sweeping was corrected by to fit the cells.
    pub evened: f64,
    /// Lost (below 0) or won by the fluid: that of cells which opened or closed and that no
    /// flow through an opening stands for.
    pub lost: f64,
    /// The largest of `lost` at any time, without its sign.
    pub most_lost: f64,
}

/// What the walls sweep in one step.
#[derive(Clone, Debug)]
pub struct Swept {
    /// By piece of the boundary, m³/s, out of the fluid.
    pub(super) by: Vec<f64>,
    pub(super) velocity: Vec<Option<DVec3>>,
    volumes: Volumes,
}

impl Swept {
    /// `velocity`: of each piece of a wall. `grows`: by how much the cells grow, m³/s.
    pub(super) fn new(
        (cells, rooms): (&Cells, &Rooms),
        velocity: Vec<Option<DVec3>>,
        grows: f64,
        (how, step): (Sweeps<'_>, f64),
    ) -> Swept {
        let mut by: Vec<f64> = (velocity.iter().zip(&cells.bounds))
            .map(|(v, b)| v.map_or(0.0, |v| v.dot(b.area)))
            .collect();
        let whole: f64 = by.iter().map(|b| b.abs()).sum();
        // Those with an opening together, each other one by itself.
        let room = |i: usize| rooms.shut(cells.bounds[i].cell);
        // Of the rooms with an opening, as drawn.
        let drawn = |of: fn(&DrawnSweep) -> f64| match how {
            Sweeps::AsDrawn(all) => {
                let free = all.iter().filter(|d| rooms.shut(d.cell).is_none());
                Some(free.map(of).sum::<f64>())
            }
            _ => None,
        };
        let mut sums: BTreeMap<Option<usize>, [f64; 2]> = BTreeMap::new();
        for (i, b) in by.iter().enumerate().filter(|b| *b.1 != 0.0) {
            let own = sums.entry(room(i)).or_default();
            own[0] += b;
            own[1] += b.abs();
        }
        // Beside a wall that stands, pieces of the one that moves can be told as its own: they
        // lack in what is swept, not in the room. As long as the cells grow by what is drawn, the
        // drawing holds however much they lack; else the speed would fall for that step.
        let holds = |all: &[DrawnSweep]| {
            let whole: f64 = all.iter().map(|d| d.by.abs()).sum();
            let off = grows - drawn(|d| d.makes).unwrap_or(grows);
            off.abs() <= EVENED * whole
        };
        let holds = matches!(how, Sweeps::AsDrawn(all) if holds(all));
        let mut evened = 0.0;
        // By what part of its size each sweep grows or shrinks.
        let mut parts: BTreeMap<Option<usize>, f64> = BTreeMap::new();
        let mut trapped = BTreeSet::new();
        for (r, [net, all]) in sums {
            // Out of a room without an opening nothing can go, whatever its cells say.
            let wanted = match (r, how) {
                (Some(_), _) => 0.0,
                (None, Sweeps::AsTold) => continue,
                (None, Sweeps::AsCells) => grows,
                (None, Sweeps::AsDrawn(_)) => drawn(|d| d.by).unwrap_or(net),
            };
            let gap: f64 = wanted - net;
            if gap.abs() <= EVENED * all || (r.is_none() && holds) {
                evened += gap.abs();
                parts.insert(r, gap / all);
            } else if r.is_some_and(|r| rooms.is_trapped(r)) {
                trapped.insert(r);
            }
        }
        for (i, b) in by.iter_mut().enumerate().filter(|b| *b.1 != 0.0) {
            let r = room(i);
            if trapped.contains(&r) {
                *b = 0.0;
            } else if let Some(part) = parts.get(&r) {
                *b += part * b.abs();
            }
        }
        let volumes = Volumes {
            swept: whole * step,
            evened: evened * step,
            lost: (grows - drawn(|d| d.makes).unwrap_or_else(|| by.iter().sum())) * step,
            most_lost: 0.0,
        };
        Swept {
            by,
            velocity,
            volumes,
        }
    }

    /// What the walls make the room grow by, m³/s.
    pub(super) fn grows(&self) -> f64 {
        self.by.iter().sum()
    }
}

impl Volumes {
    pub(super) fn add(&mut self, s: &Swept) {
        self.swept += s.volumes.swept;
        self.evened += s.volumes.evened;
        self.lost += s.volumes.lost;
        self.most_lost = self.most_lost.max(self.lost.abs());
    }

    /// The largest loss as a part of what was swept.
    pub fn part_lost(&self) -> f64 {
        if self.swept > 0.0 {
            self.most_lost / self.swept
        } else {
            0.0
        }
    }
}

/// The rooms the fluid is parted into, as when a valve is shut.
pub(super) struct Rooms {
    /// Of each cell.
    of: Vec<u32>,
    /// Of each room: does an opening of known pressure leave it?
    free: Vec<bool>,
    /// Of each room, m³.
    volume: Vec<f64>,
    whole: f64,
}

impl Rooms {
    pub(super) fn new(mesh: &Mesh, edges: &Edges) -> Rooms {
        fn first(room: &mut [u32], mut i: u32) -> u32 {
            while room[i as usize] != i {
                room[i as usize] = room[room[i as usize] as usize];
                i = room[i as usize];
            }
            i
        }
        let mut of: Vec<u32> = (0..mesh.fluid as u32).collect();
        for f in &mesh.faces {
            let (a, b) = (first(&mut of, f.from), first(&mut of, f.to));
            of[a.max(b) as usize] = a.min(b);
        }
        // Each points to an earlier one, so one pass is enough.
        for i in 0..of.len() {
            of[i] = of[of[i] as usize];
        }
        let mut free = vec![false; mesh.fluid];
        for (b, meets) in mesh.bounds.iter().zip(&edges.meets) {
            free[of[b.cell as usize] as usize] |= meets.is_free();
        }
        let mut volume = vec![0.0; mesh.fluid];
        for (r, v) in of.iter().zip(&mesh.volume) {
            volume[*r as usize] += v;
        }
        Rooms {
            of,
            free,
            whole: volume.iter().sum(),
            volume,
        }
    }

    /// The room of a cell when no opening of known pressure leaves it.
    fn shut(&self, cell: u32) -> Option<usize> {
        let r = self.of[cell as usize] as usize;
        (!self.free[r]).then_some(r)
    }

    fn is_trapped(&self, room: usize) -> bool {
        !self.free[room] && self.volume[room] < TRAPPED * self.whole
    }

    /// Refuses a room into which or out of which something is pushed and that no opening of
    /// known pressure leaves.
    pub(super) fn ways_out(&self, mesh: &Mesh, edges: &Edges, by: &[f64]) -> Result<(), FlowError> {
        let (mut net, mut all) = (vec![0.0; mesh.fluid], vec![0.0; mesh.fluid]);
        for (i, b) in mesh.bounds.iter().enumerate() {
            let r = self.of[b.cell as usize] as usize;
            let known = match edges.meets[i] {
                Meets::Velocity(v) => v.dot(b.area),
                _ => by[i],
            };
            net[r] += known;
            all[r] += known.abs();
        }
        let shut = (0..mesh.fluid).find(|r| !self.free[*r] && net[*r].abs() > 1e-9 * all[*r]);
        match shut {
            Some(r) => Err(FlowError::NoWayOut { at: mesh.centre[r] }),
            None => Ok(()),
        }
    }
}

/// The volume of the fluid, m³.
pub(super) fn volume(mesh: &Mesh) -> f64 {
    mesh.volume[..mesh.fluid].iter().sum()
}

/// Is it a wall that fluid sticks to?
pub(super) fn sticks(meets: &Meets, place: Place) -> bool {
    meets.is_wall() && matches!(place, Place::Wall(_))
}
