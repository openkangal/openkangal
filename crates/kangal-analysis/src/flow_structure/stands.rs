// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a part stands that a steady flow holds against its weight and a spring
//! (docs/design/flow-structure.md, "Where a valve stands").

use super::moving::{poses, room_of, Mover, MovingWalls, Way};
use super::pushed::{Loose, Push};
use super::Moves;
use crate::flow::moved::MovedRoom;
use crate::flow::wet_skin::{lacks, refused as skin_missing};
use crate::flow::FlowOutcome;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_flow::Flow;

/// Places looked at first, from one stop to the other.
const PLACES: usize = 5;
/// The place is known to this part of the way between the stops.
const NEAR: f64 = 1e-3;
const TRIES: usize = 20;

/// A place looked at: how far, mm or rad, and what is left of all that pushes there, N or N m.
pub type Looked = [f64; 2];

/// Where a part stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Stand {
    pub far: f64,
    /// With what a stop holds it, N or N m; 0 between the stops.
    pub held: f64,
    /// By rising place.
    pub looked: Vec<Looked>,
    /// Other places where nothing is left: the part may stand in several.
    pub others: usize,
}

pub struct Stood {
    /// The flow while it stands there.
    pub flow: FlowOutcome,
    pub displacement: Vec<DVec3>,
    pub stand: Stand,
}

/// Finds where `left` goes from above 0 to below it on the way from `low` to `high`: a part
/// pushed off that place comes back. Of several the first is taken.
pub(super) fn balance(
    [low, high]: [f64; 2],
    left: &mut dyn FnMut(f64) -> Result<f64, AnalysisError>,
) -> Result<Stand, AnalysisError> {
    let mut looked: Vec<Looked> = Vec::with_capacity(PLACES + TRIES);
    for k in 0..PLACES {
        let far = low + (high - low) * k as f64 / (PLACES - 1) as f64;
        looked.push([far, left(far)?]);
    }
    let falls = |w: &&[Looked]| w[0][1] > 0.0 && w[1][1] <= 0.0;
    let count = looked.windows(2).filter(falls).count();
    let Some([mut a, mut b]) = (looked.windows(2)).find(falls).map(|w| [w[0], w[1]]) else {
        // It is pushed to one of the stops.
        let at = match looked[PLACES - 1][1] > 0.0 {
            true => looked[PLACES - 1],
            false => looked[0],
        };
        return Ok(Stand {
            far: at[0],
            held: at[1].abs(),
            looked,
            others: 0,
        });
    };
    // By the line between two places on either side; the one that stays twice counts half.
    let (mut fa, mut fb) = (a[1], b[1]);
    let mut side = 0;
    let mut best = b;
    for _ in 0..TRIES {
        if b[1] == 0.0 || (b[0] - a[0]).abs() <= NEAR * (high - low) {
            break;
        }
        let far = a[0] + (b[0] - a[0]) * fa / (fa - fb);
        let now = [far, left(far)?];
        looked.push(now);
        let moved = (far - best[0]).abs();
        best = now;
        if now[1] > 0.0 {
            (a, fa) = (now, now[1]);
            fb *= if side == 1 { 0.5 } else { 1.0 };
            side = 1;
        } else {
            (b, fb) = (now, now[1]);
            fa *= if side == -1 { 0.5 } else { 1.0 };
            side = -1;
        }
        if moved <= NEAR * (high - low) {
            break;
        }
    }
    looked.sort_by(|a, b| a[0].total_cmp(&b[0]));
    Ok(Stand {
        far: best[0],
        held: 0.0,
        looked,
        others: count - 1,
    })
}

/// What is left of all that pushes the part `far` from where it is drawn, and the flow there.
fn look(
    case: &MovingWalls,
    mover: &Mover,
    loose: &Loose,
    (room, far): (&mut MovedRoom, f64),
    watch: &mut Watch,
) -> Result<(f64, Flow), AnalysisError> {
    let pose = loose.at(far);
    room.pose(&poses(case, 0.0, &[Some(pose)]), watch)?;
    // The cells are others each time, so every flow begins anew.
    let flow = room.steady(None, watch)?;
    let own = |p| room.whose(p).is_some_and(|b| mover.bodies.contains(&b));
    let push = flow.force(own, loose.about(&pose));
    let push = Push {
        force: push.total(),
        moment: push.moment,
    };
    Ok((loose.left(far, &push), flow))
}

/// The place of the one part the flow moves; its stops are the ends of the search.
pub fn stands(case: &MovingWalls, watch: &mut Watch) -> Result<Stood, AnalysisError> {
    let refused = |why: &str| AnalysisError::Condition(why.into());
    let [mover] = &case.movers[..] else {
        return Err(refused(
            "in a steady flow one part can look for its place: follow the flow over time for more",
        ));
    };
    let Way::Pushed(own) = &mover.course else {
        return Err(refused(
            "a part moves in it: the flow has to be followed over time",
        ));
    };
    let ([Some(low), Some(high)], false) = (own.stops, mover.moves == Moves::Freely) else {
        return Err(refused(
            "in a steady flow a part looks for its place between two stops, along or about one \
             line: type both stops, or follow the flow over time",
        ));
    };
    if low >= high {
        return Err(refused(
            "the lower stop of a part has to be below the upper",
        ));
    }
    let mut room = room_of(case, watch)?;
    let loose = Loose::new(own, mover.moves, 1.0);
    let mut last = None;
    let stand = balance([low, high], &mut |far| {
        let (left, flow) = look(case, mover, &loose, (&mut room, far), watch)?;
        last = Some((far, flow));
        Ok(left)
    })?;
    let flow = match last {
        Some((far, flow)) if far == stand.far => flow,
        _ => look(case, mover, &loose, (&mut room, stand.far), watch)?.1,
    };
    // Only where it stands: at its stops it may touch.
    if room.shut() == 0 {
        let missing = room.missing(&room.wet_skin(&mover.bodies), &mover.bodies);
        if lacks(missing) {
            return Err(skin_missing(missing, room.cell()));
        }
    }
    let mut out = room.outcome(&flow);
    out.skins = room.drawn().clone();
    let moved = room.skins().nodes.iter().zip(&room.drawn().nodes);
    Ok(Stood {
        displacement: moved.map(|(a, b)| *a - *b).collect(),
        flow: out,
        stand,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A disc in a bore that widens, held up by the stream: 0.5 N of weight are 707.4 Pa on its
    /// 30 mm, whatever passes; so 0.2 l/s of water need 274.93 mm² beside it with 0.611 for the
    /// narrowing, which is a bore of 35.356 mm.
    #[test]
    fn a_disc_stands_where_its_ring_is_wide_enough() {
        let disc = std::f64::consts::FRAC_PI_4 * 30.0 * 30.0;
        let bore = |far: f64| 30.5 + 0.1 * far;
        let mut calls = 0;
        let mut left = |far: f64| {
            calls += 1;
            let ring = (std::f64::consts::FRAC_PI_4 * bore(far).powi(2) - disc) * 1e-6;
            let speed = 2e-4 / (0.611 * ring);
            Ok(0.5 * 998.2 * speed * speed * disc * 1e-6 - 0.5)
        };
        let s = balance([1.0, 100.0], &mut left).unwrap();
        assert!((bore(s.far) - 35.356).abs() < 0.02, "{s:?}");
        assert!(calls <= PLACES + TRIES && s.held == 0.0 && s.others == 0);
        assert!(s.looked.windows(2).all(|w| w[0][0] <= w[1][0]));
    }

    #[test]
    fn a_part_pushed_too_hard_stands_on_its_stop() {
        let s = balance([0.0, 5.0], &mut |far| Ok(10.0 - far)).unwrap();
        assert_eq!((s.far, s.held), (5.0, 5.0));
        let s = balance([0.0, 5.0], &mut |_| Ok(-3.0)).unwrap();
        assert_eq!((s.far, s.held), (0.0, 3.0));
    }
}
