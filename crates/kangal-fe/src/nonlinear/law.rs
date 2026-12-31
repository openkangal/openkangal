// SPDX-License-Identifier: AGPL-3.0-or-later
//! The materials of a nonlinear study. Design: `docs/design/nonlinear.md`,
//! "Materials".

use super::point::OwnLaw;
use super::{Creep, Faster, NonlinearError, Relaxation, Rubber};

/// What holds beyond the last point of a hardening curve.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Beyond {
    /// The study ends there and says so.
    Refuse,
    /// The stress stays: ideally plastic from there on.
    #[default]
    Hold,
}

/// The stress at which a metal yields, over the plastic strain it has seen.
#[derive(Clone, Debug, PartialEq)]
pub struct Hardening {
    /// `[plastic strain, true stress]`; the first strain is 0. The strain
    /// rises, the stress does not fall.
    pub points: Vec<[f64; 2]>,
    pub beyond: Beyond,
    /// The part of the hardening that moves the yield surface instead of
    /// widening it, 0 (isotropic) to 1 (kinematic). It changes nothing as long
    /// as the load only rises.
    pub kinematic: f64,
    /// How it carries more when it flows fast. Static and slow studies do not
    /// read it.
    pub faster: Option<Faster>,
}

impl Hardening {
    /// Yields at `stress` and never carries more.
    pub fn ideal(stress: f64) -> Hardening {
        Hardening::table(vec![[0.0, stress]], Beyond::Hold)
    }

    /// Yields at `stress`; from there the stress rises by `tangent` per total
    /// strain (Young's modulus `young` before).
    pub fn bilinear(stress: f64, tangent: f64, young: f64) -> Hardening {
        // Total strain is the plastic one and stress / young.
        let slope = tangent / (1.0 - tangent / young);
        const FAR: f64 = 10.0;
        Hardening::table(
            vec![[0.0, stress], [FAR, stress + slope * FAR]],
            Beyond::Hold,
        )
    }

    /// Points `[plastic strain, true stress]`.
    pub fn table(points: Vec<[f64; 2]>, beyond: Beyond) -> Hardening {
        Hardening {
            points,
            beyond,
            kinematic: 0.0,
            faster: None,
        }
    }

    /// The same curve with this part of it kinematic.
    pub fn moving(mut self, part: f64) -> Hardening {
        self.kinematic = part;
        self
    }

    /// The same curve that rises with the speed of strain.
    pub fn with_speed(mut self, law: Option<Faster>) -> Hardening {
        self.faster = law;
        self
    }

    /// The last plastic strain the curve speaks of; `None` when it holds for
    /// any.
    pub fn last_strain(&self) -> Option<f64> {
        let last = self.points.last()?;
        (self.beyond == Beyond::Refuse).then_some(last[0])
    }

    fn is_usable(&self) -> bool {
        let finite = self.points.iter().flatten().all(|v| v.is_finite());
        let begins = (self.points.first()).is_some_and(|p| p[0] == 0.0 && p[1] > 0.0);
        let rises = |w: &[[f64; 2]]| w[1][0] > w[0][0] && w[1][1] >= w[0][1];
        finite
            && begins
            && self.points.windows(2).all(rises)
            && (0.0..=1.0).contains(&self.kinematic)
            && self.faster.is_none_or(|f| f.is_usable())
    }
}

/// How a body answers to being strained.
#[derive(Clone, Debug, PartialEq)]
pub enum Law {
    /// Linear in the strain; with large displacements in the logarithmic
    /// strain, so it turns with the body.
    Elastic { young: f64, poisson: f64 },
    /// Elastic up to the yield stress after von Mises, then plastic without
    /// change of volume.
    Plastic {
        young: f64,
        poisson: f64,
        hardening: Hardening,
    },
    /// Creeps in the stages that take time, and yields as well when there is a
    /// curve. The hardening has no kinematic part.
    Creeping {
        young: f64,
        poisson: f64,
        hardening: Option<Hardening>,
        creep: Creep,
    },
    /// Rubber: an energy of the strain without its change of volume, and the
    /// stiffness `bulk` against that change. Only with large displacements.
    Rubber { energy: Rubber, bulk: f64 },
    /// An elastic body or rubber whose stress falls in the stages that take
    /// time. `at_once` is its answer to a sudden strain.
    Relaxing {
        at_once: Box<Law>,
        relaxation: Relaxation,
    },
    /// Any other: see [`super::point`].
    Own(OwnLaw),
}

impl Law {
    /// Rubber of a shear modulus and a bulk modulus after Neo-Hooke.
    pub fn neo_hooke(shear: f64, bulk: f64) -> Law {
        Law::Rubber {
            energy: Rubber::mooney(0.5 * shear, 0.0),
            bulk,
        }
    }

    /// The shear modulus without strain.
    pub fn shear(&self) -> f64 {
        match self {
            Law::Elastic { young, poisson }
            | Law::Plastic { young, poisson, .. }
            | Law::Creeping { young, poisson, .. } => young / (2.0 * (1.0 + poisson)),
            Law::Rubber { energy, .. } => energy.shear(),
            Law::Relaxing { at_once, .. } => at_once.shear(),
            Law::Own(own) => own.about().shear,
        }
    }

    /// The bulk modulus without strain.
    pub fn bulk(&self) -> f64 {
        match self {
            Law::Elastic { young, poisson }
            | Law::Plastic { young, poisson, .. }
            | Law::Creeping { young, poisson, .. } => young / (3.0 * (1.0 - 2.0 * poisson)),
            Law::Rubber { bulk, .. } => *bulk,
            Law::Relaxing { at_once, .. } => at_once.bulk(),
            Law::Own(own) => own.about().bulk,
        }
    }

    /// Young's modulus without strain.
    pub fn young(&self) -> f64 {
        let (g, k) = (self.shear(), self.bulk());
        9.0 * k * g / (3.0 * k + g)
    }

    /// Poisson's ratio without strain.
    pub fn poisson(&self) -> f64 {
        let (g, k) = (self.shear(), self.bulk());
        (3.0 * k - 2.0 * g) / (2.0 * (3.0 * k + g))
    }

    pub(crate) fn hardening(&self) -> Option<&Hardening> {
        match self {
            Law::Plastic { hardening, .. } => Some(hardening),
            Law::Creeping { hardening, .. } => hardening.as_ref(),
            _ => None,
        }
    }

    pub(crate) fn creep(&self) -> Option<&Creep> {
        match self {
            Law::Creeping { creep, .. } => Some(creep),
            _ => None,
        }
    }

    /// The law without its relaxation.
    pub fn at_once(&self) -> &Law {
        match self {
            Law::Relaxing { at_once, .. } => at_once,
            own => own,
        }
    }

    pub(crate) fn relaxation(&self) -> Option<&Relaxation> {
        match self {
            Law::Relaxing { relaxation, .. } => Some(relaxation),
            _ => None,
        }
    }

    /// Does it answer otherwise when a load lasts?
    pub fn takes_time(&self) -> bool {
        match self {
            Law::Creeping { .. } | Law::Relaxing { .. } => true,
            Law::Own(own) => own.about().needs_time,
            _ => false,
        }
    }

    /// Does the time of a motion or an impact, a matter of seconds, mean
    /// nothing to it? Creep and relaxation go by the hour.
    pub fn is_slow(&self) -> bool {
        matches!(self, Law::Creeping { .. } | Law::Relaxing { .. })
    }

    /// The bulk modulus against the change of volume that the elements work
    /// out beside the law; 0 when the law answers to it itself.
    pub(super) fn bulk_beside(&self) -> f64 {
        match self {
            Law::Own(own) if !own.about().shares_volume => 0.0,
            law => law.bulk(),
        }
    }

    /// Refuses values that describe no material; `body` is named.
    pub fn check(&self, body: &str, large: bool) -> Result<(), NonlinearError> {
        match self.unusable(large) {
            None => Ok(()),
            Some(what) => Err(NonlinearError::Material {
                body: body.to_string(),
                what,
            }),
        }
    }

    /// Why the values describe no material, in words.
    pub(super) fn unusable(&self, large: bool) -> Option<&'static str> {
        let refuse = Some;
        let positive = |v: f64| v > 0.0 && v.is_finite();
        match self {
            Law::Elastic { young, poisson }
            | Law::Plastic { young, poisson, .. }
            | Law::Creeping { young, poisson, .. }
                if !positive(*young) || !(*poisson > -1.0 && *poisson < 0.5) =>
            {
                refuse("Young's modulus or Poisson's ratio is not usable")
            }
            Law::Creeping { creep, .. } if !creep.is_usable() => {
                refuse("the constants of the creep law are not usable")
            }
            Law::Creeping {
                hardening: Some(h), ..
            } if h.kinematic != 0.0 => refuse("creep goes with isotropic hardening only"),
            Law::Plastic { hardening, .. }
            | Law::Creeping {
                hardening: Some(hardening),
                ..
            } if !hardening.is_usable() => refuse(
                "the hardening curve must begin at plastic strain 0 with the yield stress, and rise",
            ),
            Law::Rubber { .. } if !large => refuse("rubber needs large displacements"),
            Law::Rubber { energy, bulk } if !(energy.is_usable() && positive(*bulk)) => {
                refuse("the constants of the rubber are not usable")
            }
            Law::Relaxing { relaxation, .. } if !relaxation.is_usable() => refuse(
                "the shares of a relaxation must be above 0 and add up to less than 1, its times \
                 above 0, and there are at most six",
            ),
            Law::Relaxing { at_once, .. } => match **at_once {
                Law::Elastic { .. } | Law::Rubber { .. } => at_once.unusable(large),
                _ => refuse("only elastic bodies and rubber relax"),
            },
            Law::Own(own) => own.unusable(),
            _ => None,
        }
    }
}
