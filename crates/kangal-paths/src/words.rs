// SPDX-License-Identifier: AGPL-3.0-or-later
//! The path as words for a machine (docs/design/tool-paths.md, "The
//! program"): the words the open interpreter of RS274 describes. Every control
//! has its own dialect; what is written here is read back by [`crate::reader`].

use crate::moves::{plain, Coolant, Cycle, Move, Return};
use glam::{DVec2, DVec3, Vec3Swizzles};
use std::f64::consts::PI;
use std::fmt::Write as _;

/// What differs from shop to shop.
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub inches: bool,
    /// Decimals of places; one more in inches.
    pub decimals: usize,
    /// Every line has a number.
    pub numbered: bool,
    /// Holes as cycles; else as single moves.
    pub cycles: bool,
    /// Which zero, 1 to 6: G54 to G59.
    pub zero: u32,
    /// The control knows G98 and G99.
    pub returns: bool,
    /// The length of each tool is told by a word: G43 with its number.
    pub lengths: bool,
    /// Lines of the shop at the beginning and the end.
    pub first: String,
    pub last: String,
}

impl Default for Control {
    fn default() -> Self {
        Control {
            inches: false,
            decimals: 4,
            numbered: false,
            cycles: true,
            zero: 1,
            returns: true,
            lengths: true,
            first: String::new(),
            last: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unwritten {
    /// A number is missing or is none.
    Number,
    /// An arc whose two radii differ too much when rounded: write more
    /// decimals.
    Arc,
    /// There is no such zero.
    Zero,
    /// A thread needs the cycle: the control turns the spindle back in it.
    Thread,
}

/// How much the two radii of an arc may differ, in mm and in inches.
pub(crate) const RADII: [f64; 2] = [0.002, 0.0002];

struct Writer<'a> {
    control: &'a Control,
    out: String,
    line: usize,
    /// As written last: X, Y, Z, F.
    known: [String; 4],
    at: DVec3,
    /// Was a place written in the axes as they stand now?
    placed: bool,
    /// The cycle that is on.
    cycle: Option<String>,
}

/// `v` with so many decimals, without zeros at its end.
pub(crate) fn number(v: f64, decimals: usize) -> String {
    let text = format!("{v:.decimals$}");
    let text = match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.'),
        false => text.as_str(),
    };
    match text {
        "-0" | "" => "0".to_owned(),
        text => text.to_owned(),
    }
}

/// Words for people: no brackets, no signs a control does not know.
pub(crate) fn comment(text: &str) -> String {
    let plain = |c: char| match c {
        '(' | ')' => ' ',
        c if c.is_ascii() && !c.is_control() => c,
        _ => '-',
    };
    text.chars().map(plain).collect()
}

impl Writer<'_> {
    fn scale(&self) -> f64 {
        if self.control.inches {
            1.0 / 25.4
        } else {
            1.0
        }
    }

    fn decimals(&self) -> usize {
        self.control.decimals + usize::from(self.control.inches)
    }

    fn put(&mut self, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        if self.control.numbered {
            self.line += 10;
            let _ = write!(self.out, "N{} ", self.line);
        }
        self.out.push_str(text.trim());
        self.out.push('\n');
    }

    fn place(&self, v: f64) -> String {
        number(v * self.scale(), self.decimals())
    }

    /// `v` as it will be read, in the unit of the program.
    fn rounded(&self, v: f64) -> f64 {
        self.place(v).parse().unwrap_or(0.0)
    }

    /// The words of `to` that are not known already.
    fn places(&mut self, to: DVec3) -> String {
        let mut out = String::new();
        for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
            let text = self.place(to[k]);
            if self.known[k] != text {
                let _ = write!(out, " {name}{text}");
                self.known[k] = text;
            }
        }
        out
    }

    fn feed(&mut self, feed: f64) -> String {
        let text = number(feed * self.scale(), 3);
        if self.known[3] == text {
            return String::new();
        }
        let out = format!(" F{text}");
        self.known[3] = text;
        out
    }

    fn end_cycle(&mut self) {
        if self.cycle.take().is_some() {
            self.put("G80");
        }
    }

    fn arc(&mut self, to: DVec3, centre: DVec2, ccw: bool, feed: f64) -> Result<(), Unwritten> {
        // From the start as it was rounded, and to the end as it will be.
        let from = [0, 1].map(|k| self.known[k].parse::<f64>().unwrap_or(0.0));
        let from = DVec2::from(from);
        let end = DVec2::new(self.rounded(to.x), self.rounded(to.y));
        if from == end {
            // Shorter than the last decimal: these words would mean a whole turn.
            return Ok(());
        }
        let centre = centre * self.scale() - from;
        let grain = 0.1f64.powi(self.decimals() as i32);
        let near = (centre / grain).round();
        let mut best: Option<(f64, DVec2)> = None;
        for i in -1..=1 {
            for j in -1..=1 {
                let c = (near + DVec2::new(f64::from(i), f64::from(j))) * grain;
                let off = (c.length() - (from + c).distance(end)).abs();
                // Of two alike the one nearer to the true centre.
                let cost = off + 0.01 * c.distance(centre);
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, c));
                }
            }
        }
        let c = best.map_or(centre, |b| b.1);
        let off = (c.length() - (from + c).distance(end)).abs();
        if off > RADII[usize::from(self.control.inches)] {
            return Err(Unwritten::Arc);
        }
        let digits = self.decimals();
        let word = if ccw { "G3" } else { "G2" };
        let [i, j] = [number(c.x, digits), number(c.y, digits)];
        let (to, feed) = (self.places(to), self.feed(feed));
        self.put(&format!("{word}{to} I{i} J{j}{feed}"));
        Ok(())
    }

    fn hole(&mut self, m: &Move) {
        let Move::Hole {
            cycle,
            at,
            from,
            bottom,
            back,
            feed,
        } = m
        else {
            return;
        };
        let word = match cycle {
            Cycle::Drill => "G81".to_owned(),
            Cycle::Dwell(s) => format!("G82 P{}", number(*s, 3)),
            Cycle::Peck(by) => format!("G83 Q{}", self.place(*by)),
            Cycle::Tap => "G84".to_owned(),
            Cycle::Ream => "G85".to_owned(),
        };
        let back = match (self.control.returns, back) {
            (false, _) => "",
            (true, Return::High) => "G98 ",
            (true, Return::Low) => "G99 ",
        };
        let feed = number(feed * self.scale(), 3);
        let (z, r) = (self.place(*bottom), self.place(*from));
        let own = format!("{back}{word} Z{z} R{r} F{feed}");
        let to = [self.place(at.x), self.place(at.y)];
        let places = format!("X{} Y{}", to[0], to[1]);
        if self.cycle.as_ref() == Some(&own) {
            self.put(&places);
        } else {
            // Where G98 returns to is set when a cycle begins.
            self.end_cycle();
            self.put(&format!("{back}{word} {places} Z{z} R{r} F{feed}"));
            self.cycle = Some(own);
        }
        let end = m.end(self.at);
        self.known = [to[0].clone(), to[1].clone(), self.place(end.z), feed];
    }

    /// After a change the tool hangs where the machine changed it, not where the
    /// program left off: what goes on from there needs X, Y and Z told again.
    fn go_back(&mut self) {
        if self.placed && self.known[2].is_empty() {
            let to = self.places(self.at);
            self.put(&format!("G0{to}"));
        }
    }

    fn write(&mut self, m: &Move) -> Result<(), Unwritten> {
        let is_hole = matches!(m, Move::Hole { .. });
        if !is_hole && !matches!(m, Move::Note(_)) {
            self.end_cycle();
        }
        if matches!(m, Move::Line { .. } | Move::Arc { .. } | Move::Hole { .. }) {
            self.go_back();
        }
        match m {
            Move::Note(text) => self.put(&format!("({})", comment(text))),
            Move::Tool {
                number: place,
                name,
                turns,
                coolant,
            } => {
                self.put(&format!("({})", comment(name)));
                self.put("M5");
                self.put(&format!("T{place} M6"));
                self.put(&format!("S{} M3", number(*turns, 0)));
                if self.control.lengths {
                    self.put(&format!("G43 H{place}"));
                }
                self.put(match coolant {
                    Coolant::None => "M9",
                    Coolant::Mist => "M7",
                    Coolant::Flood => "M8",
                });
                // Decision: every place is written anew. A height left out
                // because it is the same as before let the first fast move run
                // at the height of the change.
                for k in 0..3 {
                    self.known[k].clear();
                }
            }
            Move::Rapid(to) => {
                let to = self.places(*to);
                if !to.is_empty() {
                    self.put(&format!("G0{to}"));
                }
            }
            Move::Line { to, feed } => {
                let to = self.places(*to);
                if !to.is_empty() {
                    let feed = self.feed(*feed);
                    self.put(&format!("G1{to}{feed}"));
                }
            }
            Move::Arc {
                to,
                centre,
                ccw,
                feed,
            } => {
                for (to, centre) in halves(self.at, *to, *centre, *ccw) {
                    self.arc(to, centre, *ccw, *feed)?;
                }
            }
            Move::Hole { .. } => self.hole(m),
            Move::Turn { tilt, turn } => {
                self.put("G53 G0 Z0");
                let [a, c] = [tilt, turn].map(|v| number(v.to_degrees(), self.control.decimals));
                self.put(&format!("G0 A{a} C{c}"));
                // Where the tool is now depends on the machine.
                self.placed = false;
                for k in 0..3 {
                    self.known[k].clear();
                }
            }
            Move::Wait(seconds) => self.put(&format!("G4 P{}", number(*seconds, 3))),
        }
        let goes = matches!(
            m,
            Move::Rapid(_) | Move::Line { .. } | Move::Arc { .. } | Move::Hole { .. }
        );
        self.placed |= goes;
        self.at = m.end(self.at);
        Ok(())
    }
}

/// An arc of more than half a turn in two: the end and centre of each.
pub(crate) fn halves(from: DVec3, to: DVec3, centre: DVec2, ccw: bool) -> Vec<(DVec3, DVec2)> {
    let piece = crate::piece::Piece::Arc {
        a: from.xy(),
        b: to.xy(),
        centre,
        ccw,
    };
    match piece.sweep() > PI + 1e-9 {
        true => {
            let middle = piece.at(0.5).extend((from.z + to.z) / 2.0);
            vec![(middle, centre), (to, centre)]
        }
        false => vec![(to, centre)],
    }
}

fn is_whole(m: &Move) -> bool {
    match m {
        Move::Tool { turns, .. } => turns.is_finite() && *turns > 0.0,
        Move::Rapid(to) => to.is_finite(),
        Move::Line { to, feed } => to.is_finite() && feed.is_finite() && *feed > 0.0,
        Move::Arc {
            to, centre, feed, ..
        } => to.is_finite() && centre.is_finite() && feed.is_finite() && *feed > 0.0,
        Move::Hole {
            cycle,
            at,
            from,
            bottom,
            feed,
            ..
        } => {
            let own = match cycle {
                Cycle::Dwell(v) => *v >= 0.0,
                Cycle::Peck(v) => *v > 0.0,
                _ => true,
            };
            own && at.is_finite() && from.is_finite() && bottom < from && *feed > 0.0
        }
        Move::Turn { tilt, turn } => tilt.is_finite() && turn.is_finite(),
        Move::Wait(seconds) => seconds.is_finite() && *seconds >= 0.0,
        Move::Note(_) => true,
    }
}

/// The program of `moves`, `name` at its head.
pub fn write(moves: &[Move], name: &str, control: &Control) -> Result<String, Unwritten> {
    if !(1..=6).contains(&control.zero) {
        return Err(Unwritten::Zero);
    }
    if !moves.iter().all(is_whole) {
        return Err(Unwritten::Number);
    }
    let tapped = |m: &Move| {
        matches!(
            m,
            Move::Hole {
                cycle: Cycle::Tap,
                ..
            }
        )
    };
    if !control.cycles && moves.iter().any(tapped) {
        return Err(Unwritten::Thread);
    }
    let mut w = Writer {
        control,
        out: String::new(),
        line: 0,
        known: Default::default(),
        at: DVec3::ZERO,
        placed: false,
        cycle: None,
    };
    w.put(&format!("({})", comment(name)));
    w.put("(NOT PROVED - RUN IT IN AIR FIRST)");
    let unit = if control.inches { "G20" } else { "G21" };
    w.put(&format!("{unit} G17 G90 G94 G40 G49 G80"));
    w.put(&format!("G{}", 53 + control.zero));
    for line in control.first.lines() {
        w.put(line);
    }
    let single;
    let moves: &[Move] = match control.cycles {
        true => moves,
        false => {
            single = plain(moves);
            &single
        }
    };
    for m in moves {
        w.write(m)?;
    }
    w.end_cycle();
    w.put("M5");
    w.put("M9");
    for line in control.last.lines() {
        w.put(line);
    }
    w.put("M30");
    Ok(w.out)
}
