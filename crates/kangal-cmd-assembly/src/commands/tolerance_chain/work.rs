// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Tolerance Chain dialog works out: the gap from its rows, the chain found
//! from the constraints, and the shares of a wanted gap.

use super::{share, space, Space, ToleranceChain};
use crate::chain_bridge::{Bridge, Order};
use crate::command::Cx;
use crate::i18n::tr;
use kangal_handcalc::chain::{self, Truth};
use kangal_handcalc::shared::Sum;

impl ToleranceChain {
    pub(super) fn found(&self) -> Option<&Space> {
        self.space.as_ref()?.as_ref().ok()
    }

    /// The chain that was found is of another gap now.
    pub(super) fn forget(&mut self) {
        self.space = None;
        self.play = None;
        self.rows.retain(|r| r.found.is_none());
    }

    pub(super) fn compute(&mut self) {
        self.chosen = self.chosen.filter(|i| *i < self.rows.len());
        self.play = None;
        let sizes: Vec<_> = self.rows.iter().map(|r| r.size).collect();
        let Some(Ok(space)) = &self.space else {
            self.gap = chain::gap(&sizes, &self.wanted);
            return;
        };
        let places: Vec<Option<usize>> = self.rows.iter().map(|r| r.found).collect();
        if self.pushed {
            let mut deviations = vec![(0.0, 0.0); space.sizes];
            for r in &self.rows {
                if let Some(i) = r.found {
                    deviations[i] = (r.size.lower, r.size.upper);
                }
            }
            let play = space.chain.play(&deviations);
            let said = |_| tr(self.lang, "chain_play_free").to_owned();
            self.play = Some(play.map_err(said));
        }
        let solved = |off: &[f64]| {
            let mut all = vec![0.0; space.sizes];
            for (place, off) in places.iter().zip(off) {
                if let Some(i) = place {
                    all[*i] = *off;
                }
            }
            space.chain.solved(&all)
        };
        let truth = Truth {
            nominal: space.chain.value(),
            solved: &solved,
            play: self.play_now(),
            drawn: space.chain.drawn(),
        };
        self.gap = chain::gap_of(&sizes, &self.wanted, Some(&truth));
    }

    pub(super) fn play_now(&self) -> [f64; 2] {
        let found = self.play.as_ref().and_then(|p| p.as_ref().ok());
        found.copied().unwrap_or_default()
    }

    /// Asks the workspace to try the sizes of the parts between the two faces.
    pub(super) fn order(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        let (Some(from), Some(to)) = (&self.picked[0], &self.picked[1]) else {
            return Err("err_chain_no_gap");
        };
        if let Some(Err(why)) = self.in_model() {
            return Err(why);
        }
        if let Some(Err(why)) = self.angle_in_model().filter(|_| self.angle) {
            return Err(why);
        }
        cx.chain = Bridge {
            order: Some(Order {
                elements: space::elements(cx, &from.reference, &to.reference),
                general: self.wish.general,
            }),
            ..Bridge::default()
        };
        Ok(())
    }

    /// Takes what the workspace found.
    pub(super) fn take_found(&mut self, cx: &mut Cx) {
        let Some(found) = cx.chain.found.take() else {
            return;
        };
        let (Some(from), Some(to)) = (&self.picked[0], &self.picked[1]) else {
            return;
        };
        let way = self.in_model().and_then(Result::ok).map(|(way, _)| way);
        if way.is_none() && !self.angle {
            return;
        }
        let sides = [&from.reference, &to.reference];
        let made = space::find(cx, sides, way, &found, &self.wish, &self.format, self.lang);
        self.forget();
        match made {
            Ok((space, rows)) => {
                for mut row in rows {
                    row.name = self.free_name(&row.name);
                    self.rows.push(row);
                }
                self.space = Some(Ok(space));
            }
            Err(why) => self.space = Some(Err(why)),
        }
        self.chosen = None;
        self.changed(cx);
    }

    /// Puts what sharing the wanted gap gives into the table, beside the tolerances.
    pub(super) fn share(&mut self) -> Result<(), &'static str> {
        let gap = self.gap.as_ref().ok_or("err_chain_share_wanted")?;
        let play = self.play_now()[usize::from(self.share_by == Sum::Worst)];
        let (rows, by) = (&self.rows, self.share_by);
        let shares = share::propose(rows, gap, &self.wanted, by, play, &self.format)?;
        for (r, t) in self.rows.iter_mut().zip(shares) {
            r.proposed = t;
        }
        Ok(())
    }

    /// Takes the proposed tolerances; the middle of each size stays where it is.
    pub(super) fn take_shares(&mut self) {
        for r in &mut self.rows {
            if let Some(t) = r.proposed.take() {
                let middle = r.size.middle_off();
                r.set_deviations(middle + t, middle - t, &self.format);
            }
        }
    }
}
