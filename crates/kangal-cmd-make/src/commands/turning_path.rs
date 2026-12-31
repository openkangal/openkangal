// SPDX-License-Identifier: AGPL-3.0-or-later
//! A round part as it stands in the chuck, and the ways a tool goes along it
//! (docs/design/turning-paths.md).

use crate::build::{support_plane, Shape};
use crate::command::Cx;
use crate::naming::FaceName;
use crate::sketch::Support;
use glam::DVec3;
use kangal_kernel::tess_within::tessellate_within;
use kangal_make::machining::turning::turned;
use kangal_make::part::Part;
use kangal_paths::lathe::bar::{worst, Bar, Fault};
use kangal_paths::lathe::groove::{grooves, into};
use kangal_paths::lathe::insert::Insert;
use kangal_paths::lathe::outline::Outline;
use kangal_paths::lathe::passes::Turning;
use kangal_paths::lathe::thread::Thread;
use kangal_paths::lathe::Step;

const SAG: f64 = 0.01;
const TRIANGLES: usize = 200_000;
/// So far a tool may be in the part besides what is asked, mm.
const SLACK: f64 = 0.02;
/// What an insert left counts as a groove from here on, mm.
const LEAST: f64 = 0.05;

pub struct InChuck {
    shape: Shape,
    /// From its front, which is at 0.
    pub part: Outline,
    sag: f64,
}

impl InChuck {
    /// The body of `face`, a flat one across the axis: the front.
    pub fn new(cx: &Cx, face: &FaceName) -> Result<InChuck, &'static str> {
        let plane = support_plane(&cx.doc, &cx.build, &Support::Face(*face))
            .map_err(|_| "err_outline_not_flat")?;
        let shape = cx.build.shape(face.feature).ok_or("err_outline_none")?;
        let part = Part::new(&shape.solid, &shape.mesh, &shape.index).ok_or("err_make_no_solid")?;
        let round = turned(&part).ok_or("err_trn_round")?;
        let z = plane.normal().normalize_or_zero();
        if round.axis.cross(z).length() > 1e-6 {
            return Err("err_trn_face");
        }
        let (x, y) = z.any_orthonormal_pair();
        let place = |p: DVec3| {
            let d = p - round.origin;
            DVec3::new(d.dot(x), d.dot(y), (p - plane.origin).dot(z))
        };
        let near = tessellate_within(&shape.solid, SAG, TRIANGLES);
        let outline = Outline::of(near.mesh.tris.iter().map(|t| t.p.map(place)));
        if outline.points.is_empty() {
            return Err("err_trn_round");
        }
        if outline.front() > 1e-4 {
            return Err("err_trn_face");
        }
        Ok(InChuck {
            shape: shape.clone(),
            part: outline,
            sag: near.sag,
        })
    }

    /// Still the shape there is?
    pub fn is_of(&self, cx: &Cx, face: &FaceName) -> bool {
        let now = cx.build.shape(face.feature);
        now.is_some_and(|s| Shape::ptr_eq(s, &self.shape))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Front,
    Rough,
    Finish,
    Groove,
    Thread,
    Off,
}

#[derive(Clone, Copy, Debug)]
pub struct Asked {
    pub kind: Kind,
    pub insert: Insert,
    /// Width of a straight tool.
    pub wide: f64,
    pub turning: Turning,
    /// Past the back of the part.
    pub past: f64,
    /// Its radius is that of the part.
    pub thread: Thread,
}

pub enum Wrong {
    In(Fault),
    /// A rapid move through metal.
    Fast(Fault),
}

pub struct Path {
    pub steps: Vec<Step>,
    /// mm3, where the raw bar is known.
    pub removed: Option<f64>,
    /// Grooves, and the most that stays in them.
    pub grooves: Option<(usize, f64)>,
    /// The most an insert leaves because it does not get there, mm.
    pub left: Option<f64>,
    pub wrong: Option<Wrong>,
}

impl Asked {
    /// The part with the bar behind it, as far as a tool goes there.
    fn with_bar(&self, on: &InChuck) -> Outline {
        let mut points = on.part.points.clone();
        if let Some(mut last) = points.last().copied() {
            last.x -= self.past + 2.0 * self.insert.nose + 2.0;
            points.push(last);
        }
        Outline::new(points)
    }

    /// The thread on the cylinder that is there.
    pub fn thread_on(&self, on: &InChuck) -> Result<Thread, &'static str> {
        let (from, to) = (self.thread.from, self.thread.to);
        if from > on.part.front() + 1e-9 || to < on.part.back() - 1e-9 || from <= to {
            return Err("err_trn_ends");
        }
        let radius = on.part.most(to, from);
        // A chamfer at the front may be there.
        let at = |k: usize| to + (from - to) * k as f64 / 20.0;
        let same = |z: f64| on.part.radius(z).is_some_and(|r| r > radius - 0.02);
        if !(1..=15).map(at).all(same) {
            return Err("err_trn_cylinder");
        }
        let thread = Thread {
            radius,
            ..self.thread
        };
        match thread.has_room(&on.part) {
            true => Ok(thread),
            false => Err("err_trn_room"),
        }
    }

    pub fn path(&self, on: &InChuck) -> Result<Path, &'static str> {
        let t = Turning {
            to: on.part.back() - self.past,
            ..self.turning
        };
        if t.bar < on.part.largest() - SLACK {
            return Err("err_trn_bar");
        }
        let whole = self.with_bar(on);
        let can = self.insert.reaches(&whole);
        let mut found = None;
        let steps = match self.kind {
            Kind::Front => t.face(&can, &self.insert),
            Kind::Rough => t.rough(&can, &self.insert),
            Kind::Finish => Turning { left: 0.0, ..t }.along(&can, &self.insert),
            Kind::Groove => {
                let own = grooves(&on.part, &can, self.wide, LEAST, &t);
                if own.count == 0 {
                    return Err("err_trn_no_groove");
                }
                found = Some((own.count, own.stays));
                own.steps
            }
            Kind::Thread => self.thread_on(on)?.steps(t.clear),
            Kind::Off => t.off(on.part.back(), self.wide),
        };
        if steps.is_empty() {
            return Err("err_tpa_number");
        }
        let (mut removed, mut crash) = (None, None);
        if matches!(self.kind, Kind::Front | Kind::Rough) {
            let front = on.part.front() + t.before.max(t.left);
            let cell = ((front - t.to) / 2000.0).max(0.05);
            let mut bar = Bar::new(t.bar, front, t.to, cell);
            crash = bar.run(&steps, &self.insert);
            removed = Some(bar.removed());
        }
        let wrong = self.into_part(on, &steps).map(Wrong::In);
        let left = matches!(self.kind, Kind::Rough | Kind::Finish).then(|| {
            let ends = on.part.points.windows(2).filter(|p| p[0].x > p[1].x);
            let places = ends.flat_map(|p| [1e-3, 0.5, 0.999].map(|k| p[0].lerp(p[1], k)));
            let more = places.map(|p| can.radius(p.x).unwrap_or(0.0) - p.y);
            more.fold(0.0, f64::max)
        });
        Ok(Path {
            steps,
            removed,
            grooves: found,
            left,
            wrong: wrong.or(crash.map(Wrong::Fast)),
        })
    }

    /// Where the tool is deepest in the part along `steps`; asked again of the
    /// program that was read back.
    pub fn into_part(&self, on: &InChuck, steps: &[Step]) -> Option<Fault> {
        let within = on.sag + self.turning.sag + SLACK;
        match self.kind {
            Kind::Front | Kind::Rough | Kind::Finish => {
                worst(steps, &self.with_bar(on), &self.insert, within)
            }
            Kind::Groove | Kind::Off => into(steps, &on.part, self.wide, within),
            // The cut is meant to be in the part: it is asked for its depth.
            Kind::Thread => {
                let thread = self.thread_on(on).ok()?;
                let root = thread.radius - kangal_paths::lathe::thread::depth(thread.pitch);
                let ends = steps.iter().map(Step::end);
                let low = ends.min_by(|a, b| a.y.total_cmp(&b.y))?;
                let deep = root - low.y;
                (deep > within).then_some(Fault { at: low, deep })
            }
        }
    }
}
