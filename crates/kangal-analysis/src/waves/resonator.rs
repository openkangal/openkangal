// SPDX-License-Identifier: AGPL-3.0-or-later
//! The resonances of the bodies and of the hollows they enclose.

use super::mesh::{close_radius, limits_for, Fine, WaveSpace};
use super::picture::{Drawing, WavePicture, WaveSkin};
use super::{wave_error, WaveCase};
use crate::field_finer::{settle, FieldRounds, FieldStudy, OnMesh};
use crate::finer::Followed;
use crate::refine::Refine;
use crate::{AnalysisError, Stage, Watch};
use kangal_volmesh::SizePoint;
use kangal_waves::{WaveOptions, Waves, LIGHT};

/// One resonance.
#[derive(Clone, Debug)]
pub struct Resonating {
    /// Hz; without the small change its losses make.
    pub frequency: f64,
    /// 2π times the energy over what is lost in a period; `None`: nothing is
    /// lost.
    pub quality: Option<f64>,
    /// When only metal, or only what fills the space, loses.
    pub quality_of_metal: Option<f64>,
    pub quality_of_filling: Option<f64>,
    /// With the energy asked for.
    pub picture: WavePicture,
}

#[derive(Clone, Debug, Default)]
pub struct ResonatorResult {
    pub skin: WaveSkin,
    /// Rising.
    pub modes: Vec<Resonating>,
    pub elements: usize,
    pub unknowns: usize,
    /// What the meshes gave when it was refined.
    pub finer: Option<FieldRounds>,
    pub notes: Vec<String>,
}

/// Which resonances are wanted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resonances {
    /// So many, the lowest ones.
    pub count: usize,
    /// J in each.
    pub joule: f64,
    /// rad after the moment its electric field is largest: when it is drawn.
    pub phase: f64,
}

/// The resonances `asked` for. With `refine` on finer
/// meshes until the frequencies stand still.
pub fn compute_resonator(
    case: &WaveCase,
    asked: Resonances,
    refine: Option<Refine>,
    watch: &mut Watch,
) -> Result<ResonatorResult, AnalysisError> {
    if !(asked.joule > 0.0 && asked.joule.is_finite()) {
        return Err(AnalysisError::BadInput("the energy of the resonances"));
    }
    let radius = close_radius(case)?;
    // The waves of the last mesh say how fine the next one has to be anywhere.
    let shortest = |r: &ResonatorResult| r.modes.last().map(|m| LIGHT / m.frequency);
    let judging = refine.is_some();
    let mut study = FieldStudy {
        second_order: case.second_order,
        limits: &|r: &ResonatorResult| limits_for(case, shortest(r), radius),
        make: &|last: Option<&ResonatorResult>, points: Vec<SizePoint>, watch: &mut Watch| {
            if !(watch.stage)(Stage::Mesh) {
                return Err(AnalysisError::Stopped);
            }
            let length = last.and_then(shortest);
            WaveSpace::closed(case, Fine { length, points }, watch)
        },
        run: &mut |space: &WaveSpace, watch: &mut Watch| {
            on_space(case, &asked, space, judging, watch)
        },
    };
    let found = settle(&mut study, refine.unwrap_or(Refine::ONCE), watch)?;
    let mut out = found.result;
    out.finer = refine.map(|_| found.rounds);
    Ok(out)
}

/// The resonances on one mesh; `judging`: also where they are wrong.
fn on_space(
    case: &WaveCase,
    asked: &Resonances,
    space: &WaveSpace,
    judging: bool,
    watch: &mut Watch,
) -> Result<OnMesh<ResonatorResult>, AnalysisError> {
    let Resonances {
        count,
        joule,
        phase,
    } = *asked;
    let model = space.model(case);
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let stopped = watch.stopped;
    let options = WaveOptions {
        second_order: case.second_order,
        stopped: &stopped,
        ..WaveOptions::default()
    };
    let waves = Waves::closed(&model, options).map_err(wave_error)?;
    let found = waves.resonances(count).map_err(wave_error)?;
    let drawing = Drawing::new(space, case);
    let mut notes = space.notes.clone();
    if let Some(last) = found.last() {
        notes.extend(space.note_if_coarse(case, last.wave_number));
    }
    let mut modes = Vec::with_capacity(found.len());
    let mut mistakes = vec![0.0; space.mesh.tets.len()];
    for r in &found {
        if stopped() {
            return Err(AnalysisError::Stopped);
        }
        let by = r.strength_for(joule);
        let field: Vec<_> = r.field.iter().map(|v| *v * by).collect();
        let k = r.wave_number;
        if judging {
            let own = waves.mistakes(&field, k);
            mistakes.iter_mut().zip(own).for_each(|(m, e)| *m += e);
        }
        modes.push(Resonating {
            frequency: r.frequency(),
            quality: r.quality(),
            quality_of_metal: r.quality_of_walls(),
            quality_of_filling: r.quality_of_fill(),
            picture: drawing.picture(&waves, &field, k, phase, &waves.losses(&field, k)),
        });
    }
    let (elements, unknowns) = (waves.elements(), waves.unknowns());
    let followed = modes.iter().map(|m| Followed::itself(m.frequency));
    Ok(OnMesh {
        followed: followed.collect(),
        mistakes: judging.then_some(mistakes),
        result: ResonatorResult {
            skin: drawing.skin(),
            modes,
            elements,
            unknowns,
            finer: None,
            notes,
        },
    })
}
