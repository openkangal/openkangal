// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is written as an expression of a flat model: names become numbers of
//! unknowns, and what is known before the run is worked out.

use super::parts::placed;
use super::{below, Flattener, Scoped, Told};
use crate::expr::{
    angle, by_time, choice, fits, less, node, number, of, over, plus, power, times, together, Ex,
    Fun, Relation, E,
};
use crate::tree::{Path, Said, Sign};
use crate::EquationError;

/// A number, or a row of rows of them.
#[derive(Clone, Debug)]
pub enum Shape {
    One(E),
    Row(Vec<Shape>),
}

/// Expressions in expressions in parameters.
const DEEPEST: usize = 400;

/// Names in a loop with their values.
pub type Loops = Vec<(String, f64)>;

impl Shape {
    pub fn one(self) -> Told<E> {
        match self {
            Shape::One(e) => Ok(e),
            Shape::Row(_) => EquationError::model("a row stands where one number is meant"),
        }
    }

    fn pick(self, at: &[usize]) -> Told<Shape> {
        match (self, at) {
            (Shape::Row(all), [first, rest @ ..]) => match all.into_iter().nth(*first) {
                Some(own) => own.pick(rest),
                None => EquationError::model("a row has fewer places than are asked of it"),
            },
            (own, _) => Ok(own),
        }
    }

    /// Place by place.
    pub(super) fn with(self, other: Shape, f: &impl Fn(E, E) -> E) -> Told<Shape> {
        match (self, other) {
            (Shape::One(a), Shape::One(b)) => Ok(Shape::One(f(a, b))),
            (Shape::Row(a), Shape::Row(b)) if a.len() == b.len() => {
                let all = a.into_iter().zip(b).map(|(a, b)| a.with(b, f));
                Ok(Shape::Row(all.collect::<Told<_>>()?))
            }
            _ => EquationError::model("rows of different length cannot go together"),
        }
    }

    fn each(self, f: &impl Fn(E) -> E) -> Shape {
        match self {
            Shape::One(a) => Shape::One(f(a)),
            Shape::Row(all) => Shape::Row(all.into_iter().map(|a| a.each(f)).collect()),
        }
    }

    pub fn flat(self, out: &mut Vec<E>) {
        match self {
            Shape::One(a) => out.push(a),
            Shape::Row(all) => all.into_iter().for_each(|a| a.flat(out)),
        }
    }

    /// How many numbers it has, when each of them can be computed.
    fn counted(&self) -> Told<usize> {
        match self {
            Shape::One(e) => fits(e).map(|()| 1),
            Shape::Row(all) => all.iter().map(Shape::counted).sum(),
        }
    }

    fn count(&self) -> usize {
        match self {
            Shape::One(_) => 1,
            Shape::Row(all) => all.iter().map(Shape::count).sum(),
        }
    }

    /// Rows times columns.
    fn product(self, other: Shape) -> Told<Shape> {
        match (self, other) {
            (Shape::One(a), b) => Ok(b.each(&|b| times(a.clone(), b))),
            (a, Shape::One(b)) => Ok(a.each(&|a| times(a, b.clone()))),
            (Shape::Row(a), Shape::Row(b)) if a.len() == b.len() || is_table(&a) => {
                if is_table(&a) {
                    let own = |row: Shape| row.product(Shape::Row(b.clone()));
                    return Ok(Shape::Row(a.into_iter().map(own).collect::<Told<_>>()?));
                }
                let mut sum: Option<Shape> = None;
                for (a, b) in a.into_iter().zip(b) {
                    let own = a.product(b)?;
                    sum = Some(match sum {
                        Some(s) => s.with(own, &plus)?,
                        None => own,
                    });
                }
                Ok(sum.unwrap_or(Shape::One(number(0.0))))
            }
            _ => EquationError::model("rows of different length cannot be multiplied"),
        }
    }
}

fn is_table(all: &[Shape]) -> bool {
    matches!(all.first(), Some(Shape::Row(_)))
}

fn truth(v: bool) -> E {
    number(f64::from(u8::from(v)))
}

impl Flattener<'_> {
    /// The number of an expression that is known before the run.
    pub(super) fn constant(&mut self, s: &Scoped) -> Told<f64> {
        match self.scoped(s)?.known() {
            Some(v) => Ok(v),
            None => EquationError::model(
                "a size, a start or a parameter is made of something that changes with time",
            ),
        }
    }

    pub(super) fn scoped(&mut self, s: &Scoped) -> Told<E> {
        // Of a row that is written out only the place that is meant is looked at: each
        // place of a long row asks for its own.
        let (mut said, mut pick) = (&*s.said, &s.pick[..]);
        while let (Said::Row(all), [first, rest @ ..]) = (said, pick) {
            let Some(own) = all.get(*first) else {
                return EquationError::model("a row has fewer places than are asked of it");
            };
            (said, pick) = (own, rest);
        }
        let own = self.shape(said, &s.scope, &s.loops)?;
        own.pick(pick)?.one()
    }

    pub(super) fn expression(&mut self, said: &Said, scope: &str, loops: &Loops) -> Told<E> {
        self.shape(said, scope, loops)?.one()
    }

    /// The full name a path has from `scope`.
    pub(super) fn full(&mut self, path: &Path, scope: &str, loops: &Loops) -> Told<String> {
        let mut out = scope.to_owned();
        for (word, places) in &path.0 {
            let mut at = Vec::new();
            for p in places {
                let v = self.expression(p, scope, loops)?.known();
                let whole = v.filter(|v| *v >= 1.0 && v.fract() == 0.0 && *v < 1e6);
                match whole {
                    Some(v) => at.push(v as usize - 1),
                    None => {
                        return EquationError::model(format!(
                            "a place in {word} is no whole number from 1 on that is known before \
                             the run"
                        ));
                    }
                }
            }
            out = placed(&below(&out, word), &at);
        }
        self.spend(1 + out.len() / 64)?;
        Ok(out)
    }

    fn row(&mut self, name: &str, sizes: &[usize], at: &mut Vec<usize>) -> Told<Shape> {
        if at.len() == sizes.len() {
            return Ok(Shape::One(self.named(&placed(name, at), 0)?));
        }
        self.spend(sizes[at.len()] / 16)?;
        let mut out = Vec::new();
        for i in 0..sizes[at.len()] {
            at.push(i);
            out.push(self.row(name, sizes, at)?);
            at.pop();
        }
        Ok(Shape::Row(out))
    }

    pub(super) fn shape(&mut self, said: &Said, scope: &str, loops: &Loops) -> Told<Shape> {
        self.spend(1)?;
        self.deep += 1;
        let out = match self.deep > DEEPEST {
            true => EquationError::model("expressions hang on each other without end"),
            false => self.shape_here(said, scope, loops),
        };
        self.deep -= 1;
        let out = out?;
        self.spend(out.counted()?.saturating_sub(1))?;
        Ok(out)
    }

    fn shape_here(&mut self, said: &Said, scope: &str, loops: &Loops) -> Told<Shape> {
        let one = |e: E| Ok(Shape::One(e));
        match said {
            Said::Number(v) => one(number(*v)),
            Said::Truth(v) => one(truth(*v)),
            Said::Text(_) => EquationError::model("a text stands where a number is meant"),
            Said::Name(path) => {
                if let [(word, places)] = &path.0[..] {
                    if places.is_empty() {
                        if let Some((_, v)) = loops.iter().rev().find(|l| l.0 == *word) {
                            return one(number(*v));
                        }
                        if word == "time" {
                            return one(node(Ex::Time));
                        }
                    }
                }
                let name = self.full(path, scope, loops)?;
                match self.sizes.get(&name).cloned() {
                    Some(sizes) => self.row(&name, &sizes, &mut Vec::new()),
                    None => one(self.named(&name, 0)?),
                }
            }
            Said::Minus(a) => {
                let own = self.shape(a, scope, loops)?;
                Ok(own.each(&|a| less(number(0.0), a)))
            }
            Said::Not(a) => {
                let own = self.expression(a, scope, loops)?;
                one(match own.known() {
                    Some(v) => truth(v == 0.0),
                    None => node(Ex::Not(own)),
                })
            }
            Said::Two(..) => {
                // A long sum stands in itself on the left: one after the other, so that
                // it is not as deep as it is long.
                let (mut first, mut rest) = (said, Vec::new());
                while let Said::Two(sign, a, b) = first {
                    rest.push((*sign, b));
                    first = a;
                }
                let mut out = self.shape(first, scope, loops)?;
                for (sign, b) in rest.into_iter().rev() {
                    let b = self.shape(b, scope, loops)?;
                    out = self.two(sign, out, b)?;
                }
                Ok(out)
            }
            Said::If(ways, other) => {
                // Only the way that is known to be taken is looked at.
                let mut open = Vec::new();
                let mut last = None;
                for (when, then) in ways {
                    let when = self.expression(when, scope, loops)?;
                    match when.known() {
                        Some(v) if v == 0.0 => {}
                        Some(_) => {
                            last = Some(self.shape(then, scope, loops)?);
                            break;
                        }
                        None => open.push((when, self.shape(then, scope, loops)?)),
                    }
                }
                let mut out = match last {
                    Some(own) => own,
                    None => self.shape(other, scope, loops)?,
                };
                for (when, then) in open.into_iter().rev() {
                    out = then.with(out, &|a, b| choice(when.clone(), a, b))?;
                }
                Ok(out)
            }
            Said::Row(all) => {
                let own = all.iter().map(|a| self.shape(a, scope, loops));
                Ok(Shape::Row(own.collect::<Told<_>>()?))
            }
            Said::From(..) => EquationError::model("a range stands only behind in"),
            Said::Call(name, all) => self.call(name, all, scope, loops),
        }
    }

    fn two(&mut self, sign: Sign, a: Shape, b: Shape) -> Told<Shape> {
        match sign {
            Sign::Plus => return a.with(b, &plus),
            Sign::Minus => return a.with(b, &less),
            Sign::Times => {
                let (n, m) = (a.count(), b.count());
                let across = match &b {
                    Shape::Row(all) => all.len().max(1),
                    Shape::One(_) => 1,
                };
                self.spend(n + m + n.saturating_mul(m) / across)?;
                return a.product(b);
            }
            Sign::Over => {
                let b = b.one()?;
                return Ok(a.each(&|a| over(a, b.clone())));
            }
            _ => {}
        }
        let (a, b) = (a.one()?, b.one()?);
        let both = a.known().zip(b.known());
        let own = match sign {
            Sign::Power => power(a, b),
            Sign::And => match both {
                Some((a, b)) => truth(a != 0.0 && b != 0.0),
                None => node(Ex::And(a, b)),
            },
            Sign::Or => match both {
                Some((a, b)) => truth(a != 0.0 || b != 0.0),
                None => node(Ex::Or(a, b)),
            },
            Sign::Same | Sign::Other => {
                let same = match both {
                    Some((a, b)) => return Ok(Shape::One(truth((a == b) == (sign == Sign::Same)))),
                    None => node(Ex::Equal(a, b)),
                };
                match sign {
                    Sign::Same => same,
                    _ => node(Ex::Not(same)),
                }
            }
            _ => {
                self.spend(self.out.relations.len() / 16)?;
                self.relation(sign, a, b)
            }
        };
        Ok(Shape::One(own))
    }

    fn relation(&mut self, sign: Sign, a: E, b: E) -> E {
        if let Some((a, b)) = a.known().zip(b.known()) {
            return truth(match sign {
                Sign::Less => a < b,
                Sign::LessOrSame => a <= b,
                Sign::More => a > b,
                _ => a >= b,
            });
        }
        let all = &mut self.out.relations;
        let same = |r: &Relation| r.sign == sign && r.a == a && r.b == b;
        let at = all.iter().position(same).unwrap_or_else(|| {
            all.push(Relation {
                sign,
                a: a.clone(),
                b: b.clone(),
            });
            all.len() - 1
        });
        node(Ex::Is(at))
    }

    /// The derivative by time of `e`, as unknowns have it.
    pub(super) fn slope(&mut self, e: &E) -> Told<E> {
        let all = &mut self.out.unknowns;
        let own = by_time(e, &mut |i| super::slope_of(all, i))?;
        fits(&own).map(|()| own)
    }

    fn call(&mut self, name: &str, all: &[Said], scope: &str, loops: &Loops) -> Told<Shape> {
        let mut own = Vec::new();
        if name == "size" {
            return self.size(all, scope, loops);
        }
        for a in all {
            own.push(self.shape(a, scope, loops)?);
        }
        let one = |e: E| Ok(Shape::One(e));
        let count = own.len();
        let mut own = own.into_iter();
        let mut next = || match own.next() {
            Some(own) => Ok(own),
            None => EquationError::model(format!("{name} lacks something between its brackets")),
        };
        match (name, count) {
            ("noEvent", 1) => next(),
            ("smooth", 2) => {
                next()?;
                next()
            }
            ("initial", 0) => one(node(Ex::First)),
            ("sum", 1) => {
                let mut flat = Vec::new();
                next()?.flat(&mut flat);
                one(together(&flat, &mut plus).unwrap_or_else(|| number(0.0)))
            }
            ("zeros" | "ones", 1) => {
                let n = next()?.one()?.known().unwrap_or(-1.0);
                if !(0.0..=super::MOST as f64).contains(&n) {
                    return EquationError::model(format!("{name} takes a size"));
                }
                let v = if name == "ones" { 1.0 } else { 0.0 };
                Ok(Shape::Row(vec![Shape::One(number(v)); n as usize]))
            }
            ("der", 1) => match next()? {
                Shape::One(e) => one(self.slope(&e)?),
                Shape::Row(row) => {
                    let mut out = Vec::new();
                    for s in row {
                        out.push(Shape::One(self.slope(&s.one()?)?));
                    }
                    Ok(Shape::Row(out))
                }
            },
            ("pre", 1) => one(before(&next()?.one()?)?),
            ("edge", 1) => {
                let e = next()?.one()?;
                let was = before(&e)?;
                one(node(Ex::And(e, node(Ex::Not(was)))))
            }
            ("change", 1) => {
                let e = next()?.one()?;
                let was = before(&e)?;
                one(node(Ex::Not(node(Ex::Equal(e, was)))))
            }
            ("sample", 2) => {
                let (first, every) = (next()?.one()?.known(), next()?.one()?.known());
                match first.zip(every) {
                    Some((first, every)) if every > 0.0 => {
                        // The same moments are one beat, also when an expression is
                        // begun a second time.
                        let beats = &mut self.out.beats;
                        let own = [first, every];
                        let at = beats.iter().position(|b| *b == own).unwrap_or_else(|| {
                            beats.push(own);
                            beats.len() - 1
                        });
                        one(node(Ex::Beat(at)))
                    }
                    _ => EquationError::model(
                        "sample takes a first moment and a time above 0, both known before the run",
                    ),
                }
            }
            ("min" | "max", 1 | 2) => {
                let mut flat = Vec::new();
                for _ in 0..count {
                    next()?.flat(&mut flat);
                }
                let sign = if name == "min" {
                    Sign::Less
                } else {
                    Sign::More
                };
                self.spend(flat.len() * (1 + self.out.relations.len() / 16))?;
                let mut better = |out: E, b: E| {
                    let when = self.relation(sign, b.clone(), out.clone());
                    choice(when, b, out)
                };
                match together(&flat, &mut better) {
                    Some(own) => one(own),
                    None => EquationError::model(format!("{name} of nothing")),
                }
            }
            ("abs", 1) => {
                let a = next()?.one()?;
                let when = self.relation(Sign::MoreOrSame, a.clone(), number(0.0));
                one(choice(when, a.clone(), less(number(0.0), a)))
            }
            ("sign", 1) => {
                let a = next()?.one()?;
                let above = self.relation(Sign::More, a.clone(), number(0.0));
                let below = self.relation(Sign::Less, a, number(0.0));
                let rest = choice(below, number(-1.0), number(0.0));
                one(choice(above, number(1.0), rest))
            }
            ("atan2", 2) => {
                let (a, b) = (next()?.one()?, next()?.one()?);
                one(angle(a, b))
            }
            ("log10", 1) => {
                let a = of(Fun::Ln, next()?.one()?);
                one(over(a, number(std::f64::consts::LN_10)))
            }
            ("ceil", 1) => {
                let a = less(number(0.0), next()?.one()?);
                one(less(number(0.0), of(Fun::Floor, a)))
            }
            ("mod", 2) => {
                let (a, b) = (next()?.one()?, next()?.one()?);
                let whole = of(Fun::Floor, over(a.clone(), b.clone()));
                one(less(a, times(whole, b)))
            }
            (_, 1) => match Fun::named(name) {
                Some(f) => one(of(f, next()?.one()?)),
                None => unknown_function(name),
            },
            _ => unknown_function(name),
        }
    }

    fn size(&mut self, all: &[Said], scope: &str, loops: &Loops) -> Told<Shape> {
        if let [Said::Name(path), rest @ ..] = all {
            let name = self.full(path, scope, loops)?;
            let at = match rest {
                [] => 1.0,
                [at] => self.expression(at, scope, loops)?.known().unwrap_or(0.0),
                _ => 0.0,
            };
            let sizes = self.sizes.get(&name);
            let own = sizes.and_then(|s| s.get((at - 1.0) as usize).filter(|_| at >= 1.0));
            if let Some(own) = own {
                return Ok(Shape::One(number(*own as f64)));
            }
        }
        EquationError::model("size takes the name of a row and which of its sizes")
    }
}

fn unknown_function<T>(name: &str) -> Told<T> {
    EquationError::model(format!(
        "{name} is no function that is known here, or it has too many or too few things between \
         its brackets"
    ))
}

/// What `e` was before the event.
fn before(e: &E) -> Told<E> {
    match &***e {
        Ex::Kept(i) => Ok(node(Ex::Before(*i))),
        Ex::Number(_) => Ok(e.clone()),
        // At an event it is the unknown as it came there.
        Ex::Value(_) => Ok(e.clone()),
        _ => EquationError::model("pre takes the name of one number that changes only at events"),
    }
}
