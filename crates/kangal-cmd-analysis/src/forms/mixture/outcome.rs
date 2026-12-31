// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a mixture gave, as numbers, tables and sentences.

use super::layers::{Wall, STRIP};
use super::refuse;
use crate::analysis::{FormCell, FormValues, Weight, MIXTURE};
use crate::forms::cell::outcome::{warmth_row, WARMTH};
use kangal_analysis::AnalysisError;
use kangal_matdata::Material as Data;
use kangal_mixture::{Cloth, Constants, FoundFibre, Inclusions, Lying, Stuff};

/// One line of the table.
pub(super) struct Mixed {
    name: &'static str,
    /// Of fibre, by volume.
    share: f64,
    stuff: Stuff,
    along: Constants,
}

impl Mixed {
    pub(super) fn new(
        name: &'static str,
        share: f64,
        stuff: Stuff,
    ) -> Result<Mixed, AnalysisError> {
        let along = stuff.constants();
        let along = along.ok_or_else(|| refuse("the mixture holds nothing in some direction"))?;
        Ok(Mixed {
            name,
            share,
            stuff,
            along,
        })
    }

    fn row(&self) -> Vec<FormCell> {
        let d = &self.along;
        let first = [100.0 * self.share, self.stuff.density];
        let all = first
            .iter()
            .chain(&d.young)
            .chain(&d.poisson)
            .chain(&d.shear);
        let mut out: Vec<FormCell> = all.map(|v| FormCell::from(*v)).collect();
        out.push(FormCell::from(self.name.to_owned()));
        out
    }

    /// 1e-6/K, then W/(m K), as far as known.
    fn warmth(&self) -> [Option<f64>; 6] {
        let (a, k) = (self.stuff.grows(), self.stuff.conductivity);
        let a = [0, 1, 2].map(|i| a.map(|a| 1e6 * a[i]));
        let k = [0, 1, 2].map(|i| k.map(|k| k[i]));
        [a[0], a[1], a[2], k[0], k[1], k[2]]
    }
}

pub(super) struct Found {
    lines: Vec<Mixed>,
    /// The line the numbers are of.
    pub(super) wanted: usize,
    pub(super) fibre_share: Option<f64>,
    pub(super) wall: Option<Wall>,
    pub(super) found: Option<FoundFibre>,
    said: Vec<(Weight, String)>,
}

/// Above this share of short fibres the formulas are too soft.
const CROWDED: f64 = 0.3;
/// A bow of the strip below this part of its length is no bow.
const FLAT: f64 = 1e-6;
/// A value of the fibre that moves by more than so many times the miss of a
/// test is told.
const LOOSE: f64 = 3.0;

impl Found {
    pub(super) fn of(lines: Vec<Mixed>) -> Found {
        Found {
            lines,
            wanted: 0,
            fibre_share: None,
            wall: None,
            found: None,
            said: Vec::new(),
        }
    }

    fn say(&mut self, weight: Weight, text: impl Into<String>) {
        self.said.push((weight, text.into()));
    }

    pub(super) fn said_of_fibres(&mut self, own: &Inclusions, lying: &Lying) {
        if own.slender.is_finite() && own.share > CROWDED {
            self.say(
                Weight::Warning,
                format!(
                    "Short fibres fill {:.0} % of the volume: the formulas are meant for up to \
                     about 30 %, above that they come out too soft.",
                    100.0 * own.share
                ),
            );
        }
        if own.slender.is_finite() && own.slender > 1.0 {
            self.say(
                Weight::Note,
                format!(
                    "The fibres are taken as {:.0} times as long as thick. Moulding breaks them: \
                     take their length in the finished part, not in the granules.",
                    own.slender
                ),
            );
        }
        if *lying != Lying::ONE_WAY && *lying != Lying::EVERY_WAY {
            self.say(
                Weight::Note,
                "Between one way and every way the table of directions does not say all: the \
                 closure used lets the fibres lie a little too much one way, and the shear moduli \
                 are the least sure.",
            );
        }
        let e = self.lines[0].along.young;
        let most = e.into_iter().fold(0.0, kangal_field::larger);
        let least = e.into_iter().fold(f64::INFINITY, f64::min);
        if most > 1.1 * least {
            self.say(
                Weight::Note,
                format!(
                    "It is {:.1} times as stiff along its stiffest axis as along its softest: one \
                     stiffness for all directions is off by as much.",
                    most / least
                ),
            );
        }
        self.say_strength();
    }

    pub(super) fn said_of_cloth(&mut self, own: &Cloth) {
        if own.wave > 0.0 {
            self.say(
                Weight::Note,
                "The numbers are those of one layer whose threads wave freely. In a stack the \
                 neighbours hold the threads straighter: the truth lies between the two lines of \
                 the table.",
            );
        } else {
            self.say(
                Weight::Warning,
                "The threads are taken as straight, which is the stiffest a cloth can be: type how \
                 high they wave to see how much it loses.",
            );
        }
        if own.closed > 0.0 {
            self.say(
                Weight::Note,
                "X lies in the middle between warp and weft, not along the warp.",
            );
            if (own.warp - 0.5).abs() > 0.01 {
                self.say(
                    Weight::Warning,
                    "Warp and weft are not alike and no longer square to each other: a pull along X \
                     also shears this cloth, and the constants leave that out.",
                );
            }
        }
        self.say_strength();
    }

    pub(super) fn said_of_grains(&mut self, crystal: &Data) {
        let all = |i: usize| self.lines[i].along.young[0];
        let apart = 100.0 * (all(2) / all(0) - 1.0);
        self.say(
            Weight::Note,
            format!(
                "Many grains of {} that lie every way: the truth lies between the first and the \
                 last line, which are {apart:.1} % apart. A rolled or drawn metal has grains that \
                 lie one way more than another and is outside of this.",
                crystal.name
            ),
        );
        if crystal
            .expansion
            .as_ref()
            .is_some_and(|e| !e.alpha.is_same())
        {
            self.say(
                Weight::Warning,
                "The crystal grows differently along its axes: the expansion shown is that along \
                 its X axis.",
            );
        }
    }

    pub(super) fn said_of_tests(&mut self, own: &FoundFibre) {
        self.say(
            Weight::Good,
            format!(
                "The ply made of this fibre meets every test to {:.1e} of its value.",
                own.rest
            ),
        );
        let names = [
            "E along it",
            "E across it",
            "Poisson's ratio",
            "G along it",
            "G across it",
        ];
        let loose = names.into_iter().zip(own.moves);
        let loose: Vec<String> = loose
            .filter(|(_, m)| 100.0 * m > LOOSE)
            .map(|(name, m)| format!("{name} by {:.0} %", 100.0 * m))
            .collect();
        if !loose.is_empty() {
            self.say(
                Weight::Warning,
                format!(
                    "The tests say little about some values: one per cent off in a test moves {}. \
                     Do not trust them further than the tests.",
                    loose.join(", ")
                ),
            );
        }
    }

    fn say_strength(&mut self) {
        self.say(
            Weight::Note,
            "The fibres are taken as round and well bonded. Strength does not follow from any of \
             this: it needs tests.",
        );
        if self.lines[self.wanted].stuff.growth.is_none() {
            self.say(
                Weight::Note,
                "Its expansion is not told: that of the resin or of the fibre is not known.",
            );
        }
    }

    pub(super) fn values(&self) -> FormValues {
        let own = &self.lines[self.wanted];
        let rows = self.lines.iter().map(Mixed::row).collect();
        let mut out = FormValues::of(&MIXTURE).table("constants", rows);
        let d = &own.along;
        let moduli = ["young_x", "young_y", "young_z"].into_iter().zip(d.young);
        let shear = ["shear_yz", "shear_xz", "shear_xy"]
            .into_iter()
            .zip(d.shear);
        for (id, v) in moduli.chain(shear) {
            out = out.number(id, v);
        }
        if own.stuff.density > 0.0 {
            out = out.number("density", own.stuff.density);
        }
        if let Some(share) = self.fibre_share {
            out = out.number("share", 100.0 * share);
        }
        for (id, v) in WARMTH.into_iter().zip(own.warmth()) {
            if let Some(v) = v {
                out = out.number(id, v);
            }
        }
        let warmth: Vec<_> = self.lines.iter().map(|l| (l.share, l.warmth())).collect();
        if warmth.iter().any(|(_, w)| w.iter().any(Option::is_some)) {
            out = out.table("warmth", warmth.iter().map(warmth_row).collect());
        }
        if let Some(f) = &self.found {
            let names = ["E1, MPa", "E2, MPa", "Poisson 12", "G12, MPa", "G23, MPa"];
            let rows = names.into_iter().zip(f.fibre).zip(f.moves);
            let rows = rows.map(|((name, v), m)| {
                vec![
                    FormCell::from(name.to_owned()),
                    FormCell::from(v),
                    FormCell::from(100.0 * m),
                ]
            });
            out = out.table("fibre", rows.collect());
        }
        if let Some(w) = &self.wall {
            let [x, y] = w.bows();
            out = out.number("bow_x", x).number("bow_y", y);
            out = out.number("shrinks_x", -100.0 * w.strain[0]);
            out = out.number("shrinks_y", -100.0 * w.strain[1]);
            let (weight, text) = said_of_wall(w);
            out = out.say(weight, text);
        }
        for (weight, text) in &self.said {
            out = out.say(*weight, text.clone());
        }
        out
    }
}

fn said_of_wall(w: &Wall) -> (Weight, String) {
    let [x, y] = w.bows();
    let head = format!(
        "Cooled by {:.0} K, a free wall of {:.2} mm shrinks by {:.2} % along X and {:.2} % along Y",
        w.cooled,
        w.thick,
        -100.0 * w.strain[0],
        -100.0 * w.strain[1]
    );
    match x.max(y) > FLAT * STRIP {
        true => (
            Weight::Warning,
            format!(
                "{head}, and it bows: {x:.2} mm along X and {y:.2} mm along Y on {STRIP:.0} mm. The \
                 fibres do not lie alike on both sides of its middle."
            ),
        ),
        false => (
            Weight::Good,
            format!(
                "{head}, and stays flat: its layers are alike on both sides of the middle. A corner \
                 still closes when it shrinks more through the wall than along it."
            ),
        ),
    }
}
