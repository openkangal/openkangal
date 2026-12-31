// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the parser makes of a script text.

use crate::error::Pos;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnaryOp {
    Negate,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Power,
    Equal,
    Different,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

#[derive(Clone, Debug)]
pub(crate) struct Expr {
    pub pos: Pos,
    pub kind: ExprKind,
    /// How many expressions lie in each other here: bounded by the parser,
    /// so that every walk down the tree ends well within the stack.
    pub height: u16,
}

impl Expr {
    pub fn new(pos: Pos, kind: ExprKind) -> Expr {
        let height = 1 + kind.height_inside();
        Expr { pos, kind, height }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum ExprKind {
    Nil,
    Bool(bool),
    Number(f64),
    Text(Arc<str>),
    /// A text with values in it: its parts, written one after the other.
    Joined(Vec<Expr>),
    List(Vec<Expr>),
    Map(Vec<(Arc<str>, Expr)>),
    Name(String),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Range {
        from: Box<Expr>,
        to: Box<Expr>,
        /// `..=`: with the last number.
        with_last: bool,
    },
    /// `a[b]` and `a.b`.
    Index(Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    /// `a.f(b)`.
    Method(Box<Expr>, String, Vec<Expr>),
}

impl ExprKind {
    fn height_inside(&self) -> u16 {
        let of = |list: &[Expr]| list.iter().map(|e| e.height).max().unwrap_or(0);
        match self {
            ExprKind::Nil
            | ExprKind::Bool(_)
            | ExprKind::Number(_)
            | ExprKind::Text(_)
            | ExprKind::Name(_) => 0,
            ExprKind::Joined(list) | ExprKind::List(list) | ExprKind::Call(_, list) => of(list),
            ExprKind::Map(entries) => entries.iter().map(|e| e.1.height).max().unwrap_or(0),
            ExprKind::Unary(_, a) => a.height,
            ExprKind::Binary(_, a, b)
            | ExprKind::And(a, b)
            | ExprKind::Or(a, b)
            | ExprKind::Range { from: a, to: b, .. }
            | ExprKind::Index(a, b) => a.height.max(b.height),
            ExprKind::Method(a, _, list) => a.height.max(of(list)),
        }
    }
}

/// A variable, or a part of the list or map it holds.
#[derive(Clone, Debug)]
pub(crate) struct Place {
    pub pos: Pos,
    pub name: String,
    /// The indexes that lead to the part.
    pub path: Vec<Expr>,
}

pub(crate) type Block = Vec<Stmt>;

#[derive(Clone, Debug)]
pub(crate) struct Stmt {
    pub pos: Pos,
    pub kind: StmtKind,
}

#[derive(Clone, Debug)]
pub(crate) enum StmtKind {
    Let {
        name: String,
        value: Option<Expr>,
        constant: bool,
    },
    Assign {
        place: Place,
        /// `+=` and its like.
        op: Option<BinaryOp>,
        value: Expr,
    },
    Expr {
        value: Expr,
        /// The last one of a block, without `;`: what the block gives.
        given: bool,
    },
    If {
        branches: Vec<(Expr, Block)>,
        otherwise: Option<Block>,
    },
    /// `loop` has no condition.
    While {
        condition: Option<Expr>,
        body: Block,
    },
    For {
        item: String,
        list: Expr,
        body: Block,
    },
    Break,
    Continue,
    Return(Option<Expr>),
    Block(Block),
}

#[derive(Clone, Debug)]
pub(crate) struct Function {
    pub pos: Pos,
    pub name: String,
    pub parameters: Vec<String>,
    pub body: Block,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Script {
    pub functions: Vec<Function>,
    pub body: Block,
}
