// SPDX-License-Identifier: AGPL-3.0-or-later
//! A finished program followed on a machine with three axes (docs/design/
//! tool-paths.md, "The program followed"): read back from its text, then place
//! after place along each move: do the axes reach it, does the tool or its
//! holder stand in the table or a clamp, does it go fast through the raw piece.
//!
//! Only standing shapes are looked at, at places so far apart as
//! [`Followed::step`] tells. What a tool or a holder sweeps is never made, on
//! purpose (docs/design/tool-paths.md, "Never to be added").

use crate::field::Field;
use crate::moves::{seen_from_above, Move};
use crate::piece::Piece;
use crate::reader::{read_lines, words, Unread};
use glam::{DVec2, DVec3};
use std::collections::BTreeMap;

/// Cells of the raw piece along its longer side, and the least one, mm.
const CELLS: f64 = 160.0;
const LEAST: f64 = 0.25;
/// Without a raw piece: from place to place, mm.
const STEP: f64 = 0.5;
/// More places than this are not looked at: they lie farther apart then.
const PLACES: f64 = 200_000.0;
/// What is less deep than this is a touch.
const TOUCH: f64 = 1e-3;

/// A box; all places are told from the zero of the program.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub lo: DVec3,
    pub hi: DVec3,
}

/// A tool in its holder: two upright cylinders. mm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held {
    pub radius: f64,
    /// From the tip up to where it has its whole width; 0: flat.
    pub tip: f64,
    /// From the tip to the holder; 0: not told, the holder is not looked at.
    pub out: f64,
    pub holder: f64,
    /// Of the holder, up to the spindle.
    pub high: f64,
}

impl Held {
    fn has_holder(&self) -> bool {
        self.out > 0.0 && self.holder > 0.0 && self.high > 0.0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Machine {
    /// How far the tip reaches along X and Y and the spindle's end along Z.
    pub reach: [Option<[f64; 2]>; 3],
    /// The height of the top of the table.
    pub table: Option<f64>,
    pub clamps: Vec<Block>,
    pub raw: Option<Block>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum What {
    /// The axis cannot go there.
    Reach(usize),
    Table,
    Clamp(usize),
    /// The tool fast through what still stands, or the holder in it.
    Raw,
}

/// What of one tool meets one thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clash {
    pub tool: u32,
    pub what: What,
    /// The holder, not the tool.
    pub holder: bool,
    /// The first line at which it does, and in how many it does.
    pub line: usize,
    pub lines: usize,
    /// Where the tip stands at the worst place, and how deep it is there, mm.
    pub place: DVec3,
    pub deep: f64,
}

/// Why a program is not followed.
#[derive(Clone, Debug, PartialEq)]
pub enum Refused {
    /// Words that are not known.
    Unread(Vec<Unread>),
    /// Nothing in it moves.
    Empty,
    /// The table turns at this line: that is no machine with three axes.
    Turns(usize),
    /// It changes its zero at this line.
    Zeros(usize),
    /// It cuts at this line before it has told where the tool is.
    Place(usize),
    /// No diameter was told of this tool.
    Tool(u32),
}

/// A move without cycles.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub line: usize,
    pub by: Move,
    /// Where it begins; `None`: a fast way before the program has told where
    /// the tool is, which only the machine knows. It is not looked at.
    pub from: Option<DVec3>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Read {
    pub steps: Vec<Step>,
    /// The tools in the order they come, with what the line before says.
    pub tools: Vec<(u32, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Followed {
    pub clashes: Vec<Clash>,
    /// The box around all places of the tip.
    pub around: Option<Block>,
    /// mm3 of the raw piece.
    pub removed: Option<f64>,
    /// How far apart the places looked at are, mm.
    pub step: f64,
}

/// The number of the zero, from 54, that a line asks for.
fn zero_of(line: &str) -> Option<f64> {
    let own = words(line).ok()?;
    let is = |w: &(char, f64)| w.0 == 'G' && (54.0..60.0).contains(&w.1);
    own.into_iter().find(is).map(|w| w.1)
}

/// Does this line lift the tool in the axes of the machine (G53 G0 Z0)?
fn lifts(line: &str) -> bool {
    words(line).is_ok_and(|own| own.contains(&('G', 53.0)))
}

/// What stands in brackets.
fn remark(line: &str) -> Option<&str> {
    let line = &line[line.find('(')? + 1..];
    Some(line[..line.find(')')?].trim())
}

/// What the program has told so far of the place of the tool.
#[derive(Clone, Copy, Default)]
struct Known {
    /// X, Y and Z once at all.
    ever: [bool; 3],
    /// The height since the tool was changed: it hangs at the height of the
    /// change until then.
    high: bool,
    at: DVec3,
}

impl Known {
    /// Where a move begins that ends at `to`.
    fn start(&self, by: &Move, to: DVec3, before: &Known) -> Option<DVec3> {
        let sure = |k: &Known| k.high && k.ever == [true; 3];
        match by {
            Move::Rapid(_) if !sure(self) => None,
            // It comes from a place nobody told: only its end is looked at.
            Move::Rapid(_) if !sure(before) => Some(to),
            _ => Some(before.at),
        }
    }
}

/// `text` as moves; every word that is not known is named.
pub fn read(text: &str) -> Result<Read, Refused> {
    let (found, unread) = read_lines(text);
    if !unread.is_empty() {
        return Err(Refused::Unread(unread));
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut zero = None;
    for (k, line) in lines.iter().enumerate() {
        if let Some(own) = zero_of(line) {
            if zero.is_some_and(|z| z != own) {
                return Err(Refused::Zeros(k + 1));
            }
            zero = Some(own);
        }
    }
    let mut out = Read::default();
    let mut known = Known::default();
    let mut last = 0;
    for (line, m) in found {
        if lines[last..line].iter().any(|l| lifts(l)) {
            known.high = false;
        }
        last = line;
        let mut before = known;
        if out.tools.is_empty() && !matches!(m, Move::Tool { .. } | Move::Wait(_)) {
            // It moves before any change: with what is in the spindle.
            out.tools.push((0, String::new()));
        }
        match &m {
            Move::Turn { .. } => return Err(Refused::Turns(line)),
            Move::Tool { number, .. } => {
                known.high = false;
                if out.tools.iter().all(|t| t.0 != *number) {
                    // The program written here names a tool two lines before.
                    let near = lines[line.saturating_sub(4)..line].iter().rev();
                    let name = near.filter_map(|l| remark(l)).next().unwrap_or("");
                    out.tools.push((*number, name.to_owned()));
                }
            }
            Move::Rapid(_) => {
                for (c, _) in words(lines[line - 1]).unwrap_or_default() {
                    if let Some(axis) = "XYZ".find(c) {
                        known.ever[axis] = true;
                        known.high |= axis == 2;
                    }
                }
            }
            Move::Line { .. } | Move::Arc { .. } | Move::Hole { .. } => {
                if known.ever != [true; 3] {
                    return Err(Refused::Place(line));
                }
                known.high = true;
            }
            _ => {}
        }
        known.at = m.end(before.at);
        for by in m.plain(before.at) {
            let to = by.end(before.at);
            let from = known.start(&by, to, &before);
            out.steps.push(Step { line, by, from });
            (before.at, before.high) = (to, known.high);
        }
    }
    let goes = |s: &Step| matches!(s.by, Move::Rapid(_) | Move::Line { .. } | Move::Arc { .. });
    match out.steps.iter().any(goes) {
        true => Ok(out),
        false => Err(Refused::Empty),
    }
}

/// One move with its ends.
pub struct Way<'a> {
    pub line: usize,
    pub tool: u32,
    pub by: &'a Move,
    from: DVec3,
    to: DVec3,
    seen: Piece,
}

impl Way<'_> {
    pub fn is_fast(&self) -> bool {
        matches!(self.by, Move::Rapid(_))
    }

    pub fn length(&self) -> f64 {
        self.seen.length().hypot(self.to.z - self.from.z)
    }

    /// Its length seen from above.
    pub fn across(&self) -> f64 {
        self.seen.length()
    }

    /// Its points seen from above, arcs within `sag`.
    pub fn points(&self, sag: f64) -> Vec<[f64; 2]> {
        let first = self.seen.start().to_array();
        let rest = self.seen.chords(sag).into_iter().map(|p| p.to_array());
        std::iter::once(first).chain(rest).collect()
    }

    /// The tip at the part `t` of it, 0 to 1.
    pub fn at(&self, t: f64) -> DVec3 {
        // The end to the last digit: an axis may reach just so far.
        if t >= 1.0 {
            return self.to;
        }
        let z = self.from.z + (self.to.z - self.from.z) * t;
        self.seen.at(t).extend(z)
    }
}

/// The ways of `read` that are looked at.
pub fn ways(read: &Read) -> Vec<Way<'_>> {
    let mut tool = 0;
    let mut out = Vec::new();
    for Step { line, by, from } in &read.steps {
        if let Move::Tool { number, .. } = by {
            tool = *number;
        }
        let Some(from) = *from else { continue };
        let Some(seen) = seen_from_above(by, from) else {
            continue;
        };
        out.push(Way {
            line: *line,
            tool,
            by,
            from,
            to: by.end(from),
            seen,
        });
    }
    out
}

/// How deep an upright cylinder is in a box: beside it, or from above when that
/// is less.
fn deep_in(b: &Block, at: DVec2, radius: f64, low: f64, high: f64) -> f64 {
    if low >= b.hi.z || high <= b.lo.z {
        return 0.0;
    }
    let near = at.clamp(b.lo.truncate(), b.hi.truncate());
    (radius - near.distance(at)).min(b.hi.z - low).max(0.0)
}

/// Clashes by tool, thing and holder.
#[derive(Default)]
struct Told {
    all: BTreeMap<(u32, What, bool), Clash>,
    last: BTreeMap<(u32, What, bool), usize>,
}

impl Told {
    fn say(&mut self, way: &Way, what: What, holder: bool, place: DVec3, deep: f64) {
        if deep <= TOUCH {
            return;
        }
        let key = (way.tool, what, holder);
        let own = self.all.entry(key).or_insert(Clash {
            tool: way.tool,
            what,
            holder,
            line: way.line,
            lines: 0,
            place,
            deep,
        });
        if self.last.insert(key, way.line) != Some(way.line) {
            own.lines += 1;
        }
        if deep > own.deep {
            (own.place, own.deep) = (place, deep);
        }
    }
}

/// `read` followed on `machine`; `held` tells of each tool what it is.
pub fn follow(
    read: &Read,
    machine: &Machine,
    held: &dyn Fn(u32) -> Option<Held>,
) -> Result<Followed, Refused> {
    let ways = ways(read);
    let whole: f64 = ways.iter().map(Way::length).sum();
    let coarse = whole / PLACES;
    let mut field = machine.raw.map(|r| {
        let span = (r.hi - r.lo).truncate().max_element();
        let cell = (span / CELLS).max(LEAST).max(coarse);
        Field::new(r.lo.truncate(), r.hi.truncate(), r.hi.z, cell)
    });
    let fine = field.as_ref().map_or(STEP, |f| STEP.min(0.5 * f.cell()));
    let step = fine.max(coarse);
    let mut told = Told::default();
    let mut around: Option<Block> = None;
    for w in &ways {
        let own = held(w.tool).filter(|h| h.radius > 0.0);
        let own = own.ok_or(Refused::Tool(w.tool))?;
        let n = (w.length() / step).ceil().max(1.0) as usize;
        for k in 0..=n {
            let p = w.at(k as f64 / n as f64);
            let b = around.get_or_insert(Block { lo: p, hi: p });
            (b.lo, b.hi) = (b.lo.min(p), b.hi.max(p));
            look(w, p, &own, machine, field.as_mut(), &mut told);
        }
        // A fast way is looked at whole before it takes anything: place by
        // place the tool would clear the metal ahead of what is looked at.
        if let Some(field) = field.as_mut().filter(|_| w.is_fast()) {
            for k in 0..=n {
                take(field, w.at(k as f64 / n as f64), &own, machine);
            }
        }
    }
    let mut clashes: Vec<Clash> = told.all.into_values().collect();
    clashes.sort_by_key(|c| c.line);
    Ok(Followed {
        clashes,
        around,
        removed: field.map(|f| f.removed()),
        step,
    })
}

/// What the tool with its tip at `p` takes of the raw piece.
fn take(field: &mut Field, p: DVec3, own: &Held, machine: &Machine) {
    let floor = machine.raw.map_or(f64::MIN, |r| r.lo.z);
    let (at, cell) = (p.truncate(), field.cell());
    field.lower(at, own.radius, (p.z + own.tip).max(floor));
    // Wide enough that a second way along the same line, looked at in other
    // places half a cell from these, finds it free.
    field.lower(at, 1.25 * cell, p.z.max(floor));
}

/// The tool with its tip at `p`.
fn look(
    w: &Way,
    p: DVec3,
    own: &Held,
    machine: &Machine,
    field: Option<&mut Field>,
    told: &mut Told,
) {
    let foot = p.z + own.out;
    let nose = foot + own.high;
    for (axis, reach) in machine.reach.iter().enumerate() {
        let at = match axis {
            // Without its holder the place of the spindle is not known.
            2 if !own.has_holder() => continue,
            2 => nose,
            k => p[k],
        };
        if let Some([lo, hi]) = reach {
            told.say(w, What::Reach(axis), false, p, (lo - at).max(at - hi));
        }
    }
    if let Some(top) = machine.table {
        told.say(w, What::Table, false, p, top - p.z);
    }
    let at = p.truncate();
    for (i, c) in machine.clamps.iter().enumerate() {
        // The point of a drill counts as wide as the drill: the safe side.
        let up = if own.out > 0.0 { foot } else { f64::MAX };
        let deep = deep_in(c, at, own.radius, p.z, up);
        told.say(w, What::Clamp(i), false, p, deep);
        if own.has_holder() {
            let deep = deep_in(c, at, own.holder, foot, nose);
            told.say(w, What::Clamp(i), true, p, deep);
        }
    }
    let (Some(field), Some(raw)) = (field, machine.raw) else {
        return;
    };
    let (cell, floor) = (field.cell(), raw.lo.z);
    // A cell at the rim may stand for metal beside it: one cell is left out.
    let left = |f: &Field, radius: f64, low: f64| {
        f.highest(at, radius, floor).map_or(0.0, |top| top - low)
    };
    let full = p.z + own.tip;
    if w.is_fast() {
        let wide = left(field, own.radius - cell, full);
        told.say(
            w,
            What::Raw,
            false,
            p,
            wide.max(left(field, 0.71 * cell, p.z)),
        );
    }
    if !w.is_fast() {
        take(field, p, own, machine);
    }
    if own.has_holder() && foot < raw.hi.z {
        let deep = left(field, own.holder - cell, foot);
        told.say(w, What::Raw, true, p, deep);
    }
}

#[cfg(test)]
mod tests;
