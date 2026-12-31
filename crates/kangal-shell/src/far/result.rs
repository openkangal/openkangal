// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a model bent far is like in a state: as a [`Rest`], so that all that reads
//! one works, and on the shape it has now.

use super::carried::Carried;
use super::made::{Look, Made, State};
use super::rope::Hung;
use super::turn::vector;
use super::wall::{strains, Faces};
use crate::beam::BeamForces;
use crate::element::Frame;
use crate::model::{Model, ShellError};
use crate::rest::Rest;
use crate::result::{corner_shares, equivalent, spatial, CornerStrains, ShellState};
use crate::straight::UNKNOWNS;
use crate::system::Unknowns;
use crate::view::{outlines, BeamSkin, ShellBody};
use glam::{DMat3, DQuat, DVec3};

/// A step on the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FarPoint {
    /// Of the loads.
    pub part: f64,
    /// The largest displacement, and the point that has it.
    pub moved: f64,
    pub point: u32,
    /// Held by the elements and turned to heat.
    pub energy: f64,
}

#[derive(Clone, Debug)]
enum Run {
    Beam { own: Box<Bent>, d: [f64; UNKNOWNS] },
    Rope { from: DVec3, hung: Hung },
}

/// Where the frame of a beam is.
#[derive(Clone, Copy, Debug)]
struct Bent {
    turned: DMat3,
    middle: [DVec3; 2],
}

impl Bent {
    /// Where a place of the beam is now, that as drawn is at `drawn` and has moved by
    /// `own` in the axes as drawn.
    fn place(&self, drawn: DVec3, own: DVec3) -> DVec3 {
        self.middle[1] + self.turned * (drawn + own - self.middle[0])
    }
}

/// A state of a model bent far.
#[derive(Clone, Debug)]
pub struct FarState {
    pub part: f64,
    /// Strains and forces inside, seen from the frames of the elements and so along
    /// the axes as drawn; displacements, turns as vectors, and supports in space.
    pub rest: Rest,
    /// Where the points are.
    pub places: Vec<DVec3>,
    turns: Vec<DQuat>,
    /// Of each shell the turn of its frame, and the stresses at its stations.
    frames: Vec<DMat3>,
    faces: Vec<Vec<Faces>>,
    /// Of each set of layers: the stress may not be carried on to the corners.
    yields: Vec<bool>,
    runs: Vec<Run>,
}

fn total(u: &Unknowns, v: &[f64]) -> DVec3 {
    (0..u.count())
        .filter(|n| u.is_displacement(*n))
        .map(|n| DVec3::AXES[u.axis(n)] * v[n])
        .sum()
}

fn norm(v: &[f64]) -> f64 {
    v.iter().map(|v| v * v).sum::<f64>().sqrt()
}

impl FarState {
    pub(super) fn new(
        made: &Made,
        u: &Unknowns,
        s: &State,
        look: &Look,
        kept: &[f64],
    ) -> Result<FarState, ShellError> {
        let model = made.model;
        let mut values = Vec::with_capacity(model.unknowns());
        for ((x, drawn), turn) in s.x.iter().zip(&model.points).zip(&s.turns) {
            values.extend((*x - *drawn).to_array());
            values.extend(vector(*turn).to_array());
        }
        values.extend(&s.rates);
        let free = s.part * made.free;

        let mut shells = Vec::with_capacity(made.shells.len());
        let mut faces = Vec::with_capacity(made.shells.len());
        let mut frames = Vec::with_capacity(made.shells.len());
        for (n, element) in made.shells.iter().enumerate() {
            let own = made.carried_shell(n, s).ok_or(ShellError::BadShell(n))?;
            let ready = &made.readies[model.shells[n].layers];
            let layers = &model.layers[model.shells[n].layers];
            let kept = &kept[made.memory[n].clone()];
            let each = ready.keeps();
            let mut stations = Vec::with_capacity(element.stations.len());
            let mut stresses = Vec::with_capacity(element.stations.len());
            for (k, station) in element.stations.iter().enumerate() {
                let e = strains(station, &made.bows[n], &own.own);
                stations.push(CornerStrains {
                    frame: station.frame,
                    strains: e,
                });
                let kept = &kept[k * each..(k + 1) * each];
                stresses.push(ready.faces(&e, free, kept, layers));
            }
            shells.push(ShellState {
                stations,
                weights: element.stations.iter().map(|s| s.weight).collect(),
            });
            faces.push(stresses);
            frames.push(own.turned);
        }

        let mut beams = Vec::with_capacity(model.beams.len());
        let mut runs = Vec::with_capacity(model.beams.len());
        let mut hung_load = DVec3::ZERO;
        for (n, (straight, bar)) in made.straights.iter().enumerate() {
            if let Some(rope) = &made.ropes[n] {
                let [from, to] = model.beams[n].ends.map(|p| s.x[p as usize]);
                let hung = rope.at(to - from, s.part)?;
                hung_load -= hung.forces[0] + hung.forces[1];
                beams.push(BeamForces::pulled(
                    hung.pull(0.0).max(hung.pull(1.0)),
                    straight.length,
                ));
                runs.push(Run::Rope { from, hung });
                continue;
            }
            let own: Carried = made.carried_beam(n, s).ok_or(ShellError::BadBeam(n))?;
            let d = made.of_beam(n, &own, s);
            // The load in the axes the beam has its forces in.
            let even = own.turned.transpose() * made.even[n] * s.part;
            beams.push(straight.forces(bar, &d, even, free));
            let own = Box::new(Bent {
                turned: own.turned,
                middle: own.middle,
            });
            runs.push(Run::Beam { own, d });
        }

        let net: Vec<f64> = (look.inner.iter().zip(&look.outer))
            .map(|(i, o)| i - o)
            .collect();
        let supports = u.on_supports(&net);
        let springs: Vec<DVec3> = (model.springs.iter())
            .map(|own| {
                let mut moved = DVec3::ZERO;
                for (p, by) in &own.of {
                    let p = *p as usize;
                    let turned = s.turns[p] * own.arm - own.arm;
                    moved += (s.x[p] - model.points[p] + turned) * *by;
                }
                -(own.stiffness * moved)
            })
            .collect();
        let load = total(u, &look.outer) + hung_load;
        let support = total(u, &supports) + springs.iter().sum::<DVec3>();
        let size = norm(&look.outer) + norm(&supports) + hung_load.length();
        let size = size.max(f64::MIN_POSITIVE);
        Ok(FarState {
            part: s.part,
            places: s.x.clone(),
            turns: s.turns.clone(),
            frames,
            faces,
            yields: (made.readies.iter()).map(|r| r.walls.yields()).collect(),
            runs,
            rest: Rest {
                values,
                unknowns: u.clone(),
                shells,
                beams,
                springs,
                free,
                load,
                support,
                unbalanced: (load + support).length() / size,
                remainder: norm(&u.gather(&net)) / size,
                energy: look.energy,
                supports,
            },
        })
    }

    /// `model` with its points and the arms of its springs where they are now: where
    /// the supports pull.
    pub fn now(&self, model: &Model) -> Model {
        let mut out = model.clone();
        out.points.clone_from(&self.places);
        for own in &mut out.springs {
            let all = own.of.iter();
            own.arm = all
                .map(|(p, by)| self.turns[*p as usize] * own.arm * *by)
                .sum();
        }
        out
    }

    /// The largest turn of a point, radians.
    pub fn largest_turn(&self) -> f64 {
        let all = self.turns.iter().map(|t| vector(*t).length());
        all.fold(0.0, kangal_field::larger)
    }

    /// The largest equivalent stress and plastic strain of a shell at its
    /// stations.
    pub fn most(&self, shell: usize) -> [f64; 2] {
        let mut out = [0.0f64; 2];
        for own in &self.faces[shell] {
            for (s, flowed) in own.stress.iter().zip(own.flowed) {
                out[0] = kangal_field::larger(out[0], equivalent(*s));
                out[1] = out[1].max(flowed);
            }
        }
        out
    }

    /// The pull of a rope at both of its ends and how far it hangs through below
    /// the straight line; `None` for a beam.
    pub fn rope(&self, beam: usize) -> Option<([f64; 2], f64)> {
        const LOOKED: usize = 32;
        let Run::Rope { hung, .. } = self.runs.get(beam)? else {
            return None;
        };
        let along = hung.place(1.0).normalize_or_zero();
        let off = (1..LOOKED).map(|k| {
            let x = hung.place(k as f64 / LOOKED as f64);
            (x - along * x.dot(along)).length()
        });
        Some((
            [0.0, 1.0].map(|t| hung.pull(t)),
            off.fold(0.0, kangal_field::larger),
        ))
    }

    fn shares(&self, model: &Model, shell: usize, corner: usize) -> Vec<f64> {
        let count = self.faces[shell].len();
        if !self.yields[model.shells[shell].layers] {
            return corner_shares(count, corner);
        }
        // What yields has a largest stress; carried on it would be above that.
        let mut out = vec![0.0; count];
        match count {
            3 => {
                out[corner] = 0.5;
                out[(corner + 2) % 3] = 0.5;
            }
            _ => out[corner] = 1.0,
        }
        out
    }

    /// The displacement of each node of the shells as a body.
    pub fn moved(&self, body: &ShellBody) -> Vec<DVec3> {
        let place = |(point, arm): (u32, DVec3)| {
            let p = point as usize;
            let own = &self.rest.values()[6 * p..6 * p + 3];
            DVec3::from_slice(own) + self.turns[p] * arm - arm
        };
        body.over().map(place).collect()
    }

    /// The stress at each node of the shells as a body (`xx yy zz yz xz xy`, in
    /// space) and the plastic strain, both the mean of the elements around it.
    pub fn stress(&self, model: &Model, body: &ShellBody) -> (Vec<[f64; 6]>, Vec<f64>) {
        let count = body.mesh.nodes.len();
        let (mut stress, mut flowed) = (vec![[0.0; 6]; count], vec![0.0; count]);
        body.each_corner(|shell, a, node, part| {
            let shares = self.shares(model, shell, a);
            let own = &self.faces[shell];
            let frame: Frame = self.rest.shells[shell].corner(a).frame;
            let frame = frame.map(|axis| self.frames[shell] * axis);
            for k in 0..3 {
                let mut flat = [0.0; 3];
                for (own, share) in own.iter().zip(&shares) {
                    for (f, s) in flat.iter_mut().zip(own.stress[k]) {
                        *f += share * s;
                    }
                    flowed[node + k] += part * share * own.flowed[k];
                }
                let whole = spatial(&frame, flat);
                let sum = stress[node + k].iter_mut();
                sum.zip(whole).for_each(|(s, v)| *s += part * v);
            }
        });
        (stress, flowed)
    }

    /// The skin of the beams, with `pieces` stretches each; ropes as they hang.
    pub fn beam_skin(&self, model: &Model, pieces: usize) -> Result<BeamSkin, ShellError> {
        outlines(model, pieces, &self.rest.beams, |n, straight, bar, t, p| {
            let drawn = model.points[model.beams[n].ends[0] as usize]
                + straight.start()
                + straight.axes[0] * (t * straight.length);
            let arm = straight.arm(bar, p.at);
            let now = match &self.runs[n] {
                Run::Beam { own, d } => {
                    let (middle, turn, rate) = straight.moved(d, t);
                    let along = straight.axes[0] * (p.warp * rate);
                    own.place(drawn + arm, middle + turn.cross(arm) + along)
                }
                // A rope does not say how it turns.
                Run::Rope { from, hung } => *from + straight.start() + hung.place(t) + arm,
            };
            (drawn + arm, now)
        })
    }
}
