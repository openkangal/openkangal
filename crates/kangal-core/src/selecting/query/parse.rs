// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reading a search condition from text.

use super::{Cond, Key, Op, QueryError};

/// Brackets and `not` deeper than this are refused (a hostile text must not
/// use up the stack).
const DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    /// Text in quotes: a value or a name, never a keyword.
    Quoted(String),
    Op(Op),
    Open,
    Close,
}

fn tokens(text: &str) -> Result<Vec<(usize, Token)>, QueryError> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let at = i;
        let next = chars.get(i + 1) == Some(&'=');
        let token = match c {
            c if c.is_whitespace() => {
                i += 1;
                continue;
            }
            '(' => Token::Open,
            ')' => Token::Close,
            '=' => Token::Op(Op::Is),
            '!' if next => {
                i += 1;
                Token::Op(Op::IsNot)
            }
            '<' | '>' => {
                let op = match (c, next) {
                    ('<', false) => Op::Less,
                    ('<', true) => Op::AtMost,
                    (_, false) => Op::More,
                    (_, true) => Op::AtLeast,
                };
                i += usize::from(next);
                Token::Op(op)
            }
            '"' => {
                let end = chars[i + 1..]
                    .iter()
                    .position(|c| *c == '"')
                    .ok_or(QueryError {
                        key: "err_search_quote",
                        at,
                    })?;
                let word = chars[i + 1..i + 1 + end].iter().collect();
                i += end + 1;
                Token::Quoted(word)
            }
            _ => {
                let end = chars[i..]
                    .iter()
                    .position(|c| c.is_whitespace() || "()=<>\"".contains(*c))
                    .map_or(chars.len(), |n| i + n);
                // `!` ends a word only before `=`.
                let end = (i + 1..end)
                    .find(|&k| chars[k] == '!' && chars.get(k + 1) == Some(&'='))
                    .unwrap_or(end);
                let word = chars[i..end].iter().collect();
                i = end - 1;
                Token::Word(word)
            }
        };
        i += 1;
        out.push((at, token));
    }
    Ok(out)
}

struct Reader {
    tokens: Vec<(usize, Token)>,
    next: usize,
    end: usize,
}

/// Reads a condition; an empty text finds everything.
pub fn parse(text: &str) -> Result<Cond, QueryError> {
    let mut r = Reader {
        tokens: tokens(text)?,
        next: 0,
        end: text.chars().count(),
    };
    if r.tokens.is_empty() {
        return Ok(Cond::All(Vec::new()));
    }
    let cond = r.any(0)?;
    match r.peek() {
        None => Ok(cond),
        Some(_) => Err(r.error("err_search_bracket")),
    }
}

impl Reader {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.next).map(|t| &t.1)
    }

    fn error(&self, key: &'static str) -> QueryError {
        QueryError {
            key,
            at: self.tokens.get(self.next).map_or(self.end, |t| t.0),
        }
    }

    fn keyword(&mut self, word: &str) -> bool {
        let found = matches!(self.peek(), Some(Token::Word(w)) if w.eq_ignore_ascii_case(word));
        self.next += usize::from(found);
        found
    }

    fn any(&mut self, depth: usize) -> Result<Cond, QueryError> {
        let mut parts = vec![self.all(depth)?];
        while self.keyword("or") {
            parts.push(self.all(depth)?);
        }
        Ok(joined(parts, Cond::Any))
    }

    fn all(&mut self, depth: usize) -> Result<Cond, QueryError> {
        let mut parts = vec![self.one(depth)?];
        loop {
            let more = self.keyword("and")
                || match self.peek() {
                    None | Some(Token::Close) => false,
                    Some(Token::Word(w)) => !w.eq_ignore_ascii_case("or"),
                    Some(_) => true,
                };
            if !more {
                return Ok(joined(parts, Cond::All));
            }
            parts.push(self.one(depth)?);
        }
    }

    fn one(&mut self, depth: usize) -> Result<Cond, QueryError> {
        if depth > DEPTH {
            return Err(self.error("err_search_deep"));
        }
        if self.keyword("not") {
            return Ok(Cond::Not(Box::new(self.one(depth + 1)?)));
        }
        let word = match self.peek() {
            Some(Token::Open) => {
                self.next += 1;
                let inner = self.any(depth + 1)?;
                if self.peek() != Some(&Token::Close) {
                    return Err(self.error("err_search_bracket"));
                }
                self.next += 1;
                return Ok(inner);
            }
            Some(Token::Word(w) | Token::Quoted(w)) => w.clone(),
            Some(Token::Close) => return Err(self.error("err_search_bracket")),
            Some(Token::Op(_)) | None => return Err(self.error("err_search_word")),
        };
        self.next += 1;
        let Some(Token::Op(op)) = self.peek() else {
            return Ok(Cond::Holds(word));
        };
        let op = *op;
        let key = key_of(&word);
        let ordered = !matches!(op, Op::Is | Op::IsNot);
        if ordered && !matches!(key, Key::Param(_)) {
            return Err(self.error("err_search_order"));
        }
        self.next += 1;
        let mut value = match self.peek() {
            Some(Token::Word(w) | Token::Quoted(w)) => w.clone(),
            _ => return Err(self.error("err_search_value")),
        };
        self.next += 1;
        if let Key::Param(_) = key {
            // `Radius < 5 mm`: the unit after a space belongs to the number.
            if let Some(Token::Word(unit)) = self.peek() {
                let number = value.parse::<f64>().is_ok();
                if number && is_unit(unit) {
                    value.push(' ');
                    value.push_str(unit);
                    self.next += 1;
                }
            }
        }
        Ok(Cond::Is { key, op, value })
    }
}

fn joined(mut parts: Vec<Cond>, join: fn(Vec<Cond>) -> Cond) -> Cond {
    if parts.len() == 1 {
        parts.remove(0)
    } else {
        join(parts)
    }
}

fn is_unit(word: &str) -> bool {
    matches!(word, "mm" | "cm" | "m" | "in" | "ft" | "deg" | "rad" | "°")
}

fn key_of(word: &str) -> Key {
    match word.to_lowercase().as_str() {
        "name" => Key::Name,
        "kind" | "type" => Key::Kind,
        "colour" | "color" => Key::Colour,
        "in" | "body" => Key::In,
        "set" => Key::Set,
        "group" => Key::Group,
        "visible" | "shown" => Key::Visible,
        "active" => Key::Active,
        "failed" => Key::Failed,
        _ => Key::Param(word.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is(key: Key, op: Op, value: &str) -> Cond {
        Cond::Is {
            key,
            op,
            value: value.into(),
        }
    }

    #[test]
    fn conditions_join_with_and_or_not_and_brackets() {
        let radius = || Key::Param("Radius".into());
        assert_eq!(
            parse("kind=EdgeFillet and Radius < 5 mm or not (rib name!=\"Main rib\")").unwrap(),
            Cond::Any(vec![
                Cond::All(vec![
                    is(Key::Kind, Op::Is, "EdgeFillet"),
                    is(radius(), Op::Less, "5 mm"),
                ]),
                Cond::Not(Box::new(Cond::All(vec![
                    Cond::Holds("rib".into()),
                    is(Key::Name, Op::IsNot, "Main rib"),
                ]))),
            ])
        );
        assert_eq!(
            parse("Radius>=2.5").unwrap(),
            is(radius(), Op::AtLeast, "2.5")
        );
        assert_eq!(parse("").unwrap(), Cond::All(Vec::new()));
    }

    #[test]
    fn what_cannot_be_read_says_where_and_why() {
        let err = |text: &str| parse(text).map_err(|e| (e.key, e.at)).unwrap_err();
        assert_eq!(err("(pad or hole"), ("err_search_bracket", 12));
        assert_eq!(err("name="), ("err_search_value", 5));
        assert_eq!(err("colour<red"), ("err_search_order", 6));
        assert_eq!(err("name=\"Pad"), ("err_search_quote", 5));
        assert_eq!(err("= 5"), ("err_search_word", 0));
        assert_eq!(err(&"(".repeat(500)).0, "err_search_deep");
    }
}
