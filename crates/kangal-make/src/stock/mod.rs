// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars sawn out of stock lengths (docs/design/frame.md, "Stock"): how many stocks,
//! what comes out of each, and whether fewer can be proven impossible.
//!
//! A piece takes its length and one saw cut, a stock gives its length less the trim
//! at its start and one cut more, because none is needed after the last piece. The
//! longest pieces go first, each into the first stock with room. If that is above the
//! bound, a search goes through all fillings (`search`), and for many pieces columns
//! are made as they are needed (`columns`, after Gilmore and Gomory 1961).

mod columns;
mod search;

/// Pieces of one length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Want {
    pub length: f64,
    pub count: usize,
}

/// What there is to cut from.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// The lengths that can be bought, mm, as many of each as needed.
    pub stocks: Vec<f64>,
    /// The width of the cut.
    pub saw: f64,
    /// Cut off at the start of every stock.
    pub trim: f64,
}

/// Stocks that are cut alike.
#[derive(Clone, Debug, PartialEq)]
pub struct Filling {
    /// Length of the stock.
    pub stock: f64,
    /// How many stocks are cut this way.
    pub times: usize,
    /// How many of each piece come out of one.
    pub pieces: Vec<usize>,
    /// What is left of one, mm.
    pub rest: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub fillings: Vec<Filling>,
    /// Pieces longer than every stock.
    pub too_long: Vec<usize>,
    /// Length of all stocks, mm.
    pub bought: f64,
    /// No plan buys less than this, mm.
    pub bound: f64,
}

impl Plan {
    pub fn stocks(&self) -> usize {
        self.fillings.iter().map(|f| f.times).sum()
    }

    /// Is it proven that no other plan buys less?
    pub fn is_best(&self) -> bool {
        self.bought <= self.bound + 1e-6
    }
}

/// The numbers without saw and trim: what a piece takes, what a stock gives.
struct Job {
    take: Vec<f64>,
    count: Vec<usize>,
    /// Room and length of each stock, the shortest first.
    stocks: Vec<[f64; 2]>,
}

/// Room for rounding, mm.
const ROOM: f64 = 1e-6;

impl Job {
    /// The stock of least length with room for `taken`.
    fn stock_for(&self, taken: f64) -> Option<usize> {
        self.stocks.iter().position(|s| taken <= s[0] + ROOM)
    }

    fn taken(&self, pieces: &[usize]) -> f64 {
        let each = pieces.iter().zip(&self.take);
        each.map(|(n, t)| *n as f64 * t).sum()
    }

    /// No filling of `count` buys less than this.
    fn least(&self, count: &[usize]) -> f64 {
        let need = self.taken(count);
        match self.stocks[..] {
            [[room, length]] => ((need - ROOM) / room).ceil().max(0.0) * length,
            _ => {
                let rate = self.stocks.iter().map(|s| s[1] / s[0]);
                need * rate.fold(f64::INFINITY, f64::min)
            }
        }
    }

    fn cost(&self, fillings: &[Vec<usize>]) -> f64 {
        let length = |f: &Vec<usize>| {
            let stock = self.stock_for(self.taken(f));
            stock.map_or(f64::INFINITY, |s| self.stocks[s][1])
        };
        fillings.iter().map(length).sum()
    }

    /// The longest first, each into the first stock with room, all stocks as long as
    /// `stock`; the plan then takes the shortest that will do for each.
    fn first_plan(&self, count: &[usize], stock: usize) -> Vec<Vec<usize>> {
        let room = self.stocks[stock][0];
        let mut out: Vec<(f64, Vec<usize>)> = Vec::new();
        for (i, n) in count.iter().enumerate() {
            for _ in 0..*n {
                let at = out.iter().position(|o| o.0 + self.take[i] <= room + ROOM);
                let at = at.unwrap_or_else(|| {
                    out.push((0.0, vec![0; count.len()]));
                    out.len() - 1
                });
                out[at].0 += self.take[i];
                out[at].1[i] += 1;
            }
        }
        out.into_iter().map(|o| o.1).collect()
    }

    /// The best first plan of all stock lengths that take every piece.
    fn quick(&self, count: &[usize]) -> Vec<Vec<usize>> {
        let wanted = (count.iter().zip(&self.take)).filter(|c| *c.0 > 0);
        let longest = wanted.map(|c| *c.1).fold(0.0, f64::max);
        let fits = (0..self.stocks.len()).filter(|s| longest <= self.stocks[*s][0] + ROOM);
        let plans = fits.map(|s| self.first_plan(count, s));
        let best = plans.min_by(|a, b| self.cost(a).total_cmp(&self.cost(b)));
        best.unwrap_or_default()
    }
}

/// `None`: a length that is not one, or nothing to cut from.
pub fn plan(ask: &Ask, wanted: &[Want]) -> Option<Plan> {
    let good = |x: f64| x.is_finite() && x >= 0.0;
    let mut lengths = ask.stocks.iter().chain(wanted.iter().map(|w| &w.length));
    if !(good(ask.saw) && good(ask.trim)) || lengths.any(|l| !(good(*l) && *l > 0.0)) {
        return None;
    }
    let room = |s: &f64| [s - ask.trim + ask.saw, *s];
    let mut stocks: Vec<[f64; 2]> = ask.stocks.iter().map(room).collect();
    stocks.retain(|s| s[0] > ROOM);
    stocks.sort_by(|a, b| a[1].total_cmp(&b[1]));
    stocks.dedup();
    let most = stocks.last()?[0];
    let mut order: Vec<usize> = (0..wanted.len()).filter(|i| wanted[*i].count > 0).collect();
    order.sort_by(|a, b| wanted[*b].length.total_cmp(&wanted[*a].length));
    let fits = |i: &usize| wanted[*i].length + ask.saw <= most + ROOM;
    let (order, too_long): (Vec<usize>, Vec<usize>) = order.into_iter().partition(fits);
    let job = Job {
        take: order.iter().map(|i| wanted[*i].length + ask.saw).collect(),
        count: order.iter().map(|i| wanted[*i].count).collect(),
        stocks,
    };
    let mut best = job.quick(&job.count);
    let mut bound = job.least(&job.count);
    if job.cost(&best) > bound + ROOM {
        let (found, proven) = search::best(&job, &job.count, best);
        best = found;
        if proven {
            bound = job.cost(&best);
        } else {
            let (found, least) = columns::plan(&job, best);
            best = found;
            bound = bound.max(least);
        }
    }
    let mut fillings: Vec<Filling> = Vec::new();
    for own in best {
        let taken = job.taken(&own);
        let Some(stock) = job.stock_for(taken) else {
            continue;
        };
        let mut pieces = vec![0; wanted.len()];
        for (i, n) in order.iter().zip(&own) {
            pieces[*i] = *n;
        }
        let [room, length] = job.stocks[stock];
        match fillings.iter_mut().find(|f| f.pieces == pieces) {
            Some(f) => f.times += 1,
            None => fillings.push(Filling {
                stock: length,
                times: 1,
                rest: (room - taken).max(0.0),
                pieces,
            }),
        }
    }
    let bought = fillings.iter().map(|f| f.stock * f.times as f64).sum();
    Some(Plan {
        fillings,
        too_long,
        bought,
        bound,
    })
}
