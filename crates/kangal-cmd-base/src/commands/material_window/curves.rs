// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curves of a material as the page of tables shows them: S-N curves at
//! one or more stress ratios, the stress-strain curve, creep rupture tests
//! and the curve of Larson and Miller (docs/design/materials.md, "The
//! window").

use super::points::{index_of, Setting, FIRST_CELSIUS};
use super::values::number_text;
use kangal_matdata::curve::{
    AfterEnd, AfterLast, CurveAt, FluxPart, StrainMeasure, StrainPart, StressMeasure,
};
use kangal_matdata::given::Mark;
use kangal_matdata::{
    Magnetization, MasterCurve, Material, Property, Quality, RuptureTests, SnCurves, StressStrain,
    TemperatureUnit, Unit,
};

const STRESS: [StressMeasure; 2] = [StressMeasure::Amplitude, StressMeasure::Range];
const AFTER: [AfterLast; 3] = [
    AfterLast::Refuse,
    AfterLast::Endless,
    AfterLast::Extrapolate,
];
const MEASURE: [StrainMeasure; 2] = [StrainMeasure::Engineering, StrainMeasure::True];
const PART: [StrainPart; 2] = [StrainPart::Total, StrainPart::Plastic];
const END: [AfterEnd; 2] = [AfterEnd::Refuse, AfterEnd::Hold];
const FLUX: [FluxPart; 2] = [FluxPart::Whole, FluxPart::Polarization];

/// The rows with one number beside the points of a curve.
pub(super) const RATIO: &str = "f_matw_ratio";
const CONSTANT: &str = "f_matw_larson";
const COLDEST: &str = "f_matw_coldest";
const HOTTEST: &str = "f_matw_hottest";
const SCATTER: &str = "f_matw_scatter";
pub(super) const NUMBERS: [&str; 5] = [RATIO, CONSTANT, COLDEST, HOTTEST, SCATTER];

/// The constant of Larson and Miller a new curve starts with.
const USUAL_CONSTANT: f64 = 20.0;

/// One of the curves a material can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CurveOf {
    /// S-N curves; the number counts the stress ratios, 0 the main one.
    Sn(usize),
    StressStrain,
    /// Field and flux density of soft iron.
    Flux,
    /// The same across the grain of a steel that has one.
    FluxAcross,
    /// Hours to rupture and stress for each temperature.
    Rupture,
    /// Stress and the parameter of Larson and Miller.
    Master,
}

fn new_sn(ratio: f64) -> SnCurves {
    SnCurves {
        stress: StressMeasure::Amplitude,
        stress_ratio: Some(ratio),
        unit: Unit::MPa,
        after_last: AfterLast::Refuse,
        curves: vec![CurveAt::any(&[])],
        quality: Quality::User,
        source: String::new(),
        note: String::new(),
    }
}

fn new_stress_strain() -> StressStrain {
    StressStrain {
        measure: StrainMeasure::Engineering,
        strain: StrainPart::Total,
        unit: Unit::MPa,
        after_end: AfterEnd::Refuse,
        curves: vec![CurveAt::any(&[])],
        quality: Quality::User,
        source: String::new(),
        note: String::new(),
    }
}

fn new_flux() -> Magnetization {
    Magnetization {
        part: FluxPart::Whole,
        unit: Unit::Tesla,
        curves: vec![CurveAt::any(&[])],
        across: Vec::new(),
        quality: Quality::User,
        source: String::new(),
        note: String::new(),
    }
}

fn new_rupture() -> RuptureTests {
    let at = TemperatureUnit::Celsius.to_kelvin(FIRST_CELSIUS);
    RuptureTests {
        unit: Unit::MPa,
        curves: vec![CurveAt::at(at, &[])],
        constant: None,
        scatter: 0.0,
        quality: Quality::User,
        source: String::new(),
        note: String::new(),
    }
}

fn new_master() -> MasterCurve {
    let at = TemperatureUnit::Celsius.to_kelvin(FIRST_CELSIUS);
    MasterCurve {
        constant: USUAL_CONSTANT,
        unit: Unit::MPa,
        points: Vec::new(),
        temperatures: [at, at],
        scatter: 0.0,
        quality: Quality::User,
        source: String::new(),
        note: String::new(),
    }
}

/// Kelvin as °C, without digits the difference of the scales leaves.
pub(super) fn celsius(kelvin: f64) -> f64 {
    (TemperatureUnit::Celsius.of_kelvin(kelvin) * 1e6).round() / 1e6
}

/// The S-N curves of the stress ratio `at`.
fn sn(m: &Material, at: usize) -> Option<&SnCurves> {
    match at.checked_sub(1) {
        None => m.sn_curve.as_ref(),
        Some(i) => m.sn_other_ratios.get(i),
    }
}

/// The same to change; the main one is made when there is none.
fn sn_mut(m: &mut Material, at: usize) -> Option<&mut SnCurves> {
    match at.checked_sub(1) {
        None => Some(m.sn_curve.get_or_insert_with(|| new_sn(-1.0))),
        Some(i) => m.sn_other_ratios.get_mut(i),
    }
}

/// How many stress ratios have S-N curves.
pub(super) fn ratios(m: &Material) -> usize {
    1 + m.sn_other_ratios.len()
}

/// Adds S-N curves at another stress ratio; the number of the new ones.
pub(super) fn add_ratio(m: &mut Material) -> usize {
    let taken = |r: f64| {
        let all = m.sn_curve.iter().chain(&m.sn_other_ratios);
        all.into_iter().any(|c| c.stress_ratio == Some(r))
    };
    let free = [0.0, 0.1, 0.5, -1.0].into_iter().find(|r| !taken(*r));
    let new = new_sn(free.unwrap_or(0.9));
    m.sn_other_ratios.push(new);
    m.sn_other_ratios.len()
}

impl CurveOf {
    pub fn property(self) -> Property {
        match self {
            CurveOf::Sn(_) => Property::SnCurve,
            CurveOf::StressStrain => Property::StressStrain,
            CurveOf::Flux | CurveOf::FluxAcross => Property::Magnetization,
            CurveOf::Rupture | CurveOf::Master => Property::CreepRupture,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CurveOf::FluxAcross => "B-H curve across the grain",
            CurveOf::Rupture => "Creep rupture tests",
            CurveOf::Master => "Creep rupture, Larson-Miller",
            _ => self.property().label(),
        }
    }

    /// The curves by temperature; none of the master curve, which holds for
    /// all.
    pub fn by_temperature(self, m: &Material) -> &[CurveAt] {
        match self {
            CurveOf::Sn(at) => sn(m, at).map_or(&[], |c| &c.curves),
            CurveOf::StressStrain => m.stress_strain.as_ref().map_or(&[], |c| &c.curves),
            CurveOf::Flux => m.magnetization.as_ref().map_or(&[], |c| &c.curves),
            CurveOf::FluxAcross => m.magnetization.as_ref().map_or(&[], |c| &c.across),
            CurveOf::Rupture => (m.creep_rupture.tests.as_ref()).map_or(&[], |c| &c.curves),
            CurveOf::Master => &[],
        }
    }

    /// The same to change, made when there are none.
    pub fn by_temperature_mut(self, m: &mut Material) -> Option<&mut Vec<CurveAt>> {
        match self {
            CurveOf::Sn(at) => sn_mut(m, at).map(|c| &mut c.curves),
            CurveOf::StressStrain => {
                let all = m.stress_strain.get_or_insert_with(new_stress_strain);
                Some(&mut all.curves)
            }
            CurveOf::Flux => {
                let all = m.magnetization.get_or_insert_with(new_flux);
                Some(&mut all.curves)
            }
            CurveOf::FluxAcross => {
                let all = m.magnetization.get_or_insert_with(new_flux);
                if all.across.is_empty() {
                    all.across.push(CurveAt::any(&[]));
                }
                Some(&mut all.across)
            }
            CurveOf::Rupture => {
                let all = m.creep_rupture.tests.get_or_insert_with(new_rupture);
                Some(&mut all.curves)
            }
            CurveOf::Master => None,
        }
    }

    /// The points of curve `at`.
    pub fn points(self, m: &Material, at: usize) -> Vec<[f64; 2]> {
        match self {
            CurveOf::Master => {
                (m.creep_rupture.master.as_ref()).map_or_else(Vec::new, |c| c.points.clone())
            }
            _ => (self.by_temperature(m).get(at)).map_or_else(Vec::new, |c| c.points.clone()),
        }
    }

    pub fn write(self, m: &mut Material, at: usize, points: Vec<[f64; 2]>) {
        if self == CurveOf::Master {
            let master = m.creep_rupture.master.get_or_insert_with(new_master);
            master.points = points;
        } else if let Some(c) = self.by_temperature_mut(m).and_then(|all| all.get_mut(at)) {
            c.points = points;
        }
    }

    /// Takes the whole curve away.
    pub fn clear(self, m: &mut Material) {
        match self {
            CurveOf::Sn(at) => match at.checked_sub(1) {
                // Another ratio moves up: none stands without a main curve.
                None if m.sn_other_ratios.is_empty() => m.sn_curve = None,
                None => m.sn_curve = Some(m.sn_other_ratios.remove(0)),
                Some(i) if i < m.sn_other_ratios.len() => {
                    m.sn_other_ratios.remove(i);
                }
                Some(_) => {}
            },
            CurveOf::StressStrain => m.stress_strain = None,
            CurveOf::Flux => m.magnetization = None,
            CurveOf::FluxAcross => {
                if let Some(c) = &mut m.magnetization {
                    c.across.clear();
                }
            }
            CurveOf::Rupture => m.creep_rupture.tests = None,
            CurveOf::Master => m.creep_rupture.master = None,
        }
    }

    pub fn unit(self, m: &Material) -> Unit {
        let unit = match self {
            CurveOf::Sn(at) => sn(m, at).map(|c| c.unit),
            CurveOf::StressStrain => m.stress_strain.as_ref().map(|c| c.unit),
            CurveOf::Flux | CurveOf::FluxAcross => m.magnetization.as_ref().map(|c| c.unit),
            CurveOf::Rupture => m.creep_rupture.tests.as_ref().map(|c| c.unit),
            CurveOf::Master => m.creep_rupture.master.as_ref().map(|c| c.unit),
        };
        unit.unwrap_or(match self {
            CurveOf::Flux | CurveOf::FluxAcross => Unit::Tesla,
            _ => Unit::MPa,
        })
    }

    pub fn set_unit(self, m: &mut Material, unit: Unit) {
        let to = match self {
            CurveOf::Sn(at) => sn_mut(m, at).map(|c| &mut c.unit),
            CurveOf::StressStrain => {
                let c = m.stress_strain.get_or_insert_with(new_stress_strain);
                Some(&mut c.unit)
            }
            CurveOf::Flux | CurveOf::FluxAcross => {
                Some(&mut m.magnetization.get_or_insert_with(new_flux).unit)
            }
            CurveOf::Rupture => {
                let c = m.creep_rupture.tests.get_or_insert_with(new_rupture);
                Some(&mut c.unit)
            }
            CurveOf::Master => {
                let c = m.creep_rupture.master.get_or_insert_with(new_master);
                Some(&mut c.unit)
            }
        };
        if let Some(to) = to {
            *to = unit;
        }
    }

    /// Quality, source and note of the curve, while there is one.
    pub fn mark(self, m: &mut Material) -> Option<Mark<'_>> {
        let at = match self {
            CurveOf::Sn(at) => at,
            CurveOf::StressStrain | CurveOf::Flux | CurveOf::FluxAcross | CurveOf::Master => 0,
            CurveOf::Rupture => usize::from(m.creep_rupture.master.is_some()),
        };
        let given = match self {
            CurveOf::Rupture => m.creep_rupture.tests.is_some(),
            CurveOf::Master => m.creep_rupture.master.is_some(),
            _ => true,
        };
        m.marks_mut(self.property())
            .into_iter()
            .nth(at)
            .filter(|_| given)
    }

    /// The names of the two columns; the one with a unit gets it.
    pub fn columns(self) -> [&'static str; 2] {
        match self {
            CurveOf::Sn(_) => ["Cycles", "Stress"],
            CurveOf::StressStrain => ["Strain", "Stress"],
            CurveOf::Flux | CurveOf::FluxAcross => ["Field (A/m)", "Flux density"],
            CurveOf::Rupture => ["Hours to rupture", "Stress"],
            CurveOf::Master => ["Stress", "T (C + lg t), K and h"],
        }
    }

    /// Which of the two columns has the unit: the stress or flux density.
    pub fn unit_column(self) -> usize {
        usize::from(self != CurveOf::Master)
    }

    /// Whether the axes are logarithmic.
    pub fn logarithmic(self) -> [bool; 2] {
        match self {
            CurveOf::Sn(_) | CurveOf::Rupture => [true, true],
            CurveOf::StressStrain | CurveOf::Flux | CurveOf::FluxAcross => [false, false],
            CurveOf::Master => [true, false],
        }
    }

    /// The point behind `last`, or a first one.
    pub fn next(self, last: Option<[f64; 2]>) -> [f64; 2] {
        match (self, last) {
            (CurveOf::Sn(_) | CurveOf::Rupture, Some([x, s])) => [x * 10.0, s],
            (CurveOf::Sn(_), None) => [1e4, 100.0],
            (CurveOf::Rupture, None) => [100.0, 100.0],
            (CurveOf::StressStrain, Some([e, s])) => [e + 0.01, s],
            (CurveOf::StressStrain, None) => [0.0, 0.0],
            (CurveOf::Flux | CurveOf::FluxAcross, Some([h, b])) => [h * 2.0, b * 1.1],
            (CurveOf::Flux | CurveOf::FluxAcross, None) => [100.0, 1.0],
            (CurveOf::Master, Some([s, p])) => [s * 1.5, p * 0.95],
            (CurveOf::Master, None) => [100.0, 25_000.0],
        }
    }

    /// The rows with one number, as shown; empty: not given.
    pub fn numbers(self, m: &Material) -> Vec<(&'static str, String)> {
        let text = |v: Option<f64>| v.map_or_else(String::new, number_text);
        let known = |v: f64| text((v > 0.0).then_some(v));
        match self {
            CurveOf::Sn(at) => vec![(RATIO, text(sn(m, at).and_then(|c| c.stress_ratio)))],
            CurveOf::StressStrain | CurveOf::Flux | CurveOf::FluxAcross => Vec::new(),
            CurveOf::Rupture => {
                let c = m.creep_rupture.tests.as_ref();
                vec![
                    (CONSTANT, text(c.and_then(|c| c.constant))),
                    (SCATTER, known(c.map_or(0.0, |c| c.scatter))),
                ]
            }
            CurveOf::Master => {
                let c = m.creep_rupture.master.as_ref();
                let end = |i: usize| text(c.map(|c| celsius(c.temperatures[i])));
                vec![
                    (CONSTANT, text(c.map(|c| c.constant))),
                    (COLDEST, end(0)),
                    (HOTTEST, end(1)),
                    (SCATTER, known(c.map_or(0.0, |c| c.scatter))),
                ]
            }
        }
    }

    /// Takes the number of the row `key`; `None`: it is not given.
    pub fn set_number(self, m: &mut Material, key: &str, v: Option<f64>) {
        let kelvin = |c: f64| TemperatureUnit::Celsius.to_kelvin(c);
        match self {
            CurveOf::Sn(at) => {
                if let Some(c) = sn_mut(m, at) {
                    c.stress_ratio = v;
                }
            }
            CurveOf::StressStrain | CurveOf::Flux | CurveOf::FluxAcross => {}
            CurveOf::Rupture => {
                let c = m.creep_rupture.tests.get_or_insert_with(new_rupture);
                match key {
                    CONSTANT => c.constant = v,
                    _ => c.scatter = v.unwrap_or(0.0),
                }
            }
            CurveOf::Master => {
                let c = m.creep_rupture.master.get_or_insert_with(new_master);
                match (key, v) {
                    (CONSTANT, v) => c.constant = v.unwrap_or(USUAL_CONSTANT),
                    (COLDEST, Some(v)) => c.temperatures[0] = kelvin(v),
                    (HOTTEST, Some(v)) => c.temperatures[1] = kelvin(v),
                    (SCATTER, v) => c.scatter = v.unwrap_or(0.0),
                    _ => {}
                }
            }
        }
    }

    /// What the numbers of the curve measure and what holds beyond it.
    pub fn settings(self, m: &Material) -> Vec<Setting> {
        const AFTER_KEYS: &[&str] = &["matw_refuse", "matw_endless", "matw_extrapolate"];
        const STRESS_KEYS: &[&str] = &["matw_amplitude", "matw_range"];
        const MEASURE_KEYS: &[&str] = &["matw_engineering", "matw_true"];
        const PART_KEYS: &[&str] = &["matw_total", "matw_plastic"];
        const END_KEYS: &[&str] = &["matw_refuse", "matw_hold"];
        const FLUX_KEYS: &[&str] = &["matw_flux_whole", "matw_flux_part"];
        match self {
            CurveOf::Sn(at) => sn(m, at).map_or_else(Vec::new, |c| {
                vec![
                    ("f_matw_stress", STRESS_KEYS, index_of(&STRESS, &c.stress)),
                    ("f_matw_after", AFTER_KEYS, index_of(&AFTER, &c.after_last)),
                ]
            }),
            CurveOf::StressStrain => m.stress_strain.as_ref().map_or_else(Vec::new, |c| {
                let measure = index_of(&MEASURE, &c.measure);
                vec![
                    ("f_matw_measure", MEASURE_KEYS, measure),
                    ("f_matw_strain", PART_KEYS, index_of(&PART, &c.strain)),
                    ("f_matw_end", END_KEYS, index_of(&END, &c.after_end)),
                ]
            }),
            // Both curves have one meaning, set at the first.
            CurveOf::Flux => m.magnetization.as_ref().map_or_else(Vec::new, |c| {
                vec![("f_matw_flux", FLUX_KEYS, index_of(&FLUX, &c.part))]
            }),
            CurveOf::FluxAcross | CurveOf::Rupture | CurveOf::Master => Vec::new(),
        }
    }

    pub fn set_setting(self, m: &mut Material, key: &str, selected: usize) {
        match self {
            CurveOf::Sn(at) => {
                if let Some(c) = sn_mut(m, at) {
                    match key {
                        "f_matw_stress" => c.stress = STRESS[selected.min(1)],
                        "f_matw_after" => c.after_last = AFTER[selected.min(2)],
                        _ => {}
                    }
                }
            }
            CurveOf::StressStrain => {
                if let Some(c) = &mut m.stress_strain {
                    match key {
                        "f_matw_measure" => c.measure = MEASURE[selected.min(1)],
                        "f_matw_strain" => c.strain = PART[selected.min(1)],
                        "f_matw_end" => c.after_end = END[selected.min(1)],
                        _ => {}
                    }
                }
            }
            CurveOf::Flux => {
                if let (Some(c), "f_matw_flux") = (&mut m.magnetization, key) {
                    c.part = FLUX[selected.min(1)];
                }
            }
            CurveOf::FluxAcross | CurveOf::Rupture | CurveOf::Master => {}
        }
    }
}
