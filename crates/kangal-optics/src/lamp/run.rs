// SPDX-License-Identifier: AGPL-3.0-or-later
//! Following many rays and counting where their light ends (M. Pharr, W.
//! Jakob, G. Humphreys, Physically Based Rendering, for the ways of drawing;
//! the same laws hold for lamps). At a face a ray goes one way only, drawn by
//! the shares of the light: so no ray divides, and what is counted is right
//! on average. The error of each number is read from how much equal parts of
//! the run differ.

use super::colour::{eye, Colouring, LUMENS};
use super::grid::Grid;
use super::scene::{Finish, Met, Scene, Want};
use super::sheet::Sheet;
use super::source::{leaning, Sender, Source};
use super::spectrum::Drawn;
use crate::error::OpticsError;
use crate::random::Random;
use crate::surface::{mirrored, refracted, Ray};
use glam::DVec3;
use std::f64::consts::{PI, TAU};

/// How a run goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    /// Rays in all.
    pub rays: usize,
    /// Equal parts of the run, at least two: their differences give the
    /// errors.
    pub parts: usize,
    pub seed: u64,
    /// The axis the angles of the light that leaves count from, and the
    /// direction the turn around it starts at.
    pub axis: DVec3,
    pub side: DVec3,
    /// How far apart the places light is counted at are, mm, and into how
    /// many a side of a triangle is divided at most.
    pub cell: f64,
    pub most_cells: usize,
    /// So many ways are kept for a picture.
    pub ways: usize,
    /// Planes light is measured on.
    pub sheets: Vec<Sheet>,
    /// More rays are sent until the error of the sums is this part of them, up
    /// to `most_rays` in all; 0: it stays at `rays`.
    pub wanted: f64,
    pub most_rays: usize,
}

/// Steps of the angle for light that leaves, from 0 to 180 degrees.
pub const ANGLES: usize = 36;
/// Half planes about the axis that are counted on their own.
const TURNS: usize = 4;
/// A ray meets so many faces at most; what is left then is lost.
const MEETINGS: usize = 2000;
/// Weaker rays are thinned out: most end, the others get their light.
const WEAK: f64 = 1e-3;

/// A number and its likely error: the deviation of the mean.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counted {
    pub value: f64,
    pub error: f64,
}

/// The way of a ray.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub points: Vec<DVec3>,
    pub nm: f64,
}

/// What came of a run. Faces count through all bodies.
#[derive(Clone, Debug)]
pub struct Lit {
    /// All light of the sources, lm.
    pub sent: f64,
    /// What leaves for good.
    pub leaves: Counted,
    /// What was given up: rays that met too many faces or fell between two.
    pub lost: Counted,
    /// Light that falls on each face from outside, lm, and its colour.
    pub falls: Vec<Counted>,
    pub colours: Vec<Colouring>,
    /// Light each body takes in, lm, and its power, W.
    pub kept: Vec<Counted>,
    pub watts: Vec<f64>,
    /// The places on the faces and the light there, lx (lm/m²).
    pub grid: Grid,
    /// The first place of each face; one more at the end.
    pub first_node: Vec<usize>,
    pub lux: Vec<f64>,
    pub lux_error: Vec<f64>,
    /// The mean intensity, cd, in each step of the angle from the axis, and
    /// in the quarters about `side`, across it and opposite to both.
    pub candela: Vec<Counted>,
    pub candela_around: Vec<[f64; TURNS]>,
    /// The colour of what leaves.
    pub colour: Colouring,
    pub ways: Vec<Way>,
    /// Matt light that goes away from each place, lm/m², and its colour of
    /// each face.
    pub thrown: Vec<f64>,
    pub thrown_colours: Vec<Colouring>,
    /// Light on the cells of each sheet, lx, on all of it, lm, and the part of
    /// that of each source.
    pub sheets: Vec<OnSheet>,
    /// Rays that were sent, and the largest error of a sum against it.
    pub rays: usize,
    pub unsure: f64,
}

/// What fell on a sheet.
#[derive(Clone, Debug)]
pub struct OnSheet {
    pub lux: Vec<f64>,
    pub all: Counted,
    pub by_source: Vec<f64>,
}

/// What one part of a run counted, lm if not said otherwise.
struct Tally {
    leaves: f64,
    lost: f64,
    falls: Vec<f64>,
    colours: Vec<Colouring>,
    kept: Vec<f64>,
    watts: Vec<f64>,
    nodes: Vec<f64>,
    angles: Vec<[f64; TURNS]>,
    colour: Colouring,
    ways: Vec<Way>,
    thrown: Vec<f64>,
    thrown_colours: Vec<Colouring>,
    /// lm in the cells of all sheets, and by source and sheet.
    cells: Vec<f64>,
    by_source: Vec<f64>,
}

/// A source with its share of the rays.
struct Shining {
    /// Its place among those given.
    number: usize,
    sender: Sender,
    light: Drawn,
    /// W in each ray, before the light of the drawn wavelengths is counted.
    watt: f64,
    rays: usize,
    /// The body a point source stands in.
    inside: Option<usize>,
}

/// A ray on its way.
struct Moving {
    ray: Ray,
    nm: f64,
    lumens: f64,
    watt: f64,
    inside: Option<usize>,
    source: usize,
}

struct Run<'a> {
    scene: &'a Scene,
    order: &'a Order,
    sources: Vec<Shining>,
    grid: Grid,
    axis: DVec3,
    side: DVec3,
    /// How many sources were given.
    given: usize,
    /// The first cell of each sheet; one more at the end.
    first_cell: Vec<usize>,
}

/// Sends the rays. `told` gets the part of the work done; false stops it.
pub fn run(
    scene: &Scene,
    sources: &[Source],
    order: &Order,
    told: &(dyn Fn(f64) -> bool + Sync),
) -> Result<Lit, OpticsError> {
    let parts = order.parts.max(2);
    let sent: f64 = sources.iter().map(|s| s.lumens).sum();
    if !(sent.is_finite() && sent > 0.0) || sources.iter().any(|s| s.lumens < 0.0) {
        return Err(OpticsError::Dark);
    }
    if !(order.cell.is_finite() && order.cell > 0.0) {
        return Err(OpticsError::Value("the distance of the places"));
    }
    if order.sheets.iter().any(|s| !s.is_sound()) {
        return Err(OpticsError::Value("a plane light is measured on"));
    }
    let in_part = (order.rays / parts).max(1);
    let mut shining = Vec::new();
    let far = 2.0 * scene.size();
    for (number, s) in sources.iter().enumerate().filter(|s| s.1.lumens > 0.0) {
        let light = s.spectrum.drawn();
        let light = light.ok_or(OpticsError::Value("the spectrum of a source"))?;
        // Each source gets rays by its light, at least a few.
        let rays = ((in_part as f64 * s.lumens / sent).round() as usize).max(8);
        let inside = match s.shape {
            super::Shape::Point { at, .. } => scene.body_at(at),
            super::Shape::Faces(_) | super::Shape::Into(_) => None,
        };
        shining.push(Shining {
            number,
            sender: Sender::new(s, far)?,
            watt: s.lumens / light.lumens / rays as f64,
            light,
            rays,
            inside,
        });
    }
    let axis = order.axis.try_normalize().unwrap_or(DVec3::Z);
    let flat = order.side - axis * order.side.dot(axis);
    let first_cell = std::iter::once(0).chain(order.sheets.iter().scan(0, |sum, s| {
        *sum += s.cells();
        Some(*sum)
    }));
    let own = Run {
        given: sources.len(),
        first_cell: first_cell.collect(),
        scene,
        order,
        sources: shining,
        grid: scene.grid(order.cell, order.most_cells),
        axis,
        side: (flat.try_normalize()).unwrap_or_else(|| axis.any_orthonormal_vector()),
    };
    let mut tallies = own.all_parts(0..parts, told)?;
    let most = (order.most_rays / in_part).max(parts);
    let mut unsure = own.unsure(&tallies, sent);
    while order.wanted > 0.0 && unsure > order.wanted && tallies.len() < most {
        let n = tallies.len();
        let needed = (n as f64 * (unsure / order.wanted).powi(2)).ceil() as usize;
        // The error itself is a guess: never more than twice as many at once.
        let next = needed.clamp(n + 1, 2 * n).min(most);
        tallies.extend(own.all_parts(n..next, told)?);
        unsure = own.unsure(&tallies, sent);
    }
    let rays = in_part * tallies.len();
    let mut lit = own.gathered(tallies, sent);
    (lit.rays, lit.unsure) = (rays, unsure);
    Ok(lit)
}

/// After so many rays it is asked whether to go on.
const ASKED: usize = 2000;

impl Run<'_> {
    fn all_parts(
        &self,
        parts: std::ops::Range<usize>,
        told: &(dyn Fn(f64) -> bool + Sync),
    ) -> Result<Vec<Tally>, OpticsError> {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
        let (next, done, go) = (
            AtomicUsize::new(parts.start),
            AtomicUsize::new(parts.start),
            AtomicBool::new(true),
        );
        let work = || {
            let mut own = Vec::new();
            while go.load(Relaxed) {
                let part = next.fetch_add(1, Relaxed);
                if part >= parts.end {
                    break;
                }
                let go_on = || {
                    if !told(done.load(Relaxed) as f64 / parts.end as f64) {
                        go.store(false, Relaxed);
                    }
                    go.load(Relaxed)
                };
                let Some(tally) = self.one_part(part, &go_on) else {
                    break;
                };
                own.push((part, tally));
                let ready = done.fetch_add(1, Relaxed) + 1;
                if !told(ready as f64 / parts.end as f64) {
                    go.store(false, Relaxed);
                }
            }
            own
        };
        #[cfg(not(target_arch = "wasm32"))]
        let mut all = {
            let there = kangal_limits::threads();
            // One is left for the window.
            let others = there.saturating_sub(2).min(parts.len() - 1);
            std::thread::scope(|scope| {
                let hands: Vec<_> = (0..others).map(|_| scope.spawn(work)).collect();
                let mut all = work();
                for h in hands {
                    all.extend(h.join().expect("a part of the run does not panic"));
                }
                all
            })
        };
        #[cfg(target_arch = "wasm32")]
        let mut all = work();
        if all.len() < parts.len() {
            return Err(OpticsError::Stopped);
        }
        // Sums in one order give the same last digits on every computer.
        all.sort_unstable_by_key(|(part, _)| *part);
        Ok(all.into_iter().map(|(_, t)| t).collect())
    }

    /// `None`: stopped on the way.
    fn one_part(&self, part: usize, go_on: &dyn Fn() -> bool) -> Option<Tally> {
        let faces = self.scene.face_count();
        let bodies = self.scene.body_count();
        let mut tally = Tally {
            leaves: 0.0,
            lost: 0.0,
            falls: vec![0.0; faces],
            colours: vec![Colouring::default(); faces],
            kept: vec![0.0; bodies],
            watts: vec![0.0; bodies],
            nodes: vec![0.0; self.grid.nodes.len()],
            angles: vec![[0.0; TURNS]; ANGLES],
            colour: Colouring::default(),
            ways: Vec::new(),
            thrown: vec![0.0; self.grid.nodes.len()],
            thrown_colours: vec![Colouring::default(); faces],
            cells: vec![0.0; self.first_cell[self.order.sheets.len()]],
            by_source: vec![0.0; self.given * self.order.sheets.len()],
        };
        let mut chance = Random::row(self.order.seed, part as u64);
        // The kept ways come from all sources alike, by their rays.
        let whole: usize = self.sources.iter().map(|s| s.rays).sum();
        for s in &self.sources {
            let ways = if part == 0 {
                (self.order.ways * s.rays).div_ceil(whole)
            } else {
                0
            };
            let start = chance.part();
            // Wavelengths spread more evenly than by chance alone: steps of the golden
            // section.
            let nm = |i: usize| (s.light).nm((start + i as f64 * 0.618_033_988_749_894_9).fract());
            // So many wavelengths are nearly, not quite, as bright as the spectrum: the
            // rays share what is missing, so that they carry all the light and no more.
            let drawn: f64 = (0..s.rays).map(|i| LUMENS * eye(nm(i))[1]).sum();
            let watt = match drawn > 0.0 {
                true => s.watt * s.light.lumens * s.rays as f64 / drawn,
                false => s.watt,
            };
            for i in 0..s.rays {
                if i % ASKED == ASKED - 1 && !go_on() {
                    return None;
                }
                let nm = nm(i);
                let (ray, weight) = s.sender.ray(&mut chance);
                if weight <= 0.0 {
                    continue;
                }
                let moving = Moving {
                    ray,
                    nm,
                    lumens: LUMENS * eye(nm)[1],
                    watt: watt * weight,
                    inside: s.inside,
                    source: s.number,
                };
                let mut way = (i < ways).then(|| Way {
                    points: vec![moving.ray.at],
                    nm,
                });
                self.follow(moving, &mut chance, &mut tally, way.as_mut());
                tally.ways.extend(way);
            }
        }
        Some(tally)
    }

    fn follow(
        &self,
        mut m: Moving,
        chance: &mut Random,
        tally: &mut Tally,
        mut way: Option<&mut Way>,
    ) {
        let start = m.watt;
        for _ in 0..MEETINGS {
            let want = m.inside.map_or(Want::Into, Want::Out);
            // From a hair behind: a lamp may lie on a face.
            let met = self.scene.meet(&m.ray, want, [-1e-6, f64::INFINITY]);
            let end = met.map_or(f64::INFINITY, |met| met.far);
            let throw = m.inside.and_then(|b| Some((b, self.scene.milk_of(b)?)));
            let throw = throw.map(|(b, milk)| (b, milk, milk.way(chance)));
            if let Some((body, milk, far)) = throw.filter(|t| met.is_some() && t.2 < end) {
                self.pass_sheets(&m, far, tally);
                self.go_through(body, &mut m, far, tally);
                m.ray = Ray::new(m.ray.to(far), milk.thrown(m.ray.along, chance));
                if let Some(w) = &mut way {
                    w.points.push(m.ray.at);
                }
                if !thinned(&mut m, start, chance) {
                    return;
                }
                continue;
            }
            self.pass_sheets(&m, end, tally);
            let Some(met) = met else {
                if m.inside.is_some() {
                    tally.lost += m.watt * m.lumens;
                } else {
                    self.left(&m, tally);
                    if let Some(w) = &mut way {
                        w.points.push(m.ray.to(0.35 * self.scene.size()));
                    }
                }
                return;
            };
            if let Some(w) = &mut way {
                w.points.push(met.at);
            }
            if let Some(body) = m.inside {
                self.go_through(body, &mut m, met.far, tally);
            }
            if !self.turn(&mut m, &met, chance, tally) {
                return;
            }
            if !thinned(&mut m, start, chance) {
                return;
            }
        }
        tally.lost += m.watt * m.lumens;
    }

    /// What `body` takes in on the way `far`.
    fn go_through(&self, body: usize, m: &mut Moving, far: f64, tally: &mut Tally) {
        let left = self.scene.left_after(body, far);
        self.keep(body, m, 1.0 - left, tally);
        m.watt *= left;
    }

    /// Counts the ray on the planes it goes through within `far`.
    fn pass_sheets(&self, m: &Moving, far: f64, tally: &mut Tally) {
        for (i, sheet) in self.order.sheets.iter().enumerate() {
            if let Some(cell) = sheet.crossed(&m.ray, far) {
                let light = m.watt * m.lumens;
                tally.cells[self.first_cell[i] + cell] += light;
                tally.by_source[m.source * self.order.sheets.len() + i] += light;
            }
        }
    }

    /// Light a body takes in: the part `part` of the ray.
    fn keep(&self, body: usize, m: &Moving, part: f64, tally: &mut Tally) {
        tally.kept[body] += m.watt * part * m.lumens;
        tally.watts[body] += m.watt * part;
    }

    /// What happens at a face; false when the ray ends there.
    fn turn(&self, m: &mut Moving, met: &Met, chance: &mut Random, tally: &mut Tally) -> bool {
        let (next, decides) = self.scene.behind(m.inside, &m.ray, met);
        if let Some(n) = &next {
            let light = m.watt * m.lumens;
            tally.falls[n.face] += light;
            tally.colours[n.face].add(eye(m.nm), m.watt);
            for (node, part) in self.grid.sharing(n.hit.triangle, n.hit.shares) {
                tally.nodes[node] += light * part;
            }
        }
        m.ray.at = met.at;
        let face = decides.body;
        match self.scene.finish(decides.face) {
            Finish::Opaque {
                reflects,
                mirror,
                rough,
            } => {
                let reflects = reflects * self.scene.tint(decides.face, m.nm);
                self.keep(face, m, 1.0 - reflects, tally);
                m.watt *= reflects;
                if reflects <= 0.0 {
                    return false;
                }
                let matt = m.watt * (1.0 - mirror);
                if matt > 0.0 {
                    let hit = decides.hit;
                    for (node, part) in self.grid.sharing(hit.triangle, hit.shares) {
                        tally.thrown[node] += matt * m.lumens * part;
                    }
                    tally.thrown_colours[decides.face].add(eye(m.nm), matt);
                }
                let towards = facing(met.normal, m.ray.along);
                m.ray.along = if chance.part() < mirror {
                    let exact = mirrored(m.ray.along, met.normal);
                    scattered(exact, towards, rough, chance)
                } else {
                    leaning(towards, chance.part().sqrt(), TAU * chance.part())
                };
                true
            }
            Finish::Clear { coating, rough } => {
                let behind = next.map(|n| n.body);
                let n1 = self.scene.index(m.inside, m.nm);
                let n2 = self.scene.index(behind, m.nm);
                let cos = m.ray.along.dot(met.normal);
                let shares = coating.shares(n1, n2, cos, m.nm);
                let draw = chance.part();
                let towards = facing(met.normal, m.ray.along);
                if draw < shares.reflected {
                    let exact = mirrored(m.ray.along, met.normal);
                    m.ray.along = scattered(exact, towards, rough, chance);
                    return true;
                }
                if draw >= shares.reflected + shares.passed {
                    self.keep(face, m, 1.0, tally);
                    return false;
                }
                let exact = refracted(m.ray.along, met.normal, n1, n2);
                // At the very edge of the critical angle: along the face.
                let exact = exact.unwrap_or_else(|| mirrored(m.ray.along, met.normal));
                let passes = exact.dot(towards) < 0.0;
                if passes {
                    m.inside = behind;
                }
                let side = if passes { -towards } else { towards };
                m.ray.along = scattered(exact, side, rough, chance);
                true
            }
        }
    }

    /// Counts a ray that meets nothing more.
    fn left(&self, m: &Moving, tally: &mut Tally) {
        let light = m.watt * m.lumens;
        tally.leaves += light;
        tally.colour.add(eye(m.nm), m.watt);
        let up = m.ray.along.dot(self.axis).clamp(-1.0, 1.0);
        let step = (up.acos() / PI * ANGLES as f64) as usize;
        let flat = [
            m.ray.along.dot(self.side),
            m.ray.along.dot(self.axis.cross(self.side)),
        ];
        let turn = flat[1].atan2(flat[0]) / TAU * TURNS as f64;
        let quarter = (turn.round() as i64).rem_euclid(TURNS as i64) as usize;
        tally.angles[step.min(ANGLES - 1)][quarter] += light;
    }

    /// The largest error of the light that leaves, that falls on a face or a
    /// plane, against its value, of all that are a tenth of the largest one.
    fn unsure(&self, tallies: &[Tally], sent: f64) -> f64 {
        let count = tallies.len() as f64;
        let counted = |of: &dyn Fn(&Tally) -> f64| {
            let value = tallies.iter().map(of).sum::<f64>() / count;
            let off = tallies.iter().map(|t| (of(t) - value).powi(2)).sum::<f64>();
            [value, (off / (count * (count - 1.0))).sqrt()]
        };
        let sheets = self.order.sheets.len();
        let on_sheet = |t: &Tally, i: usize| -> f64 {
            t.cells[self.first_cell[i]..self.first_cell[i + 1]]
                .iter()
                .sum()
        };
        let mut groups = vec![vec![counted(&|t| t.leaves)]];
        groups[0].push([sent, 0.0]);
        let faces = 0..self.scene.face_count();
        groups.push(faces.map(|i| counted(&|t| t.falls[i])).collect());
        groups.push((0..sheets).map(|i| counted(&|t| on_sheet(t, i))).collect());
        let worst = |all: &Vec<[f64; 2]>| {
            let most = all.iter().fold(0.0f64, |m, v| m.max(v[0]));
            let large = all.iter().filter(|v| v[0] > 0.1 * most);
            large.fold(0.0f64, |m, v| m.max(v[1] / v[0]))
        };
        groups.iter().map(worst).fold(0.0, kangal_field::larger)
    }

    fn gathered(self, tallies: Vec<Tally>, sent: f64) -> Lit {
        let count = tallies.len() as f64;
        // Each part sent all the light: the mean of the parts is the
        // result, and their scatter its error.
        let counted = |of: &dyn Fn(&Tally) -> f64| {
            let value = tallies.iter().map(of).sum::<f64>() / count;
            let off = tallies.iter().map(|t| (of(t) - value).powi(2));
            Counted {
                value,
                error: (off.sum::<f64>() / (count * (count - 1.0))).sqrt(),
            }
        };
        let faces = self.scene.face_count();
        let bodies = self.scene.body_count();
        let mut colours = vec![Colouring::default(); faces];
        let mut thrown_colours = colours.clone();
        let mut colour = Colouring::default();
        for t in &tallies {
            for (sum, c) in colours.iter_mut().zip(&t.colours) {
                sum.add(c.xyz, 1.0 / count);
            }
            for (sum, c) in thrown_colours.iter_mut().zip(&t.thrown_colours) {
                sum.add(c.xyz, 1.0 / count);
            }
            colour.add(t.colour.xyz, 1.0 / count);
        }
        let on_sheet = |(i, sheet): (usize, &Sheet)| {
            let cells = self.first_cell[i]..self.first_cell[i + 1];
            let mean = |k: usize| tallies.iter().map(|t| t.cells[k]).sum::<f64>() / count;
            let of = |s: usize| {
                let at = s * self.order.sheets.len() + i;
                tallies.iter().map(|t| t.by_source[at]).sum::<f64>() / count
            };
            OnSheet {
                lux: cells.clone().map(|k| mean(k) / sheet.area()).collect(),
                all: counted(&|t| t.cells[cells.clone()].iter().sum()),
                by_source: (0..self.given).map(of).collect(),
            }
        };
        let sheets = self.order.sheets.iter().enumerate().map(on_sheet).collect();
        let thrown = |i: usize| tallies.iter().map(|t| t.thrown[i]).sum::<f64>() / count;
        let thrown: Vec<f64> = (0..self.grid.nodes.len()).map(thrown).collect();
        // lm on mm² in lm/m².
        let area = |i: usize| self.grid.areas[i] * 1e-6;
        let places: Vec<Counted> = (0..self.grid.nodes.len())
            .map(|i| counted(&|t| t.nodes[i]))
            .collect();
        let lux = |v: f64, i: usize| if area(i) > 0.0 { v / area(i) } else { 0.0 };
        let angle = |i: usize| PI * i as f64 / ANGLES as f64;
        let round = |i: usize| TAU * (angle(i).cos() - angle(i + 1).cos());
        let mean = |i: usize| {
            let own = counted(&|t| t.angles[i].iter().sum());
            Counted {
                value: own.value / round(i),
                error: own.error / round(i),
            }
        };
        let around = |i: usize| {
            [0, 1, 2, 3].map(|k| {
                let own = counted(&|t| t.angles[i][k]).value;
                own * TURNS as f64 / round(i)
            })
        };
        let mut first_node = vec![0];
        for face in 0..faces {
            let end = self.grid.end_of(face);
            first_node.push(end);
        }
        Lit {
            thrown: thrown.iter().enumerate().map(|(i, v)| lux(*v, i)).collect(),
            thrown_colours,
            sheets,
            rays: 0,
            unsure: 0.0,
            sent,
            leaves: counted(&|t| t.leaves),
            lost: counted(&|t| t.lost),
            falls: (0..faces).map(|i| counted(&|t| t.falls[i])).collect(),
            colours,
            kept: (0..bodies).map(|i| counted(&|t| t.kept[i])).collect(),
            watts: (0..bodies)
                .map(|i| counted(&|t| t.watts[i]).value)
                .collect(),
            lux: (places.iter().enumerate())
                .map(|(i, p)| lux(p.value, i))
                .collect(),
            lux_error: (places.iter().enumerate())
                .map(|(i, p)| lux(p.error, i))
                .collect(),
            first_node,
            candela: (0..ANGLES).map(mean).collect(),
            candela_around: (0..ANGLES).map(around).collect(),
            colour,
            ways: tallies.iter().flat_map(|t| t.ways.clone()).collect(),
            grid: self.grid,
        }
    }
}

/// Few rays carry on for many weak ones; false when this one ends.
fn thinned(m: &mut Moving, start: f64, chance: &mut Random) -> bool {
    if m.watt >= WEAK * start {
        return true;
    }
    // One in ten goes on with the light of all ten.
    m.watt *= 10.0;
    chance.part() >= 0.9
}

/// `normal` on the side `along` comes from.
pub(super) fn facing(normal: DVec3, along: DVec3) -> DVec3 {
    if along.dot(normal) > 0.0 {
        -normal
    } else {
        normal
    }
}

/// `exact` turned by chance about the angle `rough`, staying on the side
/// `side` of the face.
pub(super) fn scattered(exact: DVec3, side: DVec3, rough: f64, chance: &mut Random) -> DVec3 {
    if rough <= 0.0 {
        return exact;
    }
    let (u, v) = exact.any_orthonormal_pair();
    for _ in 0..16 {
        let turned = exact + (u * chance.normal() + v * chance.normal()) * rough;
        if turned.dot(side) > 0.0 {
            return turned.normalize();
        }
    }
    exact
}
