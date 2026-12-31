// SPDX-License-Identifier: AGPL-3.0-or-later
//! One mesh after another until one succeeds. A mesh fails at a place of the
//! part, nearly always where walls are thin against the elements; so the
//! next one has finer elements there and only there. After that small details
//! are left out, and the whole part finer comes last: it costs most. Where a
//! mesh is wanted in any case, a rough one follows ([`crate::last`]).
//!
//! All tries after the first share one limit ([`Work`]), so a part that
//! cannot be meshed says so instead of trying on for minutes.
//!
//! Design: `docs/design/mesher-robustness.md`, "Other ways".

use crate::controls::SizePoint;
use crate::failure::FailedIn;
use crate::last;
use crate::mesher::attempt;
use crate::work::Work;
use crate::{Failure, MeshError, MeshOptions, VolumeMesh};
use glam::DVec3;
use kangal_geom::brep::{BodyKind, Solid};

/// Tries with finer elements where the one before failed.
const LOCAL: usize = 8;
/// The size at a failure becomes this part of what it was.
const FINER: f64 = 0.4;
/// The finer size is held within this many elements of the size before.
const AROUND: f64 = 1.5;
/// It stays above this part of the size asked for.
const FINEST: f64 = 1.0 / 128.0;

/// A way to a mesh of the whole part, when those before it failed.
struct Way {
    /// On every size. A surface that cannot be brought into the tetrahedra
    /// at one size usually can at a finer one, where neighbouring faces are
    /// farther apart compared with the elements.
    factor: f64,
    /// Details smaller than this part of the element size are left out: many
    /// failures are there.
    small: f64,
}

/// Cheap ones first: a much finer mesh takes minutes.
const WAYS: [Way; 6] = [
    Way::new(1.0, 0.02),
    Way::new(1.0, 0.08),
    Way::new(0.8, 0.0),
    Way::new(0.8, 0.08),
    Way::new(0.8, 0.2),
    Way::new(0.5, 0.0),
];

impl Way {
    const fn new(factor: f64, small: f64) -> Way {
        Way { factor, small }
    }

    fn words(&self) -> String {
        let size = match self.factor {
            1.0 => String::new(),
            f => format!(" with {f} of the sizes asked for"),
        };
        let small = match self.small {
            0.0 => String::new(),
            s => format!(" without details smaller than {s} of an element"),
        };
        format!("meshed{size}{small}")
    }
}

/// What to do after a try.
enum Next {
    Done(Box<VolumeMesh>),
    /// Another way may do; the error is kept if it is the first.
    Again(MeshError),
}

struct Tries<'a> {
    solid: &'a Solid,
    /// The first failure: the one reported.
    first: Option<MeshError>,
    made: usize,
}

/// Refuses what no way meshes.
pub(crate) fn check(solid: &Solid, opts: &MeshOptions) -> Result<(), MeshError> {
    if !(opts.size > 0.0 && opts.size.is_finite()) {
        return Err(MeshError::BadInput("size must be positive".into()));
    }
    if solid.kind() != Some(BodyKind::Solid) {
        return Err(MeshError::BadInput("the body is not a solid".into()));
    }
    Ok(())
}

pub(crate) fn run(solid: &Solid, opts: &MeshOptions) -> Result<VolumeMesh, MeshError> {
    let mut opts = opts.clone();
    opts.work = Work::new(opts.tell);
    let mut mesh = one_after_another(solid, &opts)?;
    mesh.stats.seconds = opts.work.seconds();
    Ok(mesh)
}

fn one_after_another(solid: &Solid, opts: &MeshOptions) -> Result<VolumeMesh, MeshError> {
    let mut tries = Tries {
        solid,
        first: None,
        made: 0,
    };
    let asked = || opts.stop.is_some_and(|stop| stop());
    let failed = match tries.all(opts) {
        // Not the user: the limit of the tries.
        Err(MeshError::Stopped) if opts.work.spent() && !asked() => tries.failed(true),
        Err(e @ (MeshError::Surface(_) | MeshError::Recovery(_) | MeshError::At(_))) => e,
        r => return r,
    };
    // Without its layers the mesh was there: a rough one is no help.
    let layers = (failed.failure()).is_some_and(|f| f.stage == FailedIn::Layers);
    match &opts.in_any_case {
        Some(how) if !layers => match last::run(solid, opts, how, &failed) {
            Err(MeshError::TooManyNodes(_)) => Err(failed),
            r => r,
        },
        _ => Err(failed),
    }
}

impl Tries<'_> {
    fn all(&mut self, opts: &MeshOptions) -> Result<VolumeMesh, MeshError> {
        let mut last = match self.once(opts, 0.0, "")? {
            Next::Done(mesh) => return Ok(*mesh),
            Next::Again(e) => e,
        };
        // Finer where it failed.
        let mut finer_there = opts.clone();
        for n in 1..=LOCAL {
            let point = last.failure().and_then(|f| finer_at(f, opts.size));
            let Some(point) = point else { break };
            finer_there.points.push(point);
            let places = if n == 1 { "one place" } else { "some places" };
            let words = format!("meshed with finer elements at {places}");
            last = match self.once(&finer_there, 0.0, &words)? {
                Next::Done(mesh) => return Ok(*mesh),
                Next::Again(e) => e,
            };
        }
        for way in WAYS {
            // Details are left out by the length asked for, or not at all.
            if way.small > 0.0 && opts.leave_out.is_some() {
                continue;
            }
            let opts = finer(opts, way.factor);
            if let Next::Done(mesh) = self.once(&opts, way.small, &way.words())? {
                return Ok(*mesh);
            }
        }
        Err(self.failed(false))
    }

    /// One try. An error is one that no other try can help.
    fn once(&mut self, opts: &MeshOptions, small: f64, words: &str) -> Result<Next, MeshError> {
        opts.work.try_begins(self.made);
        self.made += 1;
        match alike_or_not(self.solid, opts, small) {
            Ok(mut mesh) => {
                if let Some(why) = &self.first {
                    let note = format!("{words}: {why}");
                    mesh.stats.notes.insert(0, note);
                }
                Ok(Next::Done(Box::new(mesh)))
            }
            Err(e @ (MeshError::BadInput(_) | MeshError::Stopped)) => Err(e),
            // The mesh itself was made: another one is no help.
            Err(e) if e.failure().is_some_and(|f| f.stage == FailedIn::Layers) => Err(e),
            // Of the sizes asked for: all others have more still.
            Err(e @ MeshError::TooManyNodes(_)) if self.made == 1 => Err(e),
            Err(e) => {
                self.first.get_or_insert(e.clone());
                Ok(Next::Again(e))
            }
        }
    }

    /// The first failure, with what was tried after it.
    fn failed(&mut self, limit: bool) -> MeshError {
        let others = self.made.saturating_sub(1);
        let mut tried = match others {
            0 => String::new(),
            1 => "; another way was tried".into(),
            n => format!("; {n} other ways were tried"),
        };
        if limit {
            tried += " until the limit of all tries";
        }
        match self.first.take() {
            Some(MeshError::At(mut f)) => {
                f.tried = tried;
                MeshError::At(f)
            }
            Some(MeshError::Surface(s)) => MeshError::Surface(s + &tried),
            Some(MeshError::Recovery(s)) => MeshError::Recovery(s + &tried),
            Some(e) => e,
            None => MeshError::Surface("no attempt was made".into()),
        }
    }
}

/// The finer size around a failure; `None` where it is fine enough already:
/// then the size is not what is wrong.
fn finer_at(f: &Failure, asked: f64) -> Option<SizePoint> {
    let size = f.size * FINER;
    let at = DVec3::from(f.point);
    (at.is_finite() && size > FINEST * asked).then_some(SizePoint {
        at,
        radius: AROUND * f.size,
        size,
    })
}

/// All sizes times `factor`.
fn finer(opts: &MeshOptions, factor: f64) -> MeshOptions {
    let mut o = opts.clone();
    o.size *= factor;
    o.min_size = o.min_size.map(|h| h * factor);
    o.sag = o.sag.map(|h| h * factor);
    o.leave_out = o.leave_out.map(|h| h * factor);
    o.max_size = o.max_size.map(|h| h * factor);
    // Where a surface bends, this is what decides the size.
    o.max_turn *= factor;
    o.per_circle = o.per_circle.map(|n| (f64::from(n) / factor).ceil() as u32);
    // A division count stays: it was asked for as a number.
    let faces = o.local_sizes.iter_mut().map(|c| &mut c.1);
    let edges = o.edge_sizes.iter_mut().map(|c| &mut c.1);
    let vertices = o.vertex_sizes.iter_mut().map(|c| &mut c.1);
    let regions = o.influences.iter_mut().map(|c| &mut c.size);
    let bodies = o.bodies.iter_mut().map(|c| &mut c.size);
    let points = o.points.iter_mut().map(|c| &mut c.size);
    for h in faces
        .chain(edges)
        .chain(vertices)
        .chain(regions)
        .chain(bodies)
        .chain(points)
    {
        *h *= factor;
    }
    o
}

/// [`attempt`], and when it fails with two sides kept alike, once more without
/// that: a mesh with unlike sides is worth more than none.
fn alike_or_not(solid: &Solid, opts: &MeshOptions, small: f64) -> Result<VolumeMesh, MeshError> {
    let first = attempt(solid, opts, small);
    let Err(why @ (MeshError::Surface(_) | MeshError::Recovery(_) | MeshError::At(_))) = &first
    else {
        return first;
    };
    if opts.turned.is_none() {
        return first;
    }
    let apart = MeshOptions {
        turned: None,
        ..opts.clone()
    };
    let mut out = attempt(solid, &apart, small)?;
    let note = format!("the two sides are not meshed alike: that failed with: {why}");
    out.stats.notes.push(note);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(size: f64) -> Failure {
        Failure {
            stage: FailedIn::Recovery,
            reason: "a piece shrank".into(),
            faces: Vec::new(),
            edges: Vec::new(),
            names: Vec::new(),
            point: [1.0, 2.0, 3.0],
            size,
            tried: String::new(),
        }
    }

    #[test]
    fn a_failure_asks_for_finer_elements_there_until_they_are_fine_enough() {
        let p = finer_at(&failure(20.0), 20.0).unwrap();
        assert_eq!(p.at, DVec3::new(1.0, 2.0, 3.0));
        assert!(p.size < 10.0 && p.radius > 20.0, "{p:?}");
        // Again and again at one place: it ends.
        let mut size = 20.0;
        let mut times = 0;
        while let Some(p) = finer_at(&failure(size), 20.0) {
            (size, times) = (p.size, times + 1);
        }
        assert!((3..LOCAL).contains(&times), "{times}");
    }
}
