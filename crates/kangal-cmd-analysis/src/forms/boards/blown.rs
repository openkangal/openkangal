// SPDX-License-Identifier: AGPL-3.0-or-later
//! Board Vibration study: what a blow on the frame does to the parts, in
//! words and rows.

use super::shaking::{of_motions, text};
use crate::analysis::{FormValues, Settings, Weight};
use kangal_boards::plate::Swings;
use kangal_boards::shock::{Blow, Blown, FEW, ONCE};

pub(super) fn blow(s: &Settings) -> Blow {
    Blow {
        size: s.get("size"),
        long: s.get("lasts"),
    }
}

pub(super) fn values(names: &[&str], swings: &Swings, r: &Blown) -> FormValues {
    let used = |i: usize| r.parts[i].bow / r.parts[i].limit;
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by(|a, b| used(*b).total_cmp(&used(*a)));
    let row = |i: &usize| {
        let p = &r.parts[*i];
        let own = [p.bow, p.limit, used(*i)].map(Into::into);
        std::iter::once(text(names[*i])).chain(own).collect()
    };
    let rows = order.iter().map(row).collect();
    let mut out = of_motions(swings, &r.heights).table("struck", rows);
    let Some(&worst) = order.first() else {
        return out;
    };
    let (name, share) = (names[worst], used(worst));
    out = out.number("used", share);
    out = if share > 1.0 {
        let text = format!(
            "The blow bows the board {share:.1} times as far under {name} as its joints bear."
        );
        out.say(Weight::Critical, text)
    } else {
        let text = format!(
            "The joints bear up to {FEW} such blows: under {name} the board bows {:.0} % of what \
             they bear.",
            100.0 * share
        );
        out.say(Weight::Good, text)
    };
    let text = format!(
        "The limit, {ONCE} times that for shaking, comes from tests of parts with leads. For balls \
         and pads it is a guess: the strain of the board says more there."
    );
    out.say(Weight::Note, text)
}
