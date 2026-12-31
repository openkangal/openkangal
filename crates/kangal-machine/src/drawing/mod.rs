// SPDX-License-Identifier: AGPL-3.0-or-later
//! A machine as it is drawn: the outlines of its bodies in the section and
//! what they are made of. From that follows which side turns, where the slots
//! are and which phase lies in them, which way each magnet points, and how
//! much of the whole repeats (docs/design/machines.md, "What is read from the
//! drawing").

mod cage;
mod poles;
mod repeat;
mod slots;
#[cfg(test)]
pub(crate) mod tests;

pub use cage::CageDrawn;

use crate::field::{Filling, Law, Magnet, Plan, Region, PHASES};
use crate::plane::Outline;
use crate::winding::Winding;
use crate::MachineError;
use kangal_electro::magnetic::BhCurve;
use std::sync::Arc;

/// What a body is made of, as far as a magnetic field cares.
#[derive(Clone, Debug)]
pub enum Stuff {
    Iron(Arc<BhCurve>),
    /// Permeability over that of empty space, remanence in V·s/mm².
    Magnet {
        permeability: f64,
        remanence: f64,
    },
    /// Metal that carries current when it lies in the winding.
    Conductor {
        permeability: f64,
    },
    Other {
        permeability: f64,
    },
}

#[derive(Clone, Debug)]
pub struct Body {
    pub name: String,
    pub stuff: Stuff,
    /// Its faces in the section.
    pub outlines: Vec<Outline>,
    /// The turns of each phase through every face, when they are not found from
    /// the slots.
    pub turns: Option<[f64; PHASES]>,
    /// Its magnetisation, when it is not found from the poles.
    pub magnet: Option<Magnet>,
}

/// How the magnets of a pole are magnetised.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Magnetised {
    /// Along the middle of their pole.
    #[default]
    Parallel,
    /// Away from the axis at every place.
    Round,
    /// Across each magnet, where it is thinnest.
    Across,
    /// Along the circle, towards the next pole of iron and back in turn.
    Along,
}

/// What the drawing does not tell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    pub pairs: usize,
    /// So many parts like the drawn one make the whole; 1: all is drawn.
    pub drawn: usize,
    pub magnetised: Magnetised,
    /// Slots from one side of a coil to the other; `None`: that of a pole.
    pub span: Option<usize>,
    pub two_layers: bool,
    /// Conductors in a slot, one after the other in series.
    pub in_slot: f64,
    /// The largest triangles, mm; `None`: from the size of the machine.
    pub size: Option<f64>,
    /// How far the outlines are off the true ones, mm.
    pub off: f64,
    /// Compute all of it even when it repeats.
    pub whole: bool,
}

/// A machine that is ready to be meshed.
#[derive(Clone, Debug)]
pub struct Machine {
    pub plan: Plan,
    /// The body of each region, those of the outer side last.
    pub bodies: Vec<usize>,
    /// `None`: the turns were given, or there is no winding.
    pub winding: Option<Winding>,
    /// Slots of the whole machine; 0 when there are no teeth.
    pub slots: usize,
    pub pairs: usize,
    /// So many of the regions as drawn make the whole.
    pub drawn: usize,
    /// mm² of conductors in one slot, their insulation with them.
    pub slot_area: f64,
    pub notes: Vec<String>,
}

/// A face with its body.
struct Face<'a> {
    body: usize,
    outline: &'a Outline,
    radii: [f64; 2],
}

/// The widest free rings between the bodies, inwards to outwards.
fn free_rings(faces: &[Face]) -> Vec<[f64; 2]> {
    let mut all: Vec<[f64; 2]> = faces.iter().map(|f| f.radii).collect();
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out = Vec::new();
    let mut reach = f64::NEG_INFINITY;
    for [low, high] in all {
        if low > reach && reach.is_finite() {
            out.push([reach, low]);
        }
        reach = reach.max(high);
    }
    out
}

struct Sides<'a> {
    faces: Vec<Face<'a>>,
    gap: [f64; 2],
    inner_turns: bool,
}

/// Finds the gap: the free ring with all magnets on one side and all of the
/// winding on the other.
fn sides(bodies: &[Body]) -> Result<Sides<'_>, MachineError> {
    let mut faces = Vec::new();
    for (n, b) in bodies.iter().enumerate() {
        faces.extend(b.outlines.iter().map(|outline| Face {
            body: n,
            outline,
            radii: outline.radii(),
        }));
    }
    if faces.is_empty() {
        return MachineError::refuse("the plane of the section meets no body");
    }
    let is_magnet = |f: &Face| matches!(bodies[f.body].stuff, Stuff::Magnet { .. });
    // Metal all the way round the axis is a sleeve, a shaft or a housing.
    let is_wire = |f: &Face| {
        let own = &bodies[f.body];
        own.turns.is_some() || matches!(own.stuff, Stuff::Conductor { .. }) && !f.outline.is_round()
    };
    let magnets: Vec<[f64; 2]> = faces
        .iter()
        .filter(|f| is_magnet(f))
        .map(|f| f.radii)
        .collect();
    if magnets.is_empty() {
        return MachineError::refuse(
            "no body in the section is a magnet: give the magnets a material with a remanence",
        );
    }
    if !faces.iter().any(|f| is_wire(f)) {
        return MachineError::refuse(
            "no body in the section carries current: draw the conductors in the slots as bodies \
             and give them a metal such as copper",
        );
    }
    let mut found: Option<([f64; 2], bool)> = None;
    for ring in free_rings(&faces) {
        let inside = |r: &[f64; 2]| r[1] <= ring[0];
        for inner_turns in [true, false] {
            let magnets_fit = magnets.iter().all(|r| inside(r) == inner_turns);
            // Copper beside the magnets, a damper say, does not count as winding.
            let wires = faces.iter().filter(|f| is_wire(f));
            let wound = wires.filter(|f| inside(&f.radii) != inner_turns).count();
            let given = faces.iter().filter(|f| bodies[f.body].turns.is_some());
            let given_fit = given.into_iter().all(|f| inside(&f.radii) != inner_turns);
            let wider = found.is_none_or(|(r, _)| ring[1] - ring[0] > r[1] - r[0]);
            let iron = |inner: bool| {
                let all = faces.iter().filter(|f| inside(&f.radii) == inner);
                all.filter(|f| matches!(bodies[f.body].stuff, Stuff::Iron(_)))
                    .count()
                    > 0
            };
            // Between winding and magnets, and not a slit behind the iron.
            let closes = iron(!inner_turns)
                || !faces.iter().any(|f| {
                    matches!(bodies[f.body].stuff, Stuff::Iron(_))
                        && inside(&f.radii) != inner_turns
                });
            if magnets_fit && wound > 0 && given_fit && closes && wider {
                found = Some((ring, inner_turns));
            }
        }
    }
    let Some((gap, inner_turns)) = found else {
        return MachineError::refuse(
            "there is no free ring about the axis between the magnets and the winding in this \
             section: check the axis, and that rotor and stator do not touch",
        );
    };
    Ok(Sides {
        faces,
        gap,
        inner_turns,
    })
}

impl Machine {
    pub fn new(bodies: &[Body], asked: &Asked) -> Result<Machine, MachineError> {
        Machine::of(bodies, asked, sides(bodies)?, &|plan| {
            repeat::of_whole(plan, asked.pairs, &|_| false);
        })
    }

    /// `shorten` finds the part of a whole drawing that is enough.
    fn of(
        bodies: &[Body],
        asked: &Asked,
        sides: Sides,
        shorten: &dyn Fn(&mut Plan),
    ) -> Result<Machine, MachineError> {
        if asked.pairs == 0 || asked.drawn == 0 {
            return MachineError::refuse("a machine has at least one pair of poles");
        }
        if 2 * asked.pairs % asked.drawn != 0 {
            return MachineError::refuse(format!(
                "one of {} alike parts cannot hold a whole number of the {} poles",
                asked.drawn,
                2 * asked.pairs
            ));
        }
        let Sides {
            faces,
            gap,
            inner_turns,
        } = sides;
        let is_turning = |f: &Face| (f.radii[1] <= gap[0]) == inner_turns;
        let mut notes = Vec::new();

        let magnets: Vec<(usize, &Face)> = faces
            .iter()
            .enumerate()
            .filter(|(_, f)| matches!(bodies[f.body].stuff, Stuff::Magnet { .. }))
            .collect();
        let ways = match magnets.is_empty() {
            true => Default::default(),
            false => poles::ways(bodies, &magnets, asked, inner_turns)?,
        };

        let standing: Vec<(usize, &Face)> = faces
            .iter()
            .enumerate()
            .filter(|(_, f)| !is_turning(f))
            .collect();
        let wound = slots::wound(bodies, &standing, asked)?;
        if wound.winding.is_none() {
            notes.push("the phases are those given to the bodies".into());
        }

        let mut sides: [Vec<(Region, usize)>; 2] = [Vec::new(), Vec::new()];
        for (n, f) in faces.iter().enumerate() {
            let own = &bodies[f.body];
            let straight = |m: f64| Filling {
                law: Law::Straight(m),
                ..Filling::empty()
            };
            let filling = match &own.stuff {
                Stuff::Iron(curve) => Filling::iron(curve.clone()),
                Stuff::Magnet { permeability, .. } => Filling::magnet(*permeability, ways[&n]),
                Stuff::Conductor { permeability } | Stuff::Other { permeability } => {
                    straight(*permeability)
                }
            };
            let filling = match wound.turns.get(&n) {
                Some(turns) => Filling {
                    turns: *turns,
                    ..filling
                },
                None => filling,
            };
            let region = Region {
                outline: f.outline.clone(),
                filling,
            };
            sides[usize::from(f.radii[1] > gap[0])].push((region, f.body));
        }
        let far = kangal_field::largest(faces.iter().map(|f| f.radii[1]));
        // Air outside, for what leaves a full yoke.
        let outside = 1.12 * far;
        let [inner, outer] = sides;
        let owners = inner.iter().chain(&outer).map(|r| r.1).collect();
        let mut plan = Plan {
            inner: inner.into_iter().map(|r| r.0).collect(),
            outer: outer.into_iter().map(|r| r.0).collect(),
            gap,
            inner_turns,
            sectors: asked.drawn,
            opposite: (2 * asked.pairs / asked.drawn) % 2 == 1,
            start: [0.0; 2],
            outside,
            size: asked.size.unwrap_or(far / 28.0),
            off: asked.off,
            along_gap: None,
        };
        if asked.drawn > 1 {
            repeat::of_part(&mut plan)?;
        } else if !asked.whole {
            shorten(&mut plan);
        }
        Ok(Machine {
            plan,
            bodies: owners,
            winding: wound.winding,
            slots: wound.slots,
            pairs: asked.pairs,
            drawn: asked.drawn,
            slot_area: wound.area,
            notes,
        })
    }

    /// The body of a region of the field.
    pub fn body(&self, region: u32) -> usize {
        self.bodies[region as usize]
    }
}
