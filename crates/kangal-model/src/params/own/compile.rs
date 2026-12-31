// SPDX-License-Identifier: AGPL-3.0-or-later
//! From the text of a formula over fields to the steps that work it out, with
//! the kind and the unit of every branch checked on the way.

use super::run::{Op, Reads};
use super::{FieldName, Kind, Own, OwnError, Powers, MOST_STEPS};
use crate::doc::FeatureId;
use crate::params::condition::{CmpOp, Cond};
use crate::params::expr::{parse, parse_over_fields, BinOp, Expr, FieldFunc, FormulaError, Func};
use crate::params::value::Sort;
use crate::params::ParamRef;

/// What a branch gives.
#[derive(Clone, Copy, Debug)]
struct Gives {
    kind: Kind,
    powers: Powers,
}

const PLAIN: Gives = Gives {
    kind: Kind::Number,
    powers: Powers::NONE,
};

struct Compiler<'a> {
    fields: &'a [FieldName],
    ops: Vec<Op>,
    reads: Vec<usize>,
}

/// The reference a name of a field becomes: its place in the list, and the
/// number of the component when one is named.
fn resolve(fields: &[FieldName], name: &str) -> Option<ParamRef> {
    let of = |field: usize, part: String| ParamRef::feature(FeatureId(field as u64), part);
    if let Some(i) = fields.iter().position(|f| f.name == name) {
        return Some(of(i, String::new()));
    }
    let (base, part) = name.rsplit_once('.')?;
    let i = fields.iter().position(|f| f.name == base)?;
    Some(of(i, fields[i].kind.part(part)?.to_string()))
}

pub(super) fn compile(text: &str, unit: &str, fields: &[FieldName]) -> Result<Own, OwnError> {
    let e = parse_over_fields(text, &|name| resolve(fields, name))?;
    let mut c = Compiler {
        fields,
        ops: Vec::new(),
        reads: Vec::new(),
    };
    let gives = c.branch(&e)?;
    if gives.kind != Kind::Number {
        return Err(OwnError::NotNumber(gives.kind));
    }
    let (powers, factor, zero) = wished(unit.trim())?;
    if powers != gives.powers {
        return Err(OwnError::UnitOff {
            found: gives.powers,
            unit: unit.trim().to_owned(),
        });
    }
    c.reads.sort_unstable();
    c.reads.dedup();
    Ok(Own {
        ops: c.ops,
        reads: c.reads,
        unit: (factor, zero),
    })
}

/// The powers, the size and the zero of the unit a person writes: `MPa`,
/// `kg/m³`, `1/s`, `°C`.
fn wished(unit: &str) -> Result<(Powers, f64, f64), OwnError> {
    if unit.is_empty() {
        return Ok((Powers::NONE, 1.0, 0.0));
    }
    let bad = || OwnError::BadUnit(unit.to_owned());
    let text = match unit.strip_prefix("1/") {
        Some(rest) => format!("1/(1 {rest})"),
        None => format!("1 {unit}"),
    };
    let e = parse(&text, &|_| None).map_err(|_| bad())?;
    if let Expr::Num(n, Some(u)) = &e {
        // Only a unit, no number with one.
        if *n != 1.0 {
            return Err(bad());
        }
        return Ok((u.dim().into(), u.factor(), u.value(0.0)));
    }
    let mut c = Compiler {
        fields: &[],
        ops: Vec::new(),
        reads: Vec::new(),
    };
    let gives = c.branch(&e).map_err(|_| bad())?;
    let size = super::run::run(&c.ops, 1, &|_, _, _| {});
    match size[..] {
        [v] if v.is_finite() && v > 0.0 => Ok((gives.powers, v, 0.0)),
        _ => Err(bad()),
    }
}

/// The number that is written there, with its sign.
fn written(e: &Expr) -> Option<f64> {
    match e {
        Expr::Num(v, None) => Some(*v),
        Expr::Neg(e) => written(e).map(|v| -v),
        _ => None,
    }
}

/// Is it a point on a scale, which cannot be multiplied?
fn is_on_scale(e: &Expr) -> bool {
    match e {
        Expr::Num(_, Some(u)) => u.is_scale(),
        Expr::Neg(e) => is_on_scale(e),
        _ => false,
    }
}

fn no_number(found: Sort) -> OwnError {
    OwnError::Formula(FormulaError::NotNumber { func: "=", found })
}

impl Compiler<'_> {
    fn push(&mut self, op: Op) -> Result<(), OwnError> {
        if self.ops.len() == MOST_STEPS {
            return Err(OwnError::TooMany);
        }
        self.ops.push(op);
        Ok(())
    }

    fn branch(&mut self, e: &Expr) -> Result<Gives, OwnError> {
        match e {
            Expr::Num(v, unit) => {
                self.push(Op::Number(unit.map_or(*v, |u| u.value(*v))))?;
                let powers = unit.map_or(Powers::NONE, |u| u.dim().into());
                Ok(Gives { powers, ..PLAIN })
            }
            Expr::Pi => {
                self.push(Op::Number(std::f64::consts::PI))?;
                Ok(PLAIN)
            }
            Expr::Ref(r) => self.field(r),
            Expr::Neg(e) => {
                let gives = self.branch(e)?;
                self.push(Op::Neg)?;
                Ok(gives)
            }
            Expr::Bin(op, a, b) => self.joined(*op, a, b),
            Expr::Call(f, args) => self.call(*f, args),
            Expr::If(c, yes, no) => self.choice(c, yes, no),
            Expr::Truth(_) | Expr::Test(_) => Err(no_number(Sort::Truth)),
            Expr::Text(_) => Err(no_number(Sort::Text)),
        }
    }

    /// `yes` where `c` holds, else `no`; no value where a side of a
    /// comparison has none.
    fn choice(&mut self, c: &Cond, yes: &Expr, no: &Expr) -> Result<Gives, OwnError> {
        let then = |c: &Cond, yes: &Expr, no: &Expr| {
            Expr::If(
                Box::new(c.clone()),
                Box::new(yes.clone()),
                Box::new(no.clone()),
            )
        };
        match c {
            Cond::Not(c) => self.choice(c, no, yes),
            Cond::And(a, b) => self.choice(a, &then(b, yes, no), no),
            Cond::Or(a, b) => self.choice(a, yes, &then(b, yes, no)),
            Cond::Is(Expr::Truth(always)) => self.branch(if *always { yes } else { no }),
            Cond::Is(_) => Err(no_number(Sort::Truth)),
            Cond::Cmp(a, op, b) => match op {
                CmpOp::Lt => self.less(a, b, yes, no),
                CmpOp::Gt => self.less(b, a, yes, no),
                CmpOp::Ge => self.less(a, b, no, yes),
                CmpOp::Le => self.less(b, a, no, yes),
                CmpOp::Eq | CmpOp::Ne => {
                    let (same, other) = match op {
                        CmpOp::Eq => (yes, no),
                        _ => (no, yes),
                    };
                    let turned = Cond::Cmp(b.clone(), CmpOp::Lt, a.clone());
                    self.less(a, b, other, &then(&turned, other, same))
                }
            },
        }
    }

    /// `yes` where `a` is less than `b`, else `no`.
    fn less(&mut self, a: &Expr, b: &Expr, yes: &Expr, no: &Expr) -> Result<Gives, OwnError> {
        let a = self.argument("if", a, Kind::Number)?;
        let b = self.argument("if", b, Kind::Number)?;
        self.alike("<", a, b)?;
        let yes = self.branch(yes)?;
        let no = self.branch(no)?;
        let gives = self.alike("if", yes, no)?;
        self.push(Op::Choose)?;
        Ok(gives)
    }

    fn field(&mut self, r: &ParamRef) -> Result<Gives, OwnError> {
        // Stored references of parameters have no place here.
        let missing =
            || OwnError::Formula(FormulaError::Missing(crate::params::expr::stored_ref(r)));
        let ParamRef::Feature { feature, path } = r else {
            return Err(missing());
        };
        let number = feature.0 as usize;
        let field = self.fields.get(number).ok_or_else(missing)?;
        let part = match path.as_str() {
            "" => None,
            path => {
                let own = path.parse::<usize>().ok();
                Some(
                    own.filter(|i| *i < field.kind.width())
                        .ok_or_else(missing)?,
                )
            }
        };
        let gives = Gives {
            kind: part.map_or(field.kind, |_| Kind::Number),
            powers: field.dim.into(),
        };
        self.reads.push(number);
        self.push(Op::Field(Reads {
            field: number,
            width: field.kind.width(),
            part,
            factor: field.factor,
        }))?;
        Ok(gives)
    }

    /// `b` beside `a` of the same kind and unit.
    fn alike(&self, op: &'static str, a: Gives, b: Gives) -> Result<Gives, OwnError> {
        if a.kind != b.kind {
            return Err(OwnError::Kinds {
                op,
                a: a.kind,
                b: b.kind,
            });
        }
        if a.powers != b.powers {
            return Err(OwnError::Unlike {
                op,
                a: a.powers,
                b: b.powers,
            });
        }
        Ok(a)
    }

    fn joined(&mut self, op: BinOp, a: &Expr, b: &Expr) -> Result<Gives, OwnError> {
        let adds = matches!(op, BinOp::Add | BinOp::Sub);
        if !adds && (is_on_scale(a) || is_on_scale(b)) {
            return Err(OwnError::Scale);
        }
        let first = self.branch(a)?;
        let second = self.branch(b)?;
        let kinds = |op| OwnError::Kinds {
            op,
            a: first.kind,
            b: second.kind,
        };
        let is_number = |g: Gives| g.kind == Kind::Number;
        match op {
            BinOp::Add => {
                let gives = self.alike("+", first, second)?;
                self.push(Op::Add)?;
                Ok(gives)
            }
            BinOp::Sub => {
                let gives = self.alike("-", first, second)?;
                self.push(Op::Sub)?;
                Ok(gives)
            }
            BinOp::Mul => {
                let kind = match (is_number(first), is_number(second)) {
                    (true, _) => second.kind,
                    (_, true) => first.kind,
                    _ => return Err(kinds("*")),
                };
                let powers = first.powers.times(second.powers).ok_or(OwnError::Power)?;
                self.push(Op::Times)?;
                Ok(Gives { kind, powers })
            }
            BinOp::Div => {
                if !is_number(second) {
                    return Err(kinds("/"));
                }
                let powers = first.powers.over(second.powers).ok_or(OwnError::Power)?;
                self.push(Op::Over)?;
                Ok(Gives {
                    kind: first.kind,
                    powers,
                })
            }
            BinOp::Pow => {
                if !is_number(first) || !is_number(second) {
                    return Err(kinds("^"));
                }
                if !second.powers.is_none() {
                    return Err(OwnError::Power);
                }
                let powers = match first.powers.is_none() {
                    true => Powers::NONE,
                    // The unit of the result must not depend on the point.
                    false => {
                        (written(b).and_then(|n| first.powers.to(n))).ok_or(OwnError::Power)?
                    }
                };
                self.push(Op::Power)?;
                Ok(Gives { powers, ..PLAIN })
            }
        }
    }

    /// The argument `e` of `func`, which takes a `wanted`.
    fn argument(&mut self, func: &'static str, e: &Expr, wanted: Kind) -> Result<Gives, OwnError> {
        let gives = self.branch(e)?;
        if gives.kind != wanted {
            return Err(OwnError::Kind {
                func,
                wanted,
                found: gives.kind,
            });
        }
        Ok(gives)
    }

    /// A number without a unit, or an angle.
    fn bare(&mut self, func: &'static str, e: &Expr, angle: bool) -> Result<(), OwnError> {
        let found = self.argument(func, e, Kind::Number)?.powers;
        let fits = match angle {
            true => found.is_angle(),
            false => found.is_none(),
        };
        match fits {
            true => Ok(()),
            false => Err(OwnError::Unit { func, angle, found }),
        }
    }

    fn call(&mut self, f: Func, args: &[Expr]) -> Result<Gives, OwnError> {
        let name = f.name();
        let angle = Gives {
            powers: super::Dim::ANGLE.into(),
            ..PLAIN
        };
        let gives = match f {
            Func::OfField(own) => return self.call_of_field(own, args),
            Func::Text => return Err(no_number(Sort::Text)),
            Func::Sin | Func::Cos | Func::Tan => {
                self.bare(name, &args[0], true)?;
                PLAIN
            }
            Func::Asin | Func::Acos | Func::Atan => {
                self.bare(name, &args[0], false)?;
                angle
            }
            Func::Round | Func::Floor | Func::Ceil => {
                self.bare(name, &args[0], false)?;
                PLAIN
            }
            Func::Sqrt => {
                if is_on_scale(&args[0]) {
                    return Err(OwnError::Scale);
                }
                let own = self.argument(name, &args[0], Kind::Number)?;
                let powers = own.powers.to(0.5).ok_or(OwnError::Power)?;
                Gives { powers, ..PLAIN }
            }
            Func::Abs => self.argument(name, &args[0], Kind::Number)?,
            Func::Min | Func::Max => {
                let first = self.argument(name, &args[0], Kind::Number)?;
                for e in &args[1..] {
                    let next = self.argument(name, e, Kind::Number)?;
                    self.alike(name, first, next)?;
                    self.push(Op::Call(f))?;
                }
                return Ok(first);
            }
        };
        self.push(Op::Call(f))?;
        Ok(gives)
    }

    fn call_of_field(&mut self, f: FieldFunc, args: &[Expr]) -> Result<Gives, OwnError> {
        let name = f.name();
        let gives = match f {
            FieldFunc::Exp | FieldFunc::Ln | FieldFunc::Log10 => {
                self.bare(name, &args[0], false)?;
                PLAIN
            }
            FieldFunc::Sign => {
                self.argument(name, &args[0], Kind::Number)?;
                PLAIN
            }
            FieldFunc::Atan2 => {
                let a = self.argument(name, &args[0], Kind::Number)?;
                let b = self.argument(name, &args[1], Kind::Number)?;
                self.alike(name, a, b)?;
                Gives {
                    powers: super::Dim::ANGLE.into(),
                    ..PLAIN
                }
            }
            FieldFunc::Mises | FieldFunc::Tresca | FieldFunc::Mean => {
                let own = self.argument(name, &args[0], Kind::Tensor)?;
                Gives {
                    powers: own.powers,
                    ..PLAIN
                }
            }
            FieldFunc::Principal => {
                let own = self.argument(name, &args[0], Kind::Tensor)?;
                let which = [1.0, 2.0, 3.0]
                    .iter()
                    .position(|n| written(&args[1]) == Some(*n));
                self.push(Op::Principal(which.ok_or(OwnError::Which)?))?;
                return Ok(Gives {
                    powers: own.powers,
                    ..PLAIN
                });
            }
            FieldFunc::Length => {
                let own = self.argument(name, &args[0], Kind::Vector)?;
                Gives {
                    powers: own.powers,
                    ..PLAIN
                }
            }
            FieldFunc::Dot | FieldFunc::Cross => {
                let a = self.argument(name, &args[0], Kind::Vector)?;
                let b = self.argument(name, &args[1], Kind::Vector)?;
                Gives {
                    kind: match f {
                        FieldFunc::Cross => Kind::Vector,
                        _ => Kind::Number,
                    },
                    powers: a.powers.times(b.powers).ok_or(OwnError::Power)?,
                }
            }
        };
        self.push(Op::Call(Func::OfField(f)))?;
        Ok(gives)
    }
}
