// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ways of making a part, and the five checks they belong to.

use kangal_make::machining::Machine;
use kangal_make::shop::{Area, Moulding, Printing};
use kangal_make::Limit;

/// A check of the drawer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Process {
    Machining,
    Printing,
    Sheet,
    Moulding,
    Tube,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Milled(Machine),
    Printed(Printing),
    Folded,
    Moulded(Moulding),
    Bent,
}

/// What a costing says of a part that is not made here (docs/design/cost.md).
pub const BOUGHT: &str = "bought";

/// Every way by its key, and [`BOUGHT`] among them; the text keys of their
/// names in the same order. A new one goes to the end: scripts choose a way by
/// its place.
pub const KEYS: [&str; 11] = [
    "mill", "tilt", "lathe", "filament", "resin", "powder", "sheet", "plastic", "casting", BOUGHT,
    "tube",
];
pub const NAMES: &[&str] = &[
    "make_way_mill",
    "make_way_tilt",
    "make_way_lathe",
    "make_way_filament",
    "make_way_resin",
    "make_way_powder",
    "make_way_sheet",
    "make_way_plastic",
    "make_way_casting",
    "make_way_bought",
    "make_way_tube",
];

impl Way {
    /// The way of a key; none for one that is no way of making.
    pub fn of_key(key: &str) -> Option<Way> {
        let all = Process::ALL.iter().flat_map(|p| p.ways());
        let mut keyed = KEYS.iter().filter(|k| **k != BOUGHT).zip(all);
        keyed.find(|(k, _)| **k == key).map(|(_, way)| *way)
    }
}

impl Process {
    pub const ALL: [Process; 5] = [
        Process::Machining,
        Process::Printing,
        Process::Sheet,
        Process::Moulding,
        Process::Tube,
    ];

    /// Its command.
    pub const fn command(self) -> &'static str {
        match self {
            Process::Machining => "make_machining",
            Process::Printing => "make_printing",
            Process::Sheet => "make_sheet",
            Process::Moulding => "make_moulding",
            Process::Tube => "make_tube",
        }
    }

    pub const fn ways(self) -> &'static [Way] {
        match self {
            Process::Machining => &[
                Way::Milled(Machine::ThreeAxes),
                Way::Milled(Machine::Tilting),
                Way::Milled(Machine::Lathe),
            ],
            Process::Printing => &[
                Way::Printed(Printing::Filament),
                Way::Printed(Printing::Resin),
                Way::Printed(Printing::Powder),
            ],
            Process::Sheet => &[Way::Folded],
            Process::Moulding => &[
                Way::Moulded(Moulding::Plastic),
                Way::Moulded(Moulding::Metal),
            ],
            Process::Tube => &[Way::Bent],
        }
    }

    /// The text keys of its ways, in their order.
    pub const fn names(self) -> &'static [&'static str] {
        match self {
            Process::Machining => &["make_way_mill", "make_way_tilt", "make_way_lathe"],
            Process::Printing => &["make_way_filament", "make_way_resin", "make_way_powder"],
            Process::Sheet => &["make_way_sheet"],
            Process::Moulding => &["make_way_plastic", "make_way_casting"],
            Process::Tube => &["make_way_tube"],
        }
    }

    /// The headings of the shop's table it reads.
    pub const fn areas(self) -> &'static [Area] {
        match self {
            Process::Machining => &[Area::Machining, Area::Turning, Area::Finishing, Area::Batch],
            Process::Printing => &[
                Area::Filament,
                Area::Resin,
                Area::Powder,
                Area::Finishing,
                Area::Batch,
            ],
            Process::Sheet => &[Area::Sheet, Area::Finishing, Area::Batch],
            Process::Moulding => &[Area::Moulding, Area::Casting, Area::Finishing, Area::Batch],
            Process::Tube => &[Area::Tube, Area::Finishing, Area::Batch],
        }
    }

    /// The values of the shop that `way` of it reads.
    pub fn limits(self, way: Way) -> Vec<Limit> {
        let read = |area: Area| match (way, area) {
            (Way::Milled(m), Area::Turning) => m == Machine::Lathe,
            (Way::Printed(k), Area::Filament) => k == Printing::Filament,
            (Way::Printed(k), Area::Resin) => k == Printing::Resin,
            (Way::Printed(k), Area::Powder) => k == Printing::Powder,
            (Way::Moulded(k), Area::Moulding) => k == Moulding::Plastic,
            (Way::Moulded(k), Area::Casting) => k == Moulding::Metal,
            _ => self.areas().contains(&area),
        };
        let all = Limit::ALL.iter().copied();
        all.filter(|l| read(l.about().area)).collect()
    }
}
