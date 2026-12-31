// SPDX-License-Identifier: AGPL-3.0-or-later
//! A machine without magnets whose rotor carries bars of a cage.

use super::{free_rings, repeat, Asked, Body, Face, Machine, Sides, Stuff};
use crate::MachineError;

/// A drawn machine and its cage.
#[derive(Clone, Debug)]
pub struct CageDrawn {
    pub machine: Machine,
    /// The regions of the bars, as the field numbers them.
    pub regions: Vec<u32>,
    /// Bars of the whole rotor.
    pub count: usize,
}

fn is_metal(bodies: &[Body], f: &Face) -> bool {
    // All the way round the axis it is a sleeve, a shaft or a housing.
    matches!(bodies[f.body].stuff, Stuff::Conductor { .. }) && !f.outline.is_round()
}

/// The widest free ring with iron and conductors on both sides.
fn sides(bodies: &[Body], inner_turns: bool) -> Result<Sides<'_>, MachineError> {
    let mut faces = Vec::new();
    for (body, b) in bodies.iter().enumerate() {
        if matches!(b.stuff, Stuff::Magnet { .. }) {
            return MachineError::refuse(format!("{} is a magnet: a cage motor has none", b.name));
        }
        faces.extend(b.outlines.iter().map(|outline| Face {
            body,
            outline,
            radii: outline.radii(),
        }));
    }
    let fits = |ring: &[f64; 2]| {
        [true, false].into_iter().all(|inner| {
            let own: Vec<&Face> = (faces.iter())
                .filter(|f| (f.radii[1] <= ring[0]) == inner)
                .collect();
            let has = |what: &dyn Fn(&Face) -> bool| own.iter().any(|f| what(f));
            has(&|f| matches!(bodies[f.body].stuff, Stuff::Iron(_)))
                && has(&|f| is_metal(bodies, f))
                && !(inner == inner_turns && has(&|f| bodies[f.body].turns.is_some()))
        })
    };
    let gap = free_rings(&faces)
        .into_iter()
        .filter(fits)
        .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])));
    let Some(gap) = gap else {
        return MachineError::refuse(
            "there is no free ring about the axis with iron and conductors on both sides in this \
             section: draw the bars of the cage and the winding as bodies and give them metals such \
             as aluminium and copper",
        );
    };
    Ok(Sides {
        faces,
        gap,
        inner_turns,
    })
}

impl CageDrawn {
    /// `inner_turns`: does the cage lie within the winding?
    pub fn new(
        bodies: &[Body],
        asked: &Asked,
        inner_turns: bool,
    ) -> Result<CageDrawn, MachineError> {
        let sides = sides(bodies, inner_turns)?;
        let middles: Vec<[f64; 2]> = (sides.faces.iter())
            .filter(|f| (f.radii[1] <= sides.gap[0]) == inner_turns)
            .filter(|f| is_metal(bodies, f))
            .map(|f| f.outline.area().1)
            .collect();
        let is_bar = |r: &crate::Region| middles.contains(&r.outline.area().1);
        let machine = Machine::of(bodies, asked, sides, &|plan| {
            // Not through the bars.
            repeat::of_whole(plan, asked.pairs, &|r| !r.filling.is_iron() && is_bar(r));
        })?;
        let inner = machine.plan.inner.len();
        let all = machine.plan.inner.iter().chain(&machine.plan.outer);
        let own = |n: u32| ((n as usize) < inner) == inner_turns;
        let regions: Vec<u32> = (0u32..)
            .zip(all)
            .filter(|(n, r)| own(*n) && !r.filling.is_iron() && is_bar(r))
            .map(|(n, _)| n)
            .collect();
        let count = regions.len() * asked.drawn;
        if count <= 2 * asked.pairs {
            return MachineError::refuse(format!(
                "{count} bars in the rotor: a cage has more than one for each pole"
            ));
        }
        Ok(CageDrawn {
            machine,
            regions,
            count,
        })
    }
}
