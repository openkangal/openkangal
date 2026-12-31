// SPDX-License-Identifier: AGPL-3.0-or-later
//! Layers of glue between the faces of two bodies: at every node of the first
//! face a spring to the face it lies on, across it and along it, that lets go
//! by the same rules as in a static case (`kangal_fe::coupling::Glue`). Where all
//! of it is gone the bodies touch like others. Design: `docs/design/impact.md`,
//! "Glue".

use crate::bodies::{Bodies, State};
use crate::search::{nearest, Bounds, Grid};
use crate::skin::{of_faces, Facet};
use crate::vec3::{add_to, cross, dot, doubled, length, scale, sub, unit, V3};
use crate::{ImpactError, LayerMost, Study};
use kangal_fe::coupling::Glue;

/// What the glue of a node may have of the limit 4 for its stiffness over its
/// mass times the square of the step; contacts and links have theirs beside
/// it.
pub(crate) const ROOM: f64 = 0.2;

/// The glue at one node.
struct Spot {
    layer: usize,
    node: u32,
    facet: Facet,
    weights: V3,
    /// Where the node was from the place on the facet: out of it, then along
    /// it.
    start: V3,
    area: f64,
    glue: Glue,
    /// The part that is gone.
    gone: f64,
}

/// The energy the layers keep, and the work it took to tear them since the
/// last time.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Held {
    pub kept: f64,
    pub torn: f64,
}

pub(crate) struct Layers {
    spots: Vec<Spot>,
    pub most: Vec<LayerMost>,
}

const BAD: ImpactError =
    ImpactError::Input("a layer of glue needs faces of two bodies, a distance and sound values");

/// The directions of a facet: out of it, and two along it.
fn axes([a, b, c]: [V3; 3]) -> Option<[V3; 3]> {
    let out = unit(doubled([a, b, c]))?;
    let along = unit(sub(b, a))?;
    Some([out, along, cross(out, along)])
}

/// Where `p` is from the place of `weights` on the facet at `corners`, along
/// the axes of that.
fn seen(p: V3, corners: [V3; 3], weights: V3) -> Option<([V3; 3], V3)> {
    let axes = axes(corners)?;
    let mut off = p;
    corners
        .iter()
        .zip(weights)
        .for_each(|(c, w)| add_to(&mut off, *c, -w));
    Some((axes, axes.map(|a| dot(a, off))))
}

impl Layers {
    /// Finds what of the faces lies on each other. `step` is the longest one
    /// that will be taken.
    pub fn new(study: &Study, bodies: &Bodies, step: f64) -> Result<Layers, ImpactError> {
        let mut out = Layers {
            spots: Vec::new(),
            most: Vec::with_capacity(study.layers.len()),
        };
        for (number, layer) in study.layers.iter().enumerate() {
            let sound = layer.reach >= 0.0 && layer.reach.is_finite();
            if !sound || !layer.glue.is_usable() || layer.first.0 == layer.second.0 {
                return Err(BAD);
            }
            let first = of_faces(bodies, &layer.first).ok_or(BAD)?;
            let second = of_faces(bodies, &layer.second).ok_or(BAD)?;
            out.find(bodies, number, layer, (&first, &second));
            out.most.push(LayerMost {
                left: 1.0,
                ..LayerMost::default()
            });
        }
        out.soften(&bodies.mass, step);
        Ok(out)
    }

    fn find(
        &mut self,
        bodies: &Bodies,
        number: usize,
        layer: &crate::Layer,
        (first, second): (&[Facet], &[Facet]),
    ) {
        let x = |n: u32| bodies.places[n as usize];
        let mut shares: Vec<(u32, f64)> = Vec::with_capacity(3 * first.len());
        for f in first {
            let third = length(doubled(f.map(x))) / 6.0;
            shares.extend(f.map(|n| (n, third)));
        }
        shares.sort_unstable_by_key(|s| s.0);
        let areas: Vec<(u32, f64)> = shares
            .chunk_by(|a, b| a.0 == b.0)
            .map(|own| (own[0].0, own.iter().map(|s| s.1).sum()))
            .collect();
        let within = Bounds::of(areas.iter().map(|a| x(a.0))).grown(layer.reach);
        let whole: f64 = second.iter().map(|f| length(doubled(f.map(x)))).sum();
        let size = (whole / second.len().max(1) as f64).sqrt() + 2.0 * layer.reach;
        let reach = layer.reach + 1e-9 * size;
        let grid = Grid::new(second, &x, size.max(1e-9), reach, &within);
        for (node, area) in areas {
            let near = grid.at(x(node)).filter_map(|f| {
                let facet = second[f as usize];
                let corners = facet.map(x);
                let weights = nearest(x(node), corners);
                let start = seen(x(node), corners, weights)?.1;
                Some((length(start), facet, weights, start))
            });
            let Some(best) = near.min_by(|a, b| a.0.total_cmp(&b.0)) else {
                continue;
            };
            let (far, facet, weights, start) = best;
            if far <= reach {
                self.spots.push(Spot {
                    layer: number,
                    node,
                    facet,
                    weights,
                    start,
                    area,
                    glue: layer.glue,
                    gone: 0.0,
                });
            }
        }
    }

    /// Makes the springs no stiffer than the step allows.
    fn soften(&mut self, mass: &[f64], step: f64) {
        let stiff = |s: &Spot| s.area * s.glue.stiffness[0].max(s.glue.stiffness[1]);
        let mut crowd = vec![0.0; mass.len()];
        // Each row of the matrix of the springs over the mass bounds the
        // frequencies; a spring counts there for both its ends.
        for s in &self.spots {
            for (n, w) in s.on() {
                crowd[n] += 2.0 * w.abs() * stiff(s) / mass[n];
            }
        }
        for s in &mut self.spots {
            let part = |(n, _): (usize, f64)| ROOM / (crowd[n] * step * step);
            let left = s.on().map(part).fold(1.0, f64::min);
            s.glue.stiffness = s.glue.stiffness.map(|k| left * k);
            let most = &mut self.most[s.layer];
            most.left = most.left.min(left);
        }
    }

    /// The nodes the layers hold on to, each once.
    pub fn nodes(&self) -> Vec<usize> {
        let all = self.spots.iter().flat_map(|s| s.on().map(|n| n.0));
        let mut out: Vec<usize> = all.collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Adds the forces of the layers at `time` and lets go what is led too
    /// far.
    pub fn push(&mut self, bodies: &Bodies, state: &State, time: f64, force: &mut [V3]) -> Held {
        let mut out = Held::default();
        let mut now = vec![([0.0; 3], 0.0f64); self.most.len()];
        for s in self.spots.iter_mut().filter(|s| s.gone < 1.0) {
            let x = |n: u32| bodies.at(state, n as usize);
            let Some((axes, at)) = seen(x(s.node), s.facet.map(x), s.weights) else {
                continue;
            };
            let [apart, one, two] = sub(at, s.start);
            let slip = [one, two];
            let used = s.glue.used(-apart, slip);
            let [across, along] = s.glue.stiffness.map(|k| s.area * k);
            // Pressure tears nothing.
            let pulled = 0.5 * (across * apart.max(0.0).powi(2) + along * (one * one + two * two));
            let gone = s.glue.gone(-apart, slip);
            if gone > s.gone {
                out.torn += (gone - s.gone) * pulled;
                s.gone = gone;
                let most = &mut self.most[s.layer];
                most.torn_at.get_or_insert(time);
            }
            now[s.layer].1 = now[s.layer].1.max(used.min(1.0));
            if s.gone >= 1.0 {
                // The energy of the pressure goes too: the skins touch.
                out.torn += 0.5 * across * apart.min(0.0).powi(2);
                continue;
            }
            let left = 1.0 - s.gone;
            out.kept += left * pulled + 0.5 * across * apart.min(0.0).powi(2);
            let stiff = if apart > 0.0 { left * across } else { across };
            let mut push = scale(axes[0], stiff * apart);
            add_to(&mut push, axes[1], left * along * one);
            add_to(&mut push, axes[2], left * along * two);
            add_to(&mut force[s.node as usize], push, -1.0);
            for (&n, w) in s.facet.iter().zip(s.weights) {
                add_to(&mut force[n as usize], push, w);
            }
            add_to(&mut now[s.layer].0, push, 1.0);
        }
        for (most, (push, used)) in self.most.iter_mut().zip(now) {
            most.used = most.used.max(used);
            if length(push) > length(most.force) {
                (most.force, most.time) = (scale(push, -1.0), time);
            }
        }
        out
    }

    /// What is left of each layer.
    pub fn told(mut self) -> Vec<LayerMost> {
        for s in &self.spots {
            self.most[s.layer].holds += (1.0 - s.gone) * s.area;
            self.most[s.layer].gone += s.gone * s.area;
        }
        self.most
    }
}

impl Spot {
    /// The node and the corners of its facet, each with its part of the force.
    fn on(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        let corners = self.facet.iter().zip(self.weights);
        std::iter::once((self.node as usize, 1.0)).chain(corners.map(|(n, w)| (*n as usize, w)))
    }
}
