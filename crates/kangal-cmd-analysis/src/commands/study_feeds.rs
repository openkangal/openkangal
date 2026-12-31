// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a study's dialog that link it to others
//! (docs/design/study-kinds.md, "Feeds"): for each result its kind can take
//! a list of the studies that give it, and below it which part of the
//! result goes in. A result that cannot be had from any study makes no row,
//! unless the study cannot do without.

use super::analysis_cases::text_row;
use crate::analysis::{
    Analysis, Feed, FeedChoice, Input, ItemId, Moment, Study, StudyKind, TEMPERATURE,
};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::command::{Field, FieldValue, ListRow};
use crate::units::Quantity;

const FACTOR: &str = "f_ana_feed_factor";
pub(super) const WHEN: &str = "f_ana_feed_when";
pub(super) const TIME: &str = "f_ana_feed_time";
pub(super) const FREE_AT: &str = "f_ana_free_at";
const BY_PLACE: &str = "f_ana_by_place";
/// The temperatures that go into a static case.
const STRAINS: &str = "f_ana_feed_temperature";
const BOTH_WAYS: &str = "f_ana_feed_both_ways";
pub(super) const WHENS: &[&str] = &["ana_when_last", "ana_when_time"];
/// °C at which a part is free of stress when nothing else is said.
pub(crate) const ROOM: f64 = 20.0;

/// One result the study can take.
struct Taken {
    feed: &'static Feed,
    /// The stiffness can be that of the temperature of the place.
    follows: bool,
    /// With its name, and whether its result has moments to choose from.
    from: Vec<(ItemId, String, bool)>,
    /// What goes in, of one of `from`.
    input: Option<Input>,
}

impl Taken {
    fn chosen(&self) -> Option<usize> {
        let id = self.input.as_ref()?.from;
        self.from.iter().position(|f| f.0 == id)
    }
}

/// The links of the study a dialog makes or changes.
#[derive(Default)]
pub(crate) struct Feeds(Vec<Taken>);

impl Feeds {
    /// For a study of `kind` on `mesh` (`None`: nothing says which yet), or
    /// for study `own`, with what goes into it now.
    pub(crate) fn of(
        a: &Analysis,
        kind: StudyKind,
        mesh: Option<ItemId>,
        own: Option<&Study>,
    ) -> Feeds {
        let circle = |s: &Study| own.is_some_and(|own| a.depends(s, own.id));
        let of = |feed: &'static Feed| Taken {
            feed,
            follows: feed.what == TEMPERATURE && kind.follows_the_place(),
            from: (a.studies.iter())
                .filter(|s| feed.fits(s, mesh.unwrap_or(s.mesh)) && !circle(s))
                .map(|s| (s.id, s.name.clone(), s.kind.about().over_time))
                .collect(),
            input: own.and_then(|s| s.input(feed.what).cloned()),
        };
        let feeds = kind.about().feeds.iter();
        Feeds(feeds.filter(|f| !f.adds_up).map(of).collect())
    }

    /// Takes result `what` of study `from`, if it can.
    pub(crate) fn take(&mut self, from: ItemId, what: &str) {
        let mut all = self.0.iter_mut();
        if let Some(t) = all.find(|t| t.feed.what == what) {
            if t.from.iter().any(|f| f.0 == from) {
                t.input = Some(t.feed.input(from));
            }
        }
    }

    /// These with what was chosen in `old`, as far as it is still there.
    pub(crate) fn keeping(mut self, old: &Feeds) -> Feeds {
        for (t, before) in self.0.iter_mut().zip(&old.0) {
            let there = |i: &&Input| t.from.iter().any(|f| f.0 == i.from);
            t.input = before.input.as_ref().filter(there).cloned();
        }
        self
    }

    /// The first study something is taken from.
    pub(crate) fn first(&self) -> Option<ItemId> {
        self.inputs().next().map(|i| i.from)
    }

    pub(crate) fn inputs(&self) -> impl Iterator<Item = &Input> {
        self.0.iter().filter_map(|t| t.input.as_ref())
    }

    pub(crate) fn push_rows(&self, out: &mut Vec<Field>) {
        let mut row = |key, value| out.push(Field { key, value });
        for t in &self.0 {
            if t.from.is_empty() && t.feed.needed.is_none() {
                continue;
            }
            row(
                t.feed.row,
                FieldValue::List {
                    rows: t.from.len() + 1,
                    selected: Some(t.chosen().map_or(0, |i| i + 1)),
                },
            );
            let Some(input) = &t.input else {
                continue;
            };
            if t.feed.choice == FeedChoice::Factor {
                row(FACTOR, FieldValue::Number(input.factor));
            }
            if t.feed.choice == FeedChoice::BothWays {
                row(BOTH_WAYS, FieldValue::Bool(input.both_ways));
            }
            let over_time = t.chosen().is_some_and(|i| t.from[i].2);
            if t.feed.choice == FeedChoice::Moment && over_time {
                let selected = usize::from(input.moment != Moment::Last);
                let options = WHENS;
                row(WHEN, FieldValue::Choice { options, selected });
                if let Moment::At(time) = input.moment {
                    row(TIME, FieldValue::Number(time));
                }
            }
            // Only where they strain the part.
            if t.feed.row == STRAINS {
                let celsius = input.free_at.unwrap_or(ROOM);
                row(FREE_AT, FieldValue::Number(celsius + ZERO_CELSIUS));
            }
            if t.follows {
                row(BY_PLACE, FieldValue::Bool(input.by_place));
            }
        }
    }

    /// The rows of list `key`; `nothing` is the first one. `None`: it is no
    /// list of these.
    pub(crate) fn list(&self, key: &str, nothing: &str) -> Option<Vec<ListRow>> {
        let t = self.0.iter().find(|t| t.feed.row == key)?;
        let names = t.from.iter().map(|f| f.1.clone());
        let all = std::iter::once(nothing.to_owned()).chain(names);
        Some(all.map(text_row).collect())
    }

    /// False when `key` is no list of these.
    pub(crate) fn select(&mut self, key: &str, row: Option<usize>) -> bool {
        let Some(t) = self.0.iter_mut().find(|t| t.feed.row == key) else {
            return false;
        };
        let from = row
            .and_then(|r| r.checked_sub(1))
            .and_then(|r| t.from.get(r));
        if from.map(|f| f.0) != t.input.as_ref().map(|i| i.from) {
            t.input = from.map(|f| t.feed.input(f.0));
        }
        true
    }

    pub(crate) fn set(&mut self, key: &str, value: &FieldValue) {
        if let (BY_PLACE, FieldValue::Bool(on)) = (key, value) {
            let own = self.0.iter_mut().filter(|t| t.follows);
            let inputs = own.filter_map(|t| t.input.as_mut());
            inputs.for_each(|i| i.by_place = *on);
            return;
        }
        let choice = match key {
            FACTOR => FeedChoice::Factor,
            BOTH_WAYS => FeedChoice::BothWays,
            _ => FeedChoice::Moment,
        };
        let taken = self.0.iter_mut().filter(|t| t.feed.choice == choice);
        let mut inputs = taken.filter_map(|t| t.input.as_mut());
        let number = match value {
            FieldValue::Number(v) if v.is_finite() => Some(*v),
            _ => None,
        };
        match (key, number, value) {
            (FACTOR, Some(v), _) => {
                if let Some(i) = inputs.next() {
                    i.factor = v;
                }
            }
            (BOTH_WAYS, _, FieldValue::Bool(on)) => inputs.for_each(|i| i.both_ways = *on),
            (WHEN, _, FieldValue::Choice { selected, .. }) => {
                for i in inputs {
                    i.moment = match selected {
                        0 => Moment::Last,
                        _ => Moment::At(0.0),
                    };
                }
            }
            (TIME, Some(v), _) if v >= 0.0 => inputs.for_each(|i| i.moment = Moment::At(v)),
            (FREE_AT, Some(v), _) => {
                let celsius = v - ZERO_CELSIUS;
                for i in inputs.filter(|i| i.what == TEMPERATURE) {
                    i.free_at = (celsius != ROOM).then_some(celsius);
                }
            }
            _ => {}
        }
    }
}

/// What the number of row `key` measures.
pub(crate) fn quantity_of(key: &str) -> Option<Quantity> {
    match key {
        TIME => Some(Quantity::Time),
        FREE_AT => Some(Quantity::Temperature),
        _ => None,
    }
}
