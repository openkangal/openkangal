// SPDX-License-Identifier: AGPL-3.0-or-later
//! A rough time and price for each way of making a part
//! (docs/design/manufacturability.md, "Time and cost"; docs/design/cost.md).
//!
//! It is there to compare designs and processes, not to send an offer: every
//! line names the values of the shop it rests on, and nothing else is in it.
//! An [`Estimate`] holds what is done and bought; what that costs is asked of
//! a shop ([`Estimate::priced`]), so another price or count needs no new look
//! at the part.

mod bar;
pub mod over;
mod priced;
mod stock;
mod tube;
mod ways;

pub use bar::{bar, Bar};
pub use priced::{Priced, Share};
pub use stock::Blank;
pub use tube::tube;
pub use ways::{clamping, machining, mill_rate, moulding, printing, sheet};

use crate::part::Part;
use crate::shop::{Limit, Shop};

/// What a line of an estimate is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Material,
    /// Clamping, programs, cleaning up: once for the batch or once a piece.
    Setup,
    Roughing,
    Turning,
    Finishing,
    Drilling,
    /// Cutting threads.
    Tapping,
    /// Holes with a close tolerance: reamed or bored after drilling.
    Fitting,
    /// Off a bar, a tube or a profile.
    Sawing,
    Loading,
    Printing,
    Cutting,
    Bending,
    /// The mould, spread over the pieces.
    Tool,
    Cycle,
    /// By hand, after the part is made.
    HandWork,
    Coating,
    /// The part is not made here.
    Bought,
}

impl Item {
    pub const fn key(self) -> &'static str {
        match self {
            Item::Material => "material",
            Item::Setup => "setup",
            Item::Roughing => "roughing",
            Item::Turning => "turning",
            Item::Finishing => "finishing",
            Item::Drilling => "drilling",
            Item::Tapping => "tapping",
            Item::Fitting => "fitting",
            Item::Sawing => "sawing",
            Item::Loading => "loading",
            Item::Printing => "printing",
            Item::Cutting => "cutting",
            Item::Bending => "bending",
            Item::Tool => "tool",
            Item::Cycle => "cycle",
            Item::HandWork => "hand",
            Item::Coating => "coating",
            Item::Bought => "bought",
        }
    }
}

/// What a line has to be paid for.
#[derive(Clone, Debug, PartialEq)]
pub enum Charge {
    /// The minutes of each piece, at an hourly rate.
    Each(Limit),
    /// The minutes once for the batch, at an hourly rate.
    Batch(Limit),
    /// The raw material of a piece with its waste.
    Stuff(Blank, Limit),
    /// So many things, paid once for the batch.
    Once(Vec<(f64, Limit)>),
    /// An area of each piece, m².
    Area(f64, Limit),
    /// The whole piece.
    Piece(Limit),
}

impl Charge {
    /// The prices it asks for.
    pub fn prices(&self) -> Vec<Limit> {
        match self {
            Charge::Each(l)
            | Charge::Batch(l)
            | Charge::Stuff(_, l)
            | Charge::Area(_, l)
            | Charge::Piece(l) => vec![*l],
            Charge::Once(all) => all.iter().map(|a| a.1).collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub item: Item,
    /// Of a piece, or of the whole batch ([`Charge::Batch`]).
    pub minutes: f64,
    pub charge: Charge,
    /// The values of the shop it rests on.
    pub from: Vec<Limit>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estimate {
    pub lines: Vec<Line>,
    /// In a batch.
    pub pieces: f64,
    /// What of the part is not in it, by name.
    pub without: Vec<String>,
}

/// What the shape does not show but takes time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fine {
    pub threads: usize,
    /// Holes with a tolerance closer than a drill keeps.
    pub fits: usize,
}

impl Estimate {
    fn new(shop: &Shop) -> Estimate {
        Estimate {
            lines: Vec::new(),
            pieces: shop.get(Limit::Pieces).max(1.0),
            without: Vec::new(),
        }
    }

    /// A part that is not made here but bought by the piece.
    pub fn bought(shop: &Shop) -> Estimate {
        let mut out = Estimate::new(shop);
        out.add(Item::Bought, Charge::Piece(Limit::PartPrice), &[]);
        out
    }

    /// The same work for another count.
    pub fn of_pieces(&self, pieces: f64) -> Estimate {
        Estimate {
            pieces: pieces.max(1.0),
            ..self.clone()
        }
    }

    /// The minutes `line` takes for one piece.
    pub fn minutes_of(&self, line: &Line) -> f64 {
        match line.charge {
            Charge::Batch(_) => line.minutes / self.pieces,
            _ => line.minutes,
        }
    }

    /// For one piece.
    pub fn minutes(&self) -> f64 {
        self.lines.iter().map(|l| self.minutes_of(l)).sum()
    }

    /// Every value it rests on, each once.
    pub fn assumptions(&self) -> Vec<Limit> {
        let mut out = Vec::new();
        let all = self.lines.iter().flat_map(|l| &l.from);
        for l in all.chain([&Limit::Pieces]) {
            if !out.contains(l) {
                out.push(*l);
            }
        }
        out
    }

    fn timed(&mut self, item: Item, minutes: f64, charge: Charge, from: &[Limit]) {
        let mut from = from.to_vec();
        from.extend(charge.prices());
        self.lines.push(Line {
            item,
            minutes,
            charge,
            from,
        });
    }

    fn add(&mut self, item: Item, charge: Charge, from: &[Limit]) {
        self.timed(item, 0.0, charge, from);
    }

    /// Threads and close holes, one after the other at the hourly `rate`.
    pub fn fine(&mut self, fine: Fine, shop: &Shop, rate: Limit) {
        let all = [
            (Item::Tapping, fine.threads, Limit::TapTime),
            (Item::Fitting, fine.fits, Limit::FitTime),
        ];
        for (item, count, time) in all.into_iter().filter(|a| a.1 > 0) {
            let minutes = count as f64 * shop.get(time) / 60.0;
            self.timed(item, minutes, Charge::Each(rate), &[time]);
        }
    }

    /// What is done after the part is made: work by hand, when the shop has
    /// any, and a coat on all of its skin.
    pub fn finish(&mut self, part: &Part, shop: &Shop, coated: bool) {
        let minutes = shop.get(Limit::HandTime);
        if minutes > 0.0 {
            let charge = Charge::Each(Limit::HandRate);
            self.timed(Item::HandWork, minutes, charge, &[Limit::HandTime]);
        }
        if coated {
            let area = part.mesh.area() * 1e-6;
            self.add(Item::Coating, Charge::Area(area, Limit::CoatPrice), &[]);
        }
    }
}
