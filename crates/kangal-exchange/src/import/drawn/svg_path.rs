// SPDX-License-Identifier: AGPL-3.0-or-later
//! The `d` of an SVG path, by the published SVG 1.1 grammar: its commands as
//! pieces of curves.

use glam::DVec2;
use std::f64::consts::{PI, TAU};

/// A piece of a path in the coordinates of its element.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Line(DVec2, DVec2),
    /// A Bezier curve by its three or four control points.
    Bezier(Vec<DVec2>),
    /// `centre + p cos t + q sin t` from `start` over `sweep`.
    Arc {
        centre: DVec2,
        p: DVec2,
        q: DVec2,
        start: f64,
        sweep: f64,
    },
}

/// Reads numbers the way a path writes them: `10-5`, `.5.5`, flags as `01`.
struct Numbers<'a> {
    rest: &'a str,
}

impl Numbers<'_> {
    fn space(&mut self) {
        self.rest = self
            .rest
            .trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    }

    fn command(&mut self) -> Option<char> {
        self.space();
        let c = self.rest.chars().next().filter(char::is_ascii_alphabetic)?;
        self.rest = &self.rest[1..];
        Some(c)
    }

    fn flag(&mut self) -> Option<bool> {
        self.space();
        let c = self
            .rest
            .chars()
            .next()
            .filter(|c| matches!(c, '0' | '1'))?;
        self.rest = &self.rest[1..];
        Some(c == '1')
    }

    fn number(&mut self) -> Option<f64> {
        self.space();
        let b = self.rest.as_bytes();
        let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
        let mut dot = false;
        while let Some(c) = b.get(i) {
            match c {
                b'0'..=b'9' => {}
                b'.' if !dot => dot = true,
                _ => break,
            }
            i += 1;
        }
        if matches!(b.get(i), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
            let first = i + 1 + sign;
            let digits = b[first.min(b.len())..]
                .iter()
                .take_while(|c| c.is_ascii_digit())
                .count();
            if digits > 0 {
                i = first + digits;
            }
        }
        let v: f64 = self.rest[..i].parse().ok()?;
        self.rest = &self.rest[i..];
        v.is_finite().then_some(v)
    }

    fn point(&mut self) -> Option<DVec2> {
        Some(DVec2::new(self.number()?, self.number()?))
    }
}

/// All numbers of a list such as `points` or `viewBox`.
pub fn numbers(text: &str) -> Vec<f64> {
    let mut n = Numbers { rest: text };
    std::iter::from_fn(|| n.number()).collect()
}

/// The arc from `a` to `b` by its radii, the turn of its axis and which of
/// the four it is (SVG 1.1, appendix F.6).
fn arc(a: DVec2, b: DVec2, r: DVec2, turn: f64, large: bool, sweep: bool) -> Option<Piece> {
    if a == b {
        return None;
    }
    let mut r = r.abs();
    if r.x == 0.0 || r.y == 0.0 {
        return Some(Piece::Line(a, b));
    }
    let axis = DVec2::from_angle(turn.to_radians());
    let own = |v: DVec2| DVec2::new(v.dot(axis), axis.perp_dot(v));
    let half = own((a - b) / 2.0);
    // Radii too small for the chord grow until they reach.
    let reach = (half / r).length_squared();
    if reach > 1.0 {
        r *= reach.sqrt();
    }
    let (h, rr) = (half * half, r * r);
    let over = rr.x * h.y + rr.y * h.x;
    let k = ((rr.x * rr.y - over) / over).max(0.0).sqrt();
    let k = if large == sweep { -k } else { k };
    let c = DVec2::new(k * r.x * half.y / r.y, -k * r.y * half.x / r.x);
    let centre = axis.rotate(c) + (a + b) / 2.0;
    let angle = |v: DVec2| (v / r).to_angle();
    let (from, to) = (angle(half - c), angle(-half - c));
    let mut by = (to - from).rem_euclid(TAU);
    if !sweep {
        by -= TAU;
    }
    if by.abs() < 1.0e-12 {
        by = if sweep { PI } else { -PI };
    }
    Some(Piece::Arc {
        centre,
        p: axis * r.x,
        q: axis.perp() * r.y,
        start: from,
        sweep: by,
    })
}

/// The pieces of a path. What follows a fault in it is left out, as the
/// standard asks; the second value says that there was one.
pub fn pieces(d: &str) -> (Vec<Piece>, bool) {
    let mut n = Numbers { rest: d };
    let mut out = Vec::new();
    let whole = walk(&mut n, &mut out).is_some();
    (out, !whole)
}

fn walk(n: &mut Numbers, out: &mut Vec<Piece>) -> Option<()> {
    let (mut at, mut first) = (DVec2::ZERO, DVec2::ZERO);
    let mut last = ' ';
    // The control point a smooth curve goes on from.
    let mut pull = DVec2::ZERO;
    loop {
        n.space();
        if n.rest.is_empty() {
            return Some(());
        }
        let c = match n.command() {
            Some(c) => c,
            // More numbers repeat the command; after a move they are lines.
            None => match last {
                'M' => 'L',
                'm' => 'l',
                ' ' | 'z' | 'Z' => return None,
                c => c,
            },
        };
        if last == ' ' && !matches!(c, 'M' | 'm') {
            return None;
        }
        let from = if c.is_ascii_lowercase() {
            at
        } else {
            DVec2::ZERO
        };
        let before = last.to_ascii_uppercase();
        let smooth = |kinds: [char; 2]| {
            if kinds.contains(&before) {
                at * 2.0 - pull
            } else {
                at
            }
        };
        let mut next = at;
        let mut next_pull = at;
        match c.to_ascii_uppercase() {
            'M' => {
                next = from + n.point()?;
                first = next;
            }
            'L' => {
                next = from + n.point()?;
                out.push(Piece::Line(at, next));
            }
            'H' => {
                next.x = from.x + n.number()?;
                out.push(Piece::Line(at, next));
            }
            'V' => {
                next.y = from.y + n.number()?;
                out.push(Piece::Line(at, next));
            }
            k @ ('C' | 'S') => {
                let a = if k == 'C' {
                    from + n.point()?
                } else {
                    smooth(['C', 'S'])
                };
                next_pull = from + n.point()?;
                next = from + n.point()?;
                out.push(Piece::Bezier(vec![at, a, next_pull, next]));
            }
            k @ ('Q' | 'T') => {
                next_pull = if k == 'Q' {
                    from + n.point()?
                } else {
                    smooth(['Q', 'T'])
                };
                next = from + n.point()?;
                out.push(Piece::Bezier(vec![at, next_pull, next]));
            }
            'A' => {
                let (r, turn) = (n.point()?, n.number()?);
                let (large, sweep) = (n.flag()?, n.flag()?);
                next = from + n.point()?;
                out.extend(arc(at, next, r, turn, large, sweep));
            }
            'Z' => {
                if at != first {
                    out.push(Piece::Line(at, first));
                }
                next = first;
            }
            _ => return None,
        }
        (at, pull, last) = (next, next_pull, c);
    }
}
