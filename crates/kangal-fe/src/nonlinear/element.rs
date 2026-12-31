// SPDX-License-Identifier: AGPL-3.0-or-later
//! One element: its forces, its stiffness and what its points remember, on
//! the undeformed body (total Lagrangian). Design: `docs/design/nonlinear.md`,
//! "Elements".

use super::creep;
use super::kind::MOST_POINTS;
use super::logstrain::{Answer, LogStrain};
use super::plastic::{self, Memory};
use super::point::{embedded, PointFault};
use super::relaxing;
use super::renewed::{seen, slope_on_first, stress_on_first};
use super::rubber::Pulled;
use super::solid::{Place, Sharing, Solid};
use super::swelling::Swelling;
use super::tensor::{column, inverse, matrix, product, transposed, M3, V6};
use super::uneven::Here;
use super::{point::OwnLaw, rubber::spread, Law};
use kangal_field::solid::MOST_NODES;

/// The most unknowns of an element.
pub(super) const MOST: usize = 3 * MOST_NODES;

/// What is asked of the elements.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ask {
    pub large: bool,
    /// The stiffness too, not only the forces.
    pub stiffness: bool,
    /// With the part of the stiffness that comes from the stress itself.
    pub stressed: bool,
    /// The time the step takes, for what creeps and for laws that ask for it.
    pub hours: f64,
}

/// How long a point had for a step.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Time {
    /// For what creeps.
    pub hours: f64,
    /// For metal that carries more when it flows fast; `None`: slow.
    pub seconds: Option<f64>,
}

impl Ask {
    /// Studies in steps are slow: the speed of flow does not count.
    fn time(&self) -> Time {
        Time {
            hours: self.hours,
            seconds: None,
        }
    }
}

pub(super) struct ElementAnswer {
    pub force: [f64; MOST],
    /// Row-major; empty when not asked for.
    pub stiffness: Vec<f64>,
    /// How the volume of the element changes with its unknowns.
    pub swell: [f64; MOST],
    /// What each of its points remembers now.
    pub memory: Vec<Memory>,
    /// The elastic energy without that of the volume.
    pub energy: f64,
    /// Of a law that answers to the volume itself: how the energy of each
    /// point changes with the strain it wants to take.
    pub heat: [f64; MOST_POINTS],
    /// A point whose law gave no answer; the rest has no meaning then.
    pub fault: Option<PointFault>,
}

/// The stress law at a point for the logarithmic (or the small) strain, the
/// energy per volume and what the point remembers: for the laws of the
/// program but rubber. Every engine asks here.
pub(super) fn respond(
    law: &Law,
    strain: &V6,
    before: &Memory,
    time: Time,
) -> (Answer, f64, Memory) {
    respond_at(law, &Here::PLAIN, strain, before, time)
}

/// [`respond`] at a place that differs from the law.
pub(super) fn respond_at(
    law: &Law,
    here: &Here,
    strain: &V6,
    before: &Memory,
    time: Time,
) -> (Answer, f64, Memory) {
    let shear = here.times * law.shear();
    let strain = &here.with(strain);
    let (answer, memory) = match (law.creep(), law.hardening()) {
        (Some(creep), curve) => creep::answer(strain, before, curve, creep, shear, time.hours),
        (None, Some(curve)) => plastic::answer_within(strain, before, curve, shear, time.seconds),
        (None, None) => {
            let answer = Answer {
                stress: plastic::elastic(strain, shear),
                round: 2.0 * shear,
                along: 0.0,
                flow: [0.0; 6],
            };
            (answer, *before)
        }
    };
    let energy = kept(&answer.stress, shear);
    (answer, energy, memory)
}

/// The elastic energy per volume of a stress without its mean.
pub(super) fn kept(stress: &V6, shear: f64) -> f64 {
    super::tensor::double(stress, stress) / (4.0 * shear)
}

/// The strain of small displacements, with engineering shear, from the
/// gradient plus the unit tensor.
pub(super) fn small_strain(f: &M3) -> V6 {
    [
        f[0][0] - 1.0,
        f[1][1] - 1.0,
        f[2][2] - 1.0,
        f[1][2] + f[2][1],
        f[0][2] + f[2][0],
        f[0][1] + f[1][0],
    ]
}

/// The stress of the shape, its stiffness and energy at one point, and what
/// it remembers then.
fn at_point(law: &Law, here: &Here, f: &M3, before: &Memory, ask: Ask) -> (Pulled, Memory) {
    let c = product(&transposed(f), f);
    let (own, memory) = at_once_at((law.at_once(), here), f, &c, before, ask);
    let Some(relaxation) = law.relaxation() else {
        return (own, memory);
    };
    let strain = if ask.large {
        green(&c)
    } else {
        small_strain(f)
    };
    // It counts the heat of the whole itself.
    let from = Memory {
        stress: memory.stress,
        ..*before
    };
    relaxing::answer(own, &strain, &from, relaxation, ask.hours)
}

/// Green's strain, with engineering shear.
fn green(c: &M3) -> V6 {
    let c = column(c);
    std::array::from_fn(|k| if k < 3 { 0.5 * (c[k] - 1.0) } else { c[k] })
}

/// The answer of a law without its relaxation; `c` is `Fᵀ F`.
#[cfg(test)]
pub(super) fn at_once(law: &Law, f: &M3, c: &M3, before: &Memory, ask: Ask) -> (Pulled, Memory) {
    at_once_at((law, &Here::PLAIN), f, c, before, ask)
}

/// The same at a place that differs from the law.
pub(super) fn at_once_at(
    (law, here): (&Law, &Here),
    f: &M3,
    c: &M3,
    before: &Memory,
    ask: Ask,
) -> (Pulled, Memory) {
    if !ask.large {
        let (answer, energy, memory) = respond_at(law, here, &small_strain(f), before, ask.time());
        let own = Pulled {
            stress: answer.stress,
            stiffness: answer.stiffness(),
            energy,
        };
        return (own, memory);
    }
    if let Law::Rubber { energy, .. } = law {
        let (own, memory) = energy.remembered(&seen(c, &before.start), ask.stressed, before);
        let own = Pulled {
            stress: stress_on_first(own.stress, &before.start),
            stiffness: slope_on_first(own.stiffness, &before.start),
            ..own
        };
        return (own, memory);
    }
    let start = &before.start;
    let here = &here.from(start);
    let log = LogStrain::new(&seen(c, start));
    let (answer, energy, memory) = respond_at(law, here, &log.strain(), before, ask.time());
    let (stress, stiffness) = log.pulled(&answer, ask.stressed);
    let own = Pulled {
        stress: stress_on_first(stress, start),
        stiffness: slope_on_first(stiffness, start),
        energy,
    };
    (own, memory)
}

/// The answer of a law of its own at a point that wants to take the strain
/// `free`, in an element of this size; what it remembers then, and how its
/// energy changes with that strain.
fn own_point(
    law: &OwnLaw,
    f: &M3,
    [free, size]: [f64; 2],
    before: &Memory,
    ask: Ask,
) -> Result<(Pulled, Memory, f64), PointFault> {
    let seconds = 3600.0 * ask.hours;
    let less = |mut strain: V6, by: f64| {
        strain[..3].iter_mut().for_each(|e| *e -= by);
        strain
    };
    let trace = |s: &V6| s[0] + s[1] + s[2];
    if !ask.large {
        let strain = less(small_strain(f), free);
        let own = embedded(law, &strain, before, ([seconds, size], None), ask.stiffness)?;
        let heat = -trace(&own.stress);
        let pulled = Pulled {
            energy: own.energy,
            stress: own.stress,
            stiffness: own.slope,
        };
        return Ok((pulled, own.memory, heat));
    }
    let log = LogStrain::new(&product(&transposed(f), f));
    let strain = less(log.strain(), free.ln_1p());
    let own = embedded(law, &strain, before, ([seconds, size], None), ask.stiffness)?;
    let heat = -trace(&own.stress) / (1.0 + free);
    let (stress, stiffness) = log.pulled_any(&own.stress, &own.slope, ask.stressed);
    let pulled = Pulled {
        energy: own.energy,
        stress,
        stiffness,
    };
    Ok((pulled, own.memory, heat))
}

/// How Green's strain at a point changes with each unknown.
fn strain_rows(f: &M3, place: &Place) -> [V6; MOST] {
    let mut out = [[0.0; 6]; MOST];
    for (a, g) in place.slopes.iter().enumerate() {
        for i in 0..3 {
            let r = f[i];
            out[3 * a + i] = [
                r[0] * g[0],
                r[1] * g[1],
                r[2] * g[2],
                r[1] * g[2] + r[2] * g[1],
                r[0] * g[2] + r[2] * g[0],
                r[0] * g[1] + r[1] * g[0],
            ];
        }
    }
    out
}

fn dot(a: &V6, b: &V6) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

impl Solid {
    /// The answer of element `e` to the displacements `u`.
    pub fn answer(
        &self,
        e: usize,
        u: &[f64],
        swelling: &Swelling,
        before: &[Memory],
        ask: Ask,
    ) -> ElementAnswer {
        let size = 3 * self.element(e).len();
        let sharing = self.sharing(e);
        let points = self.points(e);
        let moved = self.moved(u, e);
        let here = self.here(e);
        let mut out = ElementAnswer {
            force: [0.0; MOST],
            stiffness: vec![0.0; if ask.stiffness { size * size } else { 0 }],
            swell: [0.0; MOST],
            memory: Vec::with_capacity(points.len()),
            energy: 0.0,
            heat: [0.0; MOST_POINTS],
            fault: None,
        };
        // What its points keep of their own beside the shared change of volume.
        let apart = self.apart_at(e, (&moved, ask.large), swelling, before);
        // How large it is, for the laws that ask.
        let size_of = match self.law {
            Law::Own(_) => self.size(e),
            _ => 0.0,
        };
        for (p, at) in points.enumerate() {
            let place = &self.place(e, p);
            let f = place.gradient(&moved);
            let (mut own, memory) = match &self.law {
                Law::Own(law) => {
                    let asked = [swelling.wanted(self.piece(e, p)), size_of];
                    match own_point(law, &f, asked, &before[at], ask) {
                        Ok((own, memory, heat)) => {
                            out.heat[p] = place.volume * heat;
                            (own, memory)
                        }
                        Err(fault) => {
                            out.fault = Some(fault);
                            return out;
                        }
                    }
                }
                law => at_point(law, &here, &f, &before[at], ask),
            };
            // The law counts by the volume without load.
            let light = 1.0 / self.swollen(at);
            if light != 1.0 {
                own.energy *= light;
                own.stress.iter_mut().for_each(|s| *s *= light);
                (own.stiffness.iter_mut().flatten()).for_each(|d| *d *= light);
            }
            out.memory.push(memory);
            out.energy += place.volume * own.energy;
            // The mean stress acts on the change of volume.
            let mut mean = self.read(&swelling.mean, e, p);
            if let Some(apart) = &apart {
                mean += apart.mean(p);
                out.energy += self.volume_without_load(at) * apart.energy(p);
            }
            let kept = if ask.large { f } else { super::tensor::UNIT };
            let opening = add_mean(&mut own, &f, mean, ask);
            let rows = strain_rows(&kept, place);
            let mut swell = [0.0; MOST];
            for (r, row) in rows.iter().enumerate().take(size) {
                out.force[r] += place.volume * dot(row, &own.stress);
                swell[r] = place.volume * dot(row, &opening);
                out.swell[r] += swell[r];
            }
            if !ask.stiffness {
                continue;
            }
            add_stiffness(&mut out.stiffness, &rows, place, &own, ask);
            if let (Sharing::Point, Some(piece)) = (sharing, self.piece(e, p)) {
                add_square(&mut out.stiffness, &swell[..size], swelling.stiff[piece]);
            }
            if let Some(apart) = &apart {
                let factor = apart.bulk() / self.volume_without_load(at);
                add_square(&mut out.stiffness, &swell[..size], factor);
            }
        }
        if let Some(apart) = &apart {
            self.settle(apart, &mut out.memory);
        }
        if ask.stiffness {
            if let (Sharing::Element, Some(piece)) = (sharing, self.piece(e, 0)) {
                // The points count their own part from the mean of the element.
                let off = (apart.as_ref()).map_or(0.0, |a| a.bulk() / self.volumes[piece]);
                let factor = swelling.stiff[piece] - off;
                add_square(&mut out.stiffness, &out.swell[..size], factor);
            }
            mirror(&mut out.stiffness, size);
        }
        out
    }
}

/// Adds a point to the lower half of the stiffness.
fn add_stiffness(k: &mut [f64], rows: &[V6; MOST], place: &Place, own: &Pulled, ask: Ask) {
    let nodes = place.slopes.len();
    let size = 3 * nodes;
    for c in 0..size {
        let pull = own
            .stiffness
            .each_ref()
            .map(|d| place.volume * dot(d, &rows[c]));
        for r in c..size {
            k[r * size + c] += dot(&rows[r], &pull);
        }
    }
    if !(ask.large && ask.stressed) {
        return;
    }
    let stress = matrix(&own.stress);
    for b in 0..nodes {
        let g = place.slopes[b];
        let pull = stress.map(|r| place.volume * (r[0] * g[0] + r[1] * g[1] + r[2] * g[2]));
        for a in b..nodes {
            let h = place.slopes[a];
            let v = h[0] * pull[0] + h[1] * pull[1] + h[2] * pull[2];
            for i in 0..3 {
                k[(3 * a + i) * size + 3 * b + i] += v;
            }
        }
    }
}

/// Adds the mean stress `mean` to the answer of a point, and gives the stress
/// that a unit of it stands for: the change of the volume with the strain.
fn add_mean(own: &mut Pulled, f: &M3, mean: f64, ask: Ask) -> V6 {
    if !ask.large {
        own.stress.iter_mut().take(3).for_each(|s| *s += mean);
        return super::tensor::ONE;
    }
    let j = super::tensor::det(f);
    let inv = inverse(f, j);
    let around = product(&inv, &transposed(&inv));
    let back = column(&around);
    for (s, b) in own.stress.iter_mut().zip(&back) {
        *s += mean * j * b;
    }
    if ask.stiffness && ask.stressed {
        let twist = spread(&around);
        for (r, row) in own.stiffness.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v += mean * j * (back[r] * back[c] - 2.0 * twist[r][c]);
            }
        }
    }
    back.map(|b| j * b)
}

/// Adds `factor v vᵀ` to the lower half.
fn add_square(k: &mut [f64], v: &[f64], factor: f64) {
    for (r, a) in v.iter().enumerate() {
        for (c, b) in v.iter().enumerate().take(r + 1) {
            k[r * v.len() + c] += factor * a * b;
        }
    }
}

fn mirror(k: &mut [f64], size: usize) {
    for r in 0..size {
        for c in 0..r {
            k[c * size + r] = k[r * size + c];
        }
    }
}
