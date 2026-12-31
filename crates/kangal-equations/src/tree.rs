// SPDX-License-Identifier: AGPL-3.0-or-later
//! Classes as they are written.

use std::rc::Rc;

/// A name with its parts: `a.b[2].c`.
#[derive(Clone, Debug, PartialEq)]
pub struct Path(pub Vec<(String, Vec<Said>)>);

/// An expression as it is written.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Number(f64),
    Truth(bool),
    Text(String),
    Name(Path),
    Minus(Box<Said>),
    Not(Box<Said>),
    Two(Sign, Box<Said>, Box<Said>),
    /// Conditions with their values, and what holds otherwise.
    If(Vec<(Said, Said)>, Box<Said>),
    Call(String, Vec<Said>),
    /// `{1, 2, 3}`
    Row(Vec<Said>),
    /// `1:n`, only behind `in`.
    From(Box<Said>, Box<Said>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Plus,
    Minus,
    Times,
    Over,
    Power,
    And,
    Or,
    Less,
    LessOrSame,
    More,
    MoreOrSame,
    Same,
    Other,
}

/// What is changed in a part: `m = 2`, `x(start = 1)`; the name as a path of
/// words.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub of: Vec<String>,
    pub value: Rc<Said>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Free,
    /// Known before the run.
    Parameter,
    Input,
    Output,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub line: usize,
    pub sort: Sort,
    /// What goes through a joint and adds up to nothing.
    pub is_flow: bool,
    pub is_discrete: bool,
    pub ty: String,
    pub name: String,
    pub sizes: Vec<Said>,
    pub changes: Vec<Change>,
    pub value: Option<Rc<Said>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Equation {
    Same(Said, Rc<Said>),
    Join(Path, Path),
    If(Vec<(Said, Vec<Line>)>, Vec<Line>),
    For(String, Said, Vec<Line>),
    When(Vec<(Said, Vec<Line>)>),
    Begin(Path, Said),
    Assert(Said, String),
}

pub type Line = (usize, Equation);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Class {
    pub name: String,
    pub is_joint: bool,
    /// The name of a class that is taken over, with changes and the line.
    pub takes: Vec<(String, Vec<Change>, usize)>,
    /// Of `type X = Real(...)`: what it is.
    pub is: Option<(String, Vec<Change>)>,
    pub parts: Vec<Part>,
    pub equations: Vec<Line>,
    pub first: Vec<Line>,
    /// Classes written within it.
    pub own: Vec<Rc<Class>>,
}

/// Names of the inputs and outputs of the last class, in their order.
pub fn ports(all: &[Rc<Class>]) -> [Vec<String>; 2] {
    let of = |sort: Sort| {
        let parts = all.last().map_or(&[][..], |c| &c.parts);
        let own = parts
            .iter()
            .filter(|p| p.sort == sort && p.sizes.is_empty());
        own.map(|p| p.name.clone()).collect()
    };
    [of(Sort::Input), of(Sort::Output)]
}
