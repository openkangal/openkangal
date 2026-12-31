// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wave as the bodies see it: on their skins, and as heat in them.

use super::mesh::WaveSpace;
use super::WaveCase;
use crate::electro::Skins;
use crate::structure::BodyRange;
use glam::DVec3;
use kangal_field::PlacedHeat;
use kangal_waves::{c64, Fill, Losses, Waves, C3};
use std::collections::HashMap;

/// The skins of the bodies one after the other, each with nodes of its own;
/// the triangles of a face stand together.
#[derive(Clone, Debug, Default)]
pub struct WaveSkin {
    pub nodes: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The face of its body each triangle lies on.
    pub faces: Vec<u32>,
    pub bodies: Vec<BodyRange>,
}

/// One field on the skins: of a body waves pass through that inside it, of
/// metal that before it.
#[derive(Clone, Debug, Default)]
pub struct WavePicture {
    /// V/mm: the largest length in a period.
    pub electric: Vec<f64>,
    /// At the moment asked for.
    pub electric_now: Vec<DVec3>,
    /// A/mm.
    pub magnetic: Vec<f64>,
    pub magnetic_now: Vec<DVec3>,
    /// W/mm², into metal; 0 elsewhere.
    pub into_metal: Vec<f64>,
    /// Lost in each body, W, its skin included.
    pub lost: Vec<f64>,
    /// Lost in metal that is no body, W.
    pub elsewhere: f64,
    pub heat: PlacedHeat,
}

/// How fields are drawn on `skins`.
pub(super) struct Drawing<'a> {
    pub space: &'a WaveSpace,
    pub case: &'a WaveCase<'a>,
    pub skins: Skins,
}

/// The largest length of `Re(v e^jωt)` in a period: the long half axis of the
/// ellipse the field runs on.
pub(super) fn largest(v: &C3) -> f64 {
    let whole: f64 = v.iter().map(|v| v.norm_sqr()).sum();
    let straight: c64 = v.iter().map(|v| *v * *v).sum();
    (0.5 * (whole + straight.norm())).sqrt()
}

fn now(v: &C3, turned: c64) -> DVec3 {
    DVec3::from(v.map(|v| (v * turned).re))
}

impl<'a> Drawing<'a> {
    pub fn new(space: &'a WaveSpace, case: &'a WaveCase<'a>) -> Drawing<'a> {
        Drawing {
            space,
            case,
            skins: Skins::laid(&space.mesh.nodes, &space.skins),
        }
    }

    /// The field `x` at the wave number `k`, `phase` rad after the moment
    /// that counts as 0, with what it loses.
    pub fn picture(
        &self,
        waves: &Waves,
        x: &[c64],
        k: f64,
        phase: f64,
        losses: &Losses,
    ) -> WavePicture {
        let count = self.skins.of.len();
        let turned = c64::new(phase.cos(), phase.sin());
        let mut out = WavePicture {
            electric: vec![0.0; count],
            electric_now: vec![DVec3::ZERO; count],
            magnetic: vec![0.0; count],
            magnetic_now: vec![DVec3::ZERO; count],
            ..WavePicture::default()
        };
        let wave = |r: usize| match r.checked_sub(1) {
            None => true,
            Some(b) => matches!(self.case.bodies[b].fill, Fill::Wave(_)),
        };
        let used: std::collections::HashSet<u32> = self.space.mesh.region.iter().copied().collect();
        // One region after the other: all at once would take much memory.
        for region in (0..=self.case.bodies.len()).filter(|r| wave(*r)) {
            if !used.contains(&(region as u32)) {
                continue;
            }
            let field = waves.node_fields(x, k, region as u32);
            for (i, (v, own)) in self.skins.of.iter().enumerate() {
                if !field.there[*v] || (*own != region && wave(*own)) {
                    continue;
                }
                let (e, h) = (&field.e[*v], &field.h[*v]);
                let (e_size, h_size) = (largest(e), largest(h));
                // Before metal the strongest of what meets there.
                if e_size >= out.electric[i] {
                    (out.electric[i], out.electric_now[i]) = (e_size, now(e, turned));
                }
                if h_size >= out.magnetic[i] {
                    (out.magnetic[i], out.magnetic_now[i]) = (h_size, now(h, turned));
                }
            }
        }
        out.into_metal = self.into_metal(losses);
        self.place_heat(losses, &mut out);
        out
    }

    /// The means of the triangles around each node of a skin.
    fn into_metal(&self, losses: &Losses) -> Vec<f64> {
        let sorted = |mut f: [u32; 3]| {
            f.sort_unstable();
            f
        };
        let mut at: HashMap<[u32; 3], f64> = HashMap::new();
        for w in &losses.at_walls {
            *at.entry(sorted(w.nodes)).or_default() += w.density;
        }
        let count = self.skins.of.len();
        let (mut sum, mut area) = (vec![0.0; count], vec![0.0; count]);
        for t in &self.skins.triangles {
            let nodes = t.map(|n| self.skins.of[n as usize].0 as u32);
            let Some(density) = at.get(&sorted(nodes)) else {
                continue;
            };
            let [a, b, c] = t.map(|n| self.skins.nodes[n as usize]);
            let own = 0.5 * (b - a).cross(c - a).length();
            for n in t {
                sum[*n as usize] += own * density;
                area[*n as usize] += own;
            }
        }
        let mean = |(s, a): (f64, f64)| if a > 0.0 { s / a } else { 0.0 };
        sum.into_iter().zip(area).map(mean).collect()
    }

    fn place_heat(&self, losses: &Losses, out: &mut WavePicture) {
        let mesh = &self.space.mesh;
        out.lost = vec![0.0; self.case.bodies.len()];
        for (t, density) in losses.density.iter().enumerate() {
            let Some(body) = mesh.region[t].checked_sub(1) else {
                continue;
            };
            let heat = density * mesh.volume(t);
            out.lost[body as usize] += heat;
            out.heat.add(body, mesh.centre(t), heat);
        }
        for w in &losses.at_walls {
            let [a, b, c] = w.nodes.map(|v| DVec3::from(mesh.nodes[v as usize]));
            let heat = w.density * 0.5 * (b - a).cross(c - a).length();
            match w.behind.and_then(|r| r.checked_sub(1)) {
                Some(body) => {
                    out.lost[body as usize] += heat;
                    out.heat.add(body, ((a + b + c) / 3.0).to_array(), heat);
                }
                None => out.elsewhere += heat,
            }
        }
    }

    pub fn skin(self) -> WaveSkin {
        WaveSkin {
            nodes: self.skins.nodes,
            triangles: self.skins.triangles,
            faces: self.skins.faces,
            bodies: self.skins.bodies,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_field_of_a_period() {
        let c = c64::new;
        // Straight, round, and an ellipse.
        assert!((largest(&[c(3.0, 0.0), c(4.0, 0.0), c(0.0, 0.0)]) - 5.0).abs() < 1e-12);
        assert!((largest(&[c(2.0, 0.0), c(0.0, 2.0), c(0.0, 0.0)]) - 2.0).abs() < 1e-12);
        assert!((largest(&[c(1.0, 0.0), c(0.0, 0.0), c(0.0, -3.0)]) - 3.0).abs() < 1e-12);
    }
}
