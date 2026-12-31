// SPDX-License-Identifier: AGPL-3.0-or-later
//! The standard parts used last, first in the list while nothing is searched
//! (docs/design/standard-parts.md section 5). They are kept with the
//! preferences of the person, not in documents.

use super::{Row, Shown, StandardChooser};
use crate::command::Cx;
use crate::options::table::PART;
use crate::options::{Options, Row as Preference, RowKind, RowValue};
use crate::standard_part::library::{self, Choice};

/// What was used when, as text; not on a page of the options.
pub static USED: Preference = Preference::new(
    "o_std_used",
    "standard_parts_used",
    &PART,
    "og_make",
    RowKind::Text,
)
.advanced()
.shown(|_| false);

pub const PREFERENCES: &[Preference] = &[USED];

/// A use counts half as much after so many days.
const HALF: f64 = 30.0;
/// So many are shown.
const MOST: usize = 12;
/// So many days of use are kept of each, and so many parts.
const DAYS: usize = 20;
const KEPT: usize = 100;

/// A part, by family, size and length, and the days it was used on.
#[derive(Clone, Debug, PartialEq)]
struct Use {
    part: Choice,
    /// Since 1970, the last one last.
    days: Vec<f64>,
}

impl Use {
    fn weight(&self, today: f64) -> f64 {
        let of = |day: &f64| 0.5f64.powf((today - day).max(0.0) / HALF);
        self.days.iter().map(of).sum()
    }
}

fn read(options: &Options) -> Vec<Use> {
    let RowValue::Text(text) = options.value(&USED) else {
        return Vec::new();
    };
    let kept: Vec<(Choice, Vec<f64>)> = serde_json::from_str(&text).unwrap_or_default();
    let uses = kept.into_iter().map(|(part, days)| Use { part, days });
    uses.collect()
}

fn in_order(all: &mut [Use], today: f64) {
    all.sort_by(|a, b| b.weight(today).total_cmp(&a.weight(today)));
}

fn today() -> f64 {
    crate::platform::now_secs().map_or(0.0, |s| s as f64 / 86_400.0)
}

/// What tells one part of the list from another.
fn part_of(choice: &Choice) -> Choice {
    Choice {
        length: choice.length,
        ..Choice::new(&choice.family, &choice.size)
    }
}

/// `choice` was put into a document.
pub fn remember_use(cx: &mut Cx, choice: &Choice) {
    let (mut all, today) = (read(&cx.options), today());
    let part = part_of(choice);
    match all.iter_mut().find(|u| u.part == part) {
        Some(known) => {
            known.days.push(today);
            let old = known.days.len().saturating_sub(DAYS);
            known.days.drain(..old);
        }
        None => all.push(Use {
            part,
            days: vec![today],
        }),
    }
    in_order(&mut all, today);
    all.truncate(KEPT);
    let kept: Vec<(&Choice, &Vec<f64>)> = all.iter().map(|u| (&u.part, &u.days)).collect();
    if let Ok(text) = serde_json::to_string(&kept) {
        // A locked or full preference file loses only the order of a list.
        let _ = cx.options.set(&USED, &RowValue::Text(text));
    }
}

impl StandardChooser {
    /// Lists those used last before the others.
    pub fn offer_used(&mut self, options: &Options) {
        let mut all = read(options);
        in_order(&mut all, today());
        let there = |c: &Choice| library::data(c).is_ok();
        let used: Vec<Choice> = (all.into_iter().map(|u| u.part))
            .filter(there)
            .take(MOST)
            .collect();
        if used == self.used {
            return;
        }
        self.used = used;
        if self.text.trim().is_empty() {
            self.list_group();
        }
    }

    pub(super) fn used_rows(&self) -> Vec<Row> {
        let group = |c: &Choice| library::catalogue::family(&c.family).map(|f| f.about().group);
        let shown = |c: &&Choice| match self.shown {
            Shown::All => true,
            Shown::Group(g) => group(c) == Some(g),
            Shown::Own => false,
        };
        let rows = self.used.iter().filter(shown);
        rows.cloned().map(Row::Standard).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Many uses a while ago against one yesterday: worked out by hand.
    #[test]
    fn what_is_used_often_and_lately_comes_first() {
        let of = |family: &str, size: &str, days: &[f64]| Use {
            part: Choice::new(family, size),
            days: days.to_vec(),
        };
        let mut all = vec![
            of(
                "socket_head_screw",
                "M8",
                &[10.0, 11.0, 12.0, 13.0, 14.0, 15.0],
            ),
            of("deep_groove_bearing", "6204", &[95.0]),
            of("socket_head_screw", "M6", &[99.0, 98.0, 60.0]),
        ];
        in_order(&mut all, 100.0);
        let sizes: Vec<&str> = all.iter().map(|u| u.part.size.as_str()).collect();
        assert_eq!(sizes, ["M6", "6204", "M8"]);
        for (u, wanted) in all.iter().zip([2.3289, 0.8909, 0.7952]) {
            assert!((u.weight(100.0) - wanted).abs() < 1e-4, "{u:?}");
        }
    }
}
