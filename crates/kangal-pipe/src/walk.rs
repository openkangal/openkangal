// SPDX-License-Identifier: AGPL-3.0-or-later
//! A run of pipe gone along once, from its first point to its last. Everything
//! that is cut, welded or bought is counted on the way, so the list of parts
//! and the run cannot disagree.
//!
//! An elbow with the radius `A` of its middle line that turns by `f` takes
//! `A tan(f/2)` from both legs. A tube that is bent there takes the same, but
//! goes on as one piece.

use glam::DVec3;
use std::f64::consts::PI;

/// A corner that turns by less is none.
const STRAIGHT: f64 = 1e-3;
/// One that turns by more is a way back, not a corner.
const SHARPEST: f64 = 170.0 / 180.0 * PI;
/// Room for rounding, mm.
const ROOM: f64 = 1e-9;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum End {
    /// The pipe ends at the point.
    #[default]
    Plain,
    /// The face of a flange lies at the point.
    Flanged,
}

/// Something put into a leg.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub leg: usize,
    /// Where it begins, from the first point of the leg.
    pub at: f64,
    /// 0: a pair of flanges alone, or a weld alone.
    pub length: f64,
    /// Between flanges; else welded in.
    pub flanged: bool,
}

/// A run and the sizes of its parts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub points: Vec<DVec3>,
    pub ends: [End; 2],
    pub items: Vec<Item>,
    /// Of the middle line in an elbow or a bend.
    pub radius: f64,
    /// The corners are bent, not elbows.
    pub bent: bool,
    /// Left open for a weld.
    pub gap: f64,
    /// The length of a flange with the gap of its weld.
    pub flange: f64,
    pub gasket: f64,
    /// The longest piece there is; 0: any.
    pub stock: f64,
    /// A piece should not be shorter.
    pub shortest: f64,
}

/// A place on a run: the leg, and how far from its first point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub leg: usize,
    pub at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    /// 0: the run goes straight on.
    pub turn: f64,
    /// What it takes from both legs.
    pub takes: f64,
}

/// A pipe between two welds.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub from: Spot,
    pub to: Spot,
    pub length: f64,
    /// How often it is bent.
    pub bends: usize,
    /// The lengths it is cut to: several where it is longer than the stock.
    pub cut: Vec<f64>,
}

/// A flange: its face, and the way from there into the pipe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    pub face: DVec3,
    pub into: DVec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub elbows: usize,
    pub flanges: usize,
    pub gaskets: usize,
    pub bolt_sets: usize,
    pub welds: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Walked {
    pub corners: Vec<Corner>,
    pub pieces: Vec<Piece>,
    pub flanges: Vec<Disc>,
    pub counts: Counts,
    /// Along the middle, from the first point to the last.
    pub middle: f64,
    /// The points of the pipe with its elbows, parted where something else
    /// stands in it.
    pub stretches: Vec<Vec<DVec3>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    /// Less than two points, two that lie together, or a size that is none.
    Value,
    /// The run turns back at this point.
    Back(usize),
    /// What stands on this leg is longer than the leg by so much.
    Leg(usize, f64),
    /// This item reaches over what stands before it or over its leg.
    Item(usize, f64),
}

/// The walk while it goes on.
struct Way<'a> {
    run: &'a Run,
    /// Where the pipe that is under way begins, and what it has so far.
    from: Spot,
    so_far: f64,
    bends: usize,
    /// How far this leg is taken.
    cursor: f64,
    drawn: Vec<DVec3>,
    out: Walked,
}

impl Run {
    pub fn walk(&self) -> Result<Walked, Fault> {
        let legs: Vec<DVec3> = self.points.windows(2).map(|w| w[1] - w[0]).collect();
        let sizes = [
            self.radius,
            self.gap,
            self.flange,
            self.gasket,
            self.stock,
            self.shortest,
        ];
        let is_size = |v: &f64| v.is_finite() && *v >= 0.0;
        if legs.is_empty()
            || !legs.iter().all(|l| l.is_finite() && l.length() > 1e-6)
            || !sizes.iter().all(is_size)
            || !self
                .items
                .iter()
                .all(|i| is_size(&i.at) && is_size(&i.length))
        {
            return Err(Fault::Value);
        }
        if let Some(i) = self.items.iter().position(|i| i.leg >= legs.len()) {
            return Err(Fault::Item(i, 0.0));
        }
        let mut corners = Vec::new();
        for (i, w) in legs.windows(2).enumerate() {
            let turn = w[0].angle_between(w[1]);
            if turn > SHARPEST {
                return Err(Fault::Back(i + 1));
            }
            let turn = if turn < STRAIGHT { 0.0 } else { turn };
            corners.push(Corner {
                turn,
                takes: self.radius * (turn / 2.0).tan(),
            });
        }
        let whole: f64 = legs.iter().map(|l| l.length()).sum();
        let cut_off = corners.iter().map(|c| 2.0 * c.takes - self.radius * c.turn);
        let middle = whole - cut_off.sum::<f64>();
        let start = match self.ends[0] {
            End::Plain => 0.0,
            End::Flanged => self.flange,
        };
        let mut way = Way {
            run: self,
            from: Spot { leg: 0, at: start },
            so_far: 0.0,
            bends: 0,
            cursor: start,
            drawn: vec![self.points[0]],
            out: Walked {
                corners,
                pieces: Vec::new(),
                flanges: Vec::new(),
                counts: Counts::default(),
                middle,
                stretches: Vec::new(),
            },
        };
        if self.ends[0] == End::Flanged {
            way.flange(self.points[0], legs[0].normalize());
            way.joint();
        }
        for (leg, line) in legs.iter().enumerate() {
            way.leg(leg, *line)?;
        }
        let seams: usize = way.out.pieces.iter().map(|p| p.cut.len() - 1).sum();
        way.out.counts.welds += seams;
        Ok(way.out)
    }

    /// A pipe of `length` as it is cut from the stock, with a weld between.
    fn cut(&self, length: f64) -> Vec<f64> {
        if self.stock <= 0.0 || length <= self.stock {
            return vec![length];
        }
        let each = self.stock + self.gap;
        let count = ((length + self.gap - ROOM) / each).ceil().max(2.0) as usize;
        let mut out = vec![self.stock; count];
        let last = length - (count - 1) as f64 * each;
        out[count - 1] = last;
        if last < self.shortest {
            // The last two share.
            let half = 0.5 * (self.stock + last);
            out[count - 2..].fill(half);
        }
        out
    }
}

impl Way<'_> {
    fn flange(&mut self, face: DVec3, into: DVec3) {
        self.out.flanges.push(Disc { face, into });
        self.out.counts.flanges += 1;
        self.out.counts.welds += 1;
    }

    /// Two flanges, or one and what it is screwed to.
    fn joint(&mut self) {
        self.out.counts.gaskets += 1;
        self.out.counts.bolt_sets += 1;
    }

    /// The pipe under way ends here.
    fn close(&mut self, leg: usize, at: f64) {
        let length = (self.so_far + at - self.cursor).max(0.0);
        self.out.pieces.push(Piece {
            from: self.from,
            to: Spot { leg, at },
            length,
            bends: self.bends,
            cut: self.run.cut(length),
        });
    }

    /// A new one begins there.
    fn open(&mut self, leg: usize, at: f64) {
        self.from = Spot { leg, at };
        self.cursor = at;
        self.so_far = 0.0;
        self.bends = 0;
    }

    fn leg(&mut self, leg: usize, line: DVec3) -> Result<(), Fault> {
        let run = self.run;
        let (first, along) = (run.points[leg], line.normalize());
        let own = run.items.iter().enumerate().filter(|(_, i)| i.leg == leg);
        let mut items: Vec<(usize, &Item)> = own.collect();
        items.sort_by(|a, b| a.1.at.total_cmp(&b.1.at));
        for (number, item) in &items {
            self.item(leg, first, along, *number, item)?;
        }
        let length = line.length();
        let last = leg + 2 == run.points.len();
        let corner = (!last).then(|| self.out.corners[leg]);
        let turns = corner.is_some_and(|c| c.turn > 0.0);
        let left = match corner {
            None if run.ends[1] == End::Flanged => run.flange,
            None => 0.0,
            Some(c) if turns && !run.bent => c.takes + run.gap,
            Some(c) => c.takes,
        };
        let end = length - left;
        let over = self.cursor - end;
        if over > ROOM {
            // An item that sticks out is told by its own number.
            let beyond = items.last().filter(|(_, i)| i.at + i.length > end);
            return Err(match beyond {
                Some((number, _)) => Fault::Item(*number, over),
                None => Fault::Leg(leg, over),
            });
        }
        self.drawn.push(first + line);
        let Some(corner) = corner else {
            self.close(leg, end);
            if run.ends[1] == End::Flanged {
                self.flange(first + line, -along);
                self.joint();
            }
            let drawn = std::mem::take(&mut self.drawn);
            self.out.stretches.push(drawn);
            return Ok(());
        };
        if turns && !run.bent {
            self.close(leg, end);
            self.out.counts.elbows += 1;
            self.out.counts.welds += 2;
            self.open(leg + 1, corner.takes + run.gap);
        } else {
            self.so_far += end - self.cursor + run.radius * corner.turn;
            self.bends += usize::from(turns);
            self.cursor = corner.takes;
        }
        Ok(())
    }

    fn item(
        &mut self,
        leg: usize,
        first: DVec3,
        along: DVec3,
        number: usize,
        item: &Item,
    ) -> Result<(), Fault> {
        let run = self.run;
        let alone = item.length == 0.0;
        // From its middle or its face to the pipe, and to where it is drawn.
        let (to_pipe, to_face) = match (item.flanged, alone) {
            (true, true) => (0.5 * run.gasket + run.flange, 0.5 * run.gasket),
            (true, false) => (run.gasket + run.flange, run.gasket),
            (false, true) => (0.5 * run.gap, 0.0),
            (false, false) => (run.gap, 0.0),
        };
        let (from, to) = (item.at - to_pipe, item.at + item.length + to_pipe);
        if self.cursor - from > ROOM {
            return Err(Fault::Item(number, self.cursor - from));
        }
        self.close(leg, from);
        self.open(leg, to);
        if item.flanged || !alone {
            let faces = [item.at - to_face, item.at + item.length + to_face];
            let [a, b] = faces.map(|s| first + s * along);
            self.drawn.push(a);
            let drawn = std::mem::replace(&mut self.drawn, vec![b]);
            self.out.stretches.push(drawn);
            if item.flanged {
                self.flange(a, -along);
                self.flange(b, along);
            }
        }
        match (item.flanged, alone) {
            (true, true) => self.joint(),
            (true, false) => {
                self.joint();
                self.joint();
            }
            (false, true) => self.out.counts.welds += 1,
            (false, false) => self.out.counts.welds += 2,
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "walk_tests.rs"]
mod tests;
