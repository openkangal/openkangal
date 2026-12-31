// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is written down on the way.

use crate::bodies::{Bodies, Solid, State};
use crate::result::{Fields, Peak};
use crate::thin::Thin;
use crate::vec3::{add_to, scale, V3};
use crate::{energy, Energies, Frame, HistoryPoint, MostStress, Study};
use kangal_fe::nonlinear::{RoomState, Sharing, MOST_NODES, MOST_POINTS};

/// Pushes (force times time) since the last point of the history.
#[derive(Clone, Debug, Default)]
pub(crate) struct Pushes {
    pub floors: Vec<V3>,
    pub held: V3,
}

pub(crate) struct Record<'a> {
    study: &'a Study,
    pub history: Vec<HistoryPoint>,
    pub frames: Vec<Frame>,
    /// See [`crate::Outcome::sheared`].
    pub sheared: f64,
}

impl<'a> Record<'a> {
    pub fn new(study: &'a Study) -> Record<'a> {
        Record {
            study,
            history: Vec::new(),
            frames: Vec::new(),
            sheared: 0.0,
        }
    }

    /// `energies` has all but the kinetic and the plastic one.
    pub fn point(
        &mut self,
        (bodies, thin): (&Bodies, &Thin),
        state: &State,
        time: f64,
        mut energies: Energies,
        pushes: &mut Pushes,
        rooms: Vec<RoomState>,
    ) -> &HistoryPoint {
        energies.kinetic = energy::kinetic(bodies, state);
        let mut plastic = energy::plastic(bodies, state);
        plastic.extend(thin.plastic());
        energies.plastic = plastic.iter().sum();
        let since = self.history.last().map_or(0.0, |h| time - h.time);
        let mean = |push: V3| scale(push, if since > 0.0 { 1.0 / since } else { 0.0 });
        let mut momentum = [0.0; 3];
        let mut speed = Vec::with_capacity(plastic.len());
        for (first, nodes) in bodies.spans() {
            let (mut own, mut mass) = ([0.0; 3], 0.0);
            for n in first..first + nodes {
                // A follower counts with what it is, not with what it moves.
                add_to(&mut own, state.v[n], bodies.mass[n]);
                mass += bodies.mass[n];
            }
            add_to(&mut momentum, own, 1.0);
            speed.push(scale(own, 1.0 / mass));
        }
        let cells = state.cells.iter().flatten();
        let whole = cells.clone().filter(|c| c.whole);
        self.sheared = kangal_field::larger(
            self.sheared,
            kangal_field::largest(whole.map(|c| c.answered.sheared)),
        );
        let (broken, all) = cells.fold((0, 0), |(b, n), c| (b + usize::from(!c.whole), n + 1));
        let all = all + thin.cells();
        let watched = (self.study.watched.iter())
            .filter_map(|w| {
                let n = bodies.span(w.body)?.0 + w.node as usize;
                Some([state.u[n], state.v[n]])
            })
            .collect();
        let point = HistoryPoint {
            time,
            energies,
            momentum,
            floors: pushes.floors.iter().map(|p| mean(*p)).collect(),
            held: mean(pushes.held),
            speed,
            plastic,
            stress: largest_now(bodies, thin, state),
            broken: broken as f64 / all as f64,
            watched,
            rooms,
        };
        pushes.floors.iter_mut().for_each(|p| *p = [0.0; 3]);
        pushes.held = [0.0; 3];
        self.history.push(point);
        &self.history[self.history.len() - 1]
    }

    pub fn frame(&mut self, (bodies, thin): (&Bodies, &Thin), state: &State, time: f64) {
        let each = bodies.solids.iter().enumerate();
        let solids = each.map(|(b, s)| fields(s, state, b));
        self.frames.push(Frame {
            time,
            bodies: solids.chain(thin.fields(bodies, state)).collect(),
        });
    }
}

/// The middle of an element on the undeformed body.
pub(crate) fn middle(bodies: &Bodies, b: usize, e: usize) -> V3 {
    let mut out = [0.0; 3];
    if let Some(wall) = b.checked_sub(bodies.solids.len()) {
        let Some(sheet) = bodies.sheets.get(wall) else {
            let first = bodies.lines[wall - bodies.sheets.len()].first + e;
            for n in [first, first + 1] {
                add_to(&mut out, bodies.places[n], 0.5);
            }
            return out;
        };
        for n in sheet.triangles[e] {
            add_to(&mut out, bodies.places[n as usize], 1.0 / 3.0);
        }
        return out;
    }
    let solid = &bodies.solids[b];
    let corners = solid.particles.element_type(e).corner_count();
    for &n in &solid.particles.element(e)[..corners] {
        let place = bodies.places[solid.first + n as usize];
        add_to(&mut out, place, 1.0 / corners as f64);
    }
    out
}

fn largest_now(bodies: &Bodies, thin: &Thin, state: &State) -> Peak {
    let mut out = Peak::default();
    for (b, cells) in state.cells.iter().enumerate() {
        for (e, cell) in cells.iter().enumerate().filter(|c| c.1.whole) {
            if cell.answered.mises > out.value {
                out = Peak {
                    value: cell.answered.mises,
                    body: b,
                    element: e,
                    at: [0.0; 3],
                };
            }
        }
    }
    let (value, [body, element]) = thin.largest();
    if value > out.value {
        out = Peak {
            value,
            body,
            element,
            at: [0.0; 3],
        };
    }
    if out.value > 0.0 {
        out.at = middle(bodies, out.body, out.element);
    }
    out
}

/// The largest stress of every element, and the largest of all with its time.
pub(crate) fn most(
    bodies: &Bodies,
    thin: &Thin,
    state: &State,
) -> (Vec<Vec<MostStress>>, (Peak, f64)) {
    let of = |c: &crate::bodies::Cell| MostStress {
        value: c.most[0],
        time: c.most[1],
    };
    let all: Vec<Vec<MostStress>> = (state.cells.iter())
        .map(|cells| cells.iter().map(of).collect())
        .chain(thin.most())
        .collect();
    let mut largest = (Peak::default(), 0.0);
    for (b, own) in all.iter().enumerate() {
        for (e, m) in own.iter().enumerate() {
            if m.value > largest.0.value {
                let peak = Peak {
                    value: m.value,
                    body: b,
                    element: e,
                    at: middle(bodies, b, e),
                };
                largest = (peak, m.time);
            }
        }
    }
    (all, largest)
}

fn fields(solid: &Solid, state: &State, b: usize) -> Fields {
    let cells = &state.cells[b];
    let own = solid.first..solid.first + solid.nodes;
    let mut stress = vec![[0.0; 6]; solid.nodes];
    let mut strain = vec![0.0; solid.nodes];
    let mut count = vec![0.0f64; solid.nodes];
    let means = nodal_means(solid, state, b);
    // A rigid body has no stress.
    let bends = cells.iter().enumerate().filter(|_| !solid.rigid);
    for (e, cell) in bends.filter(|c| c.1.whole) {
        let moved = solid.moved(&state.u, e);
        let points = solid.particles.points(e);
        let whole = solid.volume(e);
        let mut sum = [0.0; 6];
        for p in 0..points {
            let mean = means.of(solid, e, p, &moved);
            let one = solid.particles.stress(e, p, &moved, mean, &cell.memory[p]);
            let part = solid.particles.point(e, p).0 / whole;
            sum.iter_mut().zip(one).for_each(|(s, v)| *s += part * v);
        }
        let flowed = solid.flowed(e, cell)[0];
        for &n in solid.particles.element(e) {
            let n = n as usize;
            stress[n].iter_mut().zip(sum).for_each(|(s, v)| *s += v);
            strain[n] += flowed;
            count[n] += 1.0;
        }
    }
    for ((s, e), n) in stress.iter_mut().zip(&mut strain).zip(&count) {
        s.iter_mut().for_each(|v| *v /= n.max(1.0));
        *e /= n.max(1.0);
    }
    Fields {
        displacement: state.u[own.clone()].iter().flatten().copied().collect(),
        velocity: state.v[own].iter().flatten().copied().collect(),
        stress,
        plastic_strain: strain,
        whole: cells.iter().map(|c| c.whole).collect(),
        turned: Vec::new(),
    }
}

/// The mean stress where it is shared at nodes.
struct Means(Vec<f64>);

fn nodal_means(solid: &Solid, state: &State, b: usize) -> Means {
    if !solid.any_at_nodes() {
        return Means(Vec::new());
    }
    let mut volumes = vec![[0.0f64; 2]; solid.nodes];
    let whole = state.cells[b].iter().enumerate().filter(|c| c.1.whole);
    for (e, _) in whole.filter(|c| solid.at_nodes(c.0)) {
        let ratio = solid.particles.ratios(e, &solid.moved(&state.u, e))[0];
        for &n in solid.particles.element(e) {
            volumes[n as usize][0] += solid.volume(e) * ratio;
            volumes[n as usize][1] += solid.volume(e);
        }
    }
    let mean = |(v, kept): (&[f64; 2], &f64)| {
        let ratio = if v[1] > 0.0 { kept * v[0] / v[1] } else { 1.0 };
        kept * solid.particles.mean(ratio.max(crate::inner::CRUSHED)).0
    };
    let kept = &state.kept[solid.first..];
    Means(volumes.iter().zip(kept).map(mean).collect())
}

impl Means {
    fn of(&self, solid: &Solid, e: usize, p: usize, moved: &[V3; MOST_NODES]) -> f64 {
        if solid.at_nodes(e) {
            let nodes = solid.particles.element(e).iter();
            return nodes.map(|&n| self.0[n as usize]).sum::<f64>() / 4.0;
        }
        let ratios: [f64; MOST_POINTS] = solid.particles.ratios(e, moved);
        let ratio = match solid.particles.sharing(e) {
            Sharing::Element => {
                let points = 0..solid.particles.points(e);
                let now: f64 = points
                    .map(|p| solid.particles.point(e, p).0 * ratios[p])
                    .sum();
                now / solid.volume(e)
            }
            _ => ratios[p],
        };
        solid.particles.mean(ratio.max(crate::inner::CRUSHED)).0
    }
}
