// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands on faces and lines of a Forming study, as the presses the engine
//! takes: the blank, the tools of each press, beads and cuts.

use super::place::{outline, picked_of, refused, thickness, Frame, Net, Picked};
use super::{usual_size, SAG};
use crate::analysis::{Item, Load, Settings, FORMING};
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_forming::{Bead, Blank, Course, Cut, Mirror, Role, Stage, Tool};
use std::collections::BTreeSet;

/// Places in `FORMING.loads`.
const BLANK: usize = 0;
const PUNCH: usize = 1;
const DIE: usize = 2;
const HOLDER: usize = 3;
const MIRROR: usize = 4;
const BEAD: usize = 5;
const CUT: usize = 6;

/// The blank and its presses in their common frame.
pub(super) struct Setup {
    pub frame: Frame,
    pub body: usize,
    pub blank: Blank,
    /// What a round bead holds is not worked out yet.
    pub course: Course,
}

type Told<'a> = (&'a Item<Load>, Settings);

/// The items of one kind with what they ask for.
fn told<'a>(job: &'a Job, kind: usize) -> Vec<Told<'a>> {
    let id = FORMING.loads[kind].id;
    let own = job.study.loads.iter().filter_map(|item| match &item.what {
        Load::Form(f) if f.of.id == id => Some((item, f.settings)),
        _ => None,
    });
    own.collect()
}

/// Those of one press. As one tool they have to say the same.
fn of_press<'a>(all: &[Told<'a>], press: usize) -> Result<Vec<Told<'a>>, AnalysisError> {
    let own = all.iter().filter(|t| t.1.count("stage") == press);
    let own: Vec<Told> = own.copied().collect();
    let differs = own.windows(2).find(|w| w[0].1 != w[1].1);
    match differs {
        Some(w) => Err(refused(format!(
            "{} and {} are one tool of press {press}, but are set in two ways",
            w[0].0.name, w[1].0.name
        ))),
        None => Ok(own),
    }
}

fn faces_of(job: &Job, bodies: &[BodyOf], items: &[Told]) -> Vec<Picked> {
    picked_of(job, bodies, items.iter().map(|t| t.0))
}

/// How many presses there are, numbered from 1 without a gap.
fn presses(all: [&[Told]; 5]) -> Result<usize, AnalysisError> {
    let stages = all[0].iter().map(|t| t.1.count("stage"));
    let stages: BTreeSet<usize> = stages.collect();
    let count = stages.len();
    if stages.last().is_some_and(|last| *last != count) {
        return Err(refused(
            "the presses are numbered 1, 2, 3 and so on, and each has its Punch",
        ));
    }
    let mut others = all[1..].iter().flat_map(|k| k.iter());
    match others.find(|t| t.1.count("stage") > count) {
        Some(t) => Err(refused(format!(
            "{} belongs to press {}, which has no Punch",
            t.0.name,
            t.1.count("stage")
        ))),
        None => Ok(count),
    }
}

struct Around<'a, 'j, 'b> {
    job: &'a Job<'j>,
    bodies: &'a [BodyOf<'b>],
    frame: Frame,
    /// Side of a triangle and how far it may leave a face.
    fine: [f64; 2],
    stopped: fn() -> bool,
}

impl Around<'_, '_, '_> {
    fn within(&self, net: &Net) -> Vec<[f64; 3]> {
        net.points.iter().map(|p| self.frame.within(*p)).collect()
    }

    fn net(&self, faces: &[Picked]) -> Result<Net, AnalysisError> {
        Net::of(self.bodies, faces, self.fine, self.stopped)
    }

    fn tool(&self, role: Role, items: &[Told]) -> Result<Option<Tool>, AnalysisError> {
        let faces = faces_of(self.job, self.bodies, items);
        if faces.is_empty() {
            return Ok(None);
        }
        let s = &items[0].1;
        let net = self.net(&faces)?;
        Ok(Some(Tool {
            role,
            points: self.within(&net),
            triangles: net.triangles,
            friction: s.is_on("rubs").then(|| s.get("friction")),
        }))
    }

    /// The line of a bead or a cut over the plane of the blank.
    fn line(&self, (item, s): &Told) -> Result<Vec<[f64; 2]>, AnalysisError> {
        let line: Vec<_> = match s.chosen("line") {
            "points" => {
                let own = item.rows.iter();
                let own = own.map(|r| self.frame.within(DVec3::new(r[0], r[1], r[2])));
                own.collect()
            }
            _ => {
                let faces = picked_of(self.job, self.bodies, [*item]);
                let net = self.net(&faces)?;
                let at = self.within(&net);
                let ring = outline(&net, &at)
                    .map_err(|why| refused(format!("{}: {why}, or type the points", item.name)))?;
                ring.into_iter().map(|n| at[n as usize]).collect()
            }
        };
        if line.is_empty() {
            return Err(refused(format!("{} has no points yet", item.name)));
        }
        Ok(line.iter().map(|p| [p[0], p[1]]).collect())
    }

    fn bead(&self, own: &Told) -> Result<Bead, AnalysisError> {
        let s = &own.1;
        let round = s.chosen("holds") == "round";
        Ok(Bead {
            line: self.line(own)?,
            closed: s.chosen("line") == "outline" || s.is_on("closed"),
            hold: if round { 0.0 } else { s.get("hold") },
            lift: s.get("lift"),
            radius: round.then(|| s.get("radius")),
        })
    }

    fn cut(&self, own: &Told) -> Result<Cut, AnalysisError> {
        Ok(Cut {
            line: self.line(own)?,
            inside_stays: own.1.chosen("stays") == "inside",
        })
    }
}

/// `[depth, force]` of the holder of a press.
fn holds(items: &[Told], study: &Settings) -> Result<Vec<[f64; 2]>, AnalysisError> {
    let Some((item, s)) = items.first() else {
        return Ok(vec![[0.0, 0.0]]);
    };
    Ok(match s.chosen("holds") {
        "own" => vec![[0.0, s.get("force")]],
        "table" if item.rows.is_empty() => {
            return Err(refused(format!("{} has no table of forces yet", item.name)))
        }
        "table" => item.rows.iter().map(|r| [r[0], r[1]]).collect(),
        _ => vec![[0.0, study.get("holder")]],
    })
}

/// The flat side that was picked, seen as it is drawn.
struct Flat {
    body: usize,
    normal: DVec3,
    middle: DVec3,
    area: f64,
    thick: f64,
}

fn flat(bodies: &[BodyOf], blank: &[Picked]) -> Result<Flat, AnalysisError> {
    let [own] = blank else {
        return Err(refused(
            "pick one flat side of the sheet as the Blank, on one body",
        ));
    };
    let body = &bodies[own.body];
    let coarse = Net::drawn(body, &own.faces);
    let (area, facing) = (coarse.area(), coarse.facing());
    if facing.length() < (1.0 - 1e-6) * area {
        return Err(refused(
            "the blank has to be flat: pick one side of a flat sheet",
        ));
    }
    let normal = facing.normalize();
    let thick = thickness(body, normal);
    if thick <= 0.0 || thick * thick > area {
        return Err(refused("the blank is no sheet: it is thicker than wide"));
    }
    Ok(Flat {
        body: own.body,
        normal,
        middle: coarse.middle() - 0.5 * thick * normal,
        area,
        thick,
    })
}

/// Which way a punch goes along `normal`: 1 or -1.
fn ahead(net: &Net, normal: DVec3) -> Result<f64, AnalysisError> {
    let ahead = net.facing().dot(normal);
    match ahead.abs() < 1e-3 * net.area() {
        true => Err(refused(
            "the faces of the punch look sideways only: pick its end too",
        )),
        false => Ok(ahead.signum()),
    }
}

pub(super) fn set_up(
    job: &Job,
    bodies: &[BodyOf],
    s: &Settings,
    stopped: fn() -> bool,
) -> Result<Setup, AnalysisError> {
    let blank = faces_of(job, bodies, &told(job, BLANK));
    let sheet = flat(bodies, &blank)?;
    let [punches, dies, holders, beads, cuts] =
        [PUNCH, DIE, HOLDER, BEAD, CUT].map(|k| told(job, k));
    if faces_of(job, bodies, &punches).is_empty() || faces_of(job, bodies, &dies).is_empty() {
        return Err(refused(
            "forming needs a punch and a die: pick the faces of both that touch the sheet",
        ));
    }
    let tools = [&punches, &dies, &holders].map(|t| faces_of(job, bodies, t));
    if tools.iter().flatten().any(|p| p.body == sheet.body) {
        return Err(refused("the blank cannot be one of its own tools"));
    }
    let count = presses([&punches, &dies, &holders, &beads, &cuts])?;

    let given = s.get("size");
    let size = match given > 0.0 {
        true => given,
        false => usual_size(sheet.area),
    };
    let fine = [size, SAG * sheet.thick];
    // The first punch says which way is forward.
    let first = faces_of(job, bodies, &of_press(&punches, 1)?);
    let forward = ahead(&Net::of(bodies, &first, fine, stopped)?, sheet.normal)?;
    let frame = Frame::new(sheet.middle, forward * sheet.normal, s.get("rolled"));
    let around = Around {
        job,
        bodies,
        frame,
        fine,
        stopped,
    };

    let net = Net::of(bodies, &blank, [size, size], stopped)?;
    let net = if forward < 0.0 { net.turned() } else { net };
    let mirror = faces_of(job, bodies, &told(job, MIRROR));
    let mirrors = (mirror.iter())
        .flat_map(|p| p.faces.iter().map(|f| (p.body, *f)))
        .map(|(on, face)| match on == sheet.body {
            true => line(&bodies[on], face, &frame),
            false => Err(no_line()),
        });
    let blank = Blank {
        points: (around.within(&net).iter()).map(|p| [p[0], p[1]]).collect(),
        triangles: net.triangles,
        thickness: sheet.thick,
        mirrors: mirrors.collect::<Result<_, _>>()?,
    };

    let mut stages = Vec::with_capacity(count);
    for n in 1..=count {
        let punch = of_press(&punches, n)?;
        let own = &punch[0].1;
        let holder = of_press(&holders, n)?;
        let missing = |what: &str| refused(format!("press {n} has no {what}"));
        let on_punch = around.tool(Role::Punch, &punch)?;
        let on_punch = on_punch.ok_or_else(|| missing("Punch"))?;
        let die = around.tool(Role::Die, &of_press(&dies, n)?)?;
        let die = die.ok_or_else(|| missing("Die"))?;
        let mut tools = vec![die, on_punch];
        tools.extend(around.tool(Role::Holder, &holder)?);
        let way = ahead(
            &around.net(&faces_of(job, bodies, &punch))?,
            forward * sheet.normal,
        )?;
        let stroke = match own.get("stroke") {
            v if v > 0.0 => v,
            _ => s.get("stroke"),
        };
        let of = |t: &&Told| t.1.count("stage") == n;
        let mut stage = Stage::new(tools, stroke, 0.0);
        stage.back = way < 0.0;
        stage.holder = holds(&holder, s)?;
        // The first one gets the sheet as it came.
        stage.let_go = n > 1 && own.is_on("let_go");
        stage.beads = (beads.iter().filter(of))
            .map(|b| around.bead(b))
            .collect::<Result<_, _>>()?;
        stage.cuts = (cuts.iter().filter(of))
            .map(|c| around.cut(c))
            .collect::<Result<_, _>>()?;
        stages.push(stage);
    }
    Ok(Setup {
        frame,
        body: sheet.body,
        blank,
        course: Course {
            stages,
            sinks: match s.chosen("sinks") {
                "with" => Some(true),
                "against" => Some(false),
                _ => None,
            },
        },
    })
}

fn no_line() -> AnalysisError {
    refused("Blank Symmetry takes flat faces of the rim of the blank, square to the sheet")
}

/// The line of a symmetry face in the plane of the blank.
fn line(blank: &BodyOf, face: usize, frame: &Frame) -> Result<Mirror, AnalysisError> {
    let net = Net::drawn(blank, &[face].into());
    let facing = net.facing();
    let normal = facing.try_normalize().ok_or_else(no_line)?;
    let own = frame.axes.map(|a| a.dot(normal));
    if facing.length() < (1.0 - 1e-6) * net.area() || own[2].abs() > 1e-6 {
        return Err(no_line());
    }
    let at = frame.within(net.middle());
    let size = own[0].hypot(own[1]);
    Ok(Mirror {
        point: [at[0], at[1]],
        normal: [own[0] / size, own[1] / size],
    })
}
