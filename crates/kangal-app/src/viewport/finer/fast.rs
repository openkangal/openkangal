// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fast, the accuracy that draws the meshes of the update, for bodies whose
//! own meshes are too many to draw.

use super::{HashMap, BUDGET, HEAVY};
use kangal_core::view_settings::{Accuracy, Fineness, ViewSettings};

/// The triangles that may be drawn of own meshes, all together.
const OWN: usize = BUDGET / 2;

/// The settings the meshes for the screen follow, and the triangles up to
/// which a body is drawn with its own mesh; `None`: no body is.
///
/// Decision: the lightest bodies keep their own meshes, as many as fit and
/// none that is heavy by itself (it would be lit in one go), and
/// the others are drawn as with Automatic, which is finer than their own mesh
/// where one looks close and nowhere coarser than can be seen. The own
/// meshes of a jet engine are fourteen million triangles: to light them and
/// to hand them to the card stopped the window for twenty seconds.
pub(super) fn rule(
    settings: &ViewSettings,
    counts: impl Iterator<Item = usize>,
) -> (ViewSettings, Option<usize>) {
    let mut settings = settings.clone();
    if settings.fineness(1.0, None) != Fineness::Own {
        return (settings, None);
    }
    settings.accuracy = Accuracy::Automatic;
    (settings, Some(lightest(counts.collect())))
}

/// The most triangles a body may have to be among the lightest that have
/// [`OWN`] together.
fn lightest(mut counts: Vec<usize>) -> usize {
    counts.sort_unstable();
    let mut places: HashMap<usize, usize> = HashMap::new();
    for &c in &counts {
        *places.entry(c).or_default() += 1;
    }
    counts.dedup();
    let (mut all, mut most) = (0usize, 0);
    for c in counts {
        all = all.saturating_add(c.saturating_mul(places[&c]));
        if all > OWN {
            return most.min(HEAVY);
        }
        most = c;
    }
    HEAVY
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lightest_bodies_keep_their_own_meshes() {
        assert_eq!(lightest(vec![100, 50, 20]), HEAVY);
        // Thirty wheels among screws.
        let mut engine = vec![400_000; 30];
        engine.extend(vec![800; 200]);
        assert_eq!(lightest(engine), 800);
        // More screws than fit, all alike: none.
        assert_eq!(lightest(vec![2_000; 1_000]), 0);
        // One body alone that is heavy by itself.
        assert_eq!(lightest(vec![OWN]), HEAVY);
        assert_eq!(lightest(vec![OWN + 1]), 0);
    }
}
