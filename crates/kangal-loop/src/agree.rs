// SPDX-License-Identifier: AGPL-3.0-or-later
//! Computations that answer each other until they agree
//! (docs/design/study-loops.md, "Method"): the values on the wires that lead
//! back are damped, or found from the rounds before, until none of them moves
//! any more. What the values are is the caller's to know.

mod secants;
#[cfg(test)]
mod tests;

use secants::Secants;

/// Beyond so many times the first difference it runs away.
const AWAY: f64 = 1e6;
/// The size of a wire is no less than this part of its largest so far.
const LEAST: f64 = 0.01;
/// Values this near are those of an earlier round.
const EQUAL: f64 = 1e-9;
/// A loop whose difference falls at least so fast needs no help.
const FAST: f64 = 0.3;

/// How the next values follow from those a round gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// As the round gave them.
    AsItIs,
    /// So large a part of the difference.
    Part(f64),
    /// A part that is found: Aitken's rule. The first one.
    Aitken(f64),
    /// From all rounds before, by least squares; the part of the first round.
    Rounds(f64),
    /// As they are while that is fast, else from the rounds before.
    Found,
}

/// What counts on one wire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire {
    /// Met when it moves by less than this part of its size.
    pub limit: f64,
    /// Its size is measured from here: temperatures from that around, never
    /// from absolute zero.
    pub zero: f64,
    /// Its size is never taken smaller, in its own unit.
    pub least: f64,
    /// Lower values make no sense.
    pub lowest: f64,
}

/// What a round means for the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// All wires settled: the values the round gave are the answer.
    Met,
    /// Another round, with [`Agreement::values`].
    Again,
    /// This wire runs away.
    Away(usize),
    /// The same values come again and again.
    Circles,
}

/// The rounds so far.
#[derive(Clone, Debug)]
pub struct Agreement {
    wires: Vec<Wire>,
    way: Way,
    /// Put into the next round.
    values: Vec<Vec<f64>>,
    /// Of the rounds: what went into them.
    before: Vec<Vec<Vec<f64>>>,
    secants: Secants,
    /// The largest size of each wire so far.
    largest: Vec<f64>,
    /// How large the difference of each wire was in the first and in the last
    /// round, in its unit.
    first: Vec<f64>,
    last: Vec<f64>,
    /// How much each wire moved in the last round, as a part of its size.
    moved: Vec<f64>,
    /// What part of the difference was left of it by the last round.
    rate: Vec<Option<f64>>,
    /// The last values were those of a round as it was, or a part of them.
    is_plain: bool,
    /// Aitken's part.
    part: f64,
    difference: Vec<Vec<f64>>,
}

fn mean_square(all: impl ExactSizeIterator<Item = f64>) -> f64 {
    let count = all.len().max(1) as f64;
    (all.map(|v| v * v).sum::<f64>() / count).sqrt()
}

impl Agreement {
    /// `values` go into the first round, a list for each of `wires`.
    pub fn new(wires: Vec<Wire>, way: Way, values: Vec<Vec<f64>>) -> Agreement {
        let count = wires.len();
        Agreement {
            secants: Secants::for_values(values.iter().map(Vec::len).sum()),
            wires,
            way,
            values,
            before: Vec::new(),
            largest: vec![0.0; count],
            first: vec![0.0; count],
            last: vec![0.0; count],
            moved: vec![f64::INFINITY; count],
            rate: vec![None; count],
            is_plain: true,
            part: 1.0,
            difference: Vec::new(),
        }
    }

    /// What goes into the next round; after [`Verdict::Met`] what it gave.
    pub fn values(&self) -> &[Vec<f64>] {
        &self.values
    }

    /// How much each wire moved in the last round, as a part of its size.
    pub fn moved(&self) -> &[f64] {
        &self.moved
    }

    /// What part of the difference each wire kept from the round before the
    /// last to the last; none after one round.
    pub fn rates(&self) -> &[Option<f64>] {
        &self.rate
    }

    /// The rounds so far.
    pub fn rounds(&self) -> usize {
        self.before.len()
    }

    /// Learns what the round with [`Agreement::values`] gave.
    pub fn round(&mut self, given: Vec<Vec<f64>>) -> Verdict {
        let fits = |(a, b): (&Vec<f64>, &Vec<f64>)| a.len() == b.len();
        if given.len() != self.values.len() || !given.iter().zip(&self.values).all(fits) {
            // Other places than before: there is nothing to compare.
            return Verdict::Away(0);
        }
        let went_in = std::mem::take(&mut self.values);
        let less = |(y, x): (&Vec<f64>, &Vec<f64>)| -> Vec<f64> {
            y.iter().zip(x).map(|(y, x)| y - x).collect()
        };
        let difference: Vec<Vec<f64>> = given.iter().zip(&went_in).map(less).collect();
        let is_first = self.before.is_empty();
        let mut sizes = Vec::with_capacity(self.wires.len());
        let mut away = None;
        for (i, wire) in self.wires.iter().enumerate() {
            let raw = mean_square(difference[i].iter().copied());
            let own = mean_square(given[i].iter().map(|v| v - wire.zero));
            let lost = !raw.is_finite() || !own.is_finite();
            if is_first {
                self.first[i] = raw;
            } else {
                self.rate[i] = (self.last[i] > 0.0).then(|| raw / self.last[i]);
            }
            if lost || (self.first[i] > 0.0 && raw > AWAY * self.first[i]) {
                away = away.or(Some(i));
            }
            self.last[i] = raw;
            self.largest[i] = self.largest[i].max(own);
            let size = own.max(LEAST * self.largest[i]).max(wire.least);
            // Nothing that moves by nothing has settled, whatever its size.
            self.moved[i] = if raw == 0.0 { 0.0 } else { raw / size };
            sizes.push(if size > 0.0 { size } else { 1.0 });
        }
        let circles = self.comes_again(&went_in, &sizes);
        self.before.push(went_in.clone());
        if let Some(wire) = away {
            self.values = given;
            return Verdict::Away(wire);
        }
        if (0..self.wires.len()).all(|i| self.is_met(i)) {
            self.values = given;
            return Verdict::Met;
        }
        self.secants.add(&difference, &given);
        if circles && self.way != Way::Found {
            self.values = given;
            return Verdict::Circles;
        }
        self.values = self.next(went_in, given, &difference, &sizes);
        self.difference = difference;
        for (values, wire) in self.values.iter_mut().zip(&self.wires) {
            values.iter_mut().for_each(|v| *v = v.max(wire.lowest));
        }
        Verdict::Again
    }

    /// Has wire `i` settled, and is what is still to come small too?
    fn is_met(&self, i: usize) -> bool {
        let (moved, limit) = (self.moved[i], self.wires[i].limit);
        let left = match self.rate[i].filter(|_| self.is_plain) {
            Some(rate) if rate >= 1.0 => return moved == 0.0,
            Some(rate) => moved * rate / (1.0 - rate),
            None => 0.0,
        };
        moved <= limit && left <= limit
    }

    /// Went `values` into an earlier round?
    fn comes_again(&self, values: &[Vec<f64>], sizes: &[f64]) -> bool {
        let near = |(old, now, size): (&Vec<f64>, &Vec<f64>, f64)| {
            let all = old.iter().zip(now);
            all.into_iter().all(|(a, b)| (a - b).abs() <= EQUAL * size)
        };
        self.before.iter().any(|old| {
            let wires = old.iter().zip(values).zip(sizes);
            wires.into_iter().all(|((a, b), s)| near((a, b, *s)))
        })
    }

    fn next(
        &mut self,
        went_in: Vec<Vec<f64>>,
        given: Vec<Vec<f64>>,
        difference: &[Vec<f64>],
        sizes: &[f64],
    ) -> Vec<Vec<f64>> {
        let is_first = self.before.len() == 1;
        let of = |part: f64, went_in: &[Vec<f64>]| -> Vec<Vec<f64>> {
            let wires = went_in.iter().zip(difference);
            let one = |(x, r): (&Vec<f64>, &Vec<f64>)| -> Vec<f64> {
                x.iter().zip(r).map(|(x, r)| x + part * r).collect()
            };
            wires.map(one).collect()
        };
        self.is_plain = matches!(self.way, Way::AsItIs | Way::Part(_));
        match self.way {
            Way::AsItIs => given,
            Way::Part(part) => of(part, &went_in),
            Way::Aitken(first) => {
                self.part = match is_first {
                    true => first,
                    false => self.aitken(difference, sizes),
                };
                of(self.part, &went_in)
            }
            Way::Rounds(first) if is_first => of(first, &went_in),
            Way::Rounds(_) => self.secants.next(&given, sizes),
            Way::Found => {
                let slowest = self.rate.iter().flatten().fold(0.0, |m: f64, r| m.max(*r));
                if is_first || slowest < FAST {
                    self.is_plain = true;
                    return given;
                }
                // From here on the rounds before are asked.
                self.way = Way::Rounds(1.0);
                self.secants.next(&given, sizes)
            }
        }
    }

    /// The part by which the last two differences would have left nothing.
    fn aitken(&self, now: &[Vec<f64>], sizes: &[f64]) -> f64 {
        let (mut above, mut below) = (0.0, 0.0);
        for ((old, now), size) in self.difference.iter().zip(now).zip(sizes) {
            let weight = 1.0 / (size * size * now.len().max(1) as f64);
            for (a, b) in old.iter().zip(now) {
                above += weight * a * (b - a);
                below += weight * (b - a) * (b - a);
            }
        }
        match below > 0.0 {
            true => -self.part * above / below,
            false => self.part,
        }
    }
}
