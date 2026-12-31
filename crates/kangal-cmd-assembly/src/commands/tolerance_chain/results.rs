// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Tolerance Chain dialog says of a gap, in words and as a table to save.

use super::sizes::{MADE, NAME, NOMINAL, WAY};
use super::{Row, ToleranceChain, BENT, COLUMNS, DRAW, LIKELY, NOMINAL_GAP, RESTS, WORST};
use crate::i18n::{tr, Lang};
use crate::units::Quantity as Q;
use kangal_cmd_base::table::{self, Table};
use kangal_handcalc::chain::Gap;

/// The model and the chain agree within this, mm.
const CLOSES: f64 = 1e-6;
/// An end further off the straight line than this part of the band is worth saying.
const BENDS: f64 = 0.05;

/// `key` with its {} filled.
fn said(lang: Lang, key: &str, with: &[String]) -> String {
    let text = tr(lang, key).to_owned();
    with.iter()
        .fold(text, |text, value| text.replacen("{}", value, 1))
}

impl ToleranceChain {
    pub(super) fn mm(&self, v: f64) -> String {
        self.format.text(Q::Length, v)
    }

    /// A value of the gap.
    fn wide(&self, v: f64) -> String {
        self.format.text(self.quantity(), v)
    }

    /// Half a tolerance as typed; empty for none.
    pub(super) fn half(&self, v: Option<f64>) -> String {
        v.map_or_else(String::new, |v| {
            super::sizes::deviations_text(v, -v, Q::Length, &self.format)
        })
    }

    pub(super) fn model_text(&self, lang: Lang) -> String {
        let far = match self.angle {
            true => self.angle_in_model(),
            false => self.in_model().map(|m| m.map(|(_, far)| far)),
        };
        let far = match far {
            None => return String::new(),
            Some(Err(why)) => return tr(lang, why).to_owned(),
            Some(Ok(far)) => far,
        };
        let Some(gap) = &self.gap else {
            return self.wide(far);
        };
        let off = far - gap.nominal;
        if off.abs() <= CLOSES {
            return said(lang, "chain_closes", &[self.wide(far)]);
        }
        let with = [self.wide(far), self.wide(gap.nominal), self.wide(off)];
        said(lang, "chain_open", &with)
    }

    /// What Find the Chain found, or why nothing.
    pub(super) fn found_text(&self, lang: Lang) -> String {
        let space = match &self.space {
            None => return String::new(),
            Some(Err(why)) => return why.clone(),
            Some(Ok(space)) => space,
        };
        let count = self.rows.iter().filter(|r| r.found.is_some()).count();
        let mut out = vec![said(lang, "chain_found", &[count.to_string()])];
        out.extend(space.notes.iter().cloned());
        if let Some(Err(why)) = &self.play {
            out.push(why.clone());
        }
        out.join(". ")
    }

    /// Whether the ends lie on the straight line.
    pub(super) fn bent_text(&self, lang: Lang) -> Option<String> {
        let bent = self.gap.as_ref()?.bent?;
        let mut out = Vec::new();
        if bent.off > BENDS {
            let percent = crate::command::number_text(100.0 * bent.off, 0);
            out.push(said(lang, "chain_bent", &[percent]));
            if !bent.all_corners {
                out.push(tr(lang, "chain_two_corners").to_owned());
            }
        }
        if bent.failed > 0 {
            out.push(tr(lang, "chain_not_together").to_owned());
        }
        (!out.is_empty()).then(|| out.join(". "))
    }

    /// The share of the products whose gap is not as wanted.
    fn outside(share: f64, lang: Lang) -> String {
        if share == 0.0 {
            return tr(lang, "chain_none_outside").to_owned();
        }
        let percent = crate::command::number_text(100.0 * share, 2);
        said(lang, "chain_outside", &[percent])
    }

    /// Can the two sides touch? `None` for an angle, and when they always do.
    fn touch(&self, g: &Gap) -> Option<&'static str> {
        let can = !self.angle && g.nominal > CLOSES && g.least < -CLOSES;
        can.then(|| match g.middle - g.spread > 0.0 {
            true => "chain_touch_seldom",
            false => "chain_touch",
        })
    }

    fn worst_text(&self, g: &Gap, lang: Lang) -> String {
        let ends = [self.wide(g.least), self.wide(g.greatest)];
        let mut text = said(lang, "chain_from_to", &ends);
        let below = self.wanted.least.is_some_and(|l| g.least < l - CLOSES);
        let above = self.wanted.greatest;
        let above = above.is_some_and(|l| g.greatest > l + CLOSES);
        let mut also = Vec::new();
        also.extend(self.touch(g));
        match (self.wanted.is_none(), below || above) {
            (true, _) => {}
            (_, true) => also.push("chain_not_kept"),
            (_, false) => also.push("chain_kept"),
        }
        for key in also {
            text = text + ": " + tr(lang, key);
        }
        text
    }

    pub(super) fn result_text(&self, key: &str, lang: Lang) -> String {
        let Some(g) = &self.gap else {
            return String::new();
        };
        match key {
            NOMINAL_GAP => self.wide(g.nominal),
            WORST => self.worst_text(g, lang),
            LIKELY => {
                let with = [
                    self.wide(g.middle - g.spread),
                    self.wide(g.middle + g.spread),
                    self.wide(g.middle),
                    self.wide(g.spread),
                ];
                said(lang, "chain_likely", &with)
            }
            DRAW => {
                let with = [
                    g.draw.drawn.to_string(),
                    self.wide(g.draw.least),
                    self.wide(g.draw.greatest),
                ];
                let text = said(lang, "chain_drawn", &with);
                match self.wanted.is_none() {
                    true => text,
                    false => text + "; " + &Self::outside(g.draw.outside, lang),
                }
            }
            BENT => self.bent_text(lang).unwrap_or_default(),
            RESTS => tr(lang, "chain_rests").to_owned(),
            _ => String::new(),
        }
    }

    pub(super) fn table(&self) -> Table {
        let f = &self.format;
        let gap = self.quantity();
        let plain = |key| tr(self.lang, key).to_owned();
        let length = |key| table::head(tr(self.lang, key), f, Q::Length);
        // The heads say the unit of lengths; an angle says its own.
        let number = |q: Q, v: f64| match q {
            Q::Length => table::Cell::of(f, q, v),
            q => table::Cell::text(f.text(q, v)),
        };
        let shares = self.gap.iter().flat_map(|g| &g.shares);
        let row = |(r, share): (&Row, &f64)| {
            let (s, text) = (&r.size, |t: &str| table::Cell::text(t));
            vec![
                text(&r.name),
                text(&r.effect(gap, f, self.lang)),
                number(r.quantity, s.nominal),
                number(r.quantity, s.upper),
                number(r.quantity, s.lower),
                text(tr(self.lang, r.made())),
                table::Cell::percent(*share),
            ]
        };
        let mut rows: Vec<_> = self.rows.iter().zip(shares).map(row).collect();
        if let Some(g) = &self.gap {
            for (key, middle, up, low) in [
                (WORST, g.nominal, g.greatest, g.least),
                (LIKELY, g.middle, g.middle + g.spread, g.middle - g.spread),
                (DRAW, g.nominal, g.draw.greatest, g.draw.least),
            ] {
                let name = table::Cell::text(plain(key));
                let none = || table::Cell::text("");
                rows.push(vec![
                    name,
                    none(),
                    number(gap, middle),
                    number(gap, up - middle),
                    number(gap, low - middle),
                    none(),
                    none(),
                ]);
            }
        }
        Table {
            heads: vec![
                plain(COLUMNS[NAME]),
                plain(COLUMNS[WAY]),
                length(COLUMNS[NOMINAL]),
                length("chain_col_upper"),
                length("chain_col_lower"),
                plain(COLUMNS[MADE]),
                plain(COLUMNS[MADE + 1]) + " (%)",
            ],
            rows,
        }
    }
}
