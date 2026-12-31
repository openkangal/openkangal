// SPDX-License-Identifier: AGPL-3.0-or-later
//! A law of its own at an integration point of a body: its numbers stand in
//! the memory of the point, and its mean stress goes where the elements share
//! their change of volume. Design: `docs/design/nonlinear.md`, "A law of its
//! own".

use super::super::plastic::Memory;
use super::super::tensor::{deviator, M6, V6};
use super::{OwnLaw, PointFault, PointStep};

/// What the element takes over.
pub(in super::super) struct Embedded {
    /// Without its mean part where the change of volume is shared.
    pub stress: V6,
    /// Zero when it was not asked for.
    pub slope: M6,
    pub energy: f64,
    pub memory: Memory,
}

/// The answer to the whole strain `strain` of a point that remembers `before`,
/// after `seconds`, in an element of this size. `mean`: the mean stress it
/// shares with its neighbours, where it is known.
pub(in super::super) fn embedded(
    law: &OwnLaw,
    strain: &V6,
    before: &Memory,
    ([seconds, size], mean): ([f64; 2], Option<f64>),
    slope: bool,
) -> Result<Embedded, PointFault> {
    let about = law.about();
    let count = about.numbers.len();
    let step = PointStep {
        strain: *strain,
        before: before.strain,
        seconds,
        size,
        mean,
        slope,
    };
    let mut memory = *before;
    let kept = &before.branches.as_flattened()[..count];
    let keeps = &mut memory.branches.as_flattened_mut()[..count];
    let own = law.answer(&step, kept, keeps)?;
    let mut out = Embedded {
        stress: own.stress,
        slope: own.slope.unwrap_or([[0.0; 6]; 6]),
        energy: own.stored,
        memory,
    };
    if about.shares_volume {
        let swell = strain[0] + strain[1] + strain[2];
        out.stress = deviator(&out.stress);
        out.energy -= 0.5 * about.bulk * swell * swell;
        if slope {
            for row in &mut out.slope[..3] {
                row[..3].iter_mut().for_each(|v| *v -= about.bulk);
            }
        }
    }
    out.memory.strain = *strain;
    out.memory.at_once = out.stress;
    out.memory.gathered += own.flowed;
    out.memory.crept += own.crept;
    out.memory.work += own.lost;
    Ok(out)
}
