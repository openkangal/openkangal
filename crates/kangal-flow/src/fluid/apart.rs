// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which fluid is in which cell: one everywhere, or others in passages of their own.

use super::kind::{Kind, Swells};
use super::Shear;
use crate::scheme::Cells;
use crate::solve::Edges;
use crate::{Case, FlowError};

pub(crate) struct Fluids {
    pub kinds: Vec<Kind>,
    /// The number of its fluid by cell; empty with one fluid.
    whose: Vec<u32>,
    /// A gas that swells and cannot leave: the mass it has, kg.
    held: Option<f64>,
}

/// The cells that hang together, by the least number of each.
fn rooms(cells: &Cells) -> Vec<u32> {
    let mut of: Vec<u32> = (0..cells.count() as u32).collect();
    fn first(of: &mut [u32], mut i: u32) -> u32 {
        while of[i as usize] != i {
            of[i as usize] = of[of[i as usize] as usize];
            i = of[i as usize];
        }
        i
    }
    for f in &cells.faces {
        let (a, b) = (first(&mut of, f.from), first(&mut of, f.to));
        of[a.max(b) as usize] = a.min(b);
    }
    (0..of.len() as u32).map(|i| first(&mut of, i)).collect()
}

impl Fluids {
    pub fn new(cells: &Cells, edges: &Edges, case: &Case) -> Result<Fluids, FlowError> {
        let first = Kind::new(case.fluid, case.changes.clone());
        let mut kinds = vec![first];
        kinds.extend((case.others.iter()).map(|o| Kind::new(o.fluid, o.changes.clone())));
        let whose = match case.others.is_empty() {
            true => Vec::new(),
            false => by_room(cells, edges, case)?,
        };
        let any_open = edges.meets.iter().any(|m| m.is_opening());
        if kinds.iter().any(Kind::swells) && any_open && !edges.any_free() {
            return Err(FlowError::BadInput(
                "the way out: a fluid that swells needs an opening of known pressure",
            ));
        }
        let own = &kinds[0];
        let gas = own.swells() && own.changes.swells == Swells::Gas;
        let held = (gas && !any_open).then(|| own.fluid.density * cells.volume.iter().sum::<f64>());
        Ok(Fluids { kinds, whose, held })
    }

    pub fn number(&self, cell: usize) -> usize {
        self.whose.get(cell).map_or(0, |k| *k as usize)
    }

    pub fn of(&self, cell: usize) -> &Kind {
        &self.kinds[self.number(cell)]
    }

    /// Does any follow its temperature?
    pub fn is_warm(&self) -> bool {
        self.kinds.iter().any(Kind::is_warm)
    }

    pub fn swells(&self) -> bool {
        self.kinds.iter().any(Kind::swells)
    }

    pub fn is_sheared(&self) -> bool {
        self.kinds.iter().any(|k| k.changes.shear.is_some())
    }

    /// Does any stand below some stress?
    pub fn yields(&self) -> bool {
        let stands = |s: &Shear| matches!(s, Shear::Power { yields, .. } if *yields > 0.0);
        let mut laws = self.kinds.iter().filter_map(|k| k.changes.shear.as_ref());
        laws.any(stands)
    }

    /// Does the viscosity or the density differ within a fluid?
    pub fn changes(&self) -> bool {
        self.is_warm() || self.is_sheared()
    }

    /// The mass that has to stay in the room.
    pub fn held(&self) -> Option<f64> {
        self.held
    }
}

fn by_room(cells: &Cells, edges: &Edges, case: &Case) -> Result<Vec<u32>, FlowError> {
    let rooms = rooms(cells);
    let mut fluid = vec![0_u32; rooms.len()];
    for (k, o) in case.others.iter().enumerate() {
        let own = k as u32 + 1;
        for place in &o.at {
            let mut found = false;
            for b in cells.bounds.iter().filter(|b| b.place == *place) {
                found = true;
                let room = &mut fluid[rooms[b.cell as usize] as usize];
                if *room != 0 && *room != own {
                    return Err(FlowError::BadInput(
                        "the fluids: two of them are said to be in one passage",
                    ));
                }
                *room = own;
            }
            if !found {
                return Err(FlowError::UnknownPlace(*place));
            }
        }
    }
    // A passage finds its pressure only from an opening of its own.
    let mut free = vec![false; rooms.len()];
    for (m, b) in edges.meets.iter().zip(&cells.bounds) {
        free[rooms[b.cell as usize] as usize] |= m.is_free();
    }
    if rooms.iter().any(|r| !free[*r as usize]) {
        return Err(FlowError::BadInput(
            "the way out: of several fluids each passage needs an opening of known pressure",
        ));
    }
    let out: Vec<u32> = rooms.iter().map(|r| fluid[*r as usize]).collect();
    if !out.contains(&0) {
        return Err(FlowError::BadInput(
            "the fluids: every passage has another one, and none is left for the first",
        ));
    }
    Ok(out)
}
