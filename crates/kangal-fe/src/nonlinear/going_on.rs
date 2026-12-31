// SPDX-License-Identifier: AGPL-3.0-or-later
//! The whole state of a study at the end of a stage, to go on from there
//! another time with other stages behind it. Nothing is rounded: the way in
//! two halves is the way in one. Design: `docs/design/nonlinear.md`, "Going
//! on".

use super::bolts::Hold;
use super::forces::{Factors, Memories};
use super::joints::Past;
use super::newton::State;
use super::plastic::Memory;
use super::record::Book;
use super::relaxing::MOST_BRANCHES;
use super::rooms::Kept;
use super::standing::Born;
use super::steps::Way;
use super::tensor::UNIT;
use super::warming::FreeStrain;
use super::NonlinearError;
use crate::coupling::contact::{Bond, NodeMemory};
use crate::coupling::Glue;

/// The first bytes, with the version of what follows.
const MARK: &[u8; 8] = b"NLSTATE1";

/// A state a study stands still in. It belongs to the model, the laws and the
/// stages that led there; whoever goes on from it sees to that.
#[derive(Clone, Debug, PartialEq)]
pub struct Paused {
    /// So many stages are done.
    pub stages: usize,
    pub(super) factors: Factors,
    pub(super) q: Vec<f64>,
    pub(super) u: Vec<f64>,
    pub(super) memories: Memories,
    pub(super) past: Past,
    /// Where the faces were met last; empty: without load.
    pub(super) met: Vec<f64>,
    /// The largest forces met.
    pub(super) scale: f64,
    pub(super) book: Book,
    /// Strength and work of the weak damping.
    pub(super) calm: [f64; 2],
    /// What came and went on the way.
    pub(super) born: Born,
}

impl Way<'_> {
    /// The state at the end of stage `stage`. The factor that guides the
    /// corrections is given up here, also when the study goes on at once.
    pub fn pause(&mut self, stage: usize) {
        self.newton.reuse = Default::default();
        self.paused = Some(Paused {
            stages: stage + 1,
            factors: Factors {
                pulling: None,
                ..self.state.factors.clone()
            },
            q: self.state.q.clone(),
            u: self.state.u.clone(),
            memories: self.state.memories.clone(),
            past: self.state.past.clone(),
            met: self.ready.meeting().at.clone(),
            scale: self.newton.scale,
            book: self.record.book.clone(),
            calm: self.calm.as_ref().map_or([0.0; 2], |c| c.kept()),
            born: self.ready.stand.born.clone(),
        });
    }

    /// Puts the study into the state `from`.
    pub fn go_on(&mut self, from: &Paused) -> Result<(), NonlinearError> {
        const OTHER: NonlinearError =
            NonlinearError::Input("the kept state belongs to another model");
        let own = &self.state;
        let points = |m: &Memories| m.iter().map(Vec::len).collect::<Vec<_>>();
        let fits = from.stages <= self.ready.study.stages.len()
            && from.factors.loads.len() == own.factors.loads.len()
            && from.q.len() == own.q.len()
            && from.u.len() == own.u.len()
            && (from.met.is_empty() || from.met.len() == own.u.len())
            && points(&from.memories) == points(&own.memories)
            && (from.born.base.is_empty() || from.born.base.len() == own.u.len())
            && from.past.holds.len() == own.past.holds.len()
            && from.past.rooms.len() == own.past.rooms.len()
            && from.book.fits(&self.record.book);
        if !fits {
            return Err(OTHER);
        }
        if !from.met.is_empty() {
            let mut unread = self.state.past.clone();
            self.ready.meet_again(&from.met, &mut unread, false)?;
        }
        if from.past.touches.len() != self.ready.untouched_joints().touches.len() {
            return Err(OTHER);
        }
        self.state = State {
            factors: from.factors.clone(),
            q: from.q.clone(),
            u: from.u.clone(),
            memories: from.memories.clone(),
            past: from.past.clone(),
        };
        self.newton.scale = from.scale;
        if let Some(calm) = &mut self.calm {
            calm.go_on(from.calm);
        }
        self.record
            .go_on(from.stages, &self.state, from.book.clone());
        self.begins = from.stages;
        Ok(())
    }
}

impl Paused {
    /// For a file. Points and nodes to which nothing has happened take no
    /// room.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Out(MARK.to_vec());
        out.count(self.stages);
        out.list(&self.factors.loads);
        out.all(&[self.factors.moved, self.factors.hours, self.scale]);
        out.all(&self.calm);
        for list in [&self.q, &self.u, &self.met] {
            out.list(list);
        }
        out.count(self.memories.len());
        for body in &self.memories {
            out.count(body.len());
            let new = |m: &&Memory| **m != Memory::NEW;
            out.count(body.iter().filter(new).count());
            for (i, m) in body.iter().enumerate().filter(|m| *m.1 != Memory::NEW) {
                out.count(i);
                out.memory(m);
            }
        }
        out.born(&self.born);
        out.past(&self.past);
        out.book(&self.book);
        let last = self.past.rooms.is_empty();
        out.starts(&self.memories, &self.born.ratios, last);
        out.rooms(&self.past.rooms);
        out.0
    }

    /// `Err`: why it is not used.
    pub fn from_bytes(bytes: &[u8]) -> Result<Paused, &'static str> {
        let left = bytes.strip_prefix(MARK).ok_or("no state of this version")?;
        let mut from = In(left);
        let stages = from.count()?;
        let loads = from.list()?;
        let [moved, hours, scale] = from.all()?;
        let calm = from.all()?;
        let [q, u, met] = [from.list()?, from.list()?, from.list()?];
        let mut memories = Vec::new();
        for _ in 0..from.count()? {
            let points = from.count()?;
            // Held against what the unknowns could belong to.
            if points > 64 * u.len().max(1) {
                return Err("a body with too many points");
            }
            let mut body = vec![Memory::NEW; points];
            for _ in 0..from.count()? {
                let at = from.count()?;
                *body.get_mut(at).ok_or("a point that is not there")? = from.memory()?;
            }
            memories.push(body);
        }
        let born = from.born()?;
        let mut out = Paused {
            stages,
            factors: Factors {
                loads,
                moved,
                hours,
                // A state is kept where no change is on its way.
                comes: 1.0,
                // Overlaps have come by the end of the first stage.
                eased: 1.0,
                pulling: None,
            },
            q,
            u,
            memories,
            past: from.past()?,
            met,
            scale,
            book: from.book()?,
            calm,
            born,
        };
        // States of metal that never flowed, and older ones, end here.
        if !from.0.is_empty() {
            out.born.ratios = from.starts(&mut out.memories)?;
        }
        if !from.0.is_empty() {
            out.past.rooms = from.rooms()?;
        }
        match from.0 {
            [] => Ok(out),
            _ => Err("more than a state"),
        }
    }
}

/// Numbers one after the other, little end first.
struct Out(Vec<u8>);

impl Out {
    fn count(&mut self, n: usize) {
        self.0.extend((n as u64).to_le_bytes());
    }

    fn all(&mut self, values: &[f64]) {
        (self.0).extend(values.iter().flat_map(|v| v.to_le_bytes()));
    }

    fn list(&mut self, values: &[f64]) {
        self.count(values.len());
        self.all(values);
    }

    fn flags(&mut self, flags: &[bool]) {
        self.count(flags.len());
        self.0.extend(flags.iter().map(|f| u8::from(*f)));
    }

    fn memory(&mut self, m: &Memory) {
        self.all(&m.strain);
        self.all(&m.back);
        self.all(&[m.gathered, m.crept, m.stress, m.work]);
        self.all(&m.at_once);
        self.all(m.branches.as_flattened());
        self.all(&m.speed);
        self.all(&[m.kept]);
    }

    /// The start shapes of the points that began anew, and with them the
    /// volumes of points whose elements were put right; nothing when there are
    /// none and nothing follows.
    fn starts(&mut self, memories: &Memories, ratios: &[Vec<f64>], last: bool) {
        let bodies = memories.iter().enumerate();
        let all = bodies.flat_map(|(b, own)| own.iter().enumerate().map(move |(i, m)| (b, i, m)));
        let anew: Vec<_> = all.filter(|(.., m)| m.start != UNIT).collect();
        if anew.is_empty() && ratios.is_empty() && last {
            return;
        }
        self.count(anew.len());
        for (body, point, memory) in anew {
            self.count(body);
            self.count(point);
            self.all(memory.start.as_flattened());
        }
        self.count(ratios.len());
        ratios.iter().for_each(|r| self.list(r));
    }

    /// The volumes closed rooms were filled at; nothing without rooms.
    fn rooms(&mut self, rooms: &[Kept]) {
        if !rooms.is_empty() {
            let full: Vec<f64> = rooms.iter().map(|r| r.full).collect();
            self.list(&full);
        }
    }

    fn born(&mut self, born: &Born) {
        self.list(&born.base);
        self.all(&[born.moved]);
        self.count(born.from.len());
        born.from.iter().for_each(|f| self.list(f));
        self.count(born.cold.len());
        for cold in &born.cold {
            let (even, more) = cold.parts();
            self.all(&[even]);
            self.list(more);
        }
    }

    fn past(&mut self, past: &Past) {
        self.count(past.touches.len());
        for t in &past.touches {
            self.all(&[t.pressure, t.bound]);
            self.all(&t.friction);
            self.all(&t.anchor);
            let more = t.worn != [0.0; 2] || t.wet.is_some();
            self.flags(&[t.bond.is_some(), glue_is_tough(t), more]);
            if more {
                self.all(&t.worn);
                self.all(&[t.wet.map_or(-1.0, f64::from), t.fluid]);
            }
            if let Some(b) = &t.bond {
                self.all(&b.glue.stiffness);
                self.all(&b.glue.strength);
                self.all(&b.glue.toughness.unwrap_or_default());
                self.all(&[b.glue.friction, b.gone]);
            }
        }
        self.flags(&past.slides);
        self.count(past.holds.len());
        for h in &past.holds {
            self.all(&[h.slack, h.tension]);
        }
    }

    fn book(&mut self, b: &Book) {
        for list in [&b.supports, &b.beds, &b.inner] {
            self.list(list);
        }
        self.count(b.holding.len());
        for (force, moment) in &b.holding {
            self.all(force);
            self.all(moment);
        }
        self.count(b.heat.len());
        b.heat.iter().for_each(|h| self.list(h));
        self.all(&[b.work, b.most_work]);
    }
}

fn glue_is_tough(t: &NodeMemory) -> bool {
    t.bond.is_some_and(|b| b.glue.toughness.is_some())
}

struct In<'a>(&'a [u8]);

type Read<T> = Result<T, &'static str>;

impl<'a> In<'a> {
    fn take(&mut self, count: usize, size: usize) -> Read<&'a [u8]> {
        let bytes = count.checked_mul(size).filter(|n| *n <= self.0.len());
        let (own, left) = self.0.split_at(bytes.ok_or("too short")?);
        self.0 = left;
        Ok(own)
    }

    fn count(&mut self) -> Read<usize> {
        let own = self.take(1, 8)?;
        let n = u64::from_le_bytes(std::array::from_fn(|i| own[i]));
        usize::try_from(n).map_err(|_| "a number too large")
    }

    fn numbers(&mut self, count: usize) -> Read<Vec<f64>> {
        let own = self.take(count, 8)?.chunks_exact(8);
        Ok(own
            .map(|b| f64::from_le_bytes(std::array::from_fn(|i| b[i])))
            .collect())
    }

    fn all<const N: usize>(&mut self) -> Read<[f64; N]> {
        let own = self.numbers(N)?;
        Ok(std::array::from_fn(|i| own[i]))
    }

    fn list(&mut self) -> Read<Vec<f64>> {
        let count = self.count()?;
        self.numbers(count)
    }

    fn flags(&mut self) -> Read<Vec<bool>> {
        let count = self.count()?;
        Ok(self.take(count, 1)?.iter().map(|f| *f != 0).collect())
    }

    fn memory(&mut self) -> Read<Memory> {
        let (strain, back) = (self.all()?, self.all()?);
        let [gathered, crept, stress, work] = self.all()?;
        let at_once = self.all()?;
        let mut branches = [[0.0; 6]; MOST_BRANCHES];
        for b in &mut branches {
            *b = self.all()?;
        }
        let speed = self.all()?;
        let [kept] = self.all()?;
        Ok(Memory {
            strain,
            back,
            gathered,
            crept,
            stress,
            work,
            at_once,
            branches,
            speed,
            kept,
            start: UNIT,
        })
    }

    fn starts(&mut self, memories: &mut Memories) -> Read<Vec<Vec<f64>>> {
        for _ in 0..self.count()? {
            let (body, point) = (self.count()?, self.count()?);
            let own = memories.get_mut(body).and_then(|b| b.get_mut(point));
            let own = own.ok_or("a point that is not there")?;
            for row in &mut own.start {
                *row = self.all()?;
            }
        }
        let mut ratios = Vec::new();
        for _ in 0..self.count()? {
            ratios.push(self.list()?);
        }
        Ok(ratios)
    }

    fn rooms(&mut self) -> Read<Vec<Kept>> {
        let kept = |full| Kept {
            full,
            filling: false,
        };
        Ok(self.list()?.into_iter().map(kept).collect())
    }

    fn born(&mut self) -> Read<Born> {
        let base = self.list()?;
        let [moved] = self.all()?;
        let mut from = Vec::new();
        for _ in 0..self.count()? {
            from.push(self.list()?);
        }
        let mut cold = Vec::new();
        for _ in 0..self.count()? {
            let [even] = self.all()?;
            cold.push(FreeStrain::of_parts(even, self.list()?));
        }
        Ok(Born {
            base,
            moved,
            from,
            cold,
            ratios: Vec::new(),
        })
    }

    fn past(&mut self) -> Read<Past> {
        let mut touches = Vec::new();
        for _ in 0..self.count()? {
            let [pressure, bound] = self.all()?;
            let (friction, anchor) = (self.all()?, self.all()?);
            let flags = self.flags()?;
            let has = |i: usize| flags.get(i).copied().unwrap_or(false);
            let mut own = NodeMemory::default();
            if has(2) {
                own.worn = self.all()?;
                let [source, fluid] = self.all()?;
                own.wet = (source >= 0.0).then_some(source as u32);
                own.fluid = fluid;
            }
            let bond = match has(0) {
                false => None,
                true => {
                    let (stiffness, strength) = (self.all()?, self.all()?);
                    let toughness = self.all()?;
                    let [friction, gone] = self.all()?;
                    let glue = Glue {
                        stiffness,
                        strength,
                        toughness: has(1).then_some(toughness),
                        mix: None,
                        friction,
                    };
                    Some(Bond { glue, gone })
                }
            };
            touches.push(NodeMemory {
                pressure,
                friction,
                bound,
                anchor,
                bond,
                ..own
            });
        }
        let slides = self.flags()?;
        let mut holds = Vec::new();
        for _ in 0..self.count()? {
            let [slack, tension] = self.all()?;
            holds.push(Hold { slack, tension });
        }
        Ok(Past {
            touches,
            slides,
            holds,
            rooms: Vec::new(),
        })
    }

    fn book(&mut self) -> Read<Book> {
        let [supports, beds, inner] = [self.list()?, self.list()?, self.list()?];
        let mut holding = Vec::new();
        for _ in 0..self.count()? {
            holding.push((self.all()?, self.all()?));
        }
        let mut heat = Vec::new();
        for _ in 0..self.count()? {
            heat.push(self.list()?);
        }
        let [work, most_work] = self.all()?;
        Ok(Book {
            supports,
            holding,
            beds,
            inner,
            heat,
            work,
            most_work,
        })
    }
}
