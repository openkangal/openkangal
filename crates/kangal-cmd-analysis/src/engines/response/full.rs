// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Harmonic Response study by its full equations
//! (docs/design/response-by-modes.md, "By the full equations"): the dampers as
//! they are and the loss of each body at each frequency.

use super::damped::Losses;
use super::given::{range_of, typed_damping};
use super::shaken::{curve, failed, refuse_rest, worst_of, Shaken, Swept, G};
use super::{Job, Swung};
use crate::analysis::{DampedMotion, StudyKind};
use kangal_analysis::structure::{Damper, FullCase, FullMotion, FullWay, ModalBasis, Stiff};
use kangal_analysis::{AnalysisError, Watch};
use kangal_response::{Damping, Frame, Interpolation, Modes};

/// Damped motions looked for at most.
const MOTIONS: usize = 40;
/// Losses that differ by less over the frequencies are the same.
const SAME: f64 = 1e-6;

/// What each group of bodies loses, and the joints.
struct Groups {
    /// The group of every body.
    of: Vec<usize>,
    /// A body for each group; without losses of their own there is one group.
    losses: Option<(Losses, Vec<usize>)>,
    otherwise: f64,
    /// The damping changes with the frequency: 1/s and s, by the mass and the
    /// stiffness.
    second: Option<[f64; 2]>,
}

impl Groups {
    fn of(job: &Job, own: &Swung) -> Result<Groups, AnalysisError> {
        let (count, otherwise) = (own.structure.bodies.len(), own.shaking.damping);
        if !own.shaking.by_material {
            let second = own.shaking.second.is_some();
            return Ok(Groups {
                of: vec![0; count],
                losses: None,
                otherwise,
                second: match second {
                    true => Some(typed_damping(own.shaking)?.rayleigh),
                    false => None,
                },
            });
        }
        let losses = Losses::of(job, own.study, otherwise)?;
        if losses.data.len() != count {
            return Err(AnalysisError::BadInput("the material"));
        }
        let mut first: Vec<usize> = Vec::new();
        let mut of = Vec::with_capacity(count);
        for (b, data) in losses.data.iter().enumerate() {
            let known = first.iter().position(|f| losses.data[*f] == *data);
            of.push(known.unwrap_or(first.len()));
            if known.is_none() {
                first.push(b);
            }
        }
        Ok(Groups {
            of,
            losses: Some((losses, first)),
            otherwise,
            second: None,
        })
    }

    /// The typed damping at a frequency; at rest nothing is lost.
    fn typed(&self, frequency: f64) -> f64 {
        let omega = std::f64::consts::TAU * frequency;
        match self.second {
            Some([alpha, beta]) if omega > 0.0 => 0.5 * (alpha / omega + beta * omega),
            Some(_) => 0.0,
            None => self.otherwise,
        }
    }

    /// How stiff each group is at a frequency, and the joints last.
    fn stiff(&self, frequency: f64) -> Result<Vec<Stiff>, AnalysisError> {
        let mut out = match &self.losses {
            None => vec![[1.0, 2.0 * self.typed(frequency)]],
            Some((losses, first)) => (first.iter())
                .map(|b| losses.stiff(&losses.data[*b], frequency))
                .collect::<Result<_, _>>()?,
        };
        out.push([1.0, 2.0 * self.typed(frequency)]);
        Ok(out)
    }

    /// The same when it is so at all `frequencies`.
    fn steady(&self, frequencies: &[f64]) -> Result<Option<Vec<Stiff>>, AnalysisError> {
        let mut found: Option<Vec<Stiff>> = None;
        for f in frequencies.iter().filter(|f| **f > 0.0) {
            let own = self.stiff(*f)?;
            match &found {
                None => found = Some(own),
                Some(first) => {
                    let near = |(a, b): (&f64, &f64)| (a - b).abs() <= SAME * a.max(*b);
                    let all = first.as_flattened().iter().zip(own.as_flattened());
                    if !all.into_iter().all(near) {
                        return Ok(None);
                    }
                }
            }
        }
        Ok(found)
    }
}

/// The largest values of the sweep, and the motions with their damping within
/// it. `basis` and `damping`: the natural motions, by which the frequencies are
/// placed when nothing better is known.
pub(super) fn sweep(
    job: &Job,
    own: &Swung,
    basis: &ModalBasis,
    damping: &Damping,
    notes: &mut Vec<String>,
    watch: &mut Watch,
) -> Result<(Shaken, Vec<DampedMotion>), AnalysisError> {
    const NONE: AnalysisError = AnalysisError::BadInput("the shaking");
    let StudyKind::Harmonic(asked) = own.study.kind else {
        return Err(NONE);
    };
    refuse_rest(own.study, basis)?;
    let groups = Groups::of(job, own)?;
    let case = FullCase {
        structure: own.structure,
        meshed: own.on,
        shake: own.shakes.first().ok_or(NONE)?,
        state: own.state(),
        dampers: own.dampers,
        groups: &groups.of,
    };
    let way = FullWay::new(&case, watch)?;
    let range = range_of(asked);
    let natural = basis.modes(damping)?;
    let even = range.frequencies(&natural).map_err(failed)?;
    let motions = match groups.steady(&even)? {
        Some(stiff) => motions_of(&way, &stiff, asked.to, notes, watch)?,
        None => {
            notes.push(
                "The damping is more at some frequencies than at others, so there are no \
                 motions with one damping to be listed"
                    .into(),
            );
            Vec::new()
        }
    };
    let frequencies = match placed(&motions)? {
        Some(modes) => range.frequencies(&modes).map_err(failed)?,
        None => even,
    };
    let stiff = frequencies.iter().map(|f| groups.stiff(*f));
    let stiff = stiff.collect::<Result<Vec<_>, _>>()?;
    let swing = way.swing(&frequencies, stiff, watch)?;
    if let Some((losses, _)) = &groups.losses {
        let softer = losses.softer();
        if !softer.is_empty() {
            notes.push(format!(
                "{} is as soft and loses as much as its relaxation says at each frequency; its \
                 stresses are told for its stiffness at once, so they are rather too high",
                softer.join(", ")
            ));
        }
    }
    notes.push(about(own.dampers, swing.solutions, swing.remainder));

    // A base strains nothing by going along.
    let patterns = &swing.displacement;
    let straining = patterns.len() - usize::from(swing.has_base());
    let mut stress = Vec::with_capacity(patterns.len());
    for (i, u) in patterns.iter().enumerate() {
        stress.push(match i < straining {
            true => basis.stress_of(u, watch)?,
            false => Vec::new(),
        });
    }
    // A base is given in g, loads as times their size.
    let unit = if own.shaking.by.axis().is_some() {
        G
    } else {
        1.0
    };
    let size = curve(own.study, unit, Interpolation::Linear)?;
    let moved: Vec<&[f64]> = patterns.iter().map(Vec::as_slice).collect();
    let stress: Vec<&[f64]> = stress.iter().map(Vec::as_slice).collect();
    let swept = Swept {
        frequencies: &frequencies,
        nodes: basis.shape.nodes.len(),
        moved: &moved,
        stress: &stress,
        from: Frame::Relative,
        rate: asked.rate,
        weights: &|i, quantity, frame| swing.weights(i, size.at(frequencies[i]), quantity, frame),
    };
    let coverage = basis.coverage(0, &natural, asked.to);
    let found = worst_of(&swept, coverage, &|| (watch.stopped)())?;
    let damped = motions.iter().map(|m| DampedMotion {
        frequency: m.frequency,
        rate: m.rate,
    });
    Ok((found, damped.collect()))
}

/// The motions up to `highest` Hz; none, and a word on it, when they are not
/// found: the swing does not need them.
fn motions_of(
    way: &FullWay,
    stiff: &[Stiff],
    highest: f64,
    notes: &mut Vec<String>,
    watch: &Watch,
) -> Result<Vec<FullMotion>, AnalysisError> {
    let (mut all, complete) = match way.motions(stiff, highest, MOTIONS, watch) {
        Err(AnalysisError::Stopped) => return Err(AnalysisError::Stopped),
        Err(_) => (Vec::new(), false),
        Ok(found) => found,
    };
    // Those beyond were found beside the others, not all of them.
    all.retain(|m| m.frequency <= highest);
    if !complete {
        notes.push(match all.len() {
            0 => "The motions with their damping were not found".into(),
            n => format!("Only {n} motions with their damping were looked for: there may be more"),
        });
    }
    Ok(all)
}

/// The motions as the places where a sweep needs more frequencies.
fn placed(motions: &[FullMotion]) -> Result<Option<Modes>, AnalysisError> {
    let swinging: Vec<&FullMotion> = motions.iter().filter(|m| m.frequency > 0.0).collect();
    if swinging.is_empty() {
        return Ok(None);
    }
    let frequencies: Vec<f64> = swinging.iter().map(|m| m.frequency).collect();
    let damping = Damping {
        per_mode: swinging.iter().map(|m| m.ratio().max(0.0)).collect(),
        ..Damping::default()
    };
    Modes::new(&frequencies, &damping).map(Some).map_err(failed)
}

fn about(dampers: &[Damper], solutions: usize, remainder: f64) -> String {
    let mut out = format!(
        "Worked out by the full equations: {solutions} full solutions, at most {remainder:.0e} of \
         the force left at the frequencies between them"
    );
    if !dampers.is_empty() {
        let names: Vec<&str> = dampers.iter().map(|d| d.name.as_str()).collect();
        out += &format!(
            "; {} as they are, with all they tie together",
            names.join(", ")
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motions_that_only_creep_back_place_no_frequencies() {
        let of = |frequency, rate| FullMotion { frequency, rate };
        assert!(placed(&[of(0.0, 40.0)]).unwrap().is_none());
        let modes = placed(&[of(100.0, 40.0), of(0.0, 40.0)]).unwrap().unwrap();
        assert_eq!(modes.len(), 1);
        assert!(
            (modes.ratio(0) - 40.0 / 40.0f64.hypot(200.0 * std::f64::consts::PI)).abs() < 1e-12
        );
    }
}
