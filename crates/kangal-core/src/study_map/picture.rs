// SPDX-License-Identifier: AGPL-3.0-or-later
//! The small picture on the card of a finished study: its usual value in
//! colours, seen from the standard isometric view.

use crate::analysis::{ItemId, Shows};
use crate::analysis_fields::Fields;
use crate::analysis_state::current_fields;
use crate::interface::picture::raster;
use crate::session::Session;

/// Width and height in pixels.
pub const SIZE: [usize; 2] = [212, 104];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardPicture {
    /// Red, green, blue and opacity, row by row from the top.
    pub rgba: Vec<u8>,
}

/// From the smallest value to the largest.
const RAMP: [[f64; 3]; 5] = [
    [40.0, 70.0, 200.0],
    [40.0, 180.0, 220.0],
    [70.0, 200.0, 90.0],
    [240.0, 210.0, 60.0],
    [220.0, 60.0, 40.0],
];

/// The colour at `part` (0 to 1) of the ramp.
fn colour(part: f64) -> [f64; 3] {
    let last = (RAMP.len() - 1) as f64;
    let at = if part.is_finite() {
        part.clamp(0.0, 1.0)
    } else {
        0.0
    } * last;
    let from = (at as usize).min(RAMP.len() - 2);
    let rest = at - from as f64;
    std::array::from_fn(|i| RAMP[from][i] + rest * (RAMP[from + 1][i] - RAMP[from][i]))
}

/// `fields` with the values of what `shown` first lists and the last step
/// has; with `moved` the parts are where they are then. What has no value is
/// left out.
fn draw(
    fields: &Fields,
    shown: &[crate::analysis::Shown],
    step: usize,
    moved: bool,
) -> Option<CardPicture> {
    let step = fields.steps.get(step)?;
    let mut quantities = shown.iter().filter_map(|s| s.quantity());
    let values = quantities.find_map(|q| step.values(q))?;
    let (lo, hi) = (values.iter()).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    let skin = fields.skin_at(step);
    let place = |n: usize| match step.displacement.get(n).filter(|_| moved) {
        Some(d) => skin.nodes[n] + *d,
        None => skin.nodes[n],
    };
    let has = |t: &&[u32; 3]| t.iter().all(|n| values[*n as usize].is_finite());
    let drawn: Vec<&[u32; 3]> = skin.triangles.iter().filter(has).collect();
    let triangles = drawn.iter().map(|t| t.map(|n| place(n as usize)));
    let mut rgba = vec![0u8; SIZE[0] * SIZE[1] * 4];
    raster(triangles, SIZE, |pixel, triangle, weights, lit| {
        let own = drawn[triangle].map(|n| values[n as usize]);
        let value: f64 = own.iter().zip(weights).map(|(v, w)| v * w).sum();
        let part = if hi > lo {
            (value - lo) / (hi - lo)
        } else {
            0.0
        };
        let shade = 0.55 + 0.45 * lit;
        let to = &mut rgba[4 * pixel..4 * pixel + 4];
        for (to, c) in to.iter_mut().zip(colour(part)) {
            *to = (c * shade) as u8;
        }
        to[3] = 255;
    })?;
    Some(CardPicture { rgba })
}

impl Session {
    /// The picture of study `id`, while its results hold and are at hand.
    pub fn card_picture(&self, id: ItemId) -> Option<CardPicture> {
        let a = self.cx.doc.analysis()?;
        let study = a.study(id)?;
        let fields = current_fields(a, study, &self.cx.analysis)?;
        let kind = study.kind.about();
        // Of modes the first, of temperatures the last.
        let told = study.solution.as_ref().map(|s| s.values.telling_step());
        let last = fields.steps.len().saturating_sub(1);
        let step = match kind.over_time && kind.shows == Shows::Heat {
            true => last,
            false => told.unwrap_or(0).min(last),
        };
        let moved = kind.shows.is_true_size();
        draw(&fields, kind.gives.fields, step, moved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ramp_runs_from_blue_to_red() {
        assert_eq!(colour(0.0), RAMP[0]);
        assert_eq!(colour(1.0), RAMP[4]);
        assert_eq!(colour(0.5), RAMP[2]);
        assert_eq!(colour(f64::NAN), RAMP[0]);
    }
}
