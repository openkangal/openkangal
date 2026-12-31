// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a run is held: as few holders as will do, none farther from the next
//! than was typed, measured along the middle of the run, and the first and
//! the last within half of that from its ends. They stand on straight pieces,
//! clear of elbows, flanges and what else is put in.
//!
//! Each one is put as far on as it may go; that takes the fewest. The spacing
//! is then made as small as the same number allows, so that they stand evenly.

use super::walk::{End, Run, Spot, Walked};

/// Between a holder and what it has to be clear of, mm. A piece too short for
/// it is held in its middle.
pub const CLEAR: f64 = 50.0;
/// More of them are a slip of the hand.
const MOST: usize = 10_000;
/// Room for rounding, mm.
const ROOM: f64 = 1e-6;

/// A place for a holder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Holder {
    pub spot: Spot,
    /// From the first point of the run along its middle.
    pub along: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Held {
    pub holders: Vec<Holder>,
    /// The widest place without a holder where it is wider than was asked,
    /// and where that begins: an elbow or a valve is longer than the spacing.
    pub wide: Option<(f64, Spot)>,
}

/// A straight piece that can be held: from and to along the middle, and what
/// has to be added for the place on its leg.
#[derive(Clone, Copy, Debug)]
struct Free {
    leg: usize,
    from: f64,
    to: f64,
    on_leg: f64,
}

/// `None`: the spacing is no length, or it takes too many.
pub fn holders(run: &Run, walked: &Walked, spacing: f64) -> Option<Held> {
    if !(spacing.is_finite() && spacing > 0.0 && walked.middle / spacing < MOST as f64) {
        return None;
    }
    let free = free(run, walked);
    let (mut places, wide) = placed(&free, walked.middle, spacing);
    if wide.is_none() {
        let (mut low, mut high) = (0.0, spacing);
        for _ in 0..60 {
            let middle = 0.5 * (low + high);
            let enough = walked.middle / middle < 4.0 * MOST as f64;
            let tried = enough.then(|| placed(&free, walked.middle, middle));
            match tried.filter(|t| t.1.is_none() && t.0.len() == places.len()) {
                Some((better, _)) => (places, high) = (better, middle),
                None => low = middle,
            }
        }
    }
    let spot = |along: f64| {
        let own = free.iter().rev().find(|f| f.from <= along + ROOM);
        own.or(free.first()).map(|f| Spot {
            leg: f.leg,
            at: along + f.on_leg,
        })
    };
    let holders = places.iter().filter_map(|along| {
        Some(Holder {
            spot: spot(*along)?,
            along: *along,
        })
    });
    let start = Spot { leg: 0, at: 0.0 };
    Some(Held {
        holders: holders.collect(),
        wide: wide.map(|(gap, from)| (gap, spot(from).unwrap_or(start))),
    })
}

/// The straight pieces, less what holders have to be clear of.
fn free(run: &Run, walked: &Walked) -> Vec<Free> {
    let mut out = Vec::new();
    let legs = run.points.windows(2).map(|w| w[0].distance(w[1]));
    let count = run.points.len().saturating_sub(1);
    // Along the middle, less the place on the leg.
    let mut before = 0.0;
    let mut taken = 0.0;
    for (leg, length) in legs.enumerate() {
        let corner = walked.corners.get(leg);
        let next = corner.map_or(0.0, |c| c.takes);
        let on_leg = taken - before;
        let flange = |k: usize, here: bool| match here && run.ends[k] == End::Flanged {
            true => run.flange,
            false => 0.0,
        };
        // Free from one end of what stands there to the next.
        let mut from = taken + flange(0, leg == 0);
        let to = length - next - flange(1, leg + 1 == count);
        let mut items: Vec<[f64; 2]> = (run.items.iter())
            .filter(|i| i.leg == leg)
            .map(|i| {
                let beside = if i.flanged { run.flange } else { 0.0 };
                [i.at - beside, i.at + i.length + beside]
            })
            .collect();
        items.sort_by(|a, b| a[0].total_cmp(&b[0]));
        items.push([to, to]);
        for [a, b] in items {
            if a > from + ROOM {
                let clear = CLEAR.min(0.5 * (a - from));
                out.push(Free {
                    leg,
                    from: from + clear - on_leg,
                    to: a - clear - on_leg,
                    on_leg,
                });
            }
            from = f64::max(from, b);
        }
        before += length - taken - next;
        if let Some(c) = corner {
            before += run.radius * c.turn;
        }
        taken = next;
    }
    out
}

/// The places along the middle, each as far on as `spacing` lets it, and the
/// widest gap that is wider, with the place it begins at.
fn placed(free: &[Free], whole: f64, spacing: f64) -> (Vec<f64>, Option<(f64, f64)>) {
    let mut out: Vec<f64> = Vec::new();
    let mut wide: Option<(f64, f64)> = None;
    let mut too_wide = |gap: f64, from: f64| {
        if wide.is_none_or(|w| gap > w.0) {
            wide = Some((gap, from));
        }
    };
    let (mut last, mut reach) = (0.0, 0.5 * spacing);
    while out.is_empty() || whole - last > 0.5 * spacing + ROOM {
        let far = last + reach;
        // Behind the last one; the first may stand at the very beginning.
        let least = if out.is_empty() { -ROOM } else { last + ROOM };
        let behind = || free.iter().filter(|f| f.to > least);
        let within = behind().rfind(|f| f.from <= far + ROOM);
        let at = match within {
            Some(f) => f.to.min(far).max(f.from),
            None => match behind().next() {
                Some(f) => {
                    too_wide(f.from - last, last);
                    f.from
                }
                None => {
                    too_wide(whole - last, last);
                    break;
                }
            },
        };
        if !out.is_empty() && at <= last + ROOM {
            too_wide(whole - last, last);
            break;
        }
        out.push(at);
        (last, reach) = (at, spacing);
    }
    (out, wide)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Item;
    use glam::DVec3;

    fn of(run: &Run, spacing: f64) -> Held {
        holders(run, &run.walk().unwrap(), spacing).unwrap()
    }

    fn near(got: f64, wanted: f64) {
        assert!((got - wanted).abs() < 1e-3, "{got} for {wanted}");
    }

    fn straight(length: f64) -> Run {
        Run {
            points: vec![DVec3::ZERO, DVec3::new(length, 0.0, 0.0)],
            ..Run::default()
        }
    }

    /// 10 m held every 3 m at most: four, 2.5 m apart, 1.25 m from the ends.
    #[test]
    fn a_straight_run_is_held_evenly() {
        let held = of(&straight(10_000.0), 3000.0);
        assert_eq!(held.wide, None);
        assert_eq!(held.holders.len(), 4);
        for (h, wanted) in held.holders.iter().zip([1250.0, 3750.0, 6250.0, 8750.0]) {
            near(h.along, wanted);
            near(h.spot.at, wanted);
        }
        // Exactly three spacings take three.
        assert_eq!(of(&straight(9000.0), 3000.0).holders.len(), 3);
        // Shorter than the spacing: one, that reaches both ends.
        let one = of(&straight(1000.0), 3000.0).holders;
        assert_eq!(one.len(), 1);
        near(one[0].along, 500.0);
    }

    /// Legs of 4 m and 3 m with an elbow of 400: the middle is 7000 - 800 +
    /// 200 pi long, the bend begins at 3600.
    #[test]
    fn none_stands_in_an_elbow() {
        let mut run = straight(4000.0);
        run.points.push(DVec3::new(4000.0, 3000.0, 0.0));
        run.radius = 400.0;
        let bend = 200.0 * std::f64::consts::PI;
        let whole = 6200.0 + bend;
        near(run.walk().unwrap().middle, whole);
        for spacing in [900.0, 1500.0, 2000.0, 5000.0] {
            let held = of(&run, spacing);
            assert_eq!(held.wide, None, "{spacing}");
            let all: Vec<f64> = held.holders.iter().map(|h| h.along).collect();
            assert!(all[0] <= 0.5 * spacing + 1e-3);
            assert!(whole - all[all.len() - 1] <= 0.5 * spacing + 1e-3);
            assert!(all.windows(2).all(|w| w[1] - w[0] <= spacing + 1e-3));
            for h in &held.holders {
                let clear = [3600.0 - CLEAR, 3600.0 + bend + CLEAR];
                assert!(h.along <= clear[0] + 1e-3 || h.along >= clear[1] - 1e-3);
                // The place on the second leg counts from its corner.
                let on_leg = match h.spot.leg {
                    0 => h.along,
                    _ => h.along - 3600.0 - bend + 400.0,
                };
                near(h.spot.at, on_leg);
            }
        }
        // The elbow with its room is longer than 700.
        let held = of(&run, 700.0);
        let (gap, _) = held.wide.unwrap();
        near(gap, bend + 2.0 * CLEAR);
    }

    #[test]
    fn a_valve_is_left_free() {
        let mut run = straight(3000.0);
        run.items.push(Item {
            leg: 0,
            at: 1400.0,
            length: 300.0,
            flanged: false,
        });
        let held = of(&run, 3000.0);
        // One would stand in the valve.
        assert_eq!(held.holders.len(), 2);
        let out = |a: f64| a <= 1350.0 + 1e-3 || a >= 1750.0 - 1e-3;
        assert!(held.holders.iter().all(|h| out(h.along)));
        let walked = run.walk().unwrap();
        assert_eq!(holders(&run, &walked, 0.0), None);
        assert_eq!(holders(&run, &walked, 1e-3), None);
    }
}
