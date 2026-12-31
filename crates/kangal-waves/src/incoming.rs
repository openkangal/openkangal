// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plane wave from outside that meets bodies in an open room. In and next
//! to the bodies the unknown is the whole field, further out only what the
//! bodies send back; where the two meet, the known wave is the source. So the
//! layer at the end of the room takes in nothing but what leaves, and in the
//! bodies no small whole is the difference of two large parts. Design:
//! `docs/design/waves.md`, "A wave from outside".

use crate::matrices::GONE;
use crate::model::Medium;
use crate::vector::{C3, NOTHING};
use crate::waves::{check_number, Waves};
use crate::{WaveError, Z0};
use faer::c64;
use kangal_field::vec3::{dot, norm, sub, V3};

/// A plane wave in empty space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Incoming {
    /// The way it goes, of length 1.
    pub towards: V3,
    /// V/mm, at the middle of the room; it stands across its way.
    pub field: C3,
}

/// The answer to it at one wave number.
#[derive(Clone, Debug)]
pub struct Met {
    pub wave_number: f64,
    /// The whole field, right in the bodies and at their skins: for
    /// [`Waves::corner_fields`] and [`Waves::losses`] there.
    pub whole: Vec<c64>,
    /// What the bodies send back, right in the room around them: for
    /// [`Waves::far_field`].
    pub sent_back: Vec<c64>,
}

impl Incoming {
    /// W/mm², the power it brings to a square across its way.
    pub fn density(&self) -> f64 {
        crate::vector::square(self.field) / (2.0 * Z0)
    }

    /// At a place, seen from the middle of the room.
    fn at(&self, k: f64, from_middle: V3) -> [V3; 2] {
        let turn = -k * dot(self.towards, from_middle);
        let turn = c64::new(turn.cos(), turn.sin());
        let now = self.field.map(|e| e * turn);
        [now.map(|e| e.re), now.map(|e| e.im)]
    }

    fn is_usable(&self) -> bool {
        let across = crate::vector::dot(self.towards, self.field).norm();
        let size = crate::vector::square(self.field).sqrt();
        (norm(self.towards) - 1.0).abs() < 1e-9 && size > 0.0 && across < 1e-9 * size
    }

    /// The power all that the bodies send back and take in takes from the
    /// wave, W: read off straight behind them, where `ahead` is the field sent
    /// back times the distance (the optical theorem, M. Born, E. Wolf,
    /// Principles of Optics, chapter 13).
    pub fn taken_out(&self, k: f64, ahead: C3) -> f64 {
        let own = self.field.iter().zip(ahead);
        let product: c64 = own.map(|(e, a)| e.conj() * a).sum();
        -2.0 * std::f64::consts::PI / (k * Z0) * product.im
    }
}

impl Waves<'_> {
    /// Which elements have the whole field: those of the bodies and all that
    /// touch one. The others are of the room, region 0.
    fn near_bodies(&self) -> Vec<bool> {
        let model = self.model;
        let empty = |t: usize| {
            let own = self.surfaces.of_mesh[t] as usize;
            model.mesh.region[own] == 0
        };
        let count = self.surfaces.tets.len();
        let mut touched = vec![false; model.mesh.nodes.len()];
        for t in (0..count).filter(|t| !empty(*t)) {
            (self.surfaces.tets[t].iter()).for_each(|v| touched[*v as usize] = true);
        }
        for s in &self.surfaces.skins {
            // The end of the room is no body.
            if s.metal.is_some() || s.sheet.is_some() {
                s.nodes.iter().for_each(|v| touched[*v as usize] = true);
            }
        }
        let near = |t: usize| (self.surfaces.tets[t].iter()).any(|v| touched[*v as usize]);
        (0..count).map(near).collect()
    }

    /// The answer to a plane wave at the wave number `k`. The room, region 0
    /// of the mesh, must be open and empty, without ports.
    pub fn met(&mut self, k: f64, wave: &Incoming) -> Result<Met, WaveError> {
        check_number(k)?;
        let refused = |what: &str| Err(WaveError::BadValue(what.into()));
        let Some(open) = self.model.open.filter(|_| self.ports.is_empty()) else {
            return refused("a wave from outside with ports, or in a room that is closed,");
        };
        if !wave.is_usable() {
            return refused("the direction of the wave from outside");
        }
        if self.model.medium(0) != Some(&Medium::EMPTY) {
            return refused("a room that is not empty");
        }
        self.analysed()?;
        let near = self.near_bodies();
        // Metal has no elements waves are in; what touches it is near.
        if !near.contains(&true) {
            return Err(WaveError::NoSpace);
        }
        let space = &self.system.space;
        let n = space.order.count();
        // Unknowns, and functions that are 0 in metal, with the whole field.
        let mut whole = vec![false; space.size()];
        for (i, place) in self.system.place.iter().enumerate() {
            whole[i] = *place == GONE;
        }
        for t in (0..near.len()).filter(|t| near[*t]) {
            space.of_tet(t)[..n].iter().for_each(|i| whole[*i] = true);
        }
        let mut known: Vec<Option<c64>> = vec![None; space.size()];
        let nodes = &self.model.mesh.nodes;
        let field = |p: V3| wave.at(k, sub(p, open.centre));
        let mut side = vec![NOTHING; self.system.count];
        for t in (0..near.len()).filter(|t| !near[*t]) {
            let ids = space.of_tet(t);
            let ids = &ids[..n];
            if !ids.iter().any(|i| whole[*i]) {
                continue;
            }
            let own = self.surfaces.of_mesh[t] as usize;
            if (self.model.mesh.corners(own).iter()).any(|p| open.at(*p).is_some()) {
                let why = "there are too few elements between the bodies and the layer waves die \
                           out in; use smaller ones or a larger room";
                return Err(WaveError::BadMesh(why.into()));
            }
            for i in ids {
                if known[*i].is_none() {
                    let [re, im] = space.laid(*i, nodes, &field);
                    known[*i] = Some(c64::new(re, im));
                }
            }
            let e = self.system.element(self.model, own, [1.0; 3])?;
            for (i, a) in ids.iter().enumerate() {
                let place = self.system.place[*a];
                if place == GONE {
                    continue;
                }
                for (j, b) in ids.iter().enumerate() {
                    if whole[*a] == whole[*b] {
                        continue;
                    }
                    let entry = e.curls[i][j] - e.field[i][j] * (k * k);
                    let by = entry * known[*b].unwrap_or(NOTHING);
                    side[place as usize] += if whole[*a] { -by } else { by };
                }
            }
        }
        let values = self.system.values(k);
        let mut found = self.solve_sides(&values, &[side])?;
        let x = found.pop().unwrap_or_default();
        let mut sent_back = vec![NOTHING; x.len()];
        for (i, place) in self.system.place.iter().enumerate() {
            if *place == GONE {
                continue;
            }
            let at = *place as usize;
            sent_back[at] = match (whole[i], known[i]) {
                (false, _) => x[at],
                (true, Some(own)) => x[at] - own,
                // Only elements with the whole field have it.
                (true, None) => NOTHING,
            };
        }
        Ok(Met {
            wave_number: k,
            whole: x,
            sent_back,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::ONE;

    #[test]
    fn a_wave_turns_back_along_its_way() {
        let wave = Incoming {
            towards: [0.0, 0.0, 1.0],
            field: [ONE * 2.0, NOTHING, NOTHING],
        };
        assert!(wave.is_usable());
        // A quarter of a wave further on it is a quarter turn behind.
        let [re, im] = wave.at(1.0, [5.0, 0.0, std::f64::consts::FRAC_PI_2]);
        assert!(re[0].abs() < 1e-12 && (im[0] + 2.0).abs() < 1e-12);
        assert!((wave.density() - 2.0 / Z0).abs() < 1e-15);
        let along = Incoming {
            towards: [1.0, 0.0, 0.0],
            ..wave
        };
        assert!(!along.is_usable());
    }
}
