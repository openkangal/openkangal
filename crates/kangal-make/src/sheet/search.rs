// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cheapest order of the bends of a sheet (docs/design/sheet-order.md, "Order
//! of bends"). Whether a stroke can follow others is asked of the press
//! ([`super::press`]); it depends on which are made, not on their order, so it is
//! asked once for each such set.

use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

/// The most strokes that are put in order.
pub const MOST: usize = 64;
/// So many looks at a stroke under a punch before the search gives up. From
/// half of them on it goes for any order, not for the cheapest.
const LOOKS: usize = 3000;
/// Lengths below this are none, mm.
const NONE: f64 = 1e-6;

/// What a change between two strokes costs. There is no source for these.
const TURNED_OVER: u32 = 3;
const TURNED_ROUND: u32 = 1;
const OTHER_TOOL: u32 = 5;

/// Bends made together, as the press sees them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub up: bool,
    pub radius: f64,
    /// Along the bend in the flat, radians in 0..pi.
    pub heading: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// The strokes, each with its punch.
    pub order: Vec<(usize, usize)>,
    /// None is cheaper.
    pub is_least: bool,
    pub cost: u32,
}

/// Why the search ended without an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Halt {
    /// Too many strokes or orders.
    Many,
    Stopped,
    /// The records of the sheet do not hang together.
    Apart,
}

/// A way to a set of strokes.
struct Way {
    made: u64,
    /// The stroke made last and its punch.
    last: Option<(usize, usize)>,
    cost: u32,
    before: Option<usize>,
}

fn change(strokes: &[Stroke], from: (usize, usize), to: (usize, usize)) -> u32 {
    let (a, b) = (&strokes[from.0], &strokes[to.0]);
    let mut out = 0;
    if a.up != b.up {
        out += TURNED_OVER;
    }
    if from.1 != to.1 || (a.radius - b.radius).abs() > NONE {
        out += OTHER_TOOL;
    }
    if (a.heading - b.heading).sin().abs() > 1e-6 {
        out += TURNED_ROUND;
    }
    out
}

/// The way to go on with is the greatest of these.
fn rank(way: &Way, place: usize, any: bool) -> [i64; 3] {
    let deep = i64::from(way.made.count_ones());
    let cost = -i64::from(way.cost);
    let place = -(place as i64);
    match any {
        true => [deep, cost, place],
        false => [cost, deep, place],
    }
}

/// The cheapest order of `strokes`; among equals those named first in `first`
/// come first. `can`: the punches, of `punches`, that make a stroke after those
/// of a set. `None`: there is no order.
pub fn cheapest(
    strokes: &[Stroke],
    first: &[usize],
    punches: usize,
    can: &mut dyn FnMut(u64, usize) -> Result<Vec<usize>, Halt>,
) -> Result<Option<Found>, Halt> {
    let n = strokes.len();
    if n > MOST {
        return Err(Halt::Many);
    }
    let whole = match n {
        0 => 0,
        n => u64::MAX >> (MOST - n),
    };
    let mut ways = vec![Way {
        made: 0,
        last: None,
        cost: 0,
        before: None,
    }];
    let mut open = BinaryHeap::from([(rank(&ways[0], 0, false), 0)]);
    let mut done = BTreeSet::new();
    let mut asked: BTreeMap<(u64, usize), Vec<usize>> = BTreeMap::new();
    let (mut looks, mut any) = (0, false);
    while let Some((_, at)) = open.pop() {
        let (made, last, cost) = (ways[at].made, ways[at].last, ways[at].cost);
        if made == whole {
            let mut order = Vec::with_capacity(n);
            let mut now = Some(at);
            while let Some(k) = now {
                order.extend(ways[k].last);
                now = ways[k].before;
            }
            order.reverse();
            return Ok(Some(Found {
                order,
                is_least: !any,
                cost,
            }));
        }
        if !done.insert((made, last)) {
            continue;
        }
        for i in first.iter().copied().filter(|i| made >> i & 1 == 0) {
            let fits = match asked.get(&(made, i)) {
                Some(fits) => fits.clone(),
                None => {
                    if kangal_kernel::interrupt::stopped() {
                        return Err(Halt::Stopped);
                    }
                    looks += punches;
                    if looks > LOOKS {
                        return Err(Halt::Many);
                    }
                    let fits = can(made, i)?;
                    asked.insert((made, i), fits.clone());
                    fits
                }
            };
            for punch in fits {
                let more = last.map_or(0, |l| change(strokes, l, (i, punch)));
                let way = Way {
                    made: made | 1 << i,
                    last: Some((i, punch)),
                    cost: cost + more,
                    before: Some(at),
                };
                open.push((rank(&way, ways.len(), any), ways.len()));
                ways.push(way);
            }
        }
        if !any && looks > LOOKS / 2 {
            any = true;
            let all: Vec<usize> = open.drain().map(|(_, k)| k).collect();
            open.extend(all.into_iter().map(|k| (rank(&ways[k], k, true), k)));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strokes(ups: &[bool]) -> Vec<Stroke> {
        let one = |up: &bool| Stroke {
            up: *up,
            radius: 1.0,
            heading: 0.0,
        };
        ups.iter().map(one).collect()
    }

    fn look(ups: &[bool], may: impl Fn(u64, usize) -> Vec<usize>) -> Result<Option<Found>, Halt> {
        let first: Vec<usize> = (0..ups.len()).collect();
        cheapest(&strokes(ups), &first, 1, &mut |made, i| Ok(may(made, i)))
    }

    #[test]
    fn the_sheet_is_turned_over_as_seldom_as_can_be() {
        let ups = [true, false, false, true];
        let free = look(&ups, |_, _| vec![0]).unwrap().unwrap();
        assert_eq!((free.cost, free.is_least), (TURNED_OVER, true));
        // 1 only after 0, 3 only after 1: over, and over again.
        let held = |made: u64, i: usize| match i {
            1 if made & 1 == 0 => Vec::new(),
            3 if made & 2 == 0 => Vec::new(),
            _ => vec![0],
        };
        let found = look(&ups, held).unwrap().unwrap();
        assert_eq!(found.cost, 2 * TURNED_OVER);
        let at = |i: usize| found.order.iter().position(|o| o.0 == i).unwrap();
        assert!(at(0) < at(1) && at(1) < at(3));
    }

    /// The second goes with both punches, the others with one each.
    #[test]
    fn a_punch_is_changed_as_seldom_as_can_be() {
        let fits = |_: u64, i: usize| [vec![0], vec![0, 1], vec![1]][i].clone();
        let found = look(&[true; 3], fits).unwrap().unwrap();
        assert_eq!(found.cost, OTHER_TOOL);
        assert_eq!(found.order.len(), 3);
    }

    #[test]
    fn what_has_no_order_and_what_is_too_much_are_told_apart() {
        let never = |_: u64, i: usize| if i == 1 { Vec::new() } else { vec![0] };
        assert_eq!(look(&[true; 3], never), Ok(None));
        assert_eq!(look(&[true; MOST + 1], |_, _| vec![0]), Err(Halt::Many));
        assert_eq!(look(&[true; 40], never), Err(Halt::Many));
        // Many, but any order goes.
        assert!(look(&[true; 40], |_, _| vec![0]).unwrap().is_some());
        assert!(look(&[], |_, _| vec![0]).unwrap().unwrap().order.is_empty());
    }
}
