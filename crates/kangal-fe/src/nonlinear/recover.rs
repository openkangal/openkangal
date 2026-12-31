// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stress and plastic strain at the nodes from what the points know. Design:
//! `docs/design/nonlinear.md`, "Results".

use super::element::{respond_at, small_strain, Time};
use super::logstrain::LogStrain;
use super::plastic::{self, Memory};
use super::renewed::{seen, stress_on_first};
use super::solid::{Moved, Place, Sharing, Solid};
use super::swelling::Swelling;
use super::tensor::{column, det, deviator, double, matrix, product, transposed, turned, V6};
use super::warming::FreeStrain;
use super::{BodyState, Law};
use crate::element::von_mises;
use crate::volume::fitted;
use kangal_field::solid::MOST_NODES;

/// The fields of a body and how rough its stress is.
pub(super) struct Fields {
    pub state: BodyState,
    /// The square of the difference between the stress of the points and the
    /// smooth one over the volume, and of the stress itself.
    pub off: f64,
    pub all: f64,
}

/// The mean stresses of a body; see [`Solid::means`].
struct Means {
    of_points: Vec<f64>,
    left: Vec<f64>,
}

impl Solid {
    /// The fields but for displacement, reaction and beds, which stay empty.
    pub fn fields(&self, u: &[f64], free: &FreeStrain, memory: &[Memory], large: bool) -> Fields {
        let swelling = (self.swell(u, free, large)).expect("a balanced state is not inside out");
        let of_points = |e: usize| {
            let moved = self.moved(u, e);
            let points = self.points(e).enumerate();
            points.map(move |(p, i)| {
                let at = (e, self.place(e, p));
                (at, moved, &memory[i], self.swollen(i))
            })
        };
        let (shape, flowing): (Vec<V6>, Vec<bool>) = (0..self.elements())
            .flat_map(of_points)
            .map(|(place, moved, memory, swollen)| {
                let (own, flows) = self.shape_stress(&place, &moved, memory, large);
                (own.map(|s| s / swollen), flows)
            })
            .unzip();
        let count = self.mesh.nodes.len();
        let mut stress = vec![[0.0; 6]; count];
        let mut gained = vec![[0.0; 2]; count];
        let mut times = vec![0u32; count];
        for e in 0..self.elements() {
            let own = self.points(e);
            let kind = self.kind(e);
            let at_nodes = kind.to_nodes(&shape[own.clone()]);
            let gathered: Vec<[f64; 2]> = (memory[own.clone()].iter())
                .map(|m| [m.gathered, m.crept])
                .collect();
            let flows = flowing[own.clone()].contains(&true);
            let most = shape[own].iter().map(von_mises).fold(0.0, f64::max);
            let strain = kind.to_nodes(&gathered);
            for (k, &n) in self.element(e).iter().enumerate() {
                let n = n as usize;
                let mut s = at_nodes[k];
                let size = von_mises(&s);
                // Where an element flows none of it carries more than its
                // points do.
                if flows && size > most {
                    s = s.map(|v| v * most / size);
                }
                (0..6).for_each(|i| stress[n][i] += s[i]);
                (0..2).for_each(|i| gained[n][i] += strain[k][i].max(0.0));
                times[n] += 1;
            }
        }
        for ((s, p), &n) in stress.iter_mut().zip(&mut gained).zip(&times) {
            let part = 1.0 / f64::from(n.max(1));
            s.iter_mut().for_each(|v| *v *= part);
            p.iter_mut().for_each(|v| *v *= part);
        }
        let means = self.means(u, &swelling, memory, large);
        let mean = self.mean_at_nodes(&swelling, &means, &times);
        for (s, m) in stress.iter_mut().zip(&mean) {
            s[..3].iter_mut().for_each(|v| *v += m);
        }
        let (off, all) = self.roughness(&shape, &means, &stress);
        Fields {
            state: BodyState {
                displacement: Vec::new(),
                reaction: Vec::new(),
                beds: Vec::new(),
                stress,
                plastic_strain: gained.iter().map(|g| g[0]).collect(),
                creep_strain: gained.iter().map(|g| g[1]).collect(),
                yielded: (0..self.elements())
                    .map(|e| memory[self.points(e)].iter().any(|m| m.gathered > 0.0))
                    .collect(),
            },
            off,
            all,
        }
    }

    /// The fields of a body that is not there: nothing anywhere.
    pub fn nothing(&self) -> BodyState {
        let count = self.mesh.nodes.len();
        BodyState {
            displacement: vec![0.0; 3 * count],
            reaction: vec![0.0; 3 * count],
            beds: vec![0.0; 3 * count],
            stress: vec![[0.0; 6]; count],
            plastic_strain: vec![0.0; count],
            creep_strain: vec![0.0; count],
            yielded: vec![false; self.elements()],
        }
    }

    /// The true stress of a point without its mean part, and whether the point is at the edge of yielding. Of a law that answers to the change of
    /// volume itself it is the whole stress, and the mean beside it is 0.
    fn shape_stress(
        &self,
        (e, place): &(usize, Place),
        moved: &Moved,
        memory: &Memory,
        large: bool,
    ) -> (V6, bool) {
        let f = place.gradient(moved);
        let law = self.law.at_once();
        let here = self.here(*e);
        if let Law::Own(own) = law {
            // What it said in the last step: asked again it could flow on.
            if !large {
                return (memory.at_once, false);
            }
            let log = LogStrain::new(&product(&transposed(&f), &f));
            let pulled = log.pulled_any(&memory.at_once, &[[0.0; 6]; 6], false).0;
            let stress = column(&turned(&f, &matrix(&pulled))).map(|v| v / det(&f));
            let shares = own.about().shares_volume;
            return (if shares { deviator(&stress) } else { stress }, false);
        }
        if !large {
            let own = respond_at(law, &here, &small_strain(&f), memory, Time::default())
                .0
                .stress;
            let stress = self.left_of(own, memory);
            return (stress, self.flows(&stress, memory));
        }
        let c = product(&transposed(&f), &f);
        let (pulled, flows) = match law {
            Law::Rubber { energy, .. } => {
                let own = energy.remembered(&seen(&c, &memory.start), false, memory).0;
                (stress_on_first(own.stress, &memory.start), false)
            }
            _ => {
                let log = LogStrain::new(&seen(&c, &memory.start));
                let here = here.from(&memory.start);
                let answer = respond_at(law, &here, &log.strain(), memory, Time::default()).0;
                let flows = self.flows(&answer.stress, memory);
                let pulled = log.pulled(&answer, false).0;
                (stress_on_first(pulled, &memory.start), flows)
            }
        };
        let pulled = self.left_of(pulled, memory);
        let true_stress = column(&turned(&f, &matrix(&pulled)));
        (deviator(&true_stress.map(|v| v / det(&f))), flows)
    }

    /// What a point still carries of the stress its law gives at once.
    fn left_of(&self, at_once: V6, memory: &Memory) -> V6 {
        let relaxation = self.law.relaxation();
        relaxation.map_or(at_once, |r| r.held(&at_once, memory))
    }

    fn flows(&self, stress: &V6, memory: &Memory) -> bool {
        let curve = self.law.hardening();
        curve.is_some_and(|curve| plastic::flows(stress, memory, curve))
    }

    /// The mean stress of every point, and the part of its own stiffness against a
    /// change of volume that the points of each element have left.
    fn means(&self, u: &[f64], swelling: &Swelling, memory: &[Memory], large: bool) -> Means {
        let mut out = Means {
            of_points: Vec::with_capacity(self.count()),
            left: Vec::with_capacity(self.elements()),
        };
        for e in 0..self.elements() {
            let apart = self.apart_at(e, (&self.moved(u, e), large), swelling, memory);
            out.left.push(apart.as_ref().map_or(0.0, |a| a.left()));
            for p in 0..self.points(e).len() {
                let own = apart.as_ref().map_or(0.0, |a| a.mean(p));
                out.of_points.push(self.read(&swelling.mean, e, p) + own);
            }
        }
        out
    }

    /// The mean stress at the nodes: the mean of what the elements around each
    /// make of it.
    fn mean_at_nodes(&self, swelling: &Swelling, means: &Means, times: &[u32]) -> Vec<f64> {
        let of_elements = |e: usize| -> f64 {
            let points = self.of_points[self.points(e)].iter().enumerate();
            let (sum, all) = points.fold((0.0, 0.0), |(sum, all), (p, volume)| {
                let mean = self.read(&swelling.mean, e, p);
                (sum + volume * mean, all + volume)
            });
            sum / all
        };
        let smooth = if self.any_shares(Sharing::Element) {
            let means: Vec<f64> = (0..self.elements()).map(of_elements).collect();
            fitted(&self.mesh, &means)
        } else {
            Vec::new()
        };
        let mut out = vec![0.0; self.mesh.nodes.len()];
        for e in 0..self.elements() {
            let left = means.left[e];
            let at_nodes = match self.sharing(e) {
                Sharing::Element if left == 0.0 => [[0.0]; MOST_NODES],
                Sharing::Point | Sharing::Element => {
                    let own = means.of_points[self.points(e)].iter().map(|m| [*m]);
                    self.kind(e).to_nodes(&own.collect::<Vec<[f64; 1]>>())
                }
                Sharing::Node => [[0.0]; MOST_NODES],
            };
            for (&n, own) in self.element(e).iter().zip(&at_nodes) {
                let n = n as usize;
                let value = match self.sharing(e) {
                    Sharing::Node => swelling.mean[n],
                    Sharing::Point => own[0],
                    // As far as the points stand by themselves they say it.
                    Sharing::Element => (1.0 - left) * smooth[n] + left * own[0],
                };
                out[n] += value / f64::from(times[n]);
            }
        }
        out
    }

    fn roughness(&self, shape: &[V6], means: &Means, smooth: &[V6]) -> (f64, f64) {
        let (mut off, mut all) = (0.0, 0.0);
        for e in 0..self.elements() {
            let (c, kind) = (self.element(e), self.kind(e));
            for (p, i) in self.points(e).enumerate() {
                let mean = means.of_points[i];
                let own: V6 = std::array::from_fn(|k| shape[i][k] + if k < 3 { mean } else { 0.0 });
                let there: V6 = std::array::from_fn(|j| {
                    let corners = kind.at_point(p).iter().zip(c);
                    corners.map(|(w, &n)| w * smooth[n as usize][j]).sum()
                });
                let gap: V6 = std::array::from_fn(|j| own[j] - there[j]);
                off += self.of_points[i] * double(&gap, &gap);
                all += self.of_points[i] * double(&own, &own);
            }
        }
        (off, all)
    }
}
