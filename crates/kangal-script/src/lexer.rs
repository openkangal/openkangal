// SPDX-License-Identifier: AGPL-3.0-or-later
//! The words, numbers, texts and signs of a script text.

use crate::error::{Pos, ScriptError};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Token {
    Word(String),
    Number(f64),
    Text(String),
    /// A text in backticks: words, and pieces of script to put in.
    Template(Vec<Piece>),
    Sign(&'static str),
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Piece {
    Text(String),
    Script(Vec<(Token, Pos)>),
}

/// Longer signs before the shorter ones they begin with.
const SIGNS: [&str; 38] = [
    "..=", "**=", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "**", "..",
    "#{", "+", "-", "*", "/", "%", "=", "<", ">", "!", "(", ")", "[", "]", "{", "}", ",", ";", ":",
    ".", "|", "&", "#",
];

/// How deep templates may lie in each other.
const MAX_NESTED: usize = 8;

/// The tokens of `text`, the last one [`Token::End`].
pub(crate) fn tokens(text: &str) -> Result<Vec<(Token, Pos)>, ScriptError> {
    let mut lexer = Lexer {
        chars: text.chars().collect(),
        at: 0,
        pos: Pos { line: 1, column: 1 },
        nested: 0,
    };
    // A byte order mark some editors write.
    if lexer.peek() == Some('\u{feff}') {
        lexer.at += 1;
    }
    lexer.read(false)
}

struct Lexer {
    chars: Vec<char>,
    at: usize,
    pos: Pos,
    nested: usize,
}

impl Lexer {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn ahead(&self, n: usize) -> Option<char> {
        self.chars.get(self.at + n).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        if c == '\n' {
            self.pos.line += 1;
            self.pos.column = 1;
        } else {
            self.pos.column += 1;
        }
        Some(c)
    }

    /// Reads up to the end, or in a template up to the `}` that closes the
    /// piece (which is read too).
    fn read(&mut self, in_template: bool) -> Result<Vec<(Token, Pos)>, ScriptError> {
        let start = self.pos;
        let mut out = Vec::new();
        let mut open = 0usize;
        loop {
            self.skip_blanks()?;
            let pos = self.pos;
            let Some(c) = self.peek() else {
                if in_template {
                    return Err(ScriptError::at(start, "`${` is not closed with `}`"));
                }
                out.push((Token::End, pos));
                return Ok(out);
            };
            let token = if c.is_ascii_digit() {
                self.number()?
            } else if c.is_alphabetic() || c == '_' {
                self.word()
            } else if c == '"' {
                self.quoted()?
            } else if c == '`' {
                self.template()?
            } else {
                let sign = self.sign()?;
                match sign {
                    "{" | "#{" => open += 1,
                    "}" if open > 0 => open -= 1,
                    "}" if in_template => {
                        out.push((Token::End, pos));
                        return Ok(out);
                    }
                    _ => {}
                }
                Token::Sign(sign)
            };
            out.push((token, pos));
        }
    }

    fn skip_blanks(&mut self) -> Result<(), ScriptError> {
        loop {
            match (self.peek(), self.ahead(1)) {
                (Some(c), _) if c.is_whitespace() => {
                    self.next();
                }
                (Some('/'), Some('/')) => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.next();
                    }
                }
                (Some('/'), Some('*')) => {
                    let start = self.pos;
                    self.next();
                    self.next();
                    while (self.peek(), self.ahead(1)) != (Some('*'), Some('/')) {
                        if self.next().is_none() {
                            return Err(ScriptError::at(start, "`/*` is not closed with `*/`"));
                        }
                    }
                    self.next();
                    self.next();
                }
                _ => return Ok(()),
            }
        }
    }

    fn word(&mut self) -> Token {
        let mut word = String::new();
        while let Some(c) = self.peek().filter(|c| c.is_alphanumeric() || *c == '_') {
            word.push(c);
            self.next();
        }
        Token::Word(word)
    }

    fn number(&mut self) -> Result<Token, ScriptError> {
        let pos = self.pos;
        let mut text = String::new();
        self.digits(&mut text);
        // `0..5` is a range, `x.len` a part: a decimal point has a digit
        // after it.
        if self.peek() == Some('.') && self.ahead(1).is_some_and(|c| c.is_ascii_digit()) {
            text.push('.');
            self.next();
            self.digits(&mut text);
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            let signed = matches!(self.ahead(1), Some('+' | '-'));
            let first = if signed { self.ahead(2) } else { self.ahead(1) };
            if first.is_some_and(|c| c.is_ascii_digit()) {
                text.push('e');
                self.next();
                if signed {
                    text.extend(self.next());
                }
                self.digits(&mut text);
            }
        }
        if let Some(c) = self.peek().filter(|c| c.is_alphabetic()) {
            let message = format!("`{text}{c}` is no number; units are not written: lengths are in mm, angles in degrees");
            return Err(ScriptError::at(pos, message));
        }
        match text.parse::<f64>() {
            Ok(n) if n.is_finite() => Ok(Token::Number(n)),
            _ => Err(ScriptError::at(pos, format!("{text} is no number"))),
        }
    }

    fn digits(&mut self, out: &mut String) {
        while let Some(c) = self.peek().filter(|c| c.is_ascii_digit() || *c == '_') {
            if c != '_' {
                out.push(c);
            }
            self.next();
        }
    }

    fn quoted(&mut self) -> Result<Token, ScriptError> {
        let start = self.pos;
        self.next();
        let mut out = String::new();
        loop {
            match self.next() {
                None | Some('\n') => {
                    let message = "the text is not closed with `\"` on its line";
                    return Err(ScriptError::at(start, message));
                }
                Some('"') => return Ok(Token::Text(out)),
                Some('\\') => out.push(self.escape()?),
                Some(c) => out.push(c),
            }
        }
    }

    /// The character after a `\`.
    fn escape(&mut self) -> Result<char, ScriptError> {
        let pos = self.pos;
        let bad = || ScriptError::at(pos, "after `\\` stands n, r, t, \", \\, `, $ or u{...}");
        Ok(match self.next() {
            Some('n') => '\n',
            Some('r') => '\r',
            Some('t') => '\t',
            Some(c @ ('"' | '\\' | '`' | '$')) => c,
            Some('u') => {
                if self.next() != Some('{') {
                    return Err(bad());
                }
                let mut code = String::new();
                while let Some(c) = self.peek().filter(|c| c.is_ascii_hexdigit()) {
                    code.push(c);
                    self.next();
                }
                if self.next() != Some('}') {
                    return Err(bad());
                }
                let code = u32::from_str_radix(&code, 16).map_err(|_| bad())?;
                char::from_u32(code).ok_or_else(bad)?
            }
            _ => return Err(bad()),
        })
    }

    fn template(&mut self) -> Result<Token, ScriptError> {
        let start = self.pos;
        if self.nested >= MAX_NESTED {
            return Err(ScriptError::at(start, "too many texts within each other"));
        }
        self.next();
        let mut pieces = Vec::new();
        let mut text = String::new();
        loop {
            match self.next() {
                None => {
                    return Err(ScriptError::at(
                        start,
                        "the text is not closed with a backtick",
                    ))
                }
                Some('`') => break,
                Some('\\') => text.push(self.escape()?),
                Some('$') if self.peek() == Some('{') => {
                    self.next();
                    if !text.is_empty() {
                        pieces.push(Piece::Text(std::mem::take(&mut text)));
                    }
                    self.nested += 1;
                    let script = self.read(true)?;
                    self.nested -= 1;
                    pieces.push(Piece::Script(script));
                }
                Some(c) => text.push(c),
            }
        }
        if !text.is_empty() || pieces.is_empty() {
            pieces.push(Piece::Text(text));
        }
        Ok(Token::Template(pieces))
    }

    fn sign(&mut self) -> Result<&'static str, ScriptError> {
        let found = SIGNS
            .iter()
            .find(|s| s.chars().enumerate().all(|(i, c)| self.ahead(i) == Some(c)));
        let Some(sign) = found else {
            let c = self.peek().unwrap_or(' ');
            return Err(ScriptError::at(
                self.pos,
                format!("`{c}` has no meaning here"),
            ));
        };
        for _ in 0..sign.len() {
            self.next();
        }
        Ok(sign)
    }
}
