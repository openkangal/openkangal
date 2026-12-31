// SPDX-License-Identifier: AGPL-3.0-or-later
//! Material from Test: measured curves at the left, the law through them in
//! the middle, the material it goes into at the right
//! (docs/design/material-tests.md).

mod dialog;
mod fitted;
mod rows;
mod store;
mod table;

use crate::material::{Family, Library, Shelf};
use fitted::Fitted;
use table::Measured;

/// The table a file is read into.
const FILE: &str = "f_mt_file";
const POINTS: &str = "f_mt_points";
const TESTS: &str = "f_mt_tests";

/// What is tested.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Metal,
    Rubber,
    Relaxation,
    Creep,
    Cycles,
}

impl Kind {
    const ALL: [Kind; 5] = [
        Kind::Metal,
        Kind::Rubber,
        Kind::Relaxation,
        Kind::Creep,
        Kind::Cycles,
    ];
    const KEYS: &'static [&'static str] = &[
        "mt_kind_metal",
        "mt_kind_rubber",
        "mt_kind_relaxation",
        "mt_kind_creep",
        "mt_kind_cycles",
    ];

    /// Is the first column a time?
    fn is_timed(self) -> bool {
        matches!(self, Kind::Relaxation | Kind::Creep)
    }

    /// Does one law come from several tests?
    fn takes_several(self) -> bool {
        matches!(self, Kind::Rubber | Kind::Relaxation | Kind::Creep)
    }
}

/// What the user chose and typed about the law.
#[derive(Clone, Debug, PartialEq)]
struct Wishes {
    metal: usize,
    rubber: usize,
    /// MPa; 0: from the curve.
    young: f64,
    /// The plastic strain up to which the formula is used.
    up_to: f64,
    /// MPa; 0: a thousand times the shear modulus.
    bulk: f64,
    /// kJ/mol; 0: from the curves.
    activation: f64,
}

impl Default for Wishes {
    fn default() -> Wishes {
        Wishes {
            metal: 0,
            rubber: 0,
            young: 0.0,
            up_to: 0.5,
            bulk: 0.0,
            activation: 0.0,
        }
    }
}

pub struct MaterialFromTest {
    kind: Kind,
    tests: Vec<Measured>,
    chosen: usize,
    /// The chosen point.
    row: Option<usize>,
    wishes: Wishes,
    fitted: Fitted,
    /// The materials that can take the law; the first row is a new one.
    places: Vec<(Shelf, String)>,
    into: usize,
    name: String,
    family: Family,
    source: String,
    library: Library,
}

impl MaterialFromTest {
    pub fn new(cx: &crate::command::Cx) -> MaterialFromTest {
        let library = cx.library.clone();
        let own = library.all().filter(|(s, _)| *s != Shelf::Builtin);
        let mut out = MaterialFromTest {
            kind: Kind::default(),
            tests: vec![Measured::new(1)],
            chosen: 0,
            row: None,
            wishes: Wishes::default(),
            fitted: Fitted::default(),
            places: own.map(|(s, m)| (s, m.name.clone())).collect(),
            into: 0,
            name: String::new(),
            family: Family::Metal,
            source: String::new(),
            library,
        };
        out.refit();
        out
    }

    fn test(&self) -> &Measured {
        &self.tests[self.chosen]
    }

    fn test_mut(&mut self) -> &mut Measured {
        &mut self.tests[self.chosen]
    }

    /// Changes the chosen test; the law follows.
    fn change<A>(&mut self, f: impl FnOnce(&mut Measured) -> A) -> A {
        let out = f(self.test_mut());
        self.refit();
        out
    }

    fn refit(&mut self) {
        // One test at a time where the law is that of one.
        let tests = match self.kind.takes_several() {
            true => &self.tests[..],
            false => std::slice::from_ref(&self.tests[self.chosen]),
        };
        self.fitted = fitted::fit(self.kind, tests, &self.wishes);
    }

    fn set_kind(&mut self, kind: Kind) {
        self.kind = kind;
        self.family = match kind {
            Kind::Metal | Kind::Creep | Kind::Cycles => Family::Metal,
            Kind::Rubber => Family::Other,
            Kind::Relaxation => Family::Plastic,
        };
        self.refit();
    }

    fn add_test(&mut self) {
        // The next one is written down like the last.
        let mut next = Measured::new(self.tests.len() + 1);
        next.how = self.test().how;
        next.time = self.test().time;
        next.celsius = self.test().celsius;
        self.tests.push(next);
        self.chosen = self.tests.len() - 1;
        self.row = None;
        self.refit();
    }

    fn drop_test(&mut self) {
        if self.tests.len() > 1 {
            self.tests.remove(self.chosen);
            self.chosen = self.chosen.min(self.tests.len() - 1);
        }
        self.row = None;
        self.refit();
    }
}
