// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::zones::{plies_from_zones, steps, steps_in, Ending, ZonePly};
use crate::Stack;

fn read(text: &str) -> Stack {
    Stack::read(text, 0).unwrap()
}

/// Every zone finds its laminate again.
fn holds(plies: &[ZonePly], zones: &[Stack]) {
    for (n, zone) in zones.iter().enumerate() {
        let there = plies.iter().filter(|p| p.zones.contains(&n));
        let own = Stack::new(there.map(|p| p.layer).collect());
        assert_eq!(&own, zone, "zone {n}");
    }
}

#[test]
fn thin_zones_share_the_plies_of_the_thick_one() {
    let zones = ["[45/-45/0_2/90]s", "[45/-45/0/90]s", "[45/-45/90]s"].map(read);
    let plies = plies_from_zones(&zones);
    holds(&plies, &zones);
    assert_eq!(plies.len(), 10);
    // The outer plies run through everything.
    assert_eq!(plies[0].zones, [0, 1, 2]);
    assert_eq!(plies[9].zones, [0, 1, 2]);
}

#[test]
fn zones_that_do_not_fit_into_each_other_need_more_plies() {
    let zones = ["[0/90/0]", "[45/0/-45]", "[90/45]"].map(read);
    let plies = plies_from_zones(&zones);
    holds(&plies, &zones);
    assert!(plies.len() <= 6, "{plies:?}");
    assert!(plies_from_zones(&[]).is_empty());
}

#[test]
fn plies_end_from_the_middle_outwards() {
    let zones = ["[45/-45/0_2/90]s", "[45/-45]s"].map(read);
    let plies = plies_from_zones(&zones);
    let pairs = steps(&plies, 0, 1, true);
    let expected = [None, None, Some(2), Some(1), Some(0)];
    assert_eq!(pairs[..5], expected);
    let upper: Vec<_> = pairs[5..].iter().rev().copied().collect();
    assert_eq!(upper, expected);
    let single = steps(&plies, 0, 1, false);
    let mut own: Vec<usize> = single.into_iter().flatten().collect();
    own.sort_unstable();
    assert_eq!(own, [0, 1, 2, 3, 4, 5]);
    assert!(steps(&plies, 1, 0, true).iter().all(Option::is_none));
}

#[test]
fn plies_end_from_the_outside_or_in_turn() {
    // Below 90 and 0 end, above 0 and 90: numbers 2, 3 and 4, 5.
    let zones = ["[45/-45/0/90]s", "[45/-45]s"].map(read);
    let plies = plies_from_zones(&zones);
    let of = |order, paired| steps_in(&plies, 0, 1, order, paired)[2..6].to_vec();
    let outer = [Some(0), Some(1), Some(1), Some(0)];
    assert_eq!(of(Ending::Outer, true), outer);
    // The 90 below, the 0 on top, the 0 below, the 90 above.
    let turn = [Some(2), Some(0), Some(3), Some(1)];
    assert_eq!(of(Ending::Alternating, false), turn);
    let two = [Some(1), Some(0), Some(1), Some(0)];
    assert_eq!(of(Ending::Alternating, true), two);
}
