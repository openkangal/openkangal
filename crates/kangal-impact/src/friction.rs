// SPDX-License-Identifier: AGPL-3.0-or-later
//! Friction that falls with the speed of sliding. Design:
//! `docs/design/impact.md`, "Contact".

use crate::{ImpactError, Study};

/// Friction is less while faces slide: `friction + (at rest - friction)
/// exp(-falls v)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sliding {
    /// The coefficient of fast sliding.
    pub friction: f64,
    /// How soon it falls with the speed, s/mm.
    pub falls: f64,
}

/// The friction of a pair of faces.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Friction {
    rest: f64,
    sliding: Option<Sliding>,
}

impl Friction {
    /// With the coefficient `rest` for faces that hold, and what `study` says of
    /// sliding ones.
    pub fn of(study: &Study, rest: f64) -> Result<Friction, ImpactError> {
        let good = |v: f64| v >= 0.0 && v.is_finite();
        if !good(rest) {
            return Err(ImpactError::Input("the friction is not usable"));
        }
        if let Some(s) = study.sliding {
            if !(good(s.friction) && good(s.falls)) {
                return Err(ImpactError::Input("the friction of sliding is not usable"));
            }
        }
        // Without friction at rest there is none in motion either.
        let sliding = study.sliding.filter(|s| rest > 0.0 && s.friction < rest);
        Ok(Friction { rest, sliding })
    }

    pub fn is_there(&self) -> bool {
        self.rest > 0.0
    }

    /// The coefficient at the speed `v`, mm/s.
    pub fn at(&self, v: f64) -> f64 {
        match self.sliding {
            Some(s) => s.friction + (self.rest - s.friction) * (-s.falls * v.abs()).exp(),
            None => self.rest,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Settings;

    fn study(sliding: Option<Sliding>) -> Study {
        Study {
            sliding,
            ..Study::new(Vec::new(), Settings::until(1.0))
        }
    }

    /// 1000 N at 10 mm/s: 1000 (0.2 + 0.1 / e) N.
    #[test]
    fn it_falls_with_the_speed() {
        let slow = Sliding {
            friction: 0.2,
            falls: 0.1,
        };
        let own = Friction::of(&study(Some(slow)), 0.3).unwrap();
        assert!((1000.0 * own.at(10.0) - 236.788).abs() < 1e-3);
        assert_eq!(own.at(0.0), 0.3);
        assert!((own.at(1e6) - 0.2).abs() < 1e-12);
        assert_eq!(own.at(-10.0), own.at(10.0));
        assert_eq!(Friction::of(&study(None), 0.3).unwrap().at(10.0), 0.3);
    }

    #[test]
    fn it_never_grows() {
        let more = Sliding {
            friction: 0.5,
            falls: 0.1,
        };
        assert_eq!(Friction::of(&study(Some(more)), 0.3).unwrap().at(10.0), 0.3);
        assert!(!Friction::of(&study(Some(more)), 0.0).unwrap().is_there());
        let bad = Sliding {
            friction: -0.1,
            falls: 0.1,
        };
        assert!(Friction::of(&study(Some(bad)), 0.3).is_err());
    }
}
