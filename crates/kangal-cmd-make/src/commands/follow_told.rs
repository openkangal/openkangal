// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Follow a Program says of a program, in words and as a picture
//! (docs/design/tool-paths.md, "The program followed").

use super::words::{self, filled};
use crate::command::{Axis, Chart, Series};
use crate::i18n::{tr, Lang};
use crate::table::{Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_paths::follow::{ways, Block, Clash, Followed, Held, Machine, Read, Refused, What};
use kangal_paths::moves::Move;
use kangal_paths::reader::Why;
use kangal_paths::time::seconds;

/// More lines with unknown words than this are only counted.
const LINES: usize = 8;

/// How it is to be said.
#[derive(Clone, Copy)]
pub(super) struct Say {
    pub lang: Lang,
    pub reading: NumberFormat,
}

impl Say {
    pub fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn fill(&self, key: &str, values: &[String]) -> String {
        filled(tr(self.lang, key), values)
    }

    fn length(&self, v: f64) -> String {
        self.reading.result(Q::Length, v)
    }

    /// Why nothing is followed.
    pub fn refused(&self, why: &Refused) -> String {
        let line = |key: &str, k: &usize| self.fill(key, &[k.to_string()]);
        match why {
            Refused::Unread(all) => {
                let mut out = vec![self.fill("fol_unread", &[all.len().to_string()])];
                out.extend(all.iter().take(LINES).map(|u| {
                    let what = match &u.what {
                        Why::Word(w) => self.fill("fol_word", std::slice::from_ref(w)),
                        Why::Arc => self.word("fol_arc"),
                        Why::Lacks(c) => self.fill("fol_lacks", &[c.to_string()]),
                    };
                    self.fill("fol_line", &[u.line.to_string(), what])
                }));
                if all.len() > LINES {
                    out.push(self.word("fol_more"));
                }
                out.join("\n")
            }
            Refused::Empty => self.word("fol_empty"),
            Refused::Turns(k) => line("fol_turns", k),
            Refused::Zeros(k) => line("fol_zeros", k),
            Refused::Place(k) => line("fol_place", k),
            Refused::Tool(n) => self.fill("fol_no_size", &[n.to_string()]),
        }
    }

    /// What is told of a program that was read and not followed yet.
    pub fn read(&self, read: &Read) -> String {
        let count = |n: usize| n.to_string();
        let moves = read.steps.iter().filter(|s| goes(&s.by)).count();
        self.fill("fol_read", &[count(moves), count(read.tools.len())])
    }

    /// The outcome, and all that was not looked at.
    pub fn followed(
        &self,
        read: &Read,
        found: &Followed,
        machine: &Machine,
        tools: &[(u32, Held)],
        rapid: f64,
    ) -> String {
        let mut out = vec![self.read(read)];
        let moves: Vec<Move> = read.steps.iter().map(|s| s.by.clone()).collect();
        let minutes = seconds(&moves, rapid) / 60.0;
        out.push(self.fill("tpa_time", &[words::time(minutes)]));
        if let Some(b) = found.around {
            let ends = [b.lo.x, b.hi.x, b.lo.y, b.hi.y, b.lo.z, b.hi.z];
            out.push(self.fill("fol_around", &ends.map(|v| self.length(v))));
        }
        if let Some(removed) = found.removed {
            let removed = self.reading.result(Q::Volume, removed);
            out.push(self.fill("fol_removed", &[removed]));
        }
        out.push(match found.clashes.len() {
            0 => self.fill("fol_none", &[self.length(found.step)]),
            n => self.fill("fol_some", &[n.to_string()]),
        });
        out.extend(self.left_out(read, machine, tools));
        out.join("\n")
    }

    /// What nobody told, so that it was not looked at.
    fn left_out(&self, read: &Read, machine: &Machine, tools: &[(u32, Held)]) -> Vec<String> {
        let mut out = Vec::new();
        let bare = |h: &Held| h.out <= 0.0 || h.holder <= 0.0 || h.high <= 0.0;
        let bare: Vec<String> = tools
            .iter()
            .filter(|(_, h)| bare(h))
            .map(|(n, _)| format!("T{n}"))
            .collect();
        if !bare.is_empty() {
            out.push(self.fill("fol_no_holder", &[bare.join(", ")]));
        }
        let missing = [
            (machine.raw.is_none(), "fol_no_raw"),
            (machine.table.is_none(), "fol_no_table"),
            (machine.clamps.is_empty(), "fol_no_clamps"),
            (machine.reach.iter().any(Option::is_none), "fol_no_reach"),
        ];
        let missing = missing.iter().filter(|m| m.0);
        out.extend(missing.map(|m| self.word(m.1)));
        let blind = |s: &&kangal_paths::follow::Step| s.from.is_none() && goes(&s.by);
        let blind = read.steps.iter().filter(blind).count();
        if blind > 0 {
            out.push(self.fill("fol_blind", &[blind.to_string()]));
        }
        out.push(self.word("fol_never"));
        out
    }

    pub fn table(&self, clashes: &[Clash]) -> Table {
        let row = |c: &Clash| {
            let who = match c.holder {
                true => self.fill("fol_holder_of", &[c.tool.to_string()]),
                false => format!("T{}", c.tool),
            };
            let what = match c.what {
                What::Reach(k) => self.fill("fol_reach", &[["X", "Y", "Z"][k].to_owned()]),
                What::Table => self.word("fol_table"),
                What::Clamp(i) => self.fill("fol_clamp", &[(i + 1).to_string()]),
                What::Raw if c.holder => self.word("fol_raw"),
                What::Raw => self.word("fol_fast"),
            };
            let place = c.place.to_array().map(|v| format!("{v:.2}")).join("  ");
            let (line, lines) = (c.line.to_string(), c.lines.to_string());
            [line, who, what, self.length(c.deep), place, lines]
                .map(Cell::text)
                .to_vec()
        };
        let heads = [
            "fol_col_line",
            "fol_col_who",
            "fol_col_what",
            "fol_col_deep",
            "fol_col_place",
            "fol_col_lines",
        ];
        Table {
            heads: heads.map(|k| self.word(k)).to_vec(),
            rows: clashes.iter().map(row).collect(),
        }
    }

    pub fn tools(&self, read: Option<&Read>, tools: &[(u32, Held)]) -> Table {
        let row = |(n, h): &(u32, Held)| {
            let named = read.and_then(|r| r.tools.iter().find(|t| t.0 == *n));
            let across = match h.radius > 0.0 {
                true => self.length(2.0 * h.radius),
                false => self.word("fol_untold"),
            };
            let name = named.map_or(String::new(), |t| t.1.clone());
            [format!("T{n}"), name, across].map(Cell::text).to_vec()
        };
        let heads = ["fol_col_tool", "fol_col_remark", "f_fol_across"];
        Table {
            heads: heads.map(|k| self.word(k)).to_vec(),
            rows: tools.iter().map(row).collect(),
        }
    }

    /// The ways from above with the raw piece, the clamps and the clashes; the
    /// `chosen` one alone when there is one.
    pub fn picture(
        &self,
        read: &Read,
        machine: &Machine,
        clashes: &[Clash],
        chosen: Option<usize>,
    ) -> Chart {
        const GAP: [f64; 2] = [f64::NAN; 2];
        let axis = |title: &str| Axis {
            title: title.to_owned(),
            logarithmic: false,
        };
        let (mut cut, mut fast) = (Vec::new(), Vec::new());
        for w in ways(read) {
            // Straight down: a point where a hole is.
            if w.across() < 1e-9 {
                continue;
            }
            let line = if w.is_fast() { &mut fast } else { &mut cut };
            line.extend(w.points(0.05));
            line.push(GAP);
        }
        let ring = |b: &Block| {
            let ([x, y, _], [u, v, _]) = (b.lo.to_array(), b.hi.to_array());
            [[x, y], [u, y], [u, v], [x, v], [x, y], GAP]
        };
        let across = |p: DVec3, by: f64| {
            let (x, y) = (p.x, p.y);
            let ends = [[x - by, y - by], [x + by, y + by], GAP];
            ends.into_iter()
                .chain([[x - by, y + by], [x + by, y - by], GAP])
        };
        let mut hits = Vec::new();
        for (i, c) in clashes.iter().enumerate() {
            if chosen.is_none_or(|k| k == i) {
                hits.extend(across(c.place, 2.0));
            }
        }
        let all = [
            (
                "fol_series_raw",
                machine.raw.iter().flat_map(ring).collect(),
            ),
            (
                "fol_series_clamps",
                machine.clamps.iter().flat_map(ring).collect(),
            ),
            ("tpa_cutting", cut),
            ("tpa_rapid", fast),
            ("fol_series_hits", hits),
        ];
        let series = all.into_iter().filter(|(_, p): &(_, Vec<_>)| !p.is_empty());
        Chart {
            x: axis("X"),
            y: axis("Y"),
            series: series
                .map(|(name, points)| Series {
                    name: self.word(name),
                    points,
                })
                .collect(),
        }
    }
}

fn goes(m: &Move) -> bool {
    matches!(m, Move::Rapid(_) | Move::Line { .. } | Move::Arc { .. })
}
