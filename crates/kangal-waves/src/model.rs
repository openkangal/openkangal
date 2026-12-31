// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a computation of waves is made of.

use crate::faces::{Conducts, Roughness, Sheet};
use crate::spread::Spread;
use crate::vector::{J, NOTHING, ONE};
use crate::{WaveError, Z0};
use faer::c64;
use kangal_field::vec3::{cross, dot, sub, V3};

/// Tetrahedra of all bodies, and of the room around them where there is one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveMesh {
    /// mm.
    pub nodes: Vec<V3>,
    /// Positively oriented, with straight edges.
    pub tets: Vec<[u32; 4]>,
    /// What each element belongs to: a place in [`WaveModel::fills`].
    pub region: Vec<u32>,
}

impl WaveMesh {
    pub fn corners(&self, t: usize) -> [V3; 4] {
        self.tets[t].map(|v| self.nodes[v as usize])
    }

    pub fn volume(&self, t: usize) -> f64 {
        let p = self.corners(t);
        dot(sub(p[1], p[0]), cross(sub(p[2], p[0]), sub(p[3], p[0]))) / 6.0
    }

    pub fn centre(&self, t: usize) -> V3 {
        let p = self.corners(t);
        [0, 1, 2].map(|k| 0.25 * (p[0][k] + p[1][k] + p[2][k] + p[3][k]))
    }
}

/// What a region is filled with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    Wave(Medium),
    /// No wave gets into it; its skin is a wall.
    Metal(Metal),
}

/// A material waves pass through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Medium {
    /// Over that of empty space.
    pub permittivity: f64,
    /// Over that of empty space.
    pub permeability: f64,
    /// The part of the electric field that is lost, over what swings: the
    /// tangent of the loss angle.
    pub loss_tangent: f64,
    /// Against a steady current, ohm mm; `None`: it carries none.
    pub resistivity: Option<f64>,
    /// How permittivity and loss follow the frequency; `None`: not at all.
    pub spread: Option<Spread>,
    /// By what the permittivity is multiplied along X, Y and Z.
    pub along: [f64; 3],
}

impl Medium {
    pub const EMPTY: Medium = Medium::insulator(1.0, 0.0);

    pub const fn insulator(permittivity: f64, loss_tangent: f64) -> Medium {
        Medium {
            permittivity,
            permeability: 1.0,
            loss_tangent,
            resistivity: None,
            spread: None,
            along: [1.0; 3],
        }
    }

    /// The permittivity with what is lost, at a wave number:
    /// `ε (1 - j tan δ) - j σ / (ω ε0)`. Of one with directions what
    /// [`Medium::along`] counts from; the current is the same along all.
    pub fn permittivity_at(&self, k: f64) -> c64 {
        self.swinging_at(k) - J * self.carried_at(k)
    }

    /// Along X, Y and Z.
    pub fn permittivities_at(&self, k: f64) -> [c64; 3] {
        let (swinging, carried) = (self.swinging_at(k), self.carried_at(k));
        self.along.map(|a| swinging * a - J * carried)
    }

    fn carried_at(&self, k: f64) -> f64 {
        self.resistivity.map_or(0.0, |r| Z0 / (r * k))
    }

    /// Without the steady current.
    fn swinging_at(&self, k: f64) -> c64 {
        match &self.spread {
            None => self.swinging(),
            Some(s) => s.at(self.permittivity, self.loss_tangent, k),
        }
    }

    /// The same for a material that does not follow the frequency.
    pub(crate) fn swinging(&self) -> c64 {
        (ONE - J * self.loss_tangent) * self.permittivity
    }

    /// Is it the same in every direction?
    pub fn is_even(&self) -> bool {
        self.along == [1.0; 3]
    }

    /// How much slower a wave is than in empty space, where it is slowest.
    pub fn index(&self) -> f64 {
        let most = self.along.iter().fold(0.0f64, |m, v| m.max(*v));
        (self.permittivity * most * self.permeability).sqrt()
    }

    pub(crate) fn is_usable(&self) -> bool {
        let good = |v: f64| v > 0.0 && v.is_finite();
        good(self.permittivity)
            && good(self.permeability)
            && self.loss_tangent >= 0.0
            && self.loss_tangent.is_finite()
            && self.resistivity.is_none_or(good)
            && self.along.iter().all(|v| good(*v))
            && self.spread.is_none_or(|s| s.is_usable(self.permittivity))
    }
}

/// A metal into which a wave gets only a little.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Metal {
    /// Nothing is lost in it.
    #[default]
    Perfect,
    /// Far thicker than its skin.
    Lossy {
        of: Conducts,
        roughness: Roughness,
        /// Another metal on it, on the side of the wave.
        coat: Option<Coat>,
    },
}

/// A metal on a metal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coat {
    pub of: Conducts,
    /// mm.
    pub thickness: f64,
}

impl Metal {
    pub const fn smooth(resistivity: f64) -> Metal {
        Metal::Lossy {
            of: Conducts {
                resistivity,
                permeability: 1.0,
            },
            roughness: Roughness::Times(1.0),
            coat: None,
        }
    }

    /// The impedance of a square of its surface, ohm: `(1 + j) √(ω μ ρ / 2)`
    /// of thick smooth metal.
    pub fn surface_impedance(&self, k: f64) -> c64 {
        match self {
            Metal::Perfect => NOTHING,
            Metal::Lossy {
                of,
                roughness,
                coat,
            } => {
                let below = of.impedance(k);
                let (outer, smooth) = match coat {
                    None => (of, below),
                    Some(c) => (&c.of, c.of.over(c.thickness, below, k)),
                };
                smooth * roughness.factor(outer.skin_depth(k))
            }
        }
    }

    /// The resistance of a square of its surface, ohm.
    pub fn surface_resistance(&self, k: f64) -> f64 {
        self.surface_impedance(k).re
    }

    /// How deep the current goes, mm: in its coat where it has one.
    pub fn skin_depth(&self, k: f64) -> Option<f64> {
        match self {
            Metal::Perfect => None,
            Metal::Lossy { of, coat, .. } => Some(coat.map_or(*of, |c| c.of).skin_depth(k)),
        }
    }

    fn is_usable(&self) -> bool {
        match self {
            Metal::Perfect => true,
            Metal::Lossy {
                of,
                roughness,
                coat,
            } => {
                let good = |c: &Coat| c.of.is_usable() && c.thickness > 0.0;
                of.is_usable() && roughness.is_usable() && coat.as_ref().is_none_or(good)
            }
        }
    }
}

/// What the field does at a wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WallKind {
    Metal(Metal),
    /// The electric field runs along it: a mirror with equal charges.
    Mirror,
    /// A wave that comes straight at it goes out.
    Absorbing,
    /// Something thin with waves on both sides of it.
    Sheet(Sheet),
}

/// Triangles of the mesh, on the outside or as a thin sheet inside.
#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub faces: Vec<[u32; 3]>,
    pub kind: WallKind,
}

/// Where waves come in and go out.
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    pub name: String,
    pub faces: Vec<[u32; 3]>,
    pub kind: PortKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PortKind {
    /// The end of a wave guide or a line that goes on as it is; so many of
    /// its modes count. `refer`: a resistance, ohm, the scattering parameters
    /// of a line between two conductors refer to instead of its own.
    Guide { modes: usize, refer: Option<f64> },
    /// A source with this resistance, ohm, between two conductors at the rim
    /// of a small face.
    Gap { resistance: f64 },
}

/// A room without end: from `inner` on the layer in which waves die out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Open {
    pub centre: V3,
    /// mm.
    pub inner: f64,
    pub outer: f64,
    /// The axes along which the room is round: all three for a ball, two for
    /// a column.
    pub free: [bool; 3],
}

/// Bodies, what they are made of, walls and ports.
#[derive(Clone, Debug)]
pub struct WaveModel<'a> {
    pub mesh: &'a WaveMesh,
    /// Of each region of the mesh.
    pub fills: Vec<Fill>,
    /// They go before what follows from the fills and from `rest`.
    pub walls: Vec<Wall>,
    /// They go before the walls.
    pub ports: Vec<Port>,
    /// What the outside of the mesh is where nothing else is said.
    pub rest: WallKind,
    pub open: Option<Open>,
}

/// How the equations are solved.
#[derive(Clone, Copy)]
pub struct WaveOptions<'a> {
    /// The field changes linearly inside an element, not evenly.
    pub second_order: bool,
    /// A factor may take so many bytes.
    pub memory: usize,
    /// Asked often; `true` ends the computation.
    pub stopped: &'a dyn Fn() -> bool,
}

impl Default for WaveOptions<'_> {
    fn default() -> Self {
        WaveOptions {
            second_order: true,
            memory: if cfg!(target_arch = "wasm32") {
                1 << 30
            } else {
                // Not a constant of the platform's size: that is 32 bits on
                // the web, where this branch is compiled too.
                (1usize << 30).saturating_mul(6)
            },
            stopped: &kangal_linsolve::never,
        }
    }
}

impl WaveModel<'_> {
    pub(crate) fn check(&self) -> Result<(), WaveError> {
        let bad = |why: &str| Err(WaveError::BadMesh(why.into()));
        let mesh = self.mesh;
        if mesh.region.len() != mesh.tets.len() {
            return bad("every element needs a region");
        }
        let count = mesh.nodes.len() as u32;
        let ports = self.ports.iter().flat_map(|p| &p.faces);
        let mut faces = self.walls.iter().flat_map(|w| &w.faces).chain(ports);
        if mesh.tets.iter().flatten().any(|v| *v >= count)
            || faces.any(|f| f.iter().any(|v| *v >= count))
        {
            return bad("an element has a node that is not there");
        }
        if mesh.region.iter().any(|r| *r as usize >= self.fills.len()) {
            return bad("an element is in a region without a material");
        }
        if (0..mesh.tets.len()).any(|t| !(mesh.volume(t) > 0.0)) {
            return bad("an element has no volume");
        }
        for (r, fill) in self.fills.iter().enumerate() {
            let good = match fill {
                Fill::Wave(m) => m.is_usable(),
                Fill::Metal(m) => m.is_usable(),
            };
            if !good {
                return Err(WaveError::BadValue(format!("the material of region {r}")));
            }
        }
        let mut kinds = self.walls.iter().map(|w| w.kind).chain([self.rest]);
        if kinds.any(|k| matches!(k, WallKind::Metal(m) if !m.is_usable())) {
            return Err(WaveError::BadValue("the metal of a wall".into()));
        }
        let mut kinds = self.walls.iter().map(|w| w.kind);
        if kinds.any(|k| matches!(k, WallKind::Sheet(s) if !s.is_usable())) {
            return Err(WaveError::BadValue("the values of a sheet".into()));
        }
        if matches!(self.rest, WallKind::Sheet(_)) {
            return Err(WaveError::BadValue("a sheet as the outside".into()));
        }
        for p in &self.ports {
            let good = match p.kind {
                PortKind::Guide { modes, refer } => {
                    (1..=20).contains(&modes) && refer.is_none_or(|r| r > 0.0 && r.is_finite())
                }
                PortKind::Gap { resistance } => resistance > 0.0 && resistance.is_finite(),
            };
            if !good {
                return Err(WaveError::BadValue(format!("the port {}", p.name)));
            }
            if p.faces.is_empty() {
                let why = "it stands on no face".to_owned();
                return Err(WaveError::Port(p.name.clone(), why));
            }
        }
        if let Some(o) = &self.open {
            if !(o.inner > 0.0 && o.outer > o.inner && o.outer.is_finite()) {
                return Err(WaveError::BadValue("the size of the room".into()));
            }
        }
        // A filling no element has, such as that of a room left out, is none.
        if !mesh.region.iter().any(|r| self.medium(*r).is_some()) {
            return Err(WaveError::NoSpace);
        }
        Ok(())
    }

    pub(crate) fn medium(&self, region: u32) -> Option<&Medium> {
        match &self.fills[region as usize] {
            Fill::Wave(m) => Some(m),
            Fill::Metal(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wave_number;

    /// Copper: 0.66 µm at 10 GHz, 8.2 mΩ at 1 GHz (`δ = √(2ρ/ωμ)`,
    /// `R = ρ/δ`).
    #[test]
    fn a_current_stays_in_the_skin() {
        let copper = Metal::smooth(1.0 / 5.813e4);
        let depth = copper.skin_depth(wave_number(10e9)).unwrap();
        assert!((depth - 0.66e-3).abs() < 0.01e-3, "{depth}");
        let r = copper.surface_resistance(wave_number(1e9));
        assert!((r - 8.24e-3).abs() < 0.03e-3, "{r}");
    }

    #[test]
    fn a_poor_insulator_loses_by_both_ways() {
        let k = wave_number(1e9);
        let sea = Medium {
            permittivity: 81.0,
            resistivity: Some(250.0),
            ..Medium::EMPTY
        };
        // σ / (ω ε0) at 4 S/m and 1 GHz: 71.9.
        let e = sea.permittivity_at(k);
        assert!(
            (e.re - 81.0).abs() < 1e-12 && (e.im + 71.9).abs() < 0.1,
            "{e}"
        );
        let board = Medium::insulator(4.4, 0.02);
        assert!((board.permittivity_at(k).im + 0.088).abs() < 1e-12);
    }
}
