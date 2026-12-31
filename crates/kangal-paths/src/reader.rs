// SPDX-License-Identifier: AGPL-3.0-or-later
//! The words of a program back to moves (docs/design/tool-paths.md, "Read
//! back"): the test of every program written, and a look at one from elsewhere.
//! A word it does not know is refused, not passed over.

use crate::moves::{plain, seen_from_above, Coolant, Cycle, Move, Return};
use crate::words::{halves, RADII};
use glam::{DVec2, DVec3, Vec3Swizzles};

#[derive(Clone, Debug, PartialEq)]
pub struct Unread {
    /// From 1.
    pub line: usize,
    pub what: Why,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// A word that is none, or that this reader does not know.
    Word(String),
    /// The two radii of an arc differ too much.
    Arc,
    /// A cycle, a line or an arc lacks a word it needs.
    Lacks(char),
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Rapid,
    Line,
    Arc { ccw: bool },
    Hole(u32),
    None,
}

struct State {
    at: DVec3,
    /// mm in one unit of the program.
    unit: f64,
    mode: Mode,
    back: Return,
    feed: f64,
    turns: f64,
    tool: u32,
    /// A tool was changed and its turns are still to come.
    changed: Option<usize>,
    /// Those that stay for the next hole: Z, R, Q, P.
    hole: [Option<f64>; 4],
    /// The spindle has just gone all the way up.
    up: bool,
}

/// The words of a line, comments left out: letter and number.
pub(crate) fn words(line: &str) -> Result<Vec<(char, f64)>, Why> {
    let mut plain = String::new();
    let mut depth = 0;
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ';' if depth == 0 => break,
            c if depth == 0 && !c.is_whitespace() => plain.push(c.to_ascii_uppercase()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    let mut rest = plain.as_str();
    while let Some(letter) = rest.chars().next() {
        if letter == '%' {
            rest = &rest[1..];
            continue;
        }
        let tail = &rest[letter.len_utf8()..];
        let end = tail.find(|c: char| c.is_ascii_alphabetic());
        let (own, next) = tail.split_at(end.unwrap_or(tail.len()));
        let value = own.parse::<f64>().ok().filter(|v| v.is_finite());
        match value.filter(|_| letter.is_ascii_uppercase()) {
            Some(v) => out.push((letter, v)),
            None => return Err(Why::Word(format!("{letter}{own}"))),
        }
        rest = next;
    }
    Ok(out)
}

/// The tool change at the place `at` of `out`.
fn changed(at: Option<usize>, out: &mut [Move]) -> Option<&mut Move> {
    match at {
        Some(k) => out.get_mut(k),
        None => None,
    }
}

impl State {
    fn motion(&mut self, words: &[(char, f64)], out: &mut Vec<Move>) -> Result<(), Why> {
        let of = |c: char| words.iter().rev().find(|w| w.0 == c).map(|w| w.1);
        let place = |c: char, was: f64| of(c).map_or(was, |v| v * self.unit);
        let moves = ['X', 'Y', 'Z'].iter().any(|c| of(*c).is_some());
        let whole_turn = matches!(self.mode, Mode::Arc { .. }) && of('I').or(of('J')).is_some();
        if !moves && !whole_turn {
            return Ok(());
        }
        if let Mode::Hole(kind) = self.mode {
            return self.hole(kind, words, out);
        }
        let to = DVec3::new(
            place('X', self.at.x),
            place('Y', self.at.y),
            place('Z', self.at.z),
        );
        let feed = self.feed;
        if !matches!(self.mode, Mode::Rapid) && feed <= 0.0 {
            return Err(Why::Lacks('F'));
        }
        out.push(match self.mode {
            Mode::Rapid => Move::Rapid(to),
            Mode::Line => Move::Line { to, feed },
            Mode::Arc { ccw } => {
                if of('I').is_none() && of('J').is_none() {
                    return Err(Why::Lacks('I'));
                }
                let from = DVec2::new(of('I').unwrap_or(0.0), of('J').unwrap_or(0.0));
                let centre = self.at.xy() + from * self.unit;
                let radii = [self.at.xy(), to.xy()].map(|p| p.distance(centre));
                let may = match self.unit > 1.0 {
                    true => RADII[1] * self.unit,
                    false => RADII[0],
                };
                if (radii[0] - radii[1]).abs() > may + 1e-9 {
                    return Err(Why::Arc);
                }
                Move::Arc {
                    to,
                    centre,
                    ccw,
                    feed,
                }
            }
            Mode::Hole(_) | Mode::None => return Err(Why::Lacks('G')),
        });
        self.at = to;
        Ok(())
    }

    fn hole(&mut self, kind: u32, words: &[(char, f64)], out: &mut Vec<Move>) -> Result<(), Why> {
        for (c, v) in words {
            let k = match c {
                'Z' => 0,
                'R' => 1,
                'Q' => 2,
                'P' => 3,
                _ => continue,
            };
            // Seconds are no length.
            self.hole[k] = Some(if k == 3 { *v } else { v * self.unit });
        }
        let of = |c: char, was: f64| {
            let found = words.iter().rev().find(|w| w.0 == c);
            found.map_or(was, |w| w.1 * self.unit)
        };
        let need = |k: usize| self.hole[k].ok_or(Why::Lacks(['Z', 'R', 'Q', 'P'][k]));
        if self.feed <= 0.0 {
            return Err(Why::Lacks('F'));
        }
        let own = Move::Hole {
            cycle: match kind {
                81 => Cycle::Drill,
                82 => Cycle::Dwell(need(3)?),
                83 => Cycle::Peck(need(2)?),
                84 => Cycle::Tap,
                _ => Cycle::Ream,
            },
            at: DVec2::new(of('X', self.at.x), of('Y', self.at.y)),
            from: need(1)?,
            bottom: need(0)?,
            back: self.back,
            feed: self.feed,
        };
        self.at = own.end(self.at);
        out.push(own);
        Ok(())
    }

    fn line(&mut self, words: &[(char, f64)], out: &mut Vec<Move>) -> Result<(), Why> {
        let unknown = |c: char, v: f64| Why::Word(format!("{c}{v}"));
        // Up in the axes of the machine, and the table only after that.
        let own: Vec<(char, f64)> = words.iter().copied().filter(|w| w.0 != 'N').collect();
        if own.contains(&('G', 53.0)) {
            self.up = own == [('G', 53.0), ('G', 0.0), ('Z', 0.0)];
            return if self.up {
                Ok(())
            } else {
                Err(unknown('G', 53.0))
            };
        }
        let was_up = std::mem::take(&mut self.up);
        if let Some(&(axis, v)) = own.iter().find(|w| "AC".contains(w.0)) {
            let [('G', g), ('A', a), ('C', c)] = own[..] else {
                return Err(unknown(axis, v));
            };
            if g != 0.0 || !was_up {
                return Err(unknown(axis, v));
            }
            self.mode = Mode::Rapid;
            out.push(Move::Turn {
                tilt: a.to_radians(),
                turn: c.to_radians(),
            });
            return Ok(());
        }
        // First what stands for the whole line, then the way.
        for &(c, v) in words {
            match c {
                'F' => self.feed = v * self.unit,
                'S' => self.turns = v,
                'T' => self.tool = v as u32,
                _ => {}
            }
        }
        for &(c, v) in words {
            match (c, v) {
                ('G', 0.0) => self.mode = Mode::Rapid,
                ('G', 1.0) => self.mode = Mode::Line,
                ('G', 2.0) => self.mode = Mode::Arc { ccw: false },
                ('G', 3.0) => self.mode = Mode::Arc { ccw: true },
                ('G', 4.0) => {
                    let seconds = words.iter().find(|w| w.0 == 'P');
                    let seconds = seconds.ok_or(Why::Lacks('P'))?.1;
                    out.push(Move::Wait(seconds));
                }
                ('G', 80.0) => {
                    self.mode = Mode::None;
                    self.hole = [None; 4];
                }
                ('G', v) if (81.0..=85.0).contains(&v) && v.fract() == 0.0 => {
                    self.mode = Mode::Hole(v as u32);
                }
                ('G', 98.0) => self.back = Return::High,
                ('G', 99.0) => self.back = Return::Low,
                ('G', 20.0) => self.unit = 25.4,
                ('G', 21.0) => self.unit = 1.0,
                // As this reader takes everything.
                ('G', 17.0 | 40.0 | 43.0 | 49.0 | 90.0 | 94.0) => {}
                ('G', v) if (54.0..=59.0).contains(&v) && v.fract() == 0.0 => {}
                ('M', 6.0) => {
                    self.changed = Some(out.len());
                    out.push(Move::Tool {
                        number: self.tool,
                        name: String::new(),
                        turns: 0.0,
                        coolant: Coolant::None,
                    });
                }
                ('M', 3.0) => {
                    let turning = self.turns;
                    if let Some(Move::Tool { turns, .. }) = changed(self.changed, out) {
                        *turns = turning;
                    }
                }
                ('M', 7.0 | 8.0) => {
                    if let Some(Move::Tool { coolant, .. }) = changed(self.changed, out) {
                        *coolant = match v {
                            7.0 => Coolant::Mist,
                            _ => Coolant::Flood,
                        };
                    }
                }
                ('M', 5.0 | 9.0 | 30.0 | 2.0) => {}
                (c, _) if "NFSTHXYZIJRQP".contains(c) => {}
                (c, v) => return Err(unknown(c, v)),
            }
        }
        self.motion(words, out)
    }
}

impl State {
    fn new() -> State {
        State {
            at: DVec3::ZERO,
            unit: 1.0,
            mode: Mode::None,
            back: Return::High,
            feed: 0.0,
            turns: 0.0,
            tool: 0,
            changed: None,
            hole: [None; 4],
            up: false,
        }
    }
}

/// The moves of `text`, each with its line from 1, and all that was not read.
pub fn read_lines(text: &str) -> (Vec<(usize, Move)>, Vec<Unread>) {
    let mut state = State::new();
    let (mut moves, mut lines, mut unread) = (Vec::new(), Vec::new(), Vec::new());
    for (k, line) in text.lines().enumerate() {
        let found = words(line).and_then(|w| state.line(&w, &mut moves));
        unread.extend(found.err().map(|what| Unread { line: k + 1, what }));
        lines.resize(moves.len(), k + 1);
    }
    (lines.into_iter().zip(moves).collect(), unread)
}

/// The moves of the program `text`.
pub fn read(text: &str) -> Result<Vec<Move>, Unread> {
    let mut state = State::new();
    let mut out = Vec::new();
    for (k, line) in text.lines().enumerate() {
        let found = words(line).and_then(|w| state.line(&w, &mut out));
        found.map_err(|what| Unread { line: k + 1, what })?;
    }
    Ok(out)
}

/// Is this an arc hardly longer than the last decimal?
fn short(m: &Move, from: DVec3, within: f64) -> bool {
    seen_from_above(m, from).is_some_and(|p| p.length() <= within)
}

/// The moves that change something, without cycles, arcs of more than half a
/// turn in two: as two lists can be laid side by side.
fn laid_out(moves: &[Move], within: f64) -> Vec<Move> {
    let mut out = Vec::new();
    let mut at: Option<DVec3> = None;
    for m in plain(moves) {
        let was = at.unwrap_or(DVec3::ZERO);
        match m {
            Move::Note(_) => continue,
            Move::Arc { .. } if at.is_some() && short(&m, was, within) => continue,
            Move::Arc {
                to,
                centre,
                ccw,
                feed,
            } => {
                for (to, centre) in halves(was, to, centre, ccw) {
                    out.push(Move::Arc {
                        to,
                        centre,
                        ccw,
                        feed,
                    });
                }
            }
            Move::Rapid(to) | Move::Line { to, .. }
                if at.is_some_and(|a| a.distance(to) <= within) =>
            {
                continue;
            }
            ref m => out.push(m.clone()),
        }
        at = Some(m.end(was));
    }
    out
}

/// The first place at which `read` is another path than `meant`, `within` mm;
/// `None`: they are the same.
pub fn differs(meant: &[Move], read: &[Move], within: f64) -> Option<usize> {
    let (a, b) = (laid_out(meant, within), laid_out(read, within));
    let near = |a: DVec3, b: DVec3| a.distance(b) <= within;
    let same = |a: &Move, b: &Move| match (a, b) {
        (Move::Rapid(a), Move::Rapid(b)) => near(*a, *b),
        (Move::Wait(a), Move::Wait(b)) => (a - b).abs() <= 1e-3,
        (Move::Turn { tilt: a, turn: c }, Move::Turn { tilt: b, turn: d }) => {
            (a - b).abs().max((c - d).abs()) <= 1e-5
        }
        (Move::Line { to: a, feed: f }, Move::Line { to: b, feed: g }) => {
            near(*a, *b) && (f - g).abs() <= 0.02
        }
        (
            Move::Arc {
                to: a,
                centre: c,
                ccw: x,
                feed: f,
            },
            Move::Arc {
                to: b,
                centre: d,
                ccw: y,
                feed: g,
            },
        ) => near(*a, *b) && c.distance(*d) <= 3.0 * within && x == y && (f - g).abs() <= 0.02,
        (
            Move::Tool {
                number: a,
                turns: s,
                coolant: x,
                ..
            },
            Move::Tool {
                number: b,
                turns: t,
                coolant: y,
                ..
            },
        ) => a == b && (s - t).abs() <= 0.5 && x == y,
        _ => false,
    };
    let first = a.iter().zip(&b).position(|(a, b)| !same(a, b));
    first.or_else(|| (a.len() != b.len()).then_some(a.len().min(b.len())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moves::along;
    use crate::offset::offset;
    use crate::piece::tests::plate;
    use crate::words::{write, Control};

    fn tool() -> Move {
        Move::Tool {
            number: 3,
            name: "Drill 8 (short)".into(),
            turns: 3000.0,
            coolant: Coolant::Flood,
        }
    }

    #[test]
    fn the_table_turns_only_after_the_spindle_went_up() {
        let at = DVec3::new(1.0, 2.0, 20.0);
        let meant = [
            tool(),
            Move::Turn {
                tilt: 0.5,
                turn: -1.25,
            },
            Move::Rapid(at),
        ];
        let numbered = Control {
            numbered: true,
            ..Control::default()
        };
        for control in [Control::default(), numbered] {
            let text = write(&meant, "side", &control).unwrap();
            assert!(text.contains("G53 G0 Z0"), "{text}");
            assert_eq!(differs(&meant, &read(&text).unwrap(), 3e-4), None);
        }
        assert!(read("G0 A10 C20").is_err());
        assert!(read("G53 G0 Z0\nG0 A10").is_err());
        assert!(read("G53 G0 Z5").is_err());
    }

    fn holes(back: Return, cycle: Cycle) -> Vec<Move> {
        let places = [(10.1234, 5.0), (30.0, 5.0), (30.0, 25.5)];
        let mut out = vec![tool(), Move::Rapid(DVec3::new(0.0, 0.0, 20.0))];
        out.extend(places.map(|p| Move::Hole {
            cycle,
            at: p.into(),
            from: 2.0,
            bottom: -12.5,
            back,
            feed: 120.0,
        }));
        out.push(Move::Rapid(DVec3::new(30.0, 25.5, 20.0)));
        out
    }

    #[test]
    fn holes_are_written_once_and_read_back() {
        for cycle in [
            Cycle::Drill,
            Cycle::Dwell(0.5),
            Cycle::Peck(4.0),
            Cycle::Ream,
        ] {
            for back in [Return::High, Return::Low] {
                let meant = holes(back, cycle);
                let text = write(&meant, "Plate", &Control::default()).unwrap();
                assert_eq!(text.matches("Z-12.5").count(), 1, "{text}");
                assert!(text.contains("\nX30 Y25.5\n"), "{text}");
                let found = read(&text).unwrap();
                assert_eq!(differs(&meant, &found, 1e-4), None, "{text}");
                // Without cycles it is the same way.
                let control = Control {
                    cycles: false,
                    numbered: true,
                    ..Control::default()
                };
                let text = write(&meant, "Plate", &control).unwrap();
                assert!(
                    !text.contains("G8") || text.matches("G8").count() == 1,
                    "{text}"
                );
                assert_eq!(differs(&meant, &read(&text).unwrap(), 1e-4), None);
            }
        }
    }

    #[test]
    fn after_a_change_of_tool_every_place_is_told_again() {
        let high = DVec3::new(30.0, 25.5, 20.0);
        let hole = holes(Return::High, Cycle::Drill).remove(2);
        let arc = Move::Arc {
            to: DVec3::new(40.0, 35.5, 20.0),
            centre: DVec2::new(30.0, 35.5),
            ccw: true,
            feed: 100.0,
        };
        // The next tool goes on at the same height, at the very same place, or
        // begins with a cycle or an arc without a fast move of its own.
        let nexts = [
            (Move::Rapid(DVec3::new(5.0, 25.5, 20.0)), "G0 X5 Y25.5 Z20"),
            (Move::Rapid(high), "G0 X30 Y25.5 Z20"),
            (hole, "G0 X30 Y25.5 Z20"),
            (arc, "G0 X30 Y25.5 Z20"),
        ];
        for (next, first) in nexts {
            let meant = [tool(), Move::Rapid(high), tool(), next];
            let text = write(&meant, "Two", &Control::default()).unwrap();
            let after = text.rsplit("M6\n").next().unwrap();
            let told = after.lines().find(|l| l.contains('X')).unwrap();
            assert_eq!(told, first, "{text}");
            assert_eq!(differs(&meant, &read(&text).unwrap(), 1e-4), None, "{text}");
        }
    }

    #[test]
    fn an_outline_with_arcs_is_read_back_in_mm_and_inches() {
        let ring = offset(&[plate()], -5.0).unwrap().remove(0);
        let start = ring[0].start();
        let mut meant = vec![tool(), Move::Rapid(start.extend(20.0))];
        meant.push(Move::Line {
            to: start.extend(-3.0),
            feed: 80.0,
        });
        meant.extend(along(&ring, -3.0, 400.0));
        for inches in [false, true] {
            let control = Control {
                inches,
                ..Control::default()
            };
            let text = write(&meant, "Plate", &control).unwrap();
            assert_eq!(text.matches("G3").count(), 4, "{text}");
            let found = read(&text).unwrap();
            assert_eq!(differs(&meant, &found, 3e-4), None, "{text}");
        }
        // Another way is found out.
        let text = write(&meant, "Plate", &Control::default()).unwrap();
        let other = text.replacen("G3", "G2", 1);
        assert!(differs(&meant, &read(&other).unwrap(), 3e-4).is_some());
    }

    /// Arcs of all sizes, places as they come: four decimals keep both radii
    /// within what a control allows.
    #[test]
    fn four_decimals_are_enough_for_any_arc() {
        let mut seed = 1u32;
        let mut next = |lo: f64, hi: f64| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            lo + (hi - lo) * f64::from(seed >> 8) / f64::from(1u32 << 24)
        };
        for _ in 0..2000 {
            let centre = DVec2::new(next(-50.0, 50.0), next(-50.0, 50.0));
            let (r, a, b) = (next(1.0, 80.0), next(0.0, 6.2), next(0.0, 6.2));
            let on = |t: f64| (centre + DVec2::from_angle(t) * r).extend(-1.0);
            let meant = [
                Move::Rapid(on(a)),
                Move::Arc {
                    to: on(b),
                    centre,
                    ccw: true,
                    feed: 100.0,
                },
            ];
            let text = write(&meant, "Arc", &Control::default()).unwrap();
            assert!(read(&text).is_ok(), "{text}");
        }
    }

    #[test]
    fn what_is_not_known_is_refused_with_its_line() {
        let of = |t: &str| read(t).unwrap_err();
        assert_eq!(of("G21\nG41 X1").line, 2);
        assert_eq!(of("G1 X1").what, Why::Lacks('F'));
        assert_eq!(of("G2 X1 Y1 F5").what, Why::Lacks('I'));
        assert_eq!(of("G0 X0 Y0\nG2 X10 Y0 I4 F5").what, Why::Arc);
        assert_eq!(of("G81 X1 Y1 Z-1 F5").what, Why::Lacks('R'));
        assert_eq!(of("G1 X#1").line, 1);
        assert!(read("(just words)\n%\n").unwrap().is_empty());
    }
}
