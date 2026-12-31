// SPDX-License-Identifier: AGPL-3.0-or-later
//! Convection given by place, read once at every point of the faces, at one
//! time or several.

use crate::curve::Moment;
use crate::error::HeatError;
use crate::model::{Condition, FaceAction, FilmField, HeatModel};
use crate::surface::{FacePoint, SurfaceFace};

/// What the fluid does at one point: the film coefficient, mW/(mm²·K), and
/// it times the temperature of the fluid; of a heat given by place 0 and that
/// heat, mW/mm².
type Film = [f64; 2];

/// One field for each time, the points of the condition in their order.
pub(crate) struct Films {
    times: Vec<f64>,
    fields: Vec<Vec<Film>>,
}

impl Films {
    /// `None` when the action of `condition` is not given by place.
    pub fn read(
        model: &HeatModel,
        condition: &Condition,
        faces: &[SurfaceFace],
    ) -> Result<Option<Films>, HeatError> {
        let one;
        let given: &[(f64, FilmField)] = match &condition.action {
            FaceAction::ConvectionBy(field) => {
                one = [(0.0, field.clone())];
                &one
            }
            FaceAction::ConvectionOver(fields) => fields,
            FaceAction::FluxBy(heat, _) => {
                let places = faces.iter().flat_map(|f| &f.points).map(|p| p.place);
                let read = |place| Ok([0.0, heat.at(&condition.name, place)?]);
                return Ok(Some(Films {
                    times: vec![0.0],
                    fields: vec![places.map(read).collect::<Result<_, HeatError>>()?],
                }));
            }
            _ => return Ok(None),
        };
        let read = |(_, field): &(f64, FilmField)| field_at(model, condition, field, faces);
        Ok(Some(Films {
            times: given.iter().map(|g| g.0).collect(),
            fields: given.iter().map(read).collect::<Result<_, _>>()?,
        }))
    }

    pub fn at(&self, moment: Moment, p: &FacePoint) -> Film {
        let of = |k: usize| self.fields[k][p.number as usize];
        let time = moment.time();
        let after = self.times.partition_point(|t| *t <= time);
        match (after.checked_sub(1), after < self.times.len()) {
            (None, _) => of(0),
            (Some(k), false) => of(k),
            (Some(k), true) => {
                let part = (time - self.times[k]) / (self.times[after] - self.times[k]);
                let (a, b) = (of(k), of(after));
                [0, 1].map(|i| a[i] + part * (b[i] - a[i]))
            }
        }
    }

    /// The lowest and the highest temperature of the fluid at any time, where
    /// it exchanges heat.
    pub fn range(&self) -> Option<[f64; 2]> {
        let all = self.fields.iter().flatten().filter(|f| f[0] > 0.0);
        all.fold(None, |r, f| {
            let t = f[1] / f[0];
            let [low, high] = r.unwrap_or([t; 2]);
            Some([low.min(t), high.max(t)])
        })
    }
}

fn field_at(
    model: &HeatModel,
    condition: &Condition,
    field: &FilmField,
    faces: &[SurfaceFace],
) -> Result<Vec<Film>, HeatError> {
    let mut out = Vec::new();
    for f in faces {
        let face = &condition.faces[f.face];
        for p in &f.points {
            let at = || p.place.map(|x| format!("{x:.3}")).join(", ");
            let known = field.told(f.face, p.place);
            let [film, around] = known.map_err(|why| match why.is_empty() {
                true => HeatError::NoFilm {
                    condition: condition.name.clone(),
                    face: format!("{} of {}", face.set, model.bodies[face.body].name),
                },
                false => HeatError::BadValue(format!(
                    "{}: its film coefficient at ({}): {why}:",
                    condition.name,
                    at()
                )),
            })?;
            if !(film >= 0.0 && film.is_finite() && around >= 0.0 && around.is_finite()) {
                return Err(HeatError::BadValue(format!(
                    "{}: its film coefficient or the temperature around it at ({})",
                    condition.name,
                    at()
                )));
            }
            out.push([film, film * around]);
        }
    }
    Ok(out)
}
