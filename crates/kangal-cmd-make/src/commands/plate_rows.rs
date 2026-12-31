// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the window Print Plate shows: its table of parts, the list of plates,
//! the picture of one, and what there is to say about them.

use super::plate::Plate;
use super::plate_piece::Piece;
use super::words;
use crate::command::{Axis, Cell as Typed, Chart, Series, Sheet, SheetRow};
use crate::i18n::tr;
use crate::table::{head, Cell, Table};
use crate::units::Quantity as Q;
use kangal_make::printing::plate::LEAN;

/// The columns of the parts that are typed.
pub(super) const COUNT: usize = 1;
pub(super) const UP: usize = 2;

impl Plate {
    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn say(&self, key: &str, values: &[String]) -> String {
        words::filled(tr(self.lang, key), values)
    }

    pub(super) fn parts(&self) -> Sheet {
        let row = |p: &Piece| {
            let held = match &p.supports {
                Some((name, _, false)) => name.clone(),
                Some((name, _, true)) => self.say("plate_old", &[name.clone()]),
                None => "-".to_owned(),
            };
            let stand = p.made.as_ref().and_then(|m| m.stand);
            SheetRow::of(vec![
                Typed::text(p.name.clone()),
                Typed::typed(p.count.to_string(), true),
                // Typed too where supports hold it: only then is it said why.
                Typed::typed(words::direction(p.up), true),
                Typed::text(held),
                Typed::text(match stand {
                    Some(s) if s.lean < 0.0 => self.word("plate_falls"),
                    Some(s) => self.reading.result(Q::Angle, s.lean),
                    None => "-".to_owned(),
                }),
            ])
        };
        let heads = [
            "nest_col_body",
            "nest_col_count",
            "make_col_up",
            "plate_col_supports",
            "plate_col_lean",
        ];
        Sheet {
            columns: heads.map(|key| self.word(key)).to_vec(),
            rows: self.pieces.iter().map(row).collect(),
        }
    }

    /// The material on plate `k` and the time it takes, mm³ and hours.
    fn work(&self, k: usize) -> (f64, f64) {
        let own = self.laying.laid.iter().filter(|l| l.sheet == k);
        let volume = own.map(|l| self.items[l.part].volume).sum::<f64>();
        let high = self.laying.heights(&self.items)[k];
        let limits = self.limits();
        (volume, volume / 1000.0 / limits.speed + high / limits.rise)
    }

    pub(super) fn plates(&self) -> Table {
        let f = &self.reading;
        let heights = self.laying.heights(&self.items);
        let row = |(k, high): (usize, &f64)| {
            let pieces = self.laying.laid.iter().filter(|l| l.sheet == k).count();
            let (volume, hours) = self.work(k);
            vec![
                Cell::text((k + 1).to_string()),
                Cell::text(pieces.to_string()),
                Cell::of(f, Q::Length, *high),
                Cell::of(f, Q::Volume, volume),
                Cell::text(words::time(60.0 * hours)),
            ]
        };
        Table {
            heads: vec![
                self.word("plate_col_plate"),
                self.word("nest_col_pieces"),
                head(&self.word("make_col_height"), f, Q::Length),
                head(&self.word("plate_col_material"), f, Q::Volume),
                self.word("make_col_time"),
            ],
            rows: heights.iter().enumerate().map(row).collect(),
        }
    }

    pub(super) fn said(&self) -> String {
        let length = |v: f64| self.reading.result(Q::Length, v);
        if self.pieces.is_empty() {
            return self.word("plate_none");
        }
        let mut out = Vec::new();
        let made = &self.laying;
        if made.plates > 0 {
            let limits = self.limits();
            let hours = made.hours(&self.items, limits.speed, limits.rise);
            out.push(self.say(
                "plate_result",
                &[
                    made.laid.len().to_string(),
                    made.plates.to_string(),
                    words::time(60.0 * hours),
                ],
            ));
            if let [gap, Some(border)] = self.least {
                let gap = gap.map_or_else(|| "-".to_owned(), length);
                out.push(self.say("nest_least", &[gap, length(border)]));
            }
        }
        let names = |all: &[usize]| {
            let mut all = all.to_vec();
            all.dedup();
            let own: Vec<&str> = all.iter().map(|k| self.pieces[*k].name.as_str()).collect();
            own.join(", ")
        };
        if !made.left.is_empty() {
            out.push(self.say("plate_left", &[names(&made.left)]));
        }
        if !made.high.is_empty() {
            out.push(self.say("plate_high", &[names(&made.high)]));
        }
        for p in self.pieces.iter().filter(|p| p.count > 0) {
            let Some(own) = &p.made else {
                out.push(self.say("plate_no_shadow", &[p.name.clone()]));
                continue;
            };
            if p.supports.as_ref().is_some_and(|s| s.2) {
                out.push(self.say("plate_supports_old", &[p.name.clone()]));
            }
            match own.stand {
                Some(s) if s.lean < 0.0 => {
                    let values = [p.name.clone(), length(s.height), length(s.brim)];
                    out.push(self.say("plate_stand_falls", &values));
                }
                Some(s) if s.lean < LEAN => {
                    let lean = self.reading.result(Q::Angle, s.lean);
                    let values = [p.name.clone(), lean, length(s.brim)];
                    out.push(self.say("plate_stand_tips", &values));
                }
                _ => {}
            }
        }
        out.join("\n")
    }

    /// The chosen plate from above.
    pub(super) fn picture(&self) -> Chart {
        let mut parts: Vec<[f64; 2]> = Vec::new();
        for l in self.on_plate() {
            let there = self.items[l.part].shadow.turned(l.turn);
            let round = there.outer.iter().chain(there.outer.first());
            parts.extend(round.map(|p| (*p + l.at).to_array()));
            parts.push([f64::NAN; 2]);
        }
        let [a, b, _] = self.limits().size;
        let axis = |name: &str| Axis {
            title: head(name, &self.reading, Q::Length),
            logarithmic: false,
        };
        Chart {
            x: axis("X"),
            y: axis("Y"),
            series: vec![
                Series {
                    name: self.word("plate_col_plate"),
                    points: vec![[0.0, 0.0], [a, 0.0], [a, b], [0.0, b], [0.0, 0.0]],
                },
                Series {
                    name: self.word("nest_col_pieces"),
                    points: parts,
                },
            ],
        }
    }
}
