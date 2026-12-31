// SPDX-License-Identifier: AGPL-3.0-or-later
//! Responses by modes as results: a case (harmonic, in time, by a response
//! spectrum, random) goes in, curves at places and fields at all nodes come
//! out, the fields in the form every other case has
//! (docs/design/response-by-modes.md, "Cases").

use super::check::refuse;
use super::fields::{field, tensors};
use super::ModalBasis;
use crate::compute::{start, vectors};
use crate::{AnalysisError, Stage, StaticResult, Watch};
use glam::DVec3;
use kangal_response::patterns::{envelope, sum, Swing};
use kangal_response::{
    harmonic, random, spectrum, transient, Coverage, Curve, Damping, DesignSpectrum, Excitation,
    Form, Frame, FrequencyRange, Modes, Peak, Quantity, ResponseError, Shaken, SpectrumCase, Start,
    TimeSpan,
};

/// One of the shakes of the basis with its course.
#[derive(Clone, Debug)]
pub struct Driven {
    /// The number of the shake.
    pub shake: usize,
    /// Over the frequency (Hz) or the time (s); for random vibration the
    /// spectral density.
    pub curve: Curve,
    /// What the curve gives of a base; not read for loads.
    pub quantity: Quantity,
    /// Radians, for harmonic loads.
    pub phase: f64,
}

impl Driven {
    pub fn new(shake: usize, curve: Curve, quantity: Quantity) -> Driven {
        Driven {
            shake,
            curve,
            quantity,
            phase: 0.0,
        }
    }
}

/// What is asked.
#[derive(Clone, Debug)]
pub enum Case {
    /// Everything swings with one frequency after the other.
    Harmonic {
        driven: Vec<Driven>,
        range: FrequencyRange,
    },
    /// Curves over time; `span` `None` with the step that shows every mode.
    Time {
        driven: Vec<Driven>,
        start: Start,
        end: f64,
        step: Option<f64>,
    },
    /// The base is shaken: for each shake its spectrum and a factor.
    Spectrum {
        shaken: Vec<(usize, DesignSpectrum, f64)>,
        rules: SpectrumCase,
    },
    /// Curves are spectral densities; shakes know nothing of each other.
    Random { driven: Vec<Driven> },
}

/// How the bodies take energy out.
#[derive(Clone, Debug)]
pub struct Losses {
    pub damping: Damping,
    /// More of it by material: the ratio of each body; may be empty.
    pub of_bodies: Vec<f64>,
}

/// A node and a direction to follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: DVec3,
    pub along: DVec3,
}

/// What a place does.
#[derive(Clone, Debug)]
pub struct PlaceCurve {
    /// The nearest node.
    pub node: usize,
    /// Harmonic: the amplitude (mm) over the frequencies; in time: the
    /// displacement; random: the density (mm²/Hz). Empty for a spectrum.
    pub values: Vec<f64>,
    /// Harmonic: the phase, radians.
    pub phase: Vec<f64>,
    /// Harmonic: the largest first.
    pub peaks: Vec<Peak>,
    /// Random: the root of the mean square, mm. Spectrum: the largest value.
    pub size: Option<f64>,
}

/// A state or a measure at all nodes.
#[derive(Clone, Debug)]
pub struct ShakenField {
    /// What it is, such as "At 121.3 Hz".
    pub name: String,
    /// Of a harmonic case and in time a state at one moment, and the largest
    /// equivalent stress over a turn, or over the time. Of a spectrum and of
    /// random vibration sizes without a sign, and the equivalent stress as a
    /// whole (not from the sizes of its parts).
    pub field: StaticResult,
}

#[derive(Clone, Debug)]
pub struct ShakenResult {
    /// Frequencies (Hz) or times (s) of the curves.
    pub over: Vec<f64>,
    pub places: Vec<PlaceCurve>,
    pub fields: Vec<ShakenField>,
    /// Random: how often per second each node goes up through zero.
    pub crossings: Vec<f64>,
    /// The damping ratio of every mode, all kinds together.
    pub ratios: Vec<f64>,
    /// For each shake used: are there enough modes?
    pub coverage: Vec<Coverage>,
}

/// Displacements and stresses at all nodes as patterns.
struct Patterns<'a> {
    displacement: Vec<&'a [f64]>,
    stress: Vec<&'a [f64]>,
}

/// Points of a density curve beside those of the table.
const EVEN: usize = 200;

pub(super) fn words(e: ResponseError) -> AnalysisError {
    match e {
        ResponseError::Stopped => AnalysisError::Stopped,
        e => refuse(e.to_string()),
    }
}

/// Computes a case. Harmonic fields come at the largest peak of the first
/// place (or, without a place, at the first natural frequency in the range),
/// those in time at the moment the first place is furthest away.
pub fn respond(
    basis: &ModalBasis,
    losses: &Losses,
    case: &Case,
    places: &[Place],
    watch: &mut Watch,
) -> Result<ShakenResult, AnalysisError> {
    start(watch, Stage::Solve)?;
    let mut damping = losses.damping.clone();
    if !losses.of_bodies.is_empty() {
        let more = Damping::by_material(&losses.of_bodies, &basis.energies()?).map_err(words)?;
        damping.per_mode.resize(more.per_mode.len(), 0.0);
        let both = damping.per_mode.iter_mut().zip(&more.per_mode);
        both.for_each(|(a, b)| *a += b);
    }
    let modes = basis.modes(&damping)?;
    let stress = basis.stress(watch)?;
    // Only the shakes the case uses take part.
    let used = case.used();
    if used.iter().any(|i| *i >= basis.layout().excitations) {
        return Err(AnalysisError::BadInput("a shake that is not there"));
    }
    let stress: Vec<&[f64]> = stress.iter().map(Vec::as_slice).collect();
    let patterns = Patterns {
        displacement: basis.pick(&basis.displacement(), &used),
        stress: basis.pick(&stress, &used),
    };
    let places = (places.iter())
        .map(|p| Followed::of(basis, &patterns, p))
        .collect::<Result<Vec<_>, _>>()?;
    let run = Run {
        basis,
        modes: &modes,
        patterns: &patterns,
        places: &places,
        frame: match used.iter().any(|i| basis.strains(*i)) {
            true => Frame::Absolute,
            false => Frame::Relative,
        },
        stopped: &watch.stopped,
    };
    let mut out = match case {
        Case::Harmonic { driven, range } => run.harmonic(driven, range),
        Case::Time {
            driven,
            start,
            end,
            step,
        } => run.time(driven, start, *end, *step),
        Case::Spectrum { shaken, rules } => run.spectrum(shaken, rules),
        Case::Random { driven } => run.random(driven),
    }?;
    out.ratios = (0..modes.len()).map(|k| modes.ratio(k)).collect();
    let highest = case.highest(&modes);
    let each = used.iter().map(|i| basis.coverage(*i, &modes, highest));
    out.coverage = each.collect();
    Ok(out)
}

impl Case {
    fn used(&self) -> Vec<usize> {
        match self {
            Case::Harmonic { driven, .. } | Case::Time { driven, .. } | Case::Random { driven } => {
                driven.iter().map(|d| d.shake).collect()
            }
            Case::Spectrum { shaken, .. } => shaken.iter().map(|s| s.0).collect(),
        }
    }

    /// The highest frequency that is asked for, Hz.
    fn highest(&self, modes: &Modes) -> f64 {
        match self {
            Case::Harmonic { range, .. } => range.to,
            Case::Random { driven } => {
                let ends = driven.iter().map(|d| d.curve.range()[1]);
                ends.fold(0.0, f64::max)
            }
            // What is above it goes along with the ground.
            Case::Spectrum { .. } => modes.highest() / 2.0,
            // Half a period between two points of a table.
            Case::Time { driven, .. } => {
                let shortest = |d: &Driven| {
                    let steps = d.curve.points().windows(2).map(|w| w[1][0] - w[0][0]);
                    steps.filter(|s| *s > 0.0).fold(f64::INFINITY, f64::min)
                };
                let least = driven.iter().map(shortest).fold(f64::INFINITY, f64::min);
                (0.5 / least).max(1e-9)
            }
        }
    }
}

/// A place as its patterns.
struct Followed {
    node: usize,
    patterns: Vec<f64>,
}

impl Followed {
    fn of(basis: &ModalBasis, all: &Patterns, place: &Place) -> Result<Followed, AnalysisError> {
        let along = (place.along.try_normalize())
            .ok_or(AnalysisError::BadInput("the direction of a place"))?;
        let away = |p: &DVec3| p.distance_squared(place.at);
        let nodes = basis.shape.nodes.iter().enumerate();
        let nearest = nodes.min_by(|a, b| away(a.1).total_cmp(&away(b.1)));
        let node = nearest.map_or(0, |n| n.0);
        let read = |p: &&[f64]| match p.get(3 * node..3 * node + 3) {
            Some(u) => DVec3::from_slice(u).dot(along),
            None => 0.0,
        };
        Ok(Followed {
            node,
            patterns: all.displacement.iter().map(read).collect(),
        })
    }

    fn curve(&self) -> PlaceCurve {
        PlaceCurve {
            node: self.node,
            values: Vec::new(),
            phase: Vec::new(),
            peaks: Vec::new(),
            size: None,
        }
    }
}

/// All that a case needs.
struct Run<'a> {
    basis: &'a ModalBasis,
    modes: &'a Modes,
    patterns: &'a Patterns<'a>,
    places: &'a [Followed],
    frame: Frame,
    stopped: &'a dyn Fn() -> bool,
}

impl Run<'_> {
    /// What the values are: from the base that moves, or from outside when
    /// only some supports do.
    fn seen(&self) -> (Quantity, Frame) {
        (Quantity::Displacement, self.frame)
    }

    fn excitations(&self, driven: &[Driven]) -> Vec<Excitation> {
        let one =
            |d: &Driven| (self.basis).excitation(d.shake, d.curve.clone(), d.quantity, d.phase);
        driven.iter().map(one).collect()
    }

    fn result(&self, over: Vec<f64>, places: Vec<PlaceCurve>) -> ShakenResult {
        ShakenResult {
            over,
            places,
            fields: Vec::new(),
            crossings: Vec::new(),
            ratios: Vec::new(),
            coverage: Vec::new(),
        }
    }

    fn field(&self, name: String, u: &[f64], stress: &[f64], mises: Vec<f64>) -> ShakenField {
        ShakenField {
            name,
            field: field(&self.basis.shape, vectors(u), tensors(stress), mises),
        }
    }

    fn harmonic(
        &self,
        driven: &[Driven],
        range: &FrequencyRange,
    ) -> Result<ShakenResult, AnalysisError> {
        let excitations = self.excitations(driven);
        let frequencies = range.frequencies(self.modes).map_err(words)?;
        let found =
            harmonic(self.modes, &excitations, &frequencies, self.stopped).map_err(words)?;
        let mut places = Vec::with_capacity(self.places.len());
        for place in self.places {
            let curve = found
                .curve(&place.patterns, self.seen().0, self.seen().1)
                .map_err(words)?;
            places.push(PlaceCurve {
                values: curve.iter().map(|c| c.amplitude()).collect(),
                phase: curve.iter().map(|c| c.phase()).collect(),
                peaks: kangal_response::peaks(&frequencies, &curve),
                ..place.curve()
            });
        }
        let inside = |k: &usize| (range.from..=range.to).contains(&self.modes.frequency(*k));
        let wanted = match places.first() {
            Some(p) => frequencies[top(&p.values)],
            None => {
                let first = (0..self.modes.len()).find(inside);
                first.map_or(range.to, |k| self.modes.frequency(k))
            }
        };
        let near = |f: &f64| (f - wanted).abs();
        let all = frequencies.iter().enumerate();
        let at = all.min_by(|a, b| near(a.1).total_cmp(&near(b.1)));
        let at = at.map_or(0, |f| f.0);
        let weights = found.weights(at, self.seen().0, self.seen().1);
        let u = Swing::of(&self.patterns.displacement, &weights).map_err(words)?;
        let stress = Swing::of(&self.patterns.stress, &weights).map_err(words)?;
        let mut out = self.result(frequencies.clone(), places);
        // The moment of the turn at which the whole is furthest away.
        let angle = furthest(&u);
        out.fields.push(self.field(
            format!("At {:.4} Hz", frequencies[at]),
            &u.at(angle),
            &stress.at(angle),
            stress.largest(Form::VonMises),
        ));
        Ok(out)
    }

    fn time(
        &self,
        driven: &[Driven],
        start: &Start,
        end: f64,
        step: Option<f64>,
    ) -> Result<ShakenResult, AnalysisError> {
        let excitations = self.excitations(driven);
        let mut span = TimeSpan::proposed(self.modes, end);
        span.step = step.unwrap_or(span.step);
        let found = transient(self.modes, &excitations, span, start, self.stopped);
        let found = found.map_err(words)?;
        let mut places = Vec::with_capacity(self.places.len());
        for place in self.places {
            places.push(PlaceCurve {
                values: (found.history(&place.patterns, self.seen().0, self.seen().1))
                    .map_err(words)?,
                ..place.curve()
            });
        }
        let form = Form::VonMises;
        let most = envelope(
            &found,
            &self.patterns.stress,
            form,
            self.seen(),
            self.stopped,
        );
        let most = most.map_err(words)?;
        // Without a place: when the largest stress comes.
        let at = match places.first() {
            Some(p) => top(&p.values),
            None => {
                let largest = most.iter().max_by(|a, b| a.value.total_cmp(&b.value));
                largest.map_or(0, |l| l.time)
            }
        };
        let weights = found.weights(at, self.seen().0, self.seen().1);
        let u = sum(&self.patterns.displacement, &weights).map_err(words)?;
        let stress = sum(&self.patterns.stress, &weights).map_err(words)?;
        let mut out = self.result(found.times.clone(), places);
        out.fields.push(self.field(
            format!("At {:.6} s", found.times[at]),
            &u,
            &stress,
            most.iter().map(|l| l.value).collect(),
        ));
        Ok(out)
    }

    fn spectrum(
        &self,
        shaken: &[(usize, DesignSpectrum, f64)],
        rules: &SpectrumCase,
    ) -> Result<ShakenResult, AnalysisError> {
        let of = |(i, spectrum, scale): &(usize, DesignSpectrum, f64)| {
            let unit = Curve::constant(1.0);
            let own = self.basis.excitation(*i, unit, Quantity::Acceleration, 0.0);
            Shaken {
                forces: own.forces,
                spectrum: spectrum.clone(),
                scale: *scale,
            }
        };
        if shaken.iter().any(|s| self.basis.strains(s.0)) {
            return Err(refuse(
                "a response spectrum is that of a base that moves as one".into(),
            ));
        }
        if shaken.iter().any(|s| !self.basis.is_base(s.0)) {
            return Err(refuse(
                "a response spectrum shakes the base: loads have none".into(),
            ));
        }
        let shaken: Vec<Shaken> = shaken.iter().map(of).collect();
        let size = |patterns: &[&[f64]], form: Form| {
            spectrum(self.modes, &shaken, rules, patterns, (form, self.seen().0)).map_err(words)
        };
        let mut places = Vec::with_capacity(self.places.len());
        for place in self.places {
            let single: Vec<&[f64]> = place.patterns.iter().map(std::slice::from_ref).collect();
            places.push(PlaceCurve {
                size: size(&single, Form::Single)?.first().copied(),
                ..place.curve()
            });
        }
        let mut out = self.result(Vec::new(), places);
        out.fields.push(self.field(
            "Largest values".into(),
            &size(&self.patterns.displacement, Form::Single)?,
            &size(&self.patterns.stress, Form::Single)?,
            size(&self.patterns.stress, Form::VonMises)?,
        ));
        Ok(out)
    }

    fn random(&self, driven: &[Driven]) -> Result<ShakenResult, AnalysisError> {
        let excitations = self.excitations(driven);
        let found = random(self.modes, &excitations, self.stopped).map_err(words)?;
        let ranges = driven.iter().map(|d| d.curve.range());
        let whole = ranges.fold([f64::INFINITY, 0.0], |w, r| {
            [f64::min(w[0], r[0]), f64::max(w[1], r[1])]
        });
        let range = FrequencyRange::new(whole[0], whole[1], EVEN);
        let frequencies = range.frequencies(self.modes).map_err(words)?;
        let size = |patterns: &[&[f64]], form: Form| {
            (found.rms(patterns, form, self.seen().0, self.seen().1)).map_err(words)
        };
        let mut places = Vec::with_capacity(self.places.len());
        for place in self.places {
            let single: Vec<&[f64]> = place.patterns.iter().map(std::slice::from_ref).collect();
            places.push(PlaceCurve {
                values: (found.density(
                    &place.patterns,
                    self.seen().0,
                    self.seen().1,
                    &frequencies,
                ))
                .map_err(words)?,
                size: size(&single, Form::Single)?.first().copied(),
                ..place.curve()
            });
        }
        let mut out = self.result(frequencies, places);
        out.fields.push(self.field(
            "Root of the mean square".into(),
            &size(&self.patterns.displacement, Form::Single)?,
            &size(&self.patterns.stress, Form::Single)?,
            size(&self.patterns.stress, Form::VonMises)?,
        ));
        let form = Form::VonMises;
        out.crossings =
            (found.crossings(&self.patterns.stress, form, self.seen().0, self.seen().1))
                .map_err(words)?;
        Ok(out)
    }
}

/// The number of the value furthest from zero.
fn top(values: &[f64]) -> usize {
    let all = values.iter().enumerate();
    all.max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .map_or(0, |v| v.0)
}

/// The angle at which the squares of all values together are largest.
fn furthest(swing: &Swing) -> f64 {
    let product = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let (aa, bb) = (product(&swing.re, &swing.re), product(&swing.im, &swing.im));
    0.5 * f64::atan2(-2.0 * product(&swing.re, &swing.im), aa - bb)
}
