// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet drawn with its thickness: two skins and the rim between them.

use super::place::Frame;
use crate::analysis_fields::Skin;
use glam::DVec3;
use std::collections::BTreeSet;

/// The middle of the sheet and its thickness at each point.
pub(super) struct Drawn<'a> {
    pub frame: &'a Frame,
    pub triangles: &'a [[u32; 3]],
}

impl Drawn<'_> {
    /// The points of both skins, the far one along the normals second.
    pub fn nodes(&self, points: &[[f64; 3]], thickness: &[f64]) -> Vec<DVec3> {
        let at: Vec<DVec3> = points.iter().map(|p| self.frame.back(*p)).collect();
        let mut normals = vec![DVec3::ZERO; at.len()];
        for t in self.triangles {
            let [a, b, c] = t.map(|n| at[n as usize]);
            let own = (b - a).cross(c - a);
            t.iter().for_each(|n| normals[*n as usize] += own);
        }
        let side = |by: f64| {
            let all = at.iter().zip(&normals).zip(thickness);
            all.map(move |((p, n), t)| *p + by * *t * n.normalize_or_zero())
        };
        side(-0.5).chain(side(0.5)).collect()
    }

    pub fn skin(&self, points: &[[f64; 3]], thickness: &[f64]) -> Skin {
        let count = points.len() as u32;
        let mut triangles = Vec::new();
        let mut sides = BTreeSet::new();
        for [a, b, c] in self.triangles {
            triangles.push([a + count, b + count, c + count]);
            triangles.push([*a, *c, *b]);
            sides.extend([[*a, *b], [*b, *c], [*c, *a]]);
        }
        for [a, b] in &sides {
            if !sides.contains(&[*b, *a]) {
                triangles.push([*a, *b, b + count]);
                triangles.push([*a, b + count, a + count]);
            }
        }
        Skin {
            nodes: self.nodes(points, thickness),
            triangles,
            parabolic: false,
            faces: Vec::new(),
        }
    }

    /// The triangles of [`Drawn::skin`] that are not there when only those of the
    /// sheet are for whose number `stays` holds, by rising number.
    pub fn without(&self, stays: impl Fn(usize) -> bool) -> Vec<u32> {
        let mut out = Vec::new();
        let mut sides = BTreeSet::new();
        let mut gone = BTreeSet::new();
        for (k, t) in (0u32..).zip(self.triangles) {
            let [a, b, c] = *t;
            let own = [[a, b], [b, c], [c, a]];
            sides.extend(own);
            if !stays(k as usize) {
                out.extend([2 * k, 2 * k + 1]);
                gone.extend(own);
            }
        }
        let rim = sides.iter().filter(|[a, b]| !sides.contains(&[*b, *a]));
        for (k, side) in (self.triangles.len() as u32..).zip(rim) {
            if gone.contains(side) {
                out.extend([2 * k, 2 * k + 1]);
            }
        }
        out
    }

    /// The way of every point of the skin from where it was drawn.
    pub fn moved(&self, skin: &Skin, points: &[[f64; 3]], thickness: &[f64]) -> Vec<DVec3> {
        let now = self.nodes(points, thickness);
        now.iter().zip(&skin.nodes).map(|(a, b)| *a - *b).collect()
    }
}

/// The same value on both skins.
pub(super) fn both(values: &[f64]) -> Vec<f64> {
    values.iter().chain(values).copied().collect()
}

/// The largest major strain over the minor one: what lies nearest to the
/// limit, by rising minor strain.
pub(super) fn front(major: &[f64], minor: &[f64]) -> Vec<[f64; 2]> {
    const BINS: usize = 40;
    let [lo, hi] = minor
        .iter()
        .fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], v| {
            [lo.min(*v), hi.max(*v)]
        });
    let wide = ((hi - lo) / BINS as f64).max(1e-9);
    let mut best: Vec<Option<[f64; 2]>> = vec![None; BINS];
    for (a, b) in major.iter().zip(minor) {
        let bin = (((b - lo) / wide) as usize).min(BINS - 1);
        if best[bin].is_none_or(|p| *a > p[1]) {
            best[bin] = Some([*b, *a]);
        }
    }
    best.into_iter().flatten().collect()
}

pub(super) fn largest(values: impl IntoIterator<Item = f64>) -> f64 {
    values.into_iter().fold(f64::NEG_INFINITY, f64::max)
}

pub(super) fn smallest(values: impl IntoIterator<Item = f64>) -> f64 {
    values.into_iter().fold(f64::INFINITY, f64::min)
}
