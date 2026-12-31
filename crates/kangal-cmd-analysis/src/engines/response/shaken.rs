// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each kind of shaking does with the natural motions of the bodies
//! (`kangal_response`): the largest values at the nodes, and how the node that
//! moves most moves. All modes that are not taken follow at rest.

use super::given::{excitations, range_of, Going};
use super::room::Ways;
use crate::analysis::{Shaking, Stiff, Study, StudyKind, Together};
use glam::DVec3;
use kangal_analysis::fatigue::SLOPES;
use kangal_analysis::structure::ModalBasis;
use kangal_analysis::{AnalysisError, Watch};
use kangal_response::patterns::{envelope, Swing};
use kangal_response::{
    harmonic, random_alike, shares_of_random, shares_of_swing, spectrum, spectrum_unlike,
    transient, Combination, Complex, Coverage, Curve, Damping, DesignSpectrum, Excitation, Form,
    Frame, FrequencyRange, Ground, Interpolation, Likeness, Modes, Quantity, ResponseError,
    SpectrumCase, Start, TimeSpan, Verdict,
};
use std::cmp::Ordering;
use std::f64::consts::TAU;

/// mm/s².
pub(super) const G: f64 = 9806.65;

/// Steps of the density of a random vibration; around each natural frequency
/// there are more.
const PIECES: usize = 200;
/// So many points of a chart are kept.
const CHART: usize = 600;
/// So many of the motions that bring the most are named.
const NAMED: usize = 10;

/// The values at the nodes, and what is said of them.
pub(super) struct Shaken {
    /// mm. Of a sweep and over time the place at the moment it is farthest
    /// out; of random vibration and a spectrum the sizes along X, Y and Z,
    /// whose length is the size of the whole.
    pub displacement: Vec<DVec3>,
    /// MPa.
    pub von_mises: Vec<f64>,
    /// mm/s², from outside.
    pub acceleration: Vec<f64>,
    pub worst: Option<f64>,
    pub chart: Vec<[f64; 2]>,
    pub is_rms: bool,
    /// Of a random stress: how often it comes up through zero, 1/s, and that
    /// over the number of its peaks, and how its cycles are spread.
    pub pace: Option<[Vec<f64>; 3]>,
    /// Of a run through the frequencies: cycles at the largest stress of each
    /// node that do as much, for each slope of [`SLOPES`].
    pub cycles: Option<[Vec<f64>; 5]>,
    /// Which natural motions (Hz) bring how much where it moves most.
    pub brings: Vec<[f64; 2]>,
    /// Of a sweep: how far every node goes along each axis.
    pub ways: Option<Ways>,
    pub coverage: Coverage,
}

impl Shaken {
    pub fn is_enough(&self) -> bool {
        self.coverage.verdict(true) == Verdict::Enough
    }

    pub fn warning(&self) -> Option<String> {
        (!self.is_enough()).then(|| {
            format!(
                "The highest natural frequency taken is only {:.2} times the highest frequency of \
                 the shaking: take more modes, up to at least 1.5 times",
                self.coverage.reach
            )
        })
    }
}

pub(super) fn failed(e: ResponseError) -> AnalysisError {
    match e {
        ResponseError::Stopped => AnalysisError::Stopped,
        other => AnalysisError::Solve(other.to_string()),
    }
}

/// The table of `study` with its values times `scale`; without one the same
/// value everywhere.
pub(super) fn curve(
    study: &Study,
    scale: f64,
    between: Interpolation,
) -> Result<Curve, AnalysisError> {
    if study.curve.is_empty() {
        return Ok(Curve::constant(scale));
    }
    let points = study.curve.iter().map(|[x, y]| [*x, y * scale]);
    Curve::new(points.collect(), between).map_err(failed)
}

/// What a kind of shaking works with.
struct Given<'a> {
    basis: &'a ModalBasis,
    modes: Modes,
    /// The patterns of the displacement and of the stress.
    moved: Vec<&'a [f64]>,
    stress: Vec<&'a [f64]>,
    /// Where displacements and stresses are seen from: the base that moves,
    /// or outside when only some supports do, whose motion strains the part.
    from: Frame,
    stopped: &'a dyn Fn() -> bool,
}

pub(super) fn by_kind(
    study: &Study,
    basis: &ModalBasis,
    stress: &[Vec<f64>],
    damping: &Damping,
    going: &Going,
    watch: &Watch,
) -> Result<Shaken, AnalysisError> {
    const NONE: AnalysisError = AnalysisError::BadInput("the shaking");
    let shaking = study.kind.shaking().ok_or(NONE)?;
    let stopped = || (watch.stopped)();
    let given = Given {
        basis,
        modes: basis.modes(damping)?,
        moved: basis.displacement(),
        stress: stress.iter().map(Vec::as_slice).collect(),
        from: match basis.strains(0) {
            true => Frame::Absolute,
            false => Frame::Relative,
        },
        stopped: &stopped,
    };
    // A base is given in g, loads as times their size.
    let unit = if shaking.by.axis().is_some() { G } else { 1.0 };
    let loads = |scale, between| excitations(study, basis, scale, between);
    refuse_rest(study, basis)?;
    match study.kind {
        StudyKind::Harmonic(sweep) => {
            let range = range_of(sweep);
            given.harmonic(&loads(unit, Interpolation::Linear)?, &range, sweep.rate)
        }
        StudyKind::Random(_) => {
            given.random(&loads(unit * unit, Interpolation::Log)?, going.likeness()?)
        }
        StudyKind::Shock(_) => given.shock(&loads(unit, Interpolation::Log)?, shaking, going),
        StudyKind::MotionOverTime(over) => {
            given.over_time(&loads(unit, Interpolation::Linear)?, over.end)
        }
        _ => Err(NONE),
    }
}

/// What nothing holds, or a support by itself, goes away without end at 0 Hz.
pub(super) fn refuse_rest(study: &Study, basis: &ModalBasis) -> Result<(), AnalysisError> {
    let runs_away = basis.floats() || basis.strains(0);
    if runs_away && matches!(study.kind, StudyKind::Harmonic(s) if s.from <= 0.0) {
        return Err(AnalysisError::Condition(
            "at 0 Hz this goes away without end: begin the frequencies above 0".into(),
        ));
    }
    Ok(())
}

/// Patterns at the nodes with their weights at each frequency of a sweep.
pub(super) struct Swept<'a> {
    /// Hz, rising.
    pub frequencies: &'a [f64],
    pub nodes: usize,
    pub moved: &'a [&'a [f64]],
    pub stress: &'a [&'a [f64]],
    /// Where displacements and stresses are seen from.
    pub from: Frame,
    /// Octaves a minute it runs through them; 0: it stays.
    pub rate: f64,
    /// The weights at a frequency, by its number.
    pub weights: &'a dyn Fn(usize, Quantity, Frame) -> Vec<Complex>,
}

/// The largest of a whole sweep: every node at the frequency that is worst for
/// it.
pub(super) fn worst_of(
    sweep: &Swept,
    coverage: Coverage,
    stopped: &dyn Fn() -> bool,
) -> Result<Shaken, AnalysisError> {
    let nodes = sweep.nodes;
    let mut moved = vec![DVec3::ZERO; nodes];
    let mut size = vec![0.0; nodes];
    let mut von_mises = vec![0.0; nodes];
    let mut acceleration = vec![0.0; nodes];
    let mut chart = Vec::with_capacity(sweep.frequencies.len());
    let mut ways = Ways::new(nodes);
    let mut run = (sweep.rate > 0.0).then(|| Run::new(nodes, sweep.rate));
    let swing = |patterns: &[&[f64]], i, seen: (Quantity, Frame)| {
        Swing::of(patterns, &(sweep.weights)(i, seen.0, seen.1)).map_err(failed)
    };
    let raise = |to: &mut Vec<f64>, by: Vec<f64>| {
        to.iter_mut()
            .zip(by)
            .for_each(|(t, b)| *t = kangal_field::larger(*t, b));
    };
    for (i, f) in sweep.frequencies.iter().enumerate() {
        if stopped() {
            return Err(AnalysisError::Stopped);
        }
        let own = swing(sweep.moved, i, (Quantity::Displacement, sweep.from))?;
        let far = own.largest(Form::Length);
        ways.step(&own);
        chart.push([*f, far.iter().copied().fold(0.0, kangal_field::larger)]);
        for (n, far) in far.iter().enumerate() {
            if *far > size[n] {
                size[n] = *far;
                moved[n] = farthest(&own, n);
            }
        }
        let stress = swing(sweep.stress, i, (Quantity::Displacement, sweep.from))?;
        let sizes = stress.largest(Form::VonMises);
        if let Some(run) = &mut run {
            run.step(*f, &sizes);
        }
        raise(&mut von_mises, sizes);
        // At rest nothing accelerates, and seen from outside its place
        // is no number.
        if *f > 0.0 {
            let felt = swing(sweep.moved, i, (Quantity::Acceleration, Frame::Absolute))?;
            raise(&mut acceleration, felt.largest(Form::Length));
        }
    }
    let worst = largest(&chart.iter().map(|c| c[1]).collect::<Vec<_>>());
    Ok(Shaken {
        cycles: run.map(|r| r.cycles(&von_mises)),
        brings: Vec::new(),
        ways: Some(ways),
        displacement: moved,
        von_mises,
        acceleration,
        worst: chart.get(worst).map(|c| c[0]),
        chart: thinned(chart),
        is_rms: false,
        pace: None,
        coverage,
    })
}

/// What a run through the frequencies does at every node.
struct Run {
    /// Cycles for each Hz: a frequency `f` lasts `60 df / (rate f ln 2)` s.
    each: f64,
    /// The frequency before and the stresses there.
    before: Option<(f64, Vec<f64>)>,
    /// The integral of the stress to the power of each slope.
    sums: [Vec<f64>; 5],
}

impl Run {
    fn new(nodes: usize, rate: f64) -> Run {
        Run {
            each: 60.0 / (rate * std::f64::consts::LN_2),
            before: None,
            sums: [(); 5].map(|()| vec![0.0; nodes]),
        }
    }

    fn step(&mut self, frequency: f64, stress: &[f64]) {
        if let Some((from, old)) = &self.before {
            let half = 0.5 * (frequency - from);
            for (sum, k) in self.sums.iter_mut().zip(SLOPES) {
                for (s, (a, b)) in sum.iter_mut().zip(old.iter().zip(stress)) {
                    *s += half * (a.powf(k) + b.powf(k));
                }
            }
        }
        self.before = Some((frequency, stress.to_vec()));
    }

    /// Cycles at the largest stress of each node that do as much.
    fn cycles(self, largest: &[f64]) -> [Vec<f64>; 5] {
        let mut out = self.sums;
        for (sum, k) in out.iter_mut().zip(SLOPES) {
            for (s, most) in sum.iter_mut().zip(largest) {
                *s = match *most > 0.0 {
                    true => self.each * *s / most.powf(k),
                    false => 0.0,
                };
            }
        }
        out
    }
}

fn stiff_of(stiff: Stiff) -> kangal_response::Stiff {
    match stiff {
        Stiff::ByChance => kangal_response::Stiff::ByChance,
        Stiff::ByFrequency => kangal_response::Stiff::ByFrequency,
        Stiff::ByGround => kangal_response::Stiff::ByGround,
    }
}

/// The rule by which the largest values of the motions make one.
fn rule_of(sum: Together) -> Combination {
    match sum {
        Together::ByNearness => Combination::Cqc,
        Together::Squares => Combination::Srss,
        Together::Within10 => Combination::TenPercent,
        Together::AllAtOnce => Combination::Sum,
    }
}

/// The number of the largest value.
fn largest(all: &[f64]) -> usize {
    let found = all.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1));
    found.map_or(0, |(i, _)| i)
}

fn vectors(numbers: &[f64]) -> Vec<DVec3> {
    numbers.chunks_exact(3).map(DVec3::from_slice).collect()
}

/// `points` with at most [`CHART`] of them: of each group the highest one,
/// so that no peak is lost.
fn thinned(points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let group = points.len().div_ceil(CHART).max(1);
    let highest = |g: &[[f64; 2]]| {
        let sizes: Vec<f64> = g.iter().map(|p| p[1].abs()).collect();
        g[largest(&sizes)]
    };
    points.chunks(group).map(highest).collect()
}

fn first(loads: &[Excitation]) -> Result<&Excitation, AnalysisError> {
    loads.first().ok_or(AnalysisError::BadInput("the shaking"))
}

impl Given<'_> {
    /// Of the shaking the motions stand for least.
    fn coverage(&self, highest: f64) -> Coverage {
        let all = (0..self.basis.layout().excitations)
            .map(|i| self.basis.coverage(i, &self.modes, highest));
        let taken = |c: &Coverage| c.taken.last().copied().unwrap_or(0.0);
        let least = all.min_by(|a, b| taken(a).total_cmp(&taken(b)));
        least.unwrap_or_else(|| self.basis.coverage(0, &self.modes, highest))
    }

    /// The numbers of the node in every pattern, along X, Y and Z.
    fn of_node(&self, node: usize) -> [Vec<f64>; 3] {
        [0, 1, 2].map(|axis| self.basis.at_node(node, axis))
    }

    /// The motions with the largest of `shares`, the first of which are those
    /// of the natural motions.
    fn named(&self, shares: &[f64]) -> Vec<[f64; 2]> {
        let own = shares.iter().take(self.modes.len()).enumerate();
        let mut all: Vec<[f64; 2]> = own.map(|(k, s)| [self.modes.frequency(k), *s]).collect();
        all.sort_by(|a, b| b[1].abs().total_cmp(&a[1].abs()));
        all.truncate(NAMED);
        all
    }

    fn harmonic(
        &self,
        loads: &[Excitation],
        range: &FrequencyRange,
        rate: f64,
    ) -> Result<Shaken, AnalysisError> {
        let frequencies = range.frequencies(&self.modes).map_err(failed)?;
        let run = harmonic(&self.modes, loads, &frequencies, self.stopped).map_err(failed)?;
        let sweep = Swept {
            frequencies: &frequencies,
            nodes: self.basis.shape.nodes.len(),
            moved: &self.moved,
            stress: &self.stress,
            from: self.from,
            rate,
            weights: &|i, quantity, frame| run.weights(i, quantity, frame),
        };
        let mut out = worst_of(&sweep, self.coverage(range.to), self.stopped)?;
        let at = frequencies.iter().position(|f| Some(*f) == out.worst);
        if let Some(at) = at {
            let sizes: Vec<f64> = out.displacement.iter().map(|d| d.length()).collect();
            let place = self.of_node(largest(&sizes));
            let weights = run.weights(at, Quantity::Displacement, self.from);
            out.brings = self.named(&shares_of_swing(&place, &weights).map_err(failed)?);
        }
        Ok(out)
    }

    /// `loads` have one table and know of each other as `likeness` says.
    fn random(&self, loads: &[Excitation], likeness: &Likeness) -> Result<Shaken, AnalysisError> {
        let load = first(loads)?;
        let run = random_alike(&self.modes, loads, likeness, self.stopped).map_err(failed)?;
        let rms = |patterns: &[&[f64]], form, quantity, frame| {
            run.rms(patterns, form, quantity, frame).map_err(failed)
        };
        let (still, felt) = (Quantity::Displacement, Quantity::Acceleration);
        let moved = vectors(&rms(&self.moved, Form::Single, still, self.from)?);
        let sizes: Vec<f64> = moved.iter().map(|d| d.length()).collect();
        let [from, to] = load.curve.range();
        let range = FrequencyRange {
            spacing: kangal_response::Spacing::Log,
            ..FrequencyRange::new(from, to, PIECES)
        };
        let frequencies = range.frequencies(&self.modes).map_err(failed)?;
        let mut density = vec![0.0; frequencies.len()];
        let place = self.of_node(largest(&sizes));
        let together = run.together(still, self.from);
        let brings = self.named(&shares_of_random(&place, &together).map_err(failed)?);
        for own in &place {
            let of_axis = run.density(own, still, self.from, &frequencies);
            let of_axis = of_axis.map_err(failed)?;
            density.iter_mut().zip(of_axis).for_each(|(d, o)| *d += o);
        }
        // The stress, its change and the change of that: the moments of its spectrum.
        let of = |quantity| rms(&self.stress, Form::VonMises, quantity, self.from);
        let stress = [of(still)?, of(Quantity::Velocity)?, of(felt)?];
        let middle = run
            .middle(&self.stress, Form::VonMises, self.from)
            .map_err(failed)?;
        let chart = frequencies.into_iter().zip(density).map(|(f, d)| [f, d]);
        Ok(Shaken {
            ways: None,
            displacement: moved,
            von_mises: stress[0].clone(),
            acceleration: rms(&self.moved, Form::Length, felt, Frame::Absolute)?,
            worst: None,
            chart: thinned(chart.collect()),
            is_rms: true,
            pace: Some(pace_of(stress, &middle)),
            cycles: None,
            brings,
            coverage: self.coverage(to),
        })
    }

    fn shock(
        &self,
        loads: &[Excitation],
        shaking: Shaking,
        going: &Going,
    ) -> Result<Shaken, AnalysisError> {
        let load = first(loads)?;
        let design = DesignSpectrum::new(load.curve.clone()).map_err(failed)?;
        let of = |load: &Excitation| kangal_response::Shaken {
            forces: load.forces.clone(),
            spectrum: design.clone(),
            scale: 1.0,
        };
        let shaken: Vec<_> = loads.iter().map(of).collect();
        // A support by itself strains the bodies by going its way.
        let apart = self.from == Frame::Absolute;
        if apart && shaking.ground == 0.0 {
            return Err(AnalysisError::Condition(
                "type the largest way of the ground: supports that do not shake as one strain the \
                 bodies by it, and the spectrum does not say it"
                    .into(),
            ));
        }
        let ground = Ground::of(shaking.ground, load.curve.range()[1]);
        let of = |patterns: &[&[f64]], form, quantity| {
            if apart {
                let known = (&going.unlike, ground);
                let what = (form, quantity);
                let own = (&self.modes, shaken.as_slice());
                return spectrum_unlike(own.0, own.1, known, patterns, what, self.stopped)
                    .map_err(failed);
            }
            let case = SpectrumCase {
                combination: rule_of(shaking.sum),
                stiff: stiff_of(shaking.stiff),
                ..SpectrumCase::default()
            };
            spectrum(&self.modes, &shaken, &case, patterns, (form, quantity)).map_err(failed)
        };
        let still = Quantity::Displacement;
        Ok(Shaken {
            ways: None,
            displacement: vectors(&of(&self.moved, Form::Single, still)?),
            von_mises: of(&self.stress, Form::VonMises, still)?,
            acceleration: of(&self.moved, Form::Length, Quantity::Acceleration)?,
            worst: None,
            chart: Vec::new(),
            is_rms: false,
            pace: None,
            cycles: None,
            brings: Vec::new(),
            // The end of the table is where the ground itself is read.
            coverage: self.coverage(load.curve.range()[1]),
        })
    }

    fn over_time(&self, loads: &[Excitation], end: f64) -> Result<Shaken, AnalysisError> {
        let load = first(loads)?;
        let span = TimeSpan::proposed(&self.modes, end);
        let run = transient(&self.modes, loads, span, &Start::Rest, self.stopped);
        let run = run.map_err(failed)?;
        let still = (Quantity::Displacement, self.from);
        let over = |patterns: &[&[f64]], form, seen| {
            envelope(&run, patterns, form, seen, self.stopped).map_err(failed)
        };
        let far = over(&self.moved, Form::Length, still)?;
        let at = |(node, far): (usize, &kangal_response::patterns::Largest)| {
            let weights = run.weights(far.time, still.0, still.1);
            let sum = |own: Vec<f64>| own.iter().zip(&weights).map(|(p, w)| p * w).sum::<f64>();
            DVec3::from(self.of_node(node).map(sum))
        };
        let sizes: Vec<f64> = far.iter().map(|f| f.value).collect();
        let node = largest(&sizes);
        let mut square = vec![0.0; run.times.len()];
        for own in self.of_node(node) {
            let of_axis = run.history(&own, still.0, still.1).map_err(failed)?;
            square
                .iter_mut()
                .zip(of_axis)
                .for_each(|(s, v)| *s += v * v);
        }
        let chart = run.times.iter().zip(square).map(|(t, s)| [*t, s.sqrt()]);
        let sizes = |all: Vec<kangal_response::patterns::Largest>| -> Vec<f64> {
            all.into_iter().map(|l| l.value).collect()
        };
        let felt = (Quantity::Acceleration, Frame::Absolute);
        Ok(Shaken {
            ways: None,
            displacement: far.iter().enumerate().map(at).collect(),
            von_mises: sizes(over(&self.stress, Form::VonMises, still)?),
            acceleration: sizes(over(&self.moved, Form::Length, felt)?),
            worst: far.get(node).map(|f| run.times[f.time]),
            chart: thinned(chart.collect()),
            is_rms: false,
            pace: None,
            cycles: None,
            brings: Vec::new(),
            coverage: self.coverage(highest_of(&load.curve, end)),
        })
    }
}

/// How often a random value comes up through zero, 1/s, and that over the number
/// of its peaks (S. O. Rice, Bell System Technical Journal 24, 1945), from the
/// roots of the mean squares of it, its change and the change of that; and how
/// its cycles are spread, `m1 / m0 sqrt(m2 / m4)`, with the root of the moment
/// `middle`.
fn pace_of([value, change, turn]: [Vec<f64>; 3], middle: &[f64]) -> [Vec<f64>; 3] {
    let over = |a: f64, b: f64| if b > 0.0 { a / b } else { 0.0 };
    let spread = value.iter().zip(&change).zip(&turn).zip(middle);
    let spread = spread
        .map(|(((v, c), t), m)| over(*m, *v).powi(2) * over(*c, *t))
        .collect();
    let [pace, regular] = regular_of([value, change, turn]);
    [pace, regular, spread]
}

fn regular_of([value, change, turn]: [Vec<f64>; 3]) -> [Vec<f64>; 2] {
    let over = |a: f64, b: f64| if b > 0.0 { a / b } else { 0.0 };
    let all = value.iter().zip(&change).zip(&turn);
    all.map(|((v, c), t)| {
        let pace = over(*c, *v);
        (pace / TAU, over(pace * *c, *t).min(1.0))
    })
    .unzip::<f64, f64, Vec<f64>, Vec<f64>>()
    .into()
}

/// Where node `n` is when it is farthest out.
fn farthest(own: &Swing, n: usize) -> DVec3 {
    let of = |all: &[f64]| DVec3::from_slice(&all[3 * n..3 * n + 3]);
    let (re, im) = (of(&own.re), of(&own.im));
    // |re cos a - im sin a|² is a mean and a wave of twice the angle.
    let angle = 0.5 * (-2.0 * re.dot(im)).atan2(re.dot(re) - im.dot(im));
    re * angle.cos() - im * angle.sin()
}

/// The highest frequency a table over time has something to say at, Hz: one
/// quarter of a swing in its shortest rise or fall, however many points it
/// has. A jump says something at all of them, but ever less; the motions not
/// taken follow it at rest.
fn highest_of(curve: &Curve, end: f64) -> f64 {
    // Which way it goes and for how long; a jump takes no time.
    let mut runs: Vec<(Ordering, f64)> = Vec::new();
    for w in curve.points().windows(2) {
        let length = w[1][0] - w[0][0];
        let way = match length > 0.0 {
            true => w[1][1].total_cmp(&w[0][1]),
            false => Ordering::Equal,
        };
        match runs.last_mut().filter(|r| r.0 == way) {
            Some(run) => run.1 += length,
            None => runs.push((way, length)),
        }
    }
    let changes = runs.iter().filter(|r| r.0 != Ordering::Equal);
    0.25 / changes.map(|r| r.1).fold(end, f64::min)
}

#[cfg(test)]
#[path = "shaken_tests.rs"]
mod tests;
