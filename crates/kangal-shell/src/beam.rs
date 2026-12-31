// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a beam is made of, and the forces inside it.

use crate::layers::Ply;
use crate::profile::Section;
use crate::twist::bimoment;

/// The section and material of beams.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub section: Section,
    pub young: f64,
    pub poisson: f64,
    pub density: f64,
    /// The strain along the beam that heat gives it when nothing holds it. It
    /// acts through [`crate::Load::Free`].
    pub free: f64,
    /// How many times it bends as much as its section says: the bend of a pipe,
    /// whose section goes oval ([`crate::pipe`]).
    pub soft: f64,
    /// The push of a pressure inside on what closes the ends, N: it bows a pipe
    /// sideways as a push in its wall does, though the wall does not carry it.
    pub inner: f64,
}

impl Bar {
    pub fn new(section: Section, material: &Ply) -> Bar {
        Bar {
            section,
            young: material.e1,
            poisson: material.nu12,
            density: material.density,
            free: 0.0,
            soft: 1.0,
            inner: 0.0,
        }
    }

    pub(crate) fn shear(&self) -> f64 {
        0.5 * self.young / (1.0 + self.poisson)
    }

    /// `L √(G J / (E Iw))`; zero where the section does not warp.
    pub(crate) fn slenderness(&self, length: f64) -> f64 {
        let s = &self.section;
        if s.warping == 0.0 {
            return 0.0;
        }
        length * (self.shear() * s.twist / (self.young * s.warping)).sqrt()
    }
}

/// What the end of a beam does to the warping of its section.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Warp {
    /// Nothing hinders it.
    #[default]
    Free,
    /// It stays flat: welded to a stiff plate or cast in.
    Flat,
    /// It goes on into the other beams at the point whose ends say the same.
    On,
}

/// The forces in a beam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeamForces {
    pub tension: f64,
    /// About the shear centre, in the middle of the beam.
    pub torque: f64,
    /// Of the turns of its ends alone, for each principal axis at the first
    /// and the second end; positive where the side the axis points to is
    /// pulled.
    pub(crate) moments: [[f64; 2]; 2],
    pub(crate) shear: [f64; 2],
    /// The load along each principal axis, over the whole length.
    pub(crate) load: [f64; 2],
    pub(crate) length: f64,
    /// The torque of the load about the shear centre, over the whole length.
    pub(crate) torque_load: f64,
    /// `E Iw φ''` at both ends.
    pub(crate) bimoments: [f64; 2],
    /// [`Bar::slenderness`].
    pub(crate) slenderness: f64,
}

impl BeamForces {
    /// Those of what only pulls.
    pub(crate) fn pulled(tension: f64, length: f64) -> BeamForces {
        BeamForces {
            tension,
            torque: 0.0,
            moments: [[0.0; 2]; 2],
            shear: [0.0; 2],
            load: [0.0; 2],
            length,
            torque_load: 0.0,
            bimoments: [0.0; 2],
            slenderness: 0.0,
        }
    }

    /// The moments at a part `t` of the length, for each principal axis;
    /// positive where the side the axis points to is pulled.
    pub fn moment(&self, t: f64) -> [f64; 2] {
        [0, 1].map(|k| {
            let [a, b] = self.moments[k];
            // A beam held at both ends under the same load comes on top.
            let held = 0.5 * t * (1.0 - t) - 1.0 / 12.0;
            a + t * (b - a) + self.load[k] * self.length * held
        })
    }

    /// The forces along both principal axes at a part `t` of the length, that
    /// the part before it puts on the part behind it.
    pub fn across(&self, t: f64) -> [f64; 2] {
        [0, 1].map(|k| self.shear[k] + self.load[k] * (t - 0.5))
    }

    /// The load along each principal axis per length.
    pub(crate) fn even_load(&self) -> [f64; 2] {
        self.load.map(|q| q / self.length)
    }

    /// The torque at a part `t` of the length.
    pub fn torque_at(&self, t: f64) -> f64 {
        self.torque + self.torque_load * (0.5 - t)
    }

    /// The bimoment, `∫ σ W dA`, and the part of the torque that the bending of
    /// the walls in their planes carries, at a part `t` of the length.
    pub fn warping(&self, t: f64) -> [f64; 2] {
        let even = self.torque_load * self.length;
        let [own, slope] = bimoment(self.slenderness, self.bimoments, even, t);
        [own, -slope / self.length]
    }

    /// The stress along the beam at a point of the section (from the centroid,
    /// in the section's `y` and `z`) at a part `t` of the length, without what
    /// warping adds.
    pub fn stress(&self, section: &Section, point: [f64; 2], t: f64) -> f64 {
        let (s, c) = section.angle.sin_cos();
        let own = [c * point[0] + s * point[1], c * point[1] - s * point[0]];
        let m = self.moment(t);
        let bent: f64 = (0..2).map(|k| m[k] * own[k] / section.second[k]).sum();
        self.tension / section.area + bent
    }

    /// The whole stress along the beam at the points of the outline, line after
    /// line.
    pub fn on_outline(&self, section: &Section, t: f64) -> Vec<f64> {
        let by = if section.warping > 0.0 {
            self.warping(t)[0] / section.warping
        } else {
            0.0
        };
        let moments = self.moment(t);
        let bent = |p: &[f64; 2]| section.bend.map_or(0.0, |b| b.added(section, moments, *p));
        let points = section.outline.iter().flatten();
        points
            .zip(section.warp.iter().flatten())
            .map(|(p, w)| self.stress(section, *p, t) + bent(p) + by * w)
            .collect()
    }

    /// The largest stress of von Mises over the outline at part `t`, with the
    /// shear stress of the torque and the mean one of the forces across.
    pub fn von_mises(&self, section: &Section, t: f64) -> f64 {
        let along = self.on_outline(section, t);
        let along = kangal_field::largest(along.iter().map(|s| s.abs()));
        let q = self.across(t);
        let across = (q[0] / section.shear_area[0]).hypot(q[1] / section.shear_area[1]);
        let shear = self.torque_stress(section, t) + across;
        (along * along + 3.0 * shear * shear).sqrt()
    }

    /// The largest shear stress of the torque: around in the walls and along
    /// them, as if both were at one place.
    pub(crate) fn torque_stress(&self, section: &Section, t: f64) -> f64 {
        let bent = self.warping(t)[1];
        let around = self.torque_at(t) - bent;
        around.abs() / section.twist_modulus + bent.abs() * section.warp_shear
    }

    /// The stress of von Mises that the twist alone makes. Where the ends cannot
    /// warp, an open section carries its torque mostly by stress along the beam.
    pub(crate) fn twist_stress(&self, section: &Section, t: f64) -> f64 {
        let along = if section.warping > 0.0 {
            let warp = section.warp.iter().flatten();
            let far = warp.fold(0.0f64, |m, w| m.max(w.abs()));
            self.warping(t)[0] / section.warping * far
        } else {
            0.0
        };
        along.hypot(3f64.sqrt() * self.torque_stress(section, t))
    }
}
