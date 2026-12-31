// SPDX-License-Identifier: AGPL-3.0-or-later
//! Expressions: from tokens to the tree, by rank of the signs.

use crate::ast::{BinaryOp, Expr, ExprKind, UnaryOp};
use crate::error::Pos;
use crate::lexer::{Piece, Token};
use crate::parse::{Parsed, Parser, KEYWORDS};
use std::sync::Arc;

/// The signs between two values with their rank; the higher ones first
/// take what stands beside them.
fn rank(sign: &str) -> Option<(u8, Option<BinaryOp>)> {
    Some(match sign {
        "||" => (1, None),
        "&&" => (2, None),
        "==" => (3, Some(BinaryOp::Equal)),
        "!=" => (3, Some(BinaryOp::Different)),
        "<" => (4, Some(BinaryOp::Less)),
        "<=" => (4, Some(BinaryOp::LessOrEqual)),
        ">" => (4, Some(BinaryOp::Greater)),
        ">=" => (4, Some(BinaryOp::GreaterOrEqual)),
        ".." | "..=" => (5, None),
        "+" => (6, Some(BinaryOp::Add)),
        "-" => (6, Some(BinaryOp::Subtract)),
        "*" => (7, Some(BinaryOp::Multiply)),
        "/" => (7, Some(BinaryOp::Divide)),
        "%" => (7, Some(BinaryOp::Remainder)),
        "**" => (8, Some(BinaryOp::Power)),
        _ => return None,
    })
}

impl Parser {
    pub fn expression(&mut self) -> Parsed<Expr> {
        self.deeper(|p| p.ranked(1))
    }

    /// An expression of signs of rank `least` and higher.
    fn ranked(&mut self, least: u8) -> Parsed<Expr> {
        let mut left = self.unary()?;
        loop {
            let Token::Sign(sign) = *self.peek() else {
                return Ok(left);
            };
            let Some((level, op)) = rank(sign).filter(|r| r.0 >= least) else {
                return Ok(left);
            };
            let pos = self.pos();
            self.next();
            // `2 ** 3 ** 2` is `2 ** 9`; the others go from left to right.
            let next = if sign == "**" { level } else { level + 1 };
            let right = self.deeper(|p| p.ranked(next))?;
            let (a, b) = (Box::new(left), Box::new(right));
            let kind = match (sign, op) {
                (_, Some(op)) => ExprKind::Binary(op, a, b),
                ("&&", _) => ExprKind::And(a, b),
                ("||", _) => ExprKind::Or(a, b),
                _ => ExprKind::Range {
                    from: a,
                    to: b,
                    with_last: sign == "..=",
                },
            };
            left = self.node(pos, kind)?;
        }
    }

    fn unary(&mut self) -> Parsed<Expr> {
        let pos = self.pos();
        let op = match self.peek() {
            Token::Sign("-") => UnaryOp::Negate,
            Token::Sign("!") => UnaryOp::Not,
            _ => return self.with_parts(),
        };
        self.next();
        // `-2 ** 2` is -4: the power is taken first.
        let of = self.deeper(|p| match op {
            UnaryOp::Negate => p.ranked(8),
            UnaryOp::Not => p.unary(),
        })?;
        // A negative number is a number, not a sum to do every time.
        let kind = match (op, &of.kind) {
            (UnaryOp::Negate, ExprKind::Number(n)) => ExprKind::Number(-n),
            _ => ExprKind::Unary(op, Box::new(of)),
        };
        self.node(pos, kind)
    }

    /// A value and the `[...]`, `.name` and `.name(...)` after it.
    fn with_parts(&mut self) -> Parsed<Expr> {
        let mut value = self.value()?;
        loop {
            let pos = self.pos();
            if self.take_sign("[") {
                let index = self.expression()?;
                self.want_sign("]")?;
                let kind = ExprKind::Index(Box::new(value), Box::new(index));
                value = self.node(pos, kind)?;
            } else if self.take_sign(".") {
                let at = self.pos();
                let name = self.any_word("a name")?;
                let kind = if self.take_sign("(") {
                    ExprKind::Method(Box::new(value), name, self.values(")")?)
                } else {
                    let key = Expr::new(at, ExprKind::Text(name.into()));
                    ExprKind::Index(Box::new(value), Box::new(key))
                };
                value = self.node(at, kind)?;
            } else {
                return Ok(value);
            }
        }
    }

    /// A word, also one of the language: after a point and as a key it
    /// cannot be mistaken.
    fn any_word(&mut self, what: &str) -> Parsed<String> {
        match self.peek() {
            Token::Word(w) => {
                let word = w.clone();
                self.next();
                Ok(word)
            }
            _ => self.error(format!("expected {what}, found {}", self.found())),
        }
    }

    /// Values with commas between them, up to `close`.
    fn values(&mut self, close: &str) -> Parsed<Vec<Expr>> {
        let mut out = Vec::new();
        while !self.take_sign(close) {
            out.push(self.expression()?);
            if !self.is_sign(close) {
                self.want_sign(",")?;
            }
        }
        Ok(out)
    }

    fn value(&mut self) -> Parsed<Expr> {
        let pos = self.pos();
        let kind = match self.peek().clone() {
            Token::Number(n) => {
                self.next();
                ExprKind::Number(n)
            }
            Token::Text(t) => {
                self.next();
                ExprKind::Text(t.into())
            }
            Token::Template(pieces) => {
                self.next();
                self.template(pieces, pos)?
            }
            Token::Word(w) => match w.as_str() {
                "true" | "false" => {
                    self.next();
                    ExprKind::Bool(w == "true")
                }
                "nil" => {
                    self.next();
                    ExprKind::Nil
                }
                _ if KEYWORDS.contains(&w.as_str()) => {
                    return self.error(format!("expected a value, found `{w}`"));
                }
                _ => {
                    self.next();
                    if self.take_sign("(") {
                        ExprKind::Call(w, self.values(")")?)
                    } else {
                        ExprKind::Name(w)
                    }
                }
            },
            Token::Sign("(") => {
                self.next();
                if self.take_sign(")") {
                    ExprKind::Nil
                } else {
                    let inner = self.expression()?;
                    self.want_sign(")")?;
                    return Ok(inner);
                }
            }
            Token::Sign("[") => {
                self.next();
                ExprKind::List(self.values("]")?)
            }
            Token::Sign("#{") => {
                self.next();
                self.map()?
            }
            _ => return self.error(format!("expected a value, found {}", self.found())),
        };
        self.node(pos, kind)
    }

    fn map(&mut self) -> Parsed<ExprKind> {
        let mut entries: Vec<(Arc<str>, Expr)> = Vec::new();
        while !self.take_sign("}") {
            let key: Arc<str> = match self.peek().clone() {
                Token::Text(t) => {
                    self.next();
                    t.into()
                }
                _ => self.any_word("a key")?.into(),
            };
            if entries.iter().any(|(k, _)| *k == key) {
                return self.error(format!("the key {key} is there twice"));
            }
            self.want_sign(":")?;
            entries.push((key, self.expression()?));
            if !self.is_sign("}") {
                self.want_sign(",")?;
            }
        }
        Ok(ExprKind::Map(entries))
    }

    fn template(&mut self, pieces: Vec<Piece>, pos: Pos) -> Parsed<ExprKind> {
        let mut parts = Vec::new();
        for piece in pieces {
            parts.push(match piece {
                Piece::Text(t) => Expr::new(pos, ExprKind::Text(t.into())),
                Piece::Script(tokens) => {
                    let mut inner = Parser::new(tokens);
                    inner.depth = self.depth;
                    let value = inner.expression()?;
                    if *inner.peek() != Token::End {
                        return inner.error(format!("expected `}}`, found {}", inner.found()));
                    }
                    value
                }
            });
        }
        Ok(ExprKind::Joined(parts))
    }
}
