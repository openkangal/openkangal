// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ghosts: light thrown back at one face, thrown back again at an earlier one
//! and let through in the end.

use super::{BentPath, Does, Light, Near, Step, Walk};
use crate::surface::Ray;

#[derive(Clone, Debug, PartialEq)]
pub struct Ghost {
    /// The faces it is thrown back at: the later one first.
    pub at: [usize; 2],
    /// Its light against that of the straight way.
    pub share: f64,
    /// Where it comes together behind the last face.
    pub foci: Vec<f64>,
    /// How bright it is `at` the place looked at, against the straight
    /// picture there; NaN when that one is a point.
    pub bright: f64,
    pub walk: Walk,
}

/// The faces a ghost meets that is thrown back at `late` and then `early`.
fn steps(path: &BentPath, late: usize, early: usize) -> impl Iterator<Item = Step> + '_ {
    let usual = move |face: usize| Step {
        face,
        from_behind: false,
        back: path.faces[face].goes_back(),
    };
    let turns = move |face: usize, from_behind: bool| Step {
        face,
        from_behind,
        back: true,
    };
    let home = (early + 1..late).rev().map(move |face| Step {
        // A mirror on the way is met from its bright side again.
        from_behind: !path.faces[face].goes_back(),
        ..usual(face)
    });
    let last = path.faces.len();
    (0..late)
        .map(usual)
        .chain([turns(late, false)])
        .chain(home)
        .chain([turns(early, true)])
        .chain((early + 1..last).map(usual))
}

/// All ghosts whose light on the base ray gets through, the strongest first;
/// `distance` is that of the object, `at` the place looked at behind the last
/// face. None where lines spread the light.
pub fn ghosts(path: &BentPath, base: &Ray, light: &Light, distance: f64, at: f64) -> Vec<Ghost> {
    let Ok(straight) = path.trace(base, light, true) else {
        return Vec::new();
    };
    if !path.is_share_known() || !(straight.light > 0.0) {
        return Vec::new();
    }
    let spread = Near::of(path, base, light).map(|n| n.area(distance, at));
    let through = |i: &usize| matches!(path.faces[*i].does, Does::Through(_));
    let faces: Vec<usize> = (0..path.faces.len()).filter(through).collect();
    let mut out = Vec::new();
    for (k, late) in faces.iter().enumerate() {
        for early in &faces[..k] {
            let own = || steps(path, *late, *early);
            let Ok(walk) = path.follow(own(), base, light, true) else {
                continue;
            };
            let share = walk.light / straight.light;
            if !(share > 0.0) {
                continue;
            }
            let near = Near::over(path, &|| Box::new(own()), base, light);
            let bright = match (&spread, &near) {
                (Ok(wide), Ok(n)) => share * wide / n.area(distance, at),
                _ => f64::NAN,
            };
            out.push(Ghost {
                at: [*late, *early],
                share,
                foci: near.map(|n| n.foci(distance)).unwrap_or_default(),
                bright,
                walk,
            });
        }
    }
    out.sort_by(|a, b| b.share.total_cmp(&a.share));
    out
}
