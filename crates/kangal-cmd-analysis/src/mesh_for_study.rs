// SPDX-License-Identifier: AGPL-3.0-or-later
//! What mesh suits a kind of study (docs/design/analysis-options.md, "Mesh"):
//! elements that bend for loads that stand still, even ones for a blow, whose
//! steps go with the shortest edge, and six along the shortest wave where the
//! part swings. Only a proposal, told with its reason: the mesh of the user
//! is changed by a click.

use crate::analysis::{ElementOrder, MeshDetail, Study, StudyKind};
use crate::i18n::{tr, Lang};
use crate::material::Material;
use crate::units::{NumberFormat, Quantity};
use std::f64::consts::{PI, TAU};

/// Elements with middle nodes along the shortest wave: its speed is then
/// wrong by less than 0.1 %.
const ALONG_WAVE: f64 = 6.0;
/// kg/mm³ times this is tonne/mm³, which goes with N and mm.
const TONNES: f64 = 1e-3;

/// What the loads of a study ask of its mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Needs {
    /// Bending and stress peaks.
    Bending,
    Blow,
    /// It is shaken up to so many Hz.
    Waves(f64),
    Smooth,
}

fn needs(study: &Study) -> Needs {
    let last = study.curve.last().map(|p| p[0]);
    match study.kind {
        StudyKind::Drop(_) | StudyKind::Impact(_) => Needs::Blow,
        StudyKind::Harmonic(s) => Needs::Waves(s.to),
        StudyKind::Random(_) | StudyKind::Shock(_) => match last {
            Some(f) if f > 0.0 => Needs::Waves(f),
            _ => Needs::Bending,
        },
        StudyKind::HeatSteady | StudyKind::HeatOverTime(_) => Needs::Smooth,
        StudyKind::FlowThrough(_) | StudyKind::FlowAround(_) => Needs::Smooth,
        _ => Needs::Bending,
    }
}

/// The length of the shortest wave at `hertz` in a wall `thick`, mm: the one
/// that bends it, or in a thick one that of sound along a bar.
fn shortest_wave(m: &Material, thick: f64, hertz: f64) -> Option<f64> {
    let (e, nu) = (m.young_modulus, m.poisson_ratio);
    let density = m.density_per_mm3() * TONNES;
    let turning = TAU * hertz;
    let bending = e * thick * thick / (12.0 * density * (1.0 - nu * nu) * turning * turning);
    let bending = 2.0 * PI * bending.sqrt().sqrt();
    let bar = (e / density).sqrt() / hertz;
    let wave = bending.min(bar);
    (wave.is_finite() && wave > 0.0).then_some(wave)
}

/// The proposal.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ForStudy {
    pub order: ElementOrder,
    pub detail: MeshDetail,
    /// The size, where the usual one is too large.
    pub size: Option<f64>,
    /// Why, in words.
    pub why: String,
}

/// A body as the proposal needs it: its material and its thinnest wall, mm.
pub(crate) type Wall<'a> = (Option<&'a Material>, f64);

/// The mesh that suits `study`; `usual` is the size proposed for the part.
pub(crate) fn for_study(
    study: &Study,
    usual: f64,
    walls: &[Wall],
    lang: Lang,
    f: &NumberFormat,
) -> ForStudy {
    let curved = |across: Option<u32>, why: String| ForStudy {
        order: ElementOrder::Parabolic,
        detail: MeshDetail {
            across,
            ..MeshDetail::default()
        },
        size: None,
        why,
    };
    let told = |key: &str| tr(lang, key).to_owned();
    match needs(study) {
        Needs::Bending => curved(Some(2), told("ana_suits_bending")),
        Needs::Smooth => curved(None, told("ana_suits_smooth")),
        Needs::Blow => ForStudy {
            order: ElementOrder::Linear,
            detail: MeshDetail {
                // No edge much shorter than the others.
                min_size: Some(usual / 2.0),
                growth: Some(1.2),
                ..MeshDetail::default()
            },
            size: None,
            why: told("ana_suits_blow"),
        },
        Needs::Waves(hertz) => {
            let waves = walls.iter();
            let waves = waves.filter_map(|(m, thick)| shortest_wave((*m)?, *thick, hertz));
            let wave = waves.fold(f64::INFINITY, f64::min);
            if !wave.is_finite() {
                return curved(None, told("ana_suits_waves_unknown"));
            }
            let why = tr(lang, "ana_suits_waves")
                .replacen("{}", &f.result(Quantity::Length, wave), 1)
                .replacen("{}", &format!("{hertz:.0}"), 1);
            ForStudy {
                size: Some(wave / ALONG_WAVE).filter(|s| *s < usual),
                ..curved(None, why)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Analysis, Fall, Sweep};

    fn steel() -> Material {
        Material {
            density: 7850.0,
            young_modulus: 210_000.0,
            poisson_ratio: 0.3,
            ..Material::BLANK
        }
    }

    fn of(kind: StudyKind, usual: f64, walls: &[Wall]) -> ForStudy {
        let study = Study {
            kind,
            ..Analysis::new().blank_study()
        };
        for_study(&study, usual, walls, Lang::En, &NumberFormat::default())
    }

    #[test]
    fn a_wave_gets_six_elements() {
        // Sound runs 5 172 m/s along a bar of steel: 2 586 mm at 2 000 Hz. A
        // wall of 2 mm bends in waves of 99.17 mm.
        let m = steel();
        assert!((shortest_wave(&m, 2.0, 2000.0).unwrap() - 99.168).abs() < 1e-3);
        assert!((shortest_wave(&m, 5000.0, 2000.0).unwrap() - 2586.097).abs() < 1e-3);
        let sweep = StudyKind::Harmonic(Sweep {
            to: 2000.0,
            ..Sweep::USUAL
        });
        let p = of(sweep, 40.0, &[(Some(&m), 2.0), (Some(&m), 50.0)]);
        assert!((p.size.unwrap() - 16.528).abs() < 1e-3);
        assert_eq!(p.order, ElementOrder::Parabolic);
        // Fine enough already.
        assert_eq!(of(sweep, 10.0, &[(Some(&m), 2.0)]).size, None);
        assert_eq!(of(sweep, 40.0, &[(None, 2.0)]).size, None);
    }

    #[test]
    fn a_blow_gets_even_elements_and_bending_curved_ones() {
        let p = of(StudyKind::Drop(Fall::USUAL), 4.0, &[]);
        assert_eq!(p.order, ElementOrder::Linear);
        assert_eq!((p.detail.min_size, p.detail.growth), (Some(2.0), Some(1.2)));
        let p = of(StudyKind::Static, 4.0, &[]);
        assert_eq!(
            (p.order, p.detail.across),
            (ElementOrder::Parabolic, Some(2))
        );
        assert!(!p.why.is_empty());
        assert!(of(StudyKind::HeatSteady, 4.0, &[]).detail.is_usual());
    }
}
