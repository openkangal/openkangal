// SPDX-License-Identifier: AGPL-3.0-or-later
//! What shakes the bodies of a response case, and how much its supports know
//! of each other (docs/design/response-cases.md).

use super::shaken::{curve, failed};
use crate::analysis::{Running, ShakenBy, Shaking, Study, StudyKind, SupportsGo};
use crate::point_holds;
use glam::DVec3;
use kangal_analysis::structure::{holds_along, support_place, Load, ModalBasis, Shake, Structure};
use kangal_analysis::{AnalysisError, Meshed};
use kangal_response::{
    Damping, Excitation, FrequencyRange, Interpolation, Likeness, Quantity, Spacing, Unlike, Wave,
};

fn refused(what: &str) -> AnalysisError {
    AnalysisError::Condition(what.into())
}

/// What shakes the bodies of `study`: its loads, each by itself when they do
/// not rise and fall together, or what holds them.
pub(super) fn shakes(
    study: &Study,
    shaking: Shaking,
    structure: &Structure,
    loads: Vec<Load>,
) -> Result<Vec<Shake>, AnalysisError> {
    let (axis, along) = match shaking.by {
        ShakenBy::Loads => {
            let apart = matches!(study.kind, StudyKind::Random(_)) && shaking.link < 1.0;
            return Ok(match apart || study.swings_apart() {
                true => loads.into_iter().map(|l| Shake::Loads(vec![l])).collect(),
                false => vec![Shake::Loads(loads)],
            });
        }
        ShakenBy::X => (0, DVec3::X),
        ShakenBy::Y => (1, DVec3::Y),
        ShakenBy::Z => (2, DVec3::Z),
    };
    if goes_apart(study.kind, shaking) {
        if point_holds::any(study) {
            return Err(refused(
                "a support that holds from a point cannot shake by itself yet: hold those faces \
                 themselves, or let all supports shake as one",
            ));
        }
        let all = holding(structure, axis);
        if all.is_empty() {
            return Err(refused(
                "no support holds its faces along the shaking: clamp one, or hold it along the \
                 axes of the part",
            ));
        }
        let each = all.into_iter().map(|own| Shake::Supports {
            which: vec![own],
            along,
        });
        return Ok(each.collect());
    }
    let Some(only) = shaking.only.filter(|_| study.kind.can_move_one()) else {
        return Ok(vec![Shake::Base(along)]);
    };
    // The structure has them in the order of the study.
    let own = point_holds::place_on_faces(study, only);
    let own = own.ok_or_else(|| {
        refused(
            "the support that moves is not there any more, or holds from a point, which cannot \
             move alone yet: choose another one",
        )
    })?;
    Ok(vec![Shake::Supports {
        which: vec![own],
        along,
    }])
}

/// Does each support shake by itself?
pub(super) fn goes_apart(kind: StudyKind, shaking: Shaking) -> bool {
    kind.can_shake_beside() && shaking.is_beside()
}

/// The supports that hold along the axis; the others do not feel the shaking.
fn holding(structure: &Structure, axis: usize) -> Vec<usize> {
    let all = 0..structure.restraints.len();
    all.filter(|i| holds_along(structure, *i, axis)).collect()
}

/// How the shakes of a study go together.
#[derive(Clone, Debug)]
pub(super) struct Going {
    pub unlike: Unlike,
}

impl Going {
    pub fn of(
        kind: StudyKind,
        shaking: Shaking,
        structure: &Structure,
        on: &[&Meshed],
    ) -> Result<Going, AnalysisError> {
        let even = |link| Unlike::Alike(Likeness::Even(link));
        if !goes_apart(kind, shaking) {
            return Ok(Going {
                unlike: even(match shaking.by {
                    ShakenBy::Loads => shaking.link,
                    _ => 1.0,
                }),
            });
        }
        let unlike = match shaking.beside {
            SupportsGo::AsOne => even(1.0),
            SupportsGo::Apart(link) => even(link),
            SupportsGo::Worst => Unlike::Worst,
            SupportsGo::Wave(w) => Unlike::Alike(wave(w, shaking, structure, on)?),
        };
        Ok(Going { unlike })
    }

    /// For a random vibration, which has no largest values to be added up.
    pub fn likeness(&self) -> Result<&Likeness, AnalysisError> {
        match &self.unlike {
            Unlike::Alike(own) => Ok(own),
            Unlike::Worst => Err(refused(
                "say how the supports shake beside each other: a random vibration has no largest \
                 value that could be added up",
            )),
        }
    }
}

fn wave(
    w: Running,
    shaking: Shaking,
    structure: &Structure,
    on: &[&Meshed],
) -> Result<Likeness, AnalysisError> {
    let axis = shaking.by.axis().unwrap_or(0);
    let place = |i| support_place(structure, on, i).map(|p| p.to_array());
    let places: Option<Vec<[f64; 3]>> = holding(structure, axis).into_iter().map(place).collect();
    Ok(Likeness::Wave(Wave {
        places: places.ok_or(AnalysisError::BadInput("where the supports stand"))?,
        way: DVec3::AXES[w.along as usize % 3].to_array(),
        speed: w.speed,
        loss: w.loss / w.shear,
    }))
}

/// All shakes of `basis` with the table of the study, whose values are `unit`
/// times as large.
pub(super) fn excitations(
    study: &Study,
    basis: &ModalBasis,
    unit: f64,
    between: Interpolation,
) -> Result<Vec<Excitation>, AnalysisError> {
    let count = basis.layout().excitations;
    let plain = |i, times: f64, degrees: f64| {
        let own = curve(study, unit * times, between)?;
        Ok(basis.excitation(i, own, Quantity::Acceleration, degrees.to_radians()))
    };
    if !study.swings_apart() {
        return (0..count).map(|i| plain(i, 1.0, 0.0)).collect();
    }
    // One shake for every load that acts, in their order.
    let swings: Vec<_> = study.acting_loads().map(|l| study.swing_of(l.id)).collect();
    if swings.len() != count {
        return Err(refused(
            "a load that does nothing here cannot swing by itself: take it out of the case, or \
             let the loads swing together",
        ));
    }
    let each = swings.iter().enumerate();
    each.map(|(i, w)| plain(i, w.times, w.degrees)).collect()
}

/// The damping of the natural motions when the materials do not say it.
pub(super) fn typed_damping(shaking: Shaking) -> Result<Damping, AnalysisError> {
    match shaking.second {
        None => Ok(Damping::of_ratio(shaking.damping)),
        Some(s) => {
            let two = [(s.from, shaking.damping), (s.to, s.ratio)];
            Damping::rayleigh_through(two).map_err(failed)
        }
    }
}

/// The frequencies a sweep looks at.
pub(super) fn range_of(sweep: crate::analysis::Sweep) -> FrequencyRange {
    use crate::analysis::Looked;
    match sweep.looked {
        Looked::Even(n) => FrequencyRange::new(sweep.from, sweep.to, n.max(1) as usize),
        Looked::PerOctave(n) => {
            let octaves = (sweep.to / sweep.from).log2();
            let pieces = (octaves * f64::from(n)).ceil().max(1.0) as usize;
            FrequencyRange {
                spacing: Spacing::Log,
                ..FrequencyRange::new(sweep.from, sweep.to, pieces)
            }
        }
    }
}
