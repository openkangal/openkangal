// SPDX-License-Identifier: AGPL-3.0-or-later
//! How density and speed of a parcel change by its neighbours and the walls.
//!
//! * Pressure and density: J. J. Monaghan, Rep. Prog. Phys. 68 (2005).
//! * The density correction: D. Molteni, A. Colagrossi, Comput. Phys. Commun.
//!   180 (2009), without what the weight does to the density: G. Fourtakas et
//!   al., Comput. Fluids 190 (2019).
//! * Shear: J. P. Morris, P. J. Fox, Y. Zhu, J. Comput. Phys. 136 (1997).
//! * Walls as filled half spaces, whose share is known in closed form: S.
//!   Kulasegaram et al., Comput. Mech. 33 (2004). What stands beyond has the
//!   pressure that goes on from the parcel by the weight: S. Adami, X. Y. Hu, N.
//!   A. Adams, J. Comput. Phys. 231 (2012).

use super::kernel::Kernel;
use super::loose::Filled;
use super::near::{parted, Around, Neighbours, Side, Sides, PLACES};
use crate::parallel;
use crate::walls::Hit;
use glam::DVec3;

/// What the parcels are made of, in the numbers the rates are worked out with.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rules {
    pub kernel: Kernel,
    pub density: f64,
    /// m/s.
    pub sound: f64,
    /// kg.
    pub mass: f64,
    /// Pa·s.
    pub viscosity: f64,
    pub calming: f64,
    pub sticks: bool,
    pub gravity: DVec3,
    pub spacing: f64,
}

/// The part of the density correction (Molteni, Colagrossi).
const EVENS: f64 = 0.1;

impl Rules {
    pub fn pressure(&self, density: f64) -> f64 {
        self.sound * self.sound * (density - self.density)
    }

    pub fn density_at(&self, pressure: f64) -> f64 {
        self.density + pressure / (self.sound * self.sound)
    }
}

/// The parcels as they are now.
#[derive(Clone, Copy)]
pub(super) struct Parcels<'a> {
    pub at: &'a [DVec3],
    pub velocity: &'a [DVec3],
    pub density: &'a [f64],
}

/// What happens to one parcel.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Rate {
    /// kg/m³s.
    pub density: f64,
    /// m/s², with its weight.
    pub speed: DVec3,
    hits: [Option<Hit>; PLACES],
}

impl Rate {
    pub fn hits(&self) -> impl Iterator<Item = &Hit> {
        self.hits.iter().flatten()
    }
}

/// Works out `sides` and `rates` of all parcels.
pub(super) fn work(
    rules: &Rules,
    parcels: Parcels,
    near: &Neighbours,
    around: &Around,
    sides: &mut Vec<Sides>,
    rates: &mut Vec<Rate>,
    threads: Option<usize>,
) {
    let count = parcels.at.len();
    let threads = parallel::threads(threads, near.near.len());
    sides.resize(count, [None; PLACES]);
    rates.resize(count, Rate::default());
    parallel::each(threads, sides, |i, own| {
        *own = around.sides(parcels.at[i], &rules.kernel);
    });
    let sides = &*sides;
    parallel::each(threads, rates, |i, own| {
        *own = rate(rules, parcels, near.of(i), around, sides, i);
    });
}

fn rate(r: &Rules, all: Parcels, near: &[u32], around: &Around, sides: &[Sides], i: usize) -> Rate {
    let (at, velocity, density) = (all.at[i], all.velocity[i], all.density[i]);
    let pressure = r.pressure(density);
    let h = r.kernel.h;
    let reach = r.kernel.reach();
    let by_wall = sides[i][0].is_some();
    let square = r.sound * r.sound;
    let mut filled = Filled::by_itself(r);
    let (mut gains, mut pressed, mut rubbed) = (0.0, DVec3::ZERO, DVec3::ZERO);
    for &j in near {
        let j = j as usize;
        let away = at - all.at[j];
        let apart = away.length_squared();
        if apart >= reach * reach {
            continue;
        }
        if by_wall && sides[j][0].is_some() && parted(at, &sides[i], all.at[j], &sides[j]) {
            continue;
        }
        let far = apart.sqrt();
        let slope = r.kernel.slope(far);
        filled.add(r.kernel.value(far), away * slope);
        let other = all.density[j];
        let volume = r.mass / other;
        let speed = velocity - all.velocity[j];
        let parts = speed.dot(away);
        gains += density * volume * parts * slope;
        // The weight alone makes it denser below.
        let more = other - density + r.density / square * away.dot(r.gravity);
        gains -= 2.0 * EVENS * h * r.sound * more * slope * volume;
        let both = (pressure + r.pressure(other)) / (density * other);
        pressed -= away * (r.mass * both * slope);
        let mean = 0.5 * (density + other);
        if parts < 0.0 {
            let calm = r.calming * h * r.sound * parts / ((apart + 0.01 * h * h) * mean);
            rubbed += away * (r.mass * calm * slope);
        }
        rubbed += speed * (2.0 * r.viscosity * r.mass * slope / (density * other));
    }
    let mut out = Rate::default();
    let felt = sides[i].iter().flatten().enumerate();
    for (k, side) in felt {
        filled.add_wall(side, &r.kernel);
        let by = by_side(r, side, around, velocity, (density, pressure), pressed);
        gains += by.gains;
        // The liquid along the wall goes on beyond it.
        pressed += by.along;
        rubbed += by.push;
        out.hits[k] = Some(Hit {
            wall: side.wall,
            triangle: side.triangle,
            at: side.foot,
            force: -by.push * r.mass,
            press: (by.push.dot(side.normal) * r.mass).max(0.0),
            rubs: 0.0,
        });
    }
    out.density = gains - filled.eased(r, density);
    out.speed = pressed + rubbed + r.gravity;
    out
}

/// What a wall does to a parcel.
struct BySide {
    gains: f64,
    /// m/s²: what comes back on the wall, and what makes up for the missing
    /// neighbours along it.
    push: DVec3,
    along: DVec3,
}

fn by_side(
    r: &Rules,
    side: &Side,
    around: &Around,
    velocity: DVec3,
    (density, pressure): (f64, f64),
    pressed: DVec3,
) -> BySide {
    let wall = &around.walls[usize::from(side.wall)];
    let n = side.normal;
    let (plane, beyond) = (
        r.kernel.plane(side.distance),
        r.kernel.beyond(side.distance),
    );
    let speed = velocity - wall.velocity(side.foot, around.time);
    let away = speed.dot(n);
    let far = side.distance.max(0.25 * r.spacing);
    // A wall does not pull.
    let pressure = pressure.max(0.0);
    let pull = (r.gravity - wall.acceleration(side.foot, around.time)).dot(n);
    let mut push = 2.0 * pressure * plane / density;
    // The weight of what presses on it, once it does.
    let part = pressure / (r.density * pull.abs() * r.kernel.h + 1e-9 * r.density);
    push -= pull * (side.distance * plane + beyond) * part.min(1.0);
    if away < 0.0 {
        push -= r.calming * r.sound * away * plane * r.kernel.h / far;
    }
    let mut push = n * push;
    if r.sticks && !wall.slippery {
        let along = speed - n * away;
        push -= along * (2.0 * r.viscosity / density * plane / far);
    }
    BySide {
        gains: -density * away * plane,
        push,
        along: (pressed - n * pressed.dot(n)) * (beyond / (1.0 - beyond)),
    }
}
