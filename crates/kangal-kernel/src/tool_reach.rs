// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far the tools of a fillet or a chamfer reach past the faces beside
//! their edges (docs/design/fillet.md §2, docs/design/chamfer.md §2): deep
//! where there is room, for a clean cut through both faces. In a thin wall a
//! deep tool comes out on the other side, or crosses the tool of the edge
//! opposite; beside a slot it meets the far side; in a slender pin it passes
//! the axis. The same tool reaching less far does none of that, so a refusal
//! that may be due to the reach is followed by another try.

/// What a refusal says about trying again with tools that reach less far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The reach has no part in it.
    Final,
    /// The reach may be the reason.
    Reach,
    /// The reach may be the reason, and the refusal names the faces in the
    /// way: what the user is told when no reach fits.
    Named,
}

/// The first of `reaches`, the longest first, with which `attempt` succeeds.
/// Where none does: the first refusal that names the faces in the way, else
/// the first of all.
pub(crate) fn at_some_reach<T, E>(
    reaches: [f64; 3],
    attempt: impl Fn(f64) -> Result<T, E>,
    refusal: impl Fn(&E) -> Refusal,
) -> Result<T, E> {
    let [longest, shorter @ ..] = reaches;
    let mut why = match attempt(longest) {
        Err(e) if refusal(&e) != Refusal::Final => e,
        done => return done,
    };
    for reach in shorter {
        match attempt(reach) {
            Err(e) => match refusal(&e) {
                Refusal::Final => return Err(e),
                Refusal::Named if refusal(&why) != Refusal::Named => why = e,
                _ => {}
            },
            made => return made,
        }
    }
    Err(why)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(e: &&str) -> Refusal {
        match *e {
            "stopped" => Refusal::Final,
            "face 3" | "face 4" => Refusal::Named,
            _ => Refusal::Reach,
        }
    }

    fn tried(results: [Result<u8, &'static str>; 3]) -> Result<u8, &'static str> {
        at_some_reach([0.0, 1.0, 2.0], |k| results[k as usize], refusal)
    }

    #[test]
    fn the_longest_reach_that_fits_is_taken() {
        assert_eq!(tried([Ok(1), Ok(2), Ok(3)]), Ok(1));
        assert_eq!(tried([Err("missed"), Err("face 3"), Ok(3)]), Ok(3));
    }

    #[test]
    fn the_refusal_that_names_faces_is_told() {
        let all = [Err("missed"), Err("face 3"), Err("face 4")];
        assert_eq!(tried(all), Err("face 3"));
        assert_eq!(tried([Err("a"), Err("b"), Err("c")]), Err("a"));
    }

    #[test]
    fn a_stopped_operation_is_not_tried_again() {
        assert_eq!(tried([Err("stopped"), Ok(2), Ok(3)]), Err("stopped"));
        assert_eq!(tried([Err("a"), Err("stopped"), Ok(3)]), Err("stopped"));
    }
}
