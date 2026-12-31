// SPDX-License-Identifier: AGPL-3.0-or-later
//! Statements: from tokens to the tree (`ast.rs`). Expressions are
//! `parse_expression.rs`.

use crate::ast::{BinaryOp, Block, Expr, ExprKind, Function, Place, Script, Stmt, StmtKind};
use crate::error::{Pos, ScriptError};
use crate::lexer::{tokens, Token};

/// Words with a meaning of their own; no variable or function has one.
pub(crate) const KEYWORDS: [&str; 15] = [
    "let", "const", "fn", "if", "else", "while", "loop", "for", "in", "break", "continue",
    "return", "true", "false", "nil",
];

/// How deep expressions and blocks may lie in each other.
const MAX_DEPTH: u32 = 48;
/// The highest tree of one expression (`a + b + c + ...` grows it too).
const MAX_HEIGHT: u16 = 150;
/// What is said when either is passed.
const TOO_DEEP: &str = "too much stands in one expression here; use variables or functions";

pub(crate) type Parsed<T> = Result<T, ScriptError>;

pub(crate) struct Parser {
    tokens: Vec<(Token, Pos)>,
    at: usize,
    pub depth: u32,
}

pub(crate) fn parse(text: &str) -> Parsed<Script> {
    let mut parser = Parser::new(tokens(text)?);
    let mut script = Script::default();
    while *parser.peek() != Token::End {
        if parser.is_word("fn") {
            let function = parser.function()?;
            script.functions.push(function);
        } else {
            let stmt = parser.statement()?;
            script.body.push(stmt);
        }
    }
    parser.check_given(&script.body)?;
    Ok(script)
}

impl Parser {
    pub fn new(tokens: Vec<(Token, Pos)>) -> Parser {
        Parser {
            tokens,
            at: 0,
            depth: 0,
        }
    }

    /// The token to read next; the last one is always `End`.
    pub fn peek(&self) -> &Token {
        self.tokens.get(self.at).map_or(&Token::End, |t| &t.0)
    }

    pub fn pos(&self) -> Pos {
        let last = self.tokens.len().saturating_sub(1);
        self.tokens
            .get(self.at.min(last))
            .map_or_else(Pos::default, |t| t.1)
    }

    pub fn next(&mut self) -> Token {
        let token = self.peek().clone();
        self.at += 1;
        token
    }

    pub fn error<T>(&self, message: impl Into<String>) -> Parsed<T> {
        Err(ScriptError::at(self.pos(), message))
    }

    /// The expression `kind` at `pos`, unless the tree gets too high.
    pub fn node(&self, pos: Pos, kind: ExprKind) -> Parsed<Expr> {
        let made = Expr::new(pos, kind);
        if made.height > MAX_HEIGHT {
            return Err(ScriptError::at(pos, TOO_DEEP));
        }
        Ok(made)
    }

    /// What stands here, for a message.
    pub fn found(&self) -> String {
        match self.peek() {
            Token::Word(w) => format!("`{w}`"),
            Token::Number(n) => format!("the number {n}"),
            Token::Text(_) | Token::Template(_) => "a text".into(),
            Token::Sign(s) => format!("`{s}`"),
            Token::End => "the end".into(),
        }
    }

    pub fn is_sign(&self, sign: &str) -> bool {
        matches!(self.peek(), Token::Sign(s) if *s == sign)
    }

    pub fn is_word(&self, word: &str) -> bool {
        matches!(self.peek(), Token::Word(w) if w == word)
    }

    pub fn take_sign(&mut self, sign: &str) -> bool {
        let found = self.is_sign(sign);
        if found {
            self.at += 1;
        }
        found
    }

    pub fn take_word(&mut self, word: &str) -> bool {
        let found = self.is_word(word);
        if found {
            self.at += 1;
        }
        found
    }

    pub fn want_sign(&mut self, sign: &str) -> Parsed<()> {
        if self.take_sign(sign) {
            return Ok(());
        }
        self.error(format!("expected `{sign}`, found {}", self.found()))
    }

    /// A name of the user's own.
    pub fn name(&mut self, what: &str) -> Parsed<String> {
        match self.peek() {
            Token::Word(w) if KEYWORDS.contains(&w.as_str()) => self.error(format!(
                "`{w}` is a word of the language and cannot be {what}"
            )),
            Token::Word(w) => {
                let name = w.clone();
                self.at += 1;
                Ok(name)
            }
            _ => self.error(format!("expected {what}, found {}", self.found())),
        }
    }

    /// Goes one level deeper for the time of `f`.
    pub fn deeper<T>(&mut self, f: impl FnOnce(&mut Parser) -> Parsed<T>) -> Parsed<T> {
        if self.depth >= MAX_DEPTH {
            return self.error(TOO_DEEP);
        }
        self.depth += 1;
        let result = f(self);
        self.depth -= 1;
        result
    }

    fn function(&mut self) -> Parsed<Function> {
        let pos = self.pos();
        self.next();
        let name = self.name("the name of a function")?;
        self.want_sign("(")?;
        let mut parameters: Vec<String> = Vec::new();
        while !self.take_sign(")") {
            let at = self.pos();
            let parameter = self.name("a parameter")?;
            if parameters.contains(&parameter) {
                let message = format!("the parameter {parameter} is there twice");
                return Err(ScriptError::at(at, message));
            }
            parameters.push(parameter);
            if !self.is_sign(")") {
                self.want_sign(",")?;
            }
        }
        let body = self.block()?;
        Ok(Function {
            pos,
            name,
            parameters,
            body,
        })
    }

    fn block(&mut self) -> Parsed<Block> {
        let open = self.pos();
        self.want_sign("{")?;
        self.deeper(|p| {
            let mut body = Vec::new();
            while !p.take_sign("}") {
                if *p.peek() == Token::End {
                    return Err(ScriptError::at(open, "`{` is not closed with `}`"));
                }
                if p.is_word("fn") {
                    return p.error("a function stands outside of blocks and other functions");
                }
                body.push(p.statement()?);
            }
            p.check_given(&body)?;
            Ok(body)
        })
    }

    /// Only the last statement may do without `;`.
    fn check_given(&self, body: &[Stmt]) -> Parsed<()> {
        let before = body.len().saturating_sub(1);
        match body[..before]
            .iter()
            .find(|s| matches!(s.kind, StmtKind::Expr { given: true, .. }))
        {
            Some(s) => Err(ScriptError::at(s.pos, "expected `;` after this")),
            None => Ok(()),
        }
    }

    fn statement(&mut self) -> Parsed<Stmt> {
        let pos = self.pos();
        let word = match self.peek() {
            Token::Word(w) => w.clone(),
            Token::Sign("{") => {
                let body = self.block()?;
                return Ok(Stmt {
                    pos,
                    kind: StmtKind::Block(body),
                });
            }
            Token::Sign(";") => {
                self.next();
                return Ok(Stmt {
                    pos,
                    kind: StmtKind::Block(Vec::new()),
                });
            }
            _ => String::new(),
        };
        let kind = match word.as_str() {
            "let" | "const" => self.binding(word == "const")?,
            "if" => self.branches()?,
            "while" => {
                self.next();
                let condition = Some(self.expression()?);
                let body = self.block()?;
                StmtKind::While { condition, body }
            }
            "loop" => {
                self.next();
                StmtKind::While {
                    condition: None,
                    body: self.block()?,
                }
            }
            "for" => {
                self.next();
                let item = self.name("a variable")?;
                if !self.take_word("in") {
                    return self.error(format!("expected `in`, found {}", self.found()));
                }
                let list = self.expression()?;
                let body = self.block()?;
                StmtKind::For { item, list, body }
            }
            "break" | "continue" => {
                self.next();
                self.end_of_statement()?;
                if word == "break" {
                    StmtKind::Break
                } else {
                    StmtKind::Continue
                }
            }
            "return" => {
                self.next();
                let none = self.is_sign(";") || self.is_sign("}") || *self.peek() == Token::End;
                let value = if none { None } else { Some(self.expression()?) };
                self.end_of_statement()?;
                StmtKind::Return(value)
            }
            _ => self.expression_statement()?,
        };
        Ok(Stmt { pos, kind })
    }

    fn at_end(&self) -> bool {
        self.is_sign("}") || *self.peek() == Token::End
    }

    /// `;`, which the last statement of a block does not need.
    fn end_of_statement(&mut self) -> Parsed<()> {
        if self.at_end() {
            return Ok(());
        }
        self.want_sign(";")
    }

    fn binding(&mut self, constant: bool) -> Parsed<StmtKind> {
        self.next();
        let name = self.name("a variable")?;
        let value = if self.take_sign("=") {
            Some(self.expression()?)
        } else if constant {
            return self.error(format!("the constant {name} needs `=` and its value"));
        } else {
            None
        };
        self.end_of_statement()?;
        Ok(StmtKind::Let {
            name,
            value,
            constant,
        })
    }

    fn branches(&mut self) -> Parsed<StmtKind> {
        let mut branches = Vec::new();
        let mut otherwise = None;
        while self.take_word("if") {
            let condition = self.expression()?;
            branches.push((condition, self.block()?));
            if !self.take_word("else") {
                break;
            }
            if !self.is_word("if") {
                otherwise = Some(self.block()?);
                break;
            }
        }
        Ok(StmtKind::If {
            branches,
            otherwise,
        })
    }

    fn expression_statement(&mut self) -> Parsed<StmtKind> {
        let value = self.expression()?;
        let op = match self.peek() {
            Token::Sign("=") => None,
            Token::Sign("+=") => Some(BinaryOp::Add),
            Token::Sign("-=") => Some(BinaryOp::Subtract),
            Token::Sign("*=") => Some(BinaryOp::Multiply),
            Token::Sign("/=") => Some(BinaryOp::Divide),
            Token::Sign("%=") => Some(BinaryOp::Remainder),
            Token::Sign("**=") => Some(BinaryOp::Power),
            Token::Sign(";") => {
                self.next();
                return Ok(StmtKind::Expr {
                    value,
                    given: false,
                });
            }
            _ if self.at_end() => return Ok(StmtKind::Expr { value, given: true }),
            _ => return self.error(format!("expected `;`, found {}", self.found())),
        };
        let at = value.pos;
        let Some(place) = place_of(value) else {
            return Err(ScriptError::at(at, "only a variable can be given a value"));
        };
        self.next();
        let value = self.expression()?;
        self.end_of_statement()?;
        Ok(StmtKind::Assign { place, op, value })
    }
}

/// The place `e` names, when it is a variable or a part of one.
pub(crate) fn place_of(e: Expr) -> Option<Place> {
    let pos = e.pos;
    match e.kind {
        ExprKind::Name(name) => Some(Place {
            pos,
            name,
            path: Vec::new(),
        }),
        ExprKind::Index(of, index) => {
            let mut place = place_of(*of)?;
            place.path.push(*index);
            Some(place)
        }
        _ => None,
    }
}
