// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which bodies and coatings are one conductor: those of one source, and
//! metal that touches it.

use super::space::Space;
use super::{ElectricCase, Gives, MadeOf};
use crate::structure::BodyFace;
use crate::AnalysisError;
use kangal_electro::electric::{Charge, ChargeOn, Conductor, ConductorOn, Drive};

/// What the solver takes, and the bodies that hang free.
pub(super) struct Charged {
    pub conductors: Vec<Conductor>,
    pub charges: Vec<Charge>,
    pub floating: Vec<String>,
}

pub(super) fn refused<T>(name: &str, why: &str) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(format!("{name}: {why}")))
}

/// The mesh triangles of faces, each once.
pub(super) fn triangles(space: &Space, on: &[BodyFace]) -> Vec<[u32; 3]> {
    let mut out = Vec::new();
    for f in on {
        let own = space.skins[f.body].iter().filter(|t| t.face == f.face);
        out.extend(own.map(|t| t.nodes));
    }
    out
}

fn area(space: &Space, faces: &[[u32; 3]]) -> f64 {
    let one = |f: &[u32; 3]| {
        let p = f.map(|v| glam::DVec3::from(space.mesh.nodes[v as usize]));
        0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length()
    };
    faces.iter().map(one).sum()
}

fn volume(space: &Space, region: u32) -> f64 {
    let own = (0..space.mesh.tets.len()).filter(|t| space.mesh.region[*t] == region);
    own.map(|t| space.mesh.volume(t)).sum()
}

impl Charged {
    pub(super) fn of(case: &ElectricCase, space: &Space) -> Result<Charged, AnalysisError> {
        let mut out = Charged {
            conductors: Vec::new(),
            charges: Vec::new(),
            floating: Vec::new(),
        };
        let is_metal = |b: usize| case.bodies[b].made_of == MadeOf::Conductor;
        for s in &case.sources {
            if s.on.is_empty() {
                return refused(&s.name, "it stands on no face");
            }
            let (metal, other): (Vec<BodyFace>, Vec<BodyFace>) =
                s.on.iter().copied().partition(|f| is_metal(f.body));
            let mut regions: Vec<u32> = metal.iter().map(|f| f.body as u32 + 1).collect();
            regions.sort_unstable();
            regions.dedup();
            let conductor = |drive, faces| Conductor {
                name: s.name.clone(),
                on: ConductorOn {
                    regions: regions.clone(),
                    faces,
                },
                drive,
            };
            let faces = triangles(space, &other);
            match s.gives {
                Gives::Voltage(v) => {
                    out.conductors.push(conductor(Drive::Voltage(v), faces));
                }
                Gives::Charge(q) if other.is_empty() => {
                    out.conductors.push(conductor(Drive::Charge(q), faces));
                }
                Gives::Charge(_) | Gives::ChargeInside(_) if !metal.is_empty() => {
                    let why = "charge on a conductor spreads by itself: give it an item of its \
                               own, over its faces, without insulators";
                    return refused(&s.name, why);
                }
                Gives::Charge(q) => out.charges.push(Charge {
                    name: s.name.clone(),
                    on: ChargeOn::Faces {
                        density: q / area(space, &faces),
                        faces,
                    },
                }),
                Gives::ChargeInside(q) => {
                    let mut own: Vec<u32> = other.iter().map(|f| f.body as u32 + 1).collect();
                    own.sort_unstable();
                    own.dedup();
                    let all: f64 = own.iter().map(|r| volume(space, *r)).sum();
                    out.charges.extend(own.into_iter().map(|region| Charge {
                        name: s.name.clone(),
                        on: ChargeOn::Region {
                            region,
                            density: q / all,
                        },
                    }));
                }
            }
        }
        out.add_free(case, space);
        Ok(out)
    }

    /// Metal without a source of its own belongs to what it touches, else
    /// it hangs free.
    fn add_free(&mut self, case: &ElectricCase, space: &Space) {
        let given = self.conductors.len();
        let taken = |all: &[Conductor], r: u32| all.iter().any(|c| c.on.regions.contains(&r));
        for (b, body) in case.bodies.iter().enumerate() {
            let region = b as u32 + 1;
            if body.made_of == MadeOf::Conductor && !taken(&self.conductors, region) {
                self.conductors.push(Conductor {
                    name: body.name.clone(),
                    on: ConductorOn {
                        regions: vec![region],
                        faces: Vec::new(),
                    },
                    drive: Drive::Charge(0.0),
                });
            }
        }
        let nodes = |c: &Conductor| {
            let mut out = (space.mesh).nodes_of(|t| c.on.regions.contains(&space.mesh.region[t]));
            c.on.faces
                .iter()
                .flatten()
                .for_each(|v| out[*v as usize] = true);
            out
        };
        let mut on: Vec<Vec<bool>> = self.conductors.iter().map(nodes).collect();
        // A chain of touching bodies joins one after the other.
        let mut i = given;
        while i < self.conductors.len() {
            let touches = |a: &Vec<bool>, b: &Vec<bool>| a.iter().zip(b).any(|(a, b)| *a && *b);
            let next = (0..self.conductors.len()).find(|j| *j != i && touches(&on[i], &on[*j]));
            let Some(j) = next else {
                i += 1;
                continue;
            };
            let (gone, was_on) = (self.conductors.remove(i), on.remove(i));
            let j = if j > i { j - 1 } else { j };
            self.conductors[j].on.regions.extend(gone.on.regions);
            on[j].iter_mut().zip(was_on).for_each(|(a, b)| *a |= b);
            // Something that did not touch before may do so now.
            i = given;
        }
        let free = self.conductors[given..].iter();
        self.floating = free.map(|c| c.name.clone()).collect();
    }
}
