// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines of equal height as they are drawn: every fifth one stronger, and their
//! numbers (docs/design/judge-skins.md). The lines come from
//! `kangal_kernel::judge::heights`.

use super::skin_check_read::{Found, Setup};
use super::surface_analysis::{BLUE, RED};
use crate::command::number_text;
use crate::surface_check::SurfaceCheck;
use glam::DVec3;
use kangal_kernel::judge::heights::{height_lines, HeightLine};
use std::collections::BTreeMap;

/// The line that stands out.
const FIFTH: i64 = 5;
/// Up to so many lines each has its number: with every fifth alone a flat skin
/// might show none. A number stands beside its line and does not break it: the
/// picture gives it a size on the screen, the gap would have one in the model.
const FEW: usize = 12;

pub(super) fn heights(x: &SurfaceCheck, setup: &Setup) -> Found {
    let up = setup.way.unwrap_or(DVec3::Z);
    let zero = setup.through.unwrap_or(DVec3::ZERO);
    let step = x.skin.spacing;
    let mut found = Found::default();
    // Numbers stand where their line reaches farthest to one side, so they climb
    // up one flank together.
    let side = up.any_orthonormal_vector();
    let mut places: BTreeMap<i64, DVec3> = BTreeMap::new();
    for shape in &setup.shapes {
        let lines = height_lines(&shape.solid, &shape.mesh.tris, (zero, up), step);
        let Ok(lines) = lines else {
            return Found::refused("err_sk_too_many_lines");
        };
        for HeightLine { number, runs } in &lines {
            let colour = if number % FIFTH == 0 { RED } else { BLUE };
            for run in runs {
                let pieces = run.windows(2).map(|w| ([w[0], w[1]], colour));
                found.overlay.coloured.extend(pieces);
                for p in run {
                    let best = places.entry(*number).or_insert(*p);
                    if p.dot(side) > best.dot(side) {
                        *best = *p;
                    }
                }
            }
        }
    }
    found.lines = places.len();
    let all = places.len() <= FEW;
    let named = places.iter().filter(|(n, _)| all || *n % FIFTH == 0);
    let label = |(n, p): (&i64, &DVec3)| (*p, number_text(*n as f64 * step, 3));
    found.overlay.labels.extend(named.map(label));
    found
}
