// SPDX-License-Identifier: AGPL-3.0-or-later
//! Arrows on a picture: the displacement, or the principal stresses in
//! their directions. They are small solids among the faces of the part, so
//! that what stands behind it is hidden in every view and in the report.

use super::scene::Scene;
use super::Solved;
use crate::analysis::{Arrows, Shown};
use crate::analysis_fields::{Skin, Step};
use crate::options::Options;
use glam::DVec3;
use kangal_post::{principal, Shear};
use std::collections::BTreeSet;

/// The longest arrow, as a part of the part's diagonal.
const LONGEST: f64 = 0.07;
/// Arrows below this part of the longest are left out.
const LEAST: f64 = 0.03;
/// About so many places along the diagonal have arrows.
const PLACES: f64 = 24.0;

/// What a picture stands on; colours that reach beyond the part follow it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Ground {
    #[default]
    Light,
    Dark,
}

/// The colours of arrows.
pub(super) struct Inks {
    pub(super) moved: [u8; 3],
    pulled: [u8; 3],
    pressed: [u8; 3],
}

impl Ground {
    /// That of the view.
    pub(crate) fn of(options: &Options) -> Ground {
        match options.background_is_light() {
            true => Ground::Light,
            false => Ground::Dark,
        }
    }

    pub(super) fn inks(self) -> Inks {
        match self {
            Ground::Light => Inks {
                moved: [40, 40, 48],
                pulled: [200, 30, 40],
                pressed: [30, 60, 200],
            },
            Ground::Dark => Inks {
                moved: [236, 238, 244],
                pulled: [255, 120, 120],
                pressed: [120, 170, 255],
            },
        }
    }
}

/// The points of the skin that get arrows: one in each small box.
fn places(skin: &Skin, size: f64) -> Vec<usize> {
    let mut taken = BTreeSet::new();
    let mut out = Vec::new();
    let mut seen = vec![false; skin.nodes.len()];
    for n in skin.triangles.iter().flatten().map(|n| *n as usize) {
        if std::mem::replace(&mut seen[n], true) {
            continue;
        }
        let cell = (skin.nodes[n] / size).floor().as_i64vec3().to_array();
        if taken.insert(cell) {
            out.push(n);
        }
    }
    out
}

/// An arrow from `from` along `along` as triangles.
pub(super) fn arrow(from: DVec3, along: DVec3) -> Vec<[DVec3; 3]> {
    let long = along.length();
    let Some(axis) = along.try_normalize() else {
        return Vec::new();
    };
    let (u, v) = axis.any_orthonormal_pair();
    let ring = |at: DVec3, r: f64| {
        [0.0, 1.0, 2.0].map(|i: f64| {
            let (s, c) = (i * std::f64::consts::TAU / 3.0).sin_cos();
            at + (u * c + v * s) * r
        })
    };
    let neck = from + along * 0.65;
    let (low, high) = (ring(from, 0.025 * long), ring(neck, 0.025 * long));
    let (head, tip) = (ring(neck, 0.1 * long), from + along);
    let mut out = Vec::with_capacity(9);
    for i in 0..3 {
        let k = (i + 1) % 3;
        out.push([low[i], low[k], high[k]]);
        out.push([low[i], high[k], high[i]]);
        out.push([head[i], head[k], tip]);
    }
    out.push([head[0], head[2], head[1]]);
    out
}

/// Which arrows are drawn on the picture of `shown`.
#[derive(Clone, Copy)]
pub(super) struct Pointers {
    pub(super) what: Arrows,
    pub(super) shown: Shown,
}

impl Pointers {
    /// The vectors at the nodes; `None` for principal stresses and values
    /// without a direction.
    fn vectors<'s>(&self, step: &'s Step) -> Option<&'s [DVec3]> {
        match self.what {
            Arrows::Displacement => Some(&step.displacement),
            Arrows::Shown => step.directions(self.shown.quantity()?),
            // The room of a flow has arrows of its own.
            Arrows::Principal | Arrows::Velocity => None,
        }
    }
}

/// Adds the arrows of `pointers` in `step`.
pub(super) fn add(scene: &mut Scene, solved: &Solved, step: &Step, pointers: Pointers, on: Ground) {
    let inks = on.inks();
    let skin = solved.fields.skin_at(step);
    let (lo, hi) = skin.bounds();
    let size = lo.distance(hi);
    if size <= 0.0 {
        return;
    }
    let places = places(&skin, size / PLACES);
    let moved = |n: usize| step.displacement.get(n).copied().unwrap_or(DVec3::ZERO);
    match pointers.what {
        Arrows::Displacement | Arrows::Shown => {
            let vectors = pointers.vectors(step).unwrap_or_default();
            let most = vectors.iter().map(|v| v.length()).fold(0.0, f64::max);
            for n in places {
                let own = vectors.get(n).copied().unwrap_or(DVec3::ZERO);
                let part = own / most;
                if part.is_finite() && part.length() > LEAST {
                    let solid = arrow(skin.nodes[n], part * LONGEST * size);
                    scene.add_solid(&solid, moved(n), inks.moved);
                }
            }
        }
        // On the plane that cuts the room: room.rs.
        Arrows::Velocity => {}
        Arrows::Principal => {
            let main = |n: &usize| {
                let own = step.stress.get(*n)?;
                Some((*n, principal(own, Shear::Tensor)))
            };
            let all: Vec<_> = places.iter().filter_map(main).collect();
            let most = (all.iter().flat_map(|a| a.1.values)).fold(0.0, |m: f64, v| m.max(v.abs()));
            for (n, own) in all {
                for (value, axis) in own.values.into_iter().zip(own.directions) {
                    let part = value / most;
                    if !part.is_finite() || part.abs() < LEAST {
                        continue;
                    }
                    let along = axis * part.abs() * LONGEST * size;
                    let colour = if value > 0.0 {
                        inks.pulled
                    } else {
                        inks.pressed
                    };
                    // Away from the point when pulled, towards it when
                    // pressed, on both sides.
                    for along in [along, -along] {
                        let solid = if value > 0.0 {
                            arrow(skin.nodes[n], along)
                        } else {
                            arrow(skin.nodes[n] + along, -along)
                        };
                        scene.add_solid(&solid, moved(n), colour);
                    }
                }
            }
        }
    }
}
