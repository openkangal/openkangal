// SPDX-License-Identifier: AGPL-3.0-or-later
//! The space a study of sound is about: what the bodies enclose, or the
//! bodies themselves, as one solid of the fluid with its mesh. The faces the
//! user picks are those of the bodies; [`Enclosed::on`] finds them again.

use crate::analysis::{Item, Load, LoadForm, Settings};
use crate::analysis_state::face_of;
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::sound::sides_on;
use kangal_analysis::{estimate, mesh, AnalysisError, MeshSpec, Meshed, Watch};
use kangal_kernel::boolean::{subtract, unite, BooleanResult, FaceOrigin, Operand};
use kangal_kernel::brep::{FaceId, Solid};
use kangal_kernel::geom::Frame;
use kangal_kernel::inner_space::{inner_space, InnerSpaceError, SpaceFace};
use kangal_kernel::primitive::make_box;

/// A face of one of the bodies: the number of the body, and the face.
pub(super) type Picked = (usize, FaceId);

/// More elements than this are not made unless the user gives their size: the
/// equations of a space fill much memory.
const ENOUGH: usize = 60_000;

/// A load of a study of sound: what it is called, its settings and its faces.
pub(super) struct Placed {
    pub(super) name: String,
    pub(super) settings: Settings,
    pub(super) faces: Vec<Picked>,
}

impl Placed {
    /// The place its settings x, y and z say, mm.
    pub(super) fn place(&self) -> [f64; 3] {
        ["x", "y", "z"].map(|id| self.settings.get(id))
    }
}

/// The loads of `form`.
pub(super) fn placed(job: &Job, bodies: &[BodyOf], form: &LoadForm) -> Vec<Placed> {
    let of = |l: &Item<Load>| {
        let Load::Form(own) = l.what else { return None };
        if own.of.id != form.id {
            return None;
        }
        let on = job.a.with_groups(&l.supports, &l.groups);
        let mut faces: Vec<Picked> = Vec::new();
        for s in on.iter().filter(|s| s.edge.is_none()) {
            let find = |(b, body): (usize, &BodyOf)| Some((b, face_of(body.solid, s)?));
            faces.extend(bodies.iter().enumerate().find_map(find));
        }
        faces.sort_unstable();
        faces.dedup();
        Some(Placed {
            name: l.name.clone(),
            settings: own.settings,
            faces,
        })
    };
    job.study.loads.iter().filter_map(of).collect()
}

/// The faces of all of them.
pub(super) fn faces_of<'p>(all: impl IntoIterator<Item = &'p Placed>) -> Vec<Picked> {
    let each = all.into_iter().map(|p| p.faces.iter().copied());
    each.flatten().collect()
}

/// The space as a solid.
pub(in crate::forms) struct Enclosed {
    pub(in crate::forms) solid: Solid,
    /// For each of its faces the faces of the bodies it lies on or closes;
    /// none for the surface of a liquid.
    from: Vec<Vec<Picked>>,
    /// Does it lie on them, and not close a hole?
    is_wall: Vec<bool>,
}

impl Enclosed {
    /// `holes`: the faces whose holes lead into the space; when the bodies are
    /// the space themselves, its ends.
    pub(super) fn of(
        bodies: &[BodyOf],
        inside: bool,
        holes: &[Picked],
    ) -> Result<Enclosed, AnalysisError> {
        let whole = united(bodies)?;
        if !inside {
            return Ok(whole);
        }
        let rims = whole.on(holes);
        let space = inner_space(&whole.solid, &rims).map_err(|e| refused(e, rims.is_empty()))?;
        let from = |f: &SpaceFace| match f {
            SpaceFace::Wall(f) | SpaceFace::Opening(f) => whole.from[*f].clone(),
        };
        let is_wall = |f: &SpaceFace| matches!(f, SpaceFace::Wall(_));
        Ok(Enclosed {
            from: space.faces.iter().map(from).collect(),
            is_wall: space.faces.iter().map(is_wall).collect(),
            solid: space.solid,
        })
    }

    /// Its faces that lie on or close the picked ones.
    pub(super) fn on(&self, picked: &[Picked]) -> Vec<FaceId> {
        let all = self.from.iter().enumerate();
        all.filter(|(_, own)| own.iter().any(|p| picked.contains(p)))
            .map(|(f, _)| f)
            .collect()
    }

    /// Its faces on the bodies, without those that close holes.
    pub(super) fn walls(&self) -> Vec<FaceId> {
        (0..self.from.len()).filter(|f| self.is_wall[*f]).collect()
    }

    /// The surface [`Enclosed::filled_to`] left.
    pub(super) fn surface(&self) -> Vec<FaceId> {
        let all = 0..self.from.len();
        all.filter(|f| self.from[*f].is_empty()).collect()
    }

    /// What lies below `level` along `up`: a liquid that does not fill the
    /// space.
    pub(super) fn filled_to(self, up: DVec3, level: f64) -> Result<Enclosed, AnalysisError> {
        let drawn = kangal_kernel::tess::tessellate(&self.solid);
        let (low, high) = drawn.bounds().unwrap_or((DVec3::ZERO, DVec3::ZERO));
        let ends = [low.dot(up), high.dot(up)];
        let (bottom, top) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
        if level >= top {
            return Ok(self);
        }
        let empty = "the level of the liquid lies below the space it is in";
        if level <= bottom {
            return Err(AnalysisError::Condition(empty.into()));
        }
        // All above the level is taken away.
        let wide = 2.0 * (high - low).length();
        let middle = 0.5 * (low + high);
        let side = up.any_orthonormal_vector();
        let origin = middle + up * (level - middle.dot(up)) - 0.5 * wide * (side + up.cross(side));
        let frame = Frame {
            origin,
            x: side,
            y: up.cross(side),
            z: up,
        };
        let above = make_box(&frame, wide, wide, wide);
        let above = above.map_err(|_| AnalysisError::BadInput("the level of the liquid"))?;
        let made = subtract(&self.solid, &above)
            .map_err(|e| AnalysisError::Condition(format!("the level of the liquid: {e}")))?;
        let BooleanResult::Solid { solid, history } = made else {
            return Err(AnalysisError::Condition(empty.into()));
        };
        let old = |o: &FaceOrigin| (o.source.operand == Operand::A).then_some(o.source.face);
        let faces = history.faces.iter().map(old);
        let from = |f: Option<FaceId>| f.map_or_else(Vec::new, |f| self.from[f].clone());
        Ok(Enclosed {
            from: faces.clone().map(from).collect(),
            is_wall: faces.map(|f| f.is_some_and(|f| self.is_wall[f])).collect(),
            solid,
        })
    }

    /// Its mesh, whose element faces [`Enclosed::sides`] finds. `size`: of the
    /// elements, mm.
    pub(super) fn mesh(&self, size: f64, watch: &mut Watch) -> Result<Meshed, AnalysisError> {
        mesh(&self.solid, &MeshSpec::of_size(size), watch)
    }

    /// The size nearest to `wanted` that makes no more than [`ENOUGH`]
    /// elements.
    pub(super) fn affordable(&self, wanted: f64) -> Result<f64, AnalysisError> {
        let usual = MeshSpec::of(&self.solid).size;
        let mut size = wanted.min(usual);
        while size < usual && estimate(&self.solid, &MeshSpec::of_size(size))? > ENOUGH {
            size = (1.2 * size).min(usual);
        }
        Ok(size)
    }

    /// The element faces on the picked faces; empty when they do not end the
    /// space.
    pub(super) fn sides(&self, meshed: &Meshed, picked: &[Picked]) -> Vec<(u32, u8)> {
        sides_on(meshed, &self.on(picked))
    }
}

/// The faces of the load `name` are not where the space ends.
pub(super) fn not_there(name: &str) -> AnalysisError {
    AnalysisError::Condition(format!(
        "the faces of {name} do not end the space of the sound"
    ))
}

fn refused(e: InnerSpaceError, no_opening: bool) -> AnalysisError {
    let more = match e {
        InnerSpaceError::Full if no_opening => {
            ": pick the faces around its holes with Room Opening, or say that the body itself is \
             the space"
        }
        InnerSpaceError::NoHole(_) => ": pick the face around the hole, not one inside it",
        InnerSpaceError::Leaks(_) => ": pick the face around every hole with Room Opening",
        _ => "",
    };
    // The numbers of faces mean nothing to the user.
    let what = match e {
        InnerSpaceError::NoHole(_) => "a face of a Room Opening has no hole".to_owned(),
        e => e.to_string(),
    };
    AnalysisError::Condition(what + more)
}

/// The bodies as one: faces that lie on each other are gone, so that a housing
/// and its lid enclose a space.
pub(in crate::forms) fn united(bodies: &[BodyOf]) -> Result<Enclosed, AnalysisError> {
    let own = |b: usize| -> Vec<Vec<Picked>> {
        let count = bodies[b].solid.solid.faces.len();
        (0..count).map(|f| vec![(b, f)]).collect()
    };
    let mut out = Enclosed {
        solid: bodies[0].solid.solid.clone(),
        from: own(0),
        is_wall: vec![true; bodies[0].solid.solid.faces.len()],
    };
    for (b, body) in bodies.iter().enumerate().skip(1) {
        let made = unite(&out.solid, &body.solid.solid).map_err(|e| {
            AnalysisError::Condition(format!("{} cannot join the others: {e}", body.name))
        })?;
        let BooleanResult::Solid { solid, history } = made else {
            return Err(AnalysisError::BadInput("the solid"));
        };
        let theirs = own(b);
        let from = |o: &FaceOrigin| {
            let all = std::iter::once(&o.source).chain(&o.merged);
            let of = all.flat_map(|r| match r.operand {
                Operand::A => &out.from[r.face],
                Operand::B => &theirs[r.face],
            });
            of.copied().collect()
        };
        out = Enclosed {
            from: history.faces.iter().map(from).collect(),
            is_wall: vec![true; solid.faces.len()],
            solid,
        };
    }
    Ok(out)
}
