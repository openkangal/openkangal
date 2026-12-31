// SPDX-License-Identifier: AGPL-3.0-or-later
//! The places at which the movement of the surface is asked for: the exact
//! distance to a changed body takes too long for every piece of the skin, so
//! neighbours that look the same way share one.

use super::skin::OnSkin;
use glam::DVec3;
use kangal_field::Sensitivity;
use std::collections::BTreeMap;

/// About so many places on the whole skin.
const MOST: f64 = 4000.0;
/// So many on each face that is held.
const ON_HELD: usize = 60;

pub(super) struct Place {
    pub(super) body: u32,
    pub(super) at: DVec3,
    /// The change of the result when all it stands for moves 1 mm outward.
    pub(super) effect: f64,
}

pub(super) struct Places {
    pub(super) free: Vec<Place>,
    /// On the faces that are held: a parameter that moves them does more than
    /// the numbers say.
    pub(super) held: Vec<(u32, DVec3)>,
}

impl Places {
    pub(super) fn new(change: &Sensitivity, skin: &OnSkin) -> Places {
        let area = |i: usize| DVec3::from(change.pieces[i].area);
        let whole: f64 = (0..change.pieces.len()).map(|i| area(i).length()).sum();
        let side = (whole / MOST).sqrt().max(f64::MIN_POSITIVE);
        let mut groups: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (i, p) in change.pieces.iter().enumerate() {
            if change.raw[i] == 0.0 {
                continue;
            }
            let cell = p.centre.map(|v| (v / side).floor() as i64);
            // Steps of about 30 degrees keep the two sides of a wall and the
            // flanks of a rounding apart.
            let looks = area(i).normalize_or_zero().to_array();
            let looks = looks.map(|v| (2.0 * v).round() as i64);
            let key = (p.body, p.face, cell, looks);
            groups.entry(key).or_default().push(i);
        }
        let place = |own: &Vec<usize>| {
            let centre = |i: usize| DVec3::from(change.pieces[i].centre);
            let sum: f64 = own.iter().map(|i| area(*i).length()).sum();
            let middle = own.iter().map(|i| centre(*i) * area(*i).length());
            let middle = middle.sum::<DVec3>() / sum.max(f64::MIN_POSITIVE);
            let off = |i: usize| centre(i).distance_squared(middle);
            // One of them, for the middle of a bent patch is off the skin.
            let near = |a: usize, b: usize| if off(b) < off(a) { b } else { a };
            let at = own.iter().copied().reduce(near).unwrap_or(own[0]);
            let effect = own.iter().map(|i| change.raw[*i] * area(*i).length());
            Place {
                body: change.pieces[at].body,
                at: centre(at),
                effect: effect.sum(),
            }
        };
        Places {
            free: groups.values().map(place).collect(),
            held: on_held(change, skin),
        }
    }
}

fn on_held(change: &Sensitivity, skin: &OnSkin) -> Vec<(u32, DVec3)> {
    let mut of_face: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for t in 0..skin.body.len() {
        if let Some(f) = skin.face(t).filter(|f| change.held.contains(f)) {
            of_face.entry(f).or_default().push(t);
        }
    }
    let some = |((body, _), all): ((u32, u32), Vec<usize>)| {
        let step = all.len().div_ceil(ON_HELD);
        let own: Vec<_> = all.iter().step_by(step).collect();
        own.into_iter()
            .map(|t| (body, skin.middle(*t)))
            .collect::<Vec<_>>()
    };
    of_face.into_iter().flat_map(some).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis_fields::Skin;
    use kangal_field::WallPiece;

    /// Two sides of a sheet 0.1 mm thick: they never share a place, and
    /// nothing gets lost.
    #[test]
    fn neighbours_share_a_place_and_the_sides_of_a_wall_do_not() {
        let mut change = Sensitivity::default();
        for i in 0..200 {
            for j in 0..100 {
                for (z, up) in [(0.1, 1.0), (0.0, -1.0)] {
                    change.pieces.push(WallPiece {
                        body: 0,
                        face: 0,
                        centre: [f64::from(i), f64::from(j), z],
                        area: [0.0, 0.0, up],
                    });
                    change.raw.push(2.0 + up);
                }
            }
        }
        let empty = Skin::default();
        let skin = OnSkin::new(&empty, &[], &[]).unwrap();
        let places = Places::new(&change, &skin);
        assert!((2000..12_000).contains(&places.free.len()));
        let on = |z: f64| {
            let own = places.free.iter().filter(move |p| p.at.z == z);
            own.map(|p| p.effect).sum::<f64>()
        };
        assert!((on(0.1) - 60_000.0).abs() < 1e-6 && (on(0.0) - 20_000.0).abs() < 1e-6);
        assert!(places.held.is_empty());
    }
}
