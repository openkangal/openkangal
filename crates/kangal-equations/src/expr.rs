// SPDX-License-Identifier: AGPL-3.0-or-later
//! Expressions of a flat model: their value, their slope by one unknown, and
//! their derivative by time as an expression.

use crate::tree::Sign;
use crate::EquationError;
use std::collections::BTreeSet;
use std::rc::Rc;

pub type E = Rc<Node>;

/// An expression with its size and height. Parts are shared, so a short text can stand
/// for an expression no computer walks through: it is told by these numbers, without
/// walking.
#[derive(Debug)]
pub struct Node {
    ex: Ex,
    /// Parts, each as often as it is looked at.
    pub size: u64,
    /// Expressions in each other.
    height: usize,
}

/// The largest expression that is computed, and the highest: what looks at one goes down
/// into it by calls of itself.
const LARGEST: u64 = 200_000;
const HIGHEST: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fun {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Exp,
    Ln,
    Root,
    /// The whole number below.
    Floor,
}

/// Truths are 1 and 0.
#[derive(Debug, PartialEq)]
pub enum Ex {
    Number(f64),
    Time,
    /// An unknown or an input, by its number.
    Value(usize),
    /// What only changes at events, now and before the event.
    Kept(usize),
    Before(usize),
    Plus(E, E),
    Less(E, E),
    Times(E, E),
    Over(E, E),
    Power(E, E),
    /// The angle of the point `(second, first)`.
    Angle(E, E),
    Of(Fun, E),
    If(E, E, E),
    Not(E),
    And(E, E),
    Or(E, E),
    Equal(E, E),
    /// A relation by its number: between events it stays as it was.
    Is(usize),
    /// Is it now that this beat comes?
    Beat(usize),
    /// Is it the very first moment?
    First,
}

/// `a` against `b`; an event is where it changes.
#[derive(Clone, Debug)]
pub struct Relation {
    pub sign: Sign,
    pub a: E,
    pub b: E,
}

/// What an expression is looked at with.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub time: f64,
    pub values: &'a [f64],
    pub kept: &'a [f64],
    pub before: &'a [f64],
    pub relations: &'a [Relation],
    /// How the relations stand; none: as they are right now. Then each is worked out
    /// wherever it is met, again and again in what is made of others: only for a few.
    pub stand: Option<&'a [f64]>,
    pub beats: &'a [bool],
    pub is_first: bool,
}

pub fn number(v: f64) -> E {
    node(Ex::Number(v))
}

pub fn value(i: usize) -> E {
    node(Ex::Value(i))
}

impl std::ops::Deref for Node {
    type Target = Ex;

    fn deref(&self) -> &Ex {
        &self.ex
    }
}

impl PartialEq for Node {
    fn eq(&self, other: &Node) -> bool {
        let is_alike = self.size == other.size && self.height == other.height;
        std::ptr::eq(self, other) || (is_alike && self.ex == other.ex)
    }
}

pub fn node(ex: Ex) -> E {
    let parts: [Option<&E>; 3] = match &ex {
        Ex::Plus(a, b)
        | Ex::Less(a, b)
        | Ex::Times(a, b)
        | Ex::Over(a, b)
        | Ex::Power(a, b)
        | Ex::Angle(a, b)
        | Ex::And(a, b)
        | Ex::Or(a, b)
        | Ex::Equal(a, b) => [Some(a), Some(b), None],
        Ex::If(a, b, c) => [Some(a), Some(b), Some(c)],
        Ex::Of(_, a) | Ex::Not(a) => [Some(a), None, None],
        _ => [None; 3],
    };
    let parts = || parts.iter().flatten();
    let size = parts().fold(1u64, |n, e| n.saturating_add(e.size));
    let height = 1 + parts().map(|e| e.height).max().unwrap_or(0);
    Rc::new(Node { ex, size, height })
}

/// Can `e` be computed in a time a person waits for?
pub fn fits(e: &E) -> Result<(), EquationError> {
    match e.size <= LARGEST && e.height <= HIGHEST {
        true => Ok(()),
        false => EquationError::model(
            "an expression becomes too large when what its names stand for is put into it: give \
             its parts names of their own",
        ),
    }
}

/// All of `all` by `two`, from the left. A long row is halved, so that the expression
/// does not become as high as the row is long.
pub fn together(all: &[E], two: &mut dyn FnMut(E, E) -> E) -> Option<E> {
    const LONG: usize = 100;
    if all.len() <= LONG {
        return all.iter().cloned().reduce(two);
    }
    let (first, second) = all.split_at(all.len() / 2);
    let first = together(first, two)?;
    let second = together(second, two)?;
    Some(two(first, second))
}

fn truth(is: bool) -> f64 {
    f64::from(u8::from(is))
}

impl Ex {
    pub fn known(&self) -> Option<f64> {
        match self {
            Ex::Number(v) => Some(*v),
            _ => None,
        }
    }

    fn is(&self, v: f64) -> bool {
        self.known() == Some(v)
    }
}

fn folded(a: &E, b: &E, f: impl Fn(f64, f64) -> f64) -> Option<E> {
    Some(number(f(a.known()?, b.known()?)))
}

pub fn plus(a: E, b: E) -> E {
    match (a.is(0.0), b.is(0.0)) {
        (true, _) => b,
        (_, true) => a,
        _ => folded(&a, &b, |a, b| a + b).unwrap_or_else(|| node(Ex::Plus(a, b))),
    }
}

pub fn less(a: E, b: E) -> E {
    match b.is(0.0) {
        true => a,
        false => folded(&a, &b, |a, b| a - b).unwrap_or_else(|| node(Ex::Less(a, b))),
    }
}

pub fn times(a: E, b: E) -> E {
    match () {
        _ if a.is(0.0) || b.is(0.0) => number(0.0),
        _ if a.is(1.0) => b,
        _ if b.is(1.0) => a,
        _ => folded(&a, &b, |a, b| a * b).unwrap_or_else(|| node(Ex::Times(a, b))),
    }
}

pub fn over(a: E, b: E) -> E {
    match () {
        _ if b.is(1.0) => a,
        _ if a.is(0.0) && !b.is(0.0) => a,
        _ => folded(&a, &b, |a, b| a / b).unwrap_or_else(|| node(Ex::Over(a, b))),
    }
}

pub fn power(a: E, b: E) -> E {
    match () {
        _ if b.is(1.0) => a,
        _ if b.is(0.0) => number(1.0),
        _ => folded(&a, &b, f64::powf).unwrap_or_else(|| node(Ex::Power(a, b))),
    }
}

pub fn angle(a: E, b: E) -> E {
    folded(&a, &b, f64::atan2).unwrap_or_else(|| node(Ex::Angle(a, b)))
}

pub fn of(f: Fun, a: E) -> E {
    match a.known() {
        Some(v) => number(f.at(v)),
        None => node(Ex::Of(f, a)),
    }
}

pub fn choice(when: E, a: E, b: E) -> E {
    match when.known() {
        Some(v) if v != 0.0 => a,
        Some(_) => b,
        None if a == b => a,
        None => node(Ex::If(when, a, b)),
    }
}

impl Fun {
    pub fn named(name: &str) -> Option<Fun> {
        Some(match name {
            "sin" => Fun::Sin,
            "cos" => Fun::Cos,
            "tan" => Fun::Tan,
            "asin" => Fun::Asin,
            "acos" => Fun::Acos,
            "atan" => Fun::Atan,
            "sinh" => Fun::Sinh,
            "cosh" => Fun::Cosh,
            "tanh" => Fun::Tanh,
            "exp" => Fun::Exp,
            "log" => Fun::Ln,
            "sqrt" => Fun::Root,
            "floor" | "integer" => Fun::Floor,
            _ => return None,
        })
    }

    fn at(self, x: f64) -> f64 {
        match self {
            Fun::Sin => x.sin(),
            Fun::Cos => x.cos(),
            Fun::Tan => x.tan(),
            Fun::Asin => x.asin(),
            Fun::Acos => x.acos(),
            Fun::Atan => x.atan(),
            Fun::Sinh => x.sinh(),
            Fun::Cosh => x.cosh(),
            Fun::Tanh => x.tanh(),
            Fun::Exp => x.exp(),
            Fun::Ln => x.ln(),
            Fun::Root => x.sqrt(),
            Fun::Floor => x.floor(),
        }
    }

    /// Its slope by what is in it, as an expression.
    fn slope(self, a: &E) -> E {
        let own = |f: Fun| of(f, a.clone());
        let square = |e: E| times(e.clone(), e);
        let one = || number(1.0);
        match self {
            Fun::Sin => own(Fun::Cos),
            Fun::Cos => less(number(0.0), own(Fun::Sin)),
            Fun::Tan => plus(one(), square(own(Fun::Tan))),
            Fun::Asin => over(one(), of(Fun::Root, less(one(), square(a.clone())))),
            Fun::Acos => over(number(-1.0), of(Fun::Root, less(one(), square(a.clone())))),
            Fun::Atan => over(one(), plus(one(), square(a.clone()))),
            Fun::Sinh => own(Fun::Cosh),
            Fun::Cosh => own(Fun::Sinh),
            Fun::Tanh => less(one(), square(own(Fun::Tanh))),
            Fun::Exp => own(Fun::Exp),
            Fun::Ln => over(one(), a.clone()),
            Fun::Root => over(number(0.5), own(Fun::Root)),
            Fun::Floor => number(0.0),
        }
    }

    fn slope_at(self, x: f64) -> f64 {
        match self {
            Fun::Sin => x.cos(),
            Fun::Cos => -x.sin(),
            Fun::Tan => 1.0 + x.tan().powi(2),
            Fun::Asin => 1.0 / (1.0 - x * x).sqrt(),
            Fun::Acos => -1.0 / (1.0 - x * x).sqrt(),
            Fun::Atan => 1.0 / (1.0 + x * x),
            Fun::Sinh => x.cosh(),
            Fun::Cosh => x.sinh(),
            Fun::Tanh => 1.0 - x.tanh().powi(2),
            Fun::Exp => x.exp(),
            Fun::Ln => 1.0 / x,
            Fun::Root => 0.5 / x.sqrt(),
            Fun::Floor => 0.0,
        }
    }
}

impl Relation {
    /// Above 0 where it holds, below 0 where it does not; 0 between.
    pub fn margin(&self, l: &Look) -> f64 {
        let (a, b) = (l.at(&self.a), l.at(&self.b));
        match self.sign {
            Sign::Less | Sign::LessOrSame => b - a,
            _ => a - b,
        }
    }

    pub fn holds(&self, l: &Look) -> bool {
        let margin = self.margin(l);
        match self.sign {
            Sign::LessOrSame | Sign::MoreOrSame => margin >= 0.0,
            _ => margin > 0.0,
        }
    }
}

impl Look<'_> {
    pub fn at(&self, e: &Ex) -> f64 {
        self.slope(e, usize::MAX).0
    }

    /// The value of `e` and how fast it changes with unknown `by`.
    pub fn slope(&self, e: &Ex, by: usize) -> (f64, f64) {
        let is = |e: &Ex| self.at(e) != 0.0;
        match e {
            Ex::Number(v) => (*v, 0.0),
            Ex::Time => (self.time, 0.0),
            Ex::Value(i) => (self.values[*i], truth(*i == by)),
            Ex::Kept(i) => (self.kept[*i], 0.0),
            Ex::Before(i) => (self.before[*i], 0.0),
            Ex::Plus(a, b) => {
                let ((a, da), (b, db)) = (self.slope(a, by), self.slope(b, by));
                (a + b, da + db)
            }
            Ex::Less(a, b) => {
                let ((a, da), (b, db)) = (self.slope(a, by), self.slope(b, by));
                (a - b, da - db)
            }
            Ex::Times(a, b) => {
                let ((a, da), (b, db)) = (self.slope(a, by), self.slope(b, by));
                (a * b, da * b + a * db)
            }
            Ex::Over(a, b) => {
                let ((a, da), (b, db)) = (self.slope(a, by), self.slope(b, by));
                (a / b, (da - a / b * db) / b)
            }
            Ex::Power(a, b) => {
                let ((a, da), (b, db)) = (self.slope(a, by), self.slope(b, by));
                let own = a.powf(b);
                let mut slope = 0.0;
                if da != 0.0 {
                    slope += b * a.powf(b - 1.0) * da;
                }
                if db != 0.0 {
                    slope += own * a.ln() * db;
                }
                (own, slope)
            }
            Ex::Angle(a, b) => {
                let ((a, da), (b, db)) = (self.slope(a, by), self.slope(b, by));
                (a.atan2(b), (da * b - a * db) / (a * a + b * b))
            }
            Ex::Of(f, a) => {
                let (a, da) = self.slope(a, by);
                let slope = if da == 0.0 { 0.0 } else { f.slope_at(a) * da };
                (f.at(a), slope)
            }
            Ex::If(when, a, b) => self.slope(if is(when) { a } else { b }, by),
            Ex::Not(a) => (truth(!is(a)), 0.0),
            Ex::And(a, b) => (truth(is(a) && is(b)), 0.0),
            Ex::Or(a, b) => (truth(is(a) || is(b)), 0.0),
            Ex::Equal(a, b) => (truth(self.at(a) == self.at(b)), 0.0),
            Ex::Is(k) => {
                let own = match self.stand {
                    Some(stand) => stand[*k],
                    None => truth(self.relations[*k].holds(self)),
                };
                (own, 0.0)
            }
            Ex::Beat(k) => (truth(self.beats.get(*k) == Some(&true)), 0.0),
            Ex::First => (truth(self.is_first), 0.0),
        }
    }
}

/// Every unknown and input in `e`, those of its conditions left out.
pub fn within(e: &Ex, out: &mut BTreeSet<usize>) {
    match e {
        Ex::Value(i) => {
            out.insert(*i);
        }
        Ex::Plus(a, b)
        | Ex::Less(a, b)
        | Ex::Times(a, b)
        | Ex::Over(a, b)
        | Ex::Power(a, b)
        | Ex::Angle(a, b)
        | Ex::If(_, a, b) => {
            within(a, out);
            within(b, out);
        }
        Ex::Of(_, a) => within(a, out),
        _ => {}
    }
}

/// The derivative of `e` by time; `of` gives that of an unknown.
pub fn by_time(
    e: &E,
    of_value: &mut dyn FnMut(usize) -> Result<E, EquationError>,
) -> Result<E, EquationError> {
    Ok(match &***e {
        Ex::Time => number(1.0),
        Ex::Value(i) => of_value(*i)?,
        Ex::Plus(a, b) => plus(by_time(a, of_value)?, by_time(b, of_value)?),
        Ex::Less(a, b) => less(by_time(a, of_value)?, by_time(b, of_value)?),
        Ex::Times(a, b) => {
            let (da, db) = (by_time(a, of_value)?, by_time(b, of_value)?);
            plus(times(da, b.clone()), times(a.clone(), db))
        }
        Ex::Over(a, b) => {
            let (da, db) = (by_time(a, of_value)?, by_time(b, of_value)?);
            over(less(da, times(e.clone(), db)), b.clone())
        }
        Ex::Power(a, b) => {
            let (da, db) = (by_time(a, of_value)?, by_time(b, of_value)?);
            let lower = power(a.clone(), less(b.clone(), number(1.0)));
            let of_base = times(times(b.clone(), lower), da);
            let of_power = match db.is(0.0) {
                true => db,
                false => times(times(e.clone(), of(Fun::Ln, a.clone())), db),
            };
            plus(of_base, of_power)
        }
        Ex::Angle(a, b) => {
            let (da, db) = (by_time(a, of_value)?, by_time(b, of_value)?);
            let up = less(times(da, b.clone()), times(a.clone(), db));
            let square = |e: &E| times(e.clone(), e.clone());
            over(up, plus(square(a), square(b)))
        }
        Ex::Of(f, a) => times(f.slope(a), by_time(a, of_value)?),
        Ex::If(when, a, b) => {
            let (da, db) = (by_time(a, of_value)?, by_time(b, of_value)?);
            choice(when.clone(), da, db)
        }
        // They change only at events.
        _ => number(0.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Doubled a hundred times it has more parts than there are atoms; it is told by its
    /// numbers, at once.
    #[test]
    fn what_is_too_large_is_told_without_walking_it() {
        let doubled = |times: usize| (0..times).fold(value(0), |e, _| node(Ex::Plus(e.clone(), e)));
        assert_eq!(doubled(10).size, 2047);
        assert!(fits(&doubled(10)).is_ok() && fits(&doubled(100)).is_err());
        let own = doubled(100);
        assert!(own == own.clone());
        let row = vec![value(0); 5000];
        let sum = together(&row, &mut plus).unwrap();
        assert!(fits(&sum).is_ok() && sum.height < 120);
        let high = row[..1000].iter().cloned().reduce(plus).unwrap();
        assert!(fits(&high).is_err());
    }

    #[test]
    fn slopes_and_derivatives_by_time_agree_with_differences() {
        // x = sin t, y = 2 + cos t; the derivatives are numbers 2 and 3.
        let (x, y) = (value(0), value(1));
        let all = [
            of(Fun::Exp, times(x.clone(), y.clone())),
            power(y.clone(), number(1.5)),
            power(y.clone(), x.clone()),
            over(of(Fun::Tanh, x.clone()), plus(y.clone(), node(Ex::Time))),
            angle(x.clone(), y.clone()),
            of(Fun::Asin, times(number(0.5), x.clone())),
            of(
                Fun::Root,
                less(times(y.clone(), y.clone()), of(Fun::Atan, x)),
            ),
        ];
        let at = |t: f64| [t.sin(), 2.0 + t.cos(), t.cos(), -t.sin()];
        let look = |t: f64, values: &[f64; 4], e: &Ex, by: usize| {
            let l = Look {
                time: t,
                values,
                kept: &[],
                before: &[],
                relations: &[],
                stand: None,
                beats: &[],
                is_first: false,
            };
            l.slope(e, by)
        };
        for e in &all {
            let own = by_time(e, &mut |i| Ok(value(i + 2))).unwrap();
            let t = 0.7;
            let h = 1e-5;
            let step = |t: f64| look(t, &at(t), e, 0).0;
            let wanted = (step(t + h) - step(t - h)) / (2.0 * h);
            let found = look(t, &at(t), &own, 0).0;
            assert!((found - wanted).abs() < 1e-8, "{found} {wanted}");
            for by in 0..2 {
                let (mut more, mut fewer) = (at(t), at(t));
                more[by] += h;
                fewer[by] -= h;
                let wanted = (look(t, &more, e, 0).0 - look(t, &fewer, e, 0).0) / (2.0 * h);
                let found = look(t, &at(t), e, by).1;
                assert!((found - wanted).abs() < 1e-8, "{found} {wanted}");
            }
        }
    }
}
