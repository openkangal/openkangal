// SPDX-License-Identifier: AGPL-3.0-or-later
//! The restraints and loads of a study for kinds that make a model of their own
//! of each body: what of them stands on which body.

use crate::analysis::{
    Analysis, Behaviour, Connection, Item, Load as Kept, Restraint as Held, Settings, Study,
    Support,
};
use crate::analysis_bodies::{face_among, is_structure, joining, taking, Taking};
use crate::analysis_case::{action_on_faces, faces, hold, per_second, MM};
use crate::analysis_source::Source;
use crate::analysis_standing::{refuse_edges, refuse_varied};
use crate::analysis_symbols::turning_line;
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::thin::Weld;
use kangal_analysis::{Action, AnalysisError, Hold, Load, Restraint};
use std::collections::BTreeSet;

pub(super) struct OnEach<'a> {
    a: &'a Analysis,
    study: &'a Study,
    bodies: &'a [BodyOf<'a>],
    taking: Vec<Taking<'a>>,
}

fn condition(what: String) -> AnalysisError {
    AnalysisError::Condition(what)
}

/// What a load does on faces, with those of each body; none: it stands on no face.
type Acts = Option<(Action, Vec<Vec<usize>>)>;

impl<'a> OnEach<'a> {
    pub(super) fn new(job: &'a Job<'a>, bodies: &'a [BodyOf<'a>]) -> OnEach<'a> {
        OnEach::about(job.a, job.study, job.source, bodies)
    }

    pub(super) fn about(
        a: &'a Analysis,
        study: &'a Study,
        source: &'a Source,
        bodies: &'a [BodyOf<'a>],
    ) -> OnEach<'a> {
        let taking = match is_structure(a) {
            true => taking(a, source),
            false => Vec::new(),
        };
        OnEach {
            a,
            study,
            bodies,
            taking,
        }
    }

    /// The faces of each body `supports` stand on, each once.
    pub(super) fn faces(&self, supports: &[Support]) -> Vec<Vec<usize>> {
        if self.taking.is_empty() {
            return vec![faces(self.bodies[0].solid, supports)];
        }
        let mut out = vec![Vec::new(); self.bodies.len()];
        for s in supports.iter().filter(|s| s.edge.is_none()) {
            if let Some((body, face)) = face_among(&self.taking, s) {
                out[body].push(face);
            }
        }
        for own in &mut out {
            own.sort_unstable();
            own.dedup();
        }
        out
    }

    pub(super) fn supports<T>(&self, item: &Item<T>) -> Vec<Support> {
        self.a.with_groups(&item.supports, &item.groups)
    }

    /// What `item` holds, and the faces of each body it does so on. One on an
    /// edge or a corner is refused: it would hold nothing.
    pub(super) fn held(&self, item: &Item<Held>) -> Result<(Hold, Vec<Vec<usize>>), AnalysisError> {
        let supports = self.supports::<Held>(item);
        if supports.iter().any(|s| s.edge.is_some()) {
            return Err(condition(format!(
                "{} is on an edge or a corner, which the middle of a wall or of a bar does \
                 not have: hold the face of the end instead",
                item.name
            )));
        }
        let on = self.faces(&supports);
        let first = on.iter().position(|f| !f.is_empty()).unwrap_or(0);
        Ok((hold(&item.what, self.bodies[first].solid, &supports)?, on))
    }

    /// The restraints of each body. All bodies have all of them, in the order
    /// of the study; one that is not on a body has no faces there.
    pub(super) fn restraints(&self) -> Result<Vec<Vec<Restraint>>, AnalysisError> {
        let mut out = vec![Vec::new(); self.bodies.len()];
        for item in &self.study.restraints {
            let (hold, on) = self.held(item)?;
            for (own, faces) in out.iter_mut().zip(on) {
                own.push(Restraint {
                    hold,
                    faces,
                    narrow: Vec::new(),
                });
            }
        }
        Ok(out)
    }

    /// What `item` does on faces.
    pub(super) fn acts(&self, item: &Item<Kept>) -> Result<Acts, AnalysisError> {
        let supports = self.supports::<Kept>(item);
        refuse_edges(item, &supports)?;
        refuse_varied(item)?;
        let on = self.faces(&supports);
        let first = on.iter().position(|f| !f.is_empty()).unwrap_or(0);
        let solid = self.bodies[first].solid;
        let action = action_on_faces(&item.what, solid, on[first].first().copied())?;
        let Some(action) = action else {
            return Ok(None);
        };
        let several = on.iter().filter(|f| !f.is_empty()).count() > 1;
        if several && matches!(action, Action::Remote { .. } | Action::Bearing { .. }) {
            return Err(condition(format!(
                "{} is on several bodies: give each body a load of its own",
                item.name
            )));
        }
        Ok(Some((action, on)))
    }

    /// The loads of each body. A force over faces of several bodies is shared
    /// by `area`, that of faces of a body.
    pub(super) fn loads(
        &self,
        area: impl Fn(usize, &[usize]) -> Result<f64, AnalysisError>,
    ) -> Result<Vec<Vec<Load>>, AnalysisError> {
        let mut out = vec![Vec::new(); self.bodies.len()];
        for item in &self.study.loads {
            let Some((action, on)) = self.acts(item)? else {
                let supports = self.supports::<Kept>(item);
                for (n, own) in out.iter_mut().enumerate() {
                    own.extend(self.on_mass(&item.what, n, &supports));
                }
                continue;
            };
            let share = Share::new(action, &on, &area, &item.name)?;
            for (n, faces) in on.into_iter().enumerate() {
                if !faces.is_empty() {
                    let action = share.of(n);
                    out[n].push(Load { action, faces });
                }
            }
        }
        Ok(out)
    }

    /// The items of the described load `id` with their settings and the faces of each
    /// body they stand on.
    pub(super) fn of_form(
        &self,
        id: &str,
    ) -> Result<Vec<(&'a Item<Kept>, Settings, Vec<Vec<usize>>)>, AnalysisError> {
        let mut out = Vec::new();
        for item in &self.study.loads {
            let Kept::Form(form) = &item.what else {
                continue;
            };
            if form.of.id == id {
                let supports = self.supports::<Kept>(item);
                refuse_edges(item, &supports)?;
                out.push((item, form.settings, self.faces(&supports)));
            }
        }
        Ok(out)
    }

    /// Weight, turning or warmth of body `n`.
    fn on_mass(&self, load: &Kept, n: usize, supports: &[Support]) -> Option<Load> {
        let body = &self.bodies[n];
        let material = body.material.as_deref();
        let density = material.map_or(0.0, |m| m.density);
        let action = match *load {
            Kept::Acceleration(pull) => Action::Gravity {
                pull: DVec3::from(pull) * MM,
                density,
            },
            Kept::Rotation {
                speed,
                spin_up,
                point,
                direction,
            } => {
                let of = supports.first();
                let shown = of.and_then(|s| face_among(&self.taking, s));
                let solid = self.bodies[shown.map_or(0, |f| f.0)].solid;
                let (point, direction) =
                    turning_line(solid, supports, point.into(), direction.into());
                Action::Spin {
                    point,
                    direction,
                    speed: per_second(speed),
                    spin_up,
                    density,
                }
            }
            Kept::Temperature(rise) => Action::Heat {
                rise,
                expansion: material.map_or(0.0, |m| m.thermal_expansion),
            },
            _ => return None,
        };
        let faces = Vec::new();
        Some(Load { action, faces })
    }
}

/// The connections of `a` that shells and beams refuse: they can only be bonded.
pub(super) fn not_bonded<'a>(
    a: &'a Analysis,
    source: &'a Source,
) -> impl Iterator<Item = &'a Connection> {
    let all = match is_structure(a) {
        true => joining(a, &taking(a, source)),
        false => Vec::new(),
    };
    let all = all.into_iter().map(|j| j.connection);
    all.filter(|c| c.behaviour != Behaviour::Bonded)
}

/// The bonds of the analysis between the bodies. What is not bonded was refused
/// before (`told_first`).
pub(super) fn welds(job: &Job) -> Vec<Weld> {
    if !is_structure(job.a) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let all = joining(job.a, &taking(job.a, job.source)).into_iter();
    for j in all.filter(|j| j.connection.behaviour == Behaviour::Bonded) {
        let name = &j.connection.name;
        let bodies =
            |side: usize| -> BTreeSet<usize> { j.sides[side].iter().map(|f| f.0).collect() };
        let faces = |side: usize, body: usize| -> Vec<usize> {
            let own = j.sides[side].iter().filter(|f| f.0 == body);
            own.map(|f| f.1).collect()
        };
        for one in bodies(0) {
            for two in bodies(1).into_iter().filter(|two| *two != one) {
                out.push(Weld {
                    name: name.clone(),
                    bodies: [one, two],
                    faces: [faces(0, one), faces(1, two)],
                    gap: 0.0,
                });
            }
        }
    }
    out
}

/// An action on faces, cut up among the bodies they are on.
struct Share {
    action: Action,
    /// Of each body.
    parts: Vec<f64>,
}

impl Share {
    fn new(
        action: Action,
        on: &[Vec<usize>],
        area: &impl Fn(usize, &[usize]) -> Result<f64, AnalysisError>,
        name: &str,
    ) -> Result<Share, AnalysisError> {
        let several = on.iter().filter(|f| !f.is_empty()).count() > 1;
        let whole = Share {
            action,
            parts: vec![1.0; on.len()],
        };
        match action {
            Action::Force(_) | Action::NormalForce(_) if several => {}
            _ => return Ok(whole),
        }
        let own: Result<Vec<f64>, AnalysisError> = (on.iter().enumerate())
            .map(|(n, faces)| match faces.is_empty() {
                true => Ok(0.0),
                false => area(n, faces),
            })
            .collect();
        let own = own?;
        let sum: f64 = own.iter().sum();
        if sum <= 0.0 {
            return Err(condition(format!("{name} is on faces without an area")));
        }
        Ok(Share {
            action,
            parts: own.into_iter().map(|a| a / sum).collect(),
        })
    }

    fn of(&self, body: usize) -> Action {
        let part = self.parts[body];
        match self.action {
            Action::Force(f) => Action::Force(f * part),
            Action::NormalForce(f) => Action::NormalForce(f * part),
            action => action,
        }
    }
}
