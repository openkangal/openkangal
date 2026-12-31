// SPDX-License-Identifier: AGPL-3.0-or-later
//! A layer of cloth in resin: bundles of fibres in warp and weft, each with
//! the waves it makes over and under the others.

use crate::inclusion::Inclusions;
use crate::stuff::Stuff;
use crate::tensor::{about_2, about_3, inverse, sum, turned_vector};
use std::f64::consts::{FRAC_PI_4, PI, TAU};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cloth {
    /// The part of the volume that is fibre, in all.
    pub share: f64,
    /// The part of a bundle that is fibre.
    pub in_bundle: f64,
    /// The part of the fibres that lies in the warp.
    pub warp: f64,
    /// How high a thread waves, from its lowest place to its highest, over the
    /// length of a wave. 0: straight.
    pub wave: f64,
    /// How far the right angle between warp and weft has closed, radians.
    /// Above 0 axis 1 lies in the middle between the threads, not along the
    /// warp.
    pub closed: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClothError {
    /// More fibre than its bundles hold.
    Full,
    /// Other shares, waves or angles than cloth has.
    Shape,
    /// A stiffness that no body has.
    Stuff,
}

impl fmt::Display for ClothError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ClothError::Full => {
                "the bundles cannot hold so much fibre: its share of the whole must be below that \
                 in a bundle"
            }
            ClothError::Shape => "no cloth has these shares, waves or angles",
            ClothError::Stuff => "a stiffness of the fibre or the resin is that of no body",
        })
    }
}

impl std::error::Error for ClothError {}

/// Places along a wave.
const PLACES: usize = 400;
/// Higher waves are no cloth, and turn the thread by more than 45 degrees.
const HIGHEST: f64 = 0.3;

/// A straight bundle along axis 1 made to wave towards axis 3. All pieces of a
/// thread carry the same pull, so their strains add up.
fn waving(bundle: &Stuff, wave: f64) -> Option<Stuff> {
    if wave == 0.0 {
        return Some(*bundle);
    }
    let part = 1.0 / PLACES as f64;
    let mut soft = [[0.0; 6]; 6];
    let mut growth = bundle.growth.map(|_| [0.0; 6]);
    // Along the thread the heat passes one piece after the other.
    let mut resists = 0.0;
    let mut across = [0.0; 2];
    for n in 0..PLACES {
        let at = TAU * (n as f64 + 0.5) * part;
        let turn = about_2((PI * wave * at.cos()).atan());
        let own = bundle.turned(&turn);
        soft = sum(1.0, &soft, part, &inverse(&own.stiffness)?);
        if let Some((all, one)) = growth.as_mut().zip(bundle.growth) {
            let one = turned_vector(&one, &turn);
            all.iter_mut().zip(one).for_each(|(a, o)| *a += part * o);
        }
        if let Some([along, beside, through]) = own.conductivity {
            resists += part / along;
            across = [across[0] + part * beside, across[1] + part * through];
        }
    }
    Some(Stuff {
        stiffness: inverse(&soft)?,
        growth,
        conductivity: bundle
            .conductivity
            .map(|_| [1.0 / resists, across[0], across[1]]),
        density: bundle.density,
    })
}

impl Cloth {
    fn is_possible(&self) -> bool {
        (0.0..1.0).contains(&self.in_bundle)
            && self.share > 0.0
            && (0.0..=1.0).contains(&self.warp)
            && (0.0..=HIGHEST).contains(&self.wave)
            && (0.0..FRAC_PI_4 * 2.0).contains(&self.closed)
    }

    /// The layer: axis 1 along the warp (or between the threads), 2 across it
    /// in the layer, 3 through it.
    pub fn layer(&self, resin: &Stuff, fibre: &Stuff) -> Result<Stuff, ClothError> {
        if !self.is_possible() {
            return Err(ClothError::Shape);
        }
        let bundles = self.share / self.in_bundle;
        if bundles > 1.0 + 1e-9 {
            return Err(ClothError::Full);
        }
        let bundles = bundles.min(1.0);
        let one_way = Inclusions {
            share: self.in_bundle,
            slender: f64::INFINITY,
        };
        let bundle = one_way.mixed(resin, fibre).ok_or(ClothError::Stuff)?;
        let thread = waving(&bundle, self.wave).ok_or(ClothError::Stuff)?;
        let half = FRAC_PI_4 - 0.5 * self.closed;
        let [warp, weft] = match self.closed > 0.0 {
            true => [-half, half],
            false => [0.0, 2.0 * half],
        };
        let parts = [
            (bundles * self.warp, thread.turned(&about_3(warp))),
            (bundles * (1.0 - self.warp), thread.turned(&about_3(weft))),
            (1.0 - bundles, *resin),
        ];
        let mut out = Stuff::beside(&parts).ok_or(ClothError::Stuff)?;
        // Through the layer the heat passes warp, weft and resin in turn.
        let through: Option<f64> = parts
            .iter()
            .map(|(share, own)| own.conductivity.map(|k| share / k[2]))
            .sum();
        if let Some((k, resists)) = out.conductivity.as_mut().zip(through) {
            k[2] = 1.0 / resists;
        }
        Ok(out)
    }

    /// `E1, E2, n12, G12` of the layer when nothing presses on it, which
    /// includes what a crossed cloth couples through its thickness.
    pub fn plane(layer: &Stuff) -> Option<[f64; 4]> {
        let own = layer.constants()?;
        Some([own.young[0], own.young[1], own.poisson[2], own.shear[2]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inclusion::tests::near;
    use crate::stuff::Constants;

    fn carbon() -> [Stuff; 2] {
        let fibre = Constants::round([230_000.0, 15_000.0, 0.2, 20_000.0, 5800.0]);
        [
            Stuff::new(&Constants::even(3500.0, 0.35), 1200.0).unwrap(),
            Stuff::new(&fibre, 1780.0).unwrap(),
        ]
    }

    const FULL: Cloth = Cloth {
        share: 0.6,
        in_bundle: 0.6,
        warp: 0.5,
        wave: 0.0,
        closed: 0.0,
    };

    /// Bundles without resin between them, by a program of its own.
    #[test]
    fn waves_make_cloth_soft() {
        let [resin, fibre] = carbon();
        for (wave, young, poisson, shear) in [
            (0.0, 73_868.0116, 0.027_032_3, 4184.3682),
            (0.05, 55_005.240, 0.035_937_4, 4158.176),
        ] {
            let layer = Cloth { wave, ..FULL }.layer(&resin, &fibre).unwrap();
            let [e1, e2, n12, g12] = Cloth::plane(&layer).unwrap();
            near(e1, young, 1e-7);
            near(e2, young, 1e-7);
            near(n12, poisson, 1e-5);
            near(g12, shear, 1e-6);
        }
        let high = Cloth { wave: 0.1, ..FULL };
        let high = high.layer(&resin, &fibre).unwrap();
        near(high.constants().unwrap().young[0], 33_480.593, 1e-7);
    }

    /// Seen between the threads a cloth is that turned by 45 degrees, and it
    /// is stiffer along them the more it closes.
    #[test]
    fn a_closed_cloth_is_stiffer_between_its_threads() {
        let [resin, fibre] = carbon();
        let of = |closed: f64| {
            let own = Cloth { closed, ..FULL }.layer(&resin, &fibre).unwrap();
            own.constants().unwrap()
        };
        let little = of(1e-9);
        near(little.young[0], 15_075.6733, 1e-6);
        near(little.poisson[2], 0.801_427_671_9, 1e-6);
        near(little.shear[2], 35_961.8733, 1e-6);
        let much = of(0.5);
        assert!(much.young[0] > 1.5 * little.young[0] && much.young[1] < little.young[1]);
    }

    #[test]
    fn what_is_no_cloth_is_refused() {
        let [resin, fibre] = carbon();
        let of = |c: Cloth| c.layer(&resin, &fibre).map(|_| ());
        assert_eq!(of(Cloth { share: 0.7, ..FULL }), Err(ClothError::Full));
        assert_eq!(of(Cloth { wave: 0.5, ..FULL }), Err(ClothError::Shape));
        let thin = Cloth { share: 0.3, ..FULL };
        let own = thin.layer(&resin, &fibre).unwrap();
        near(own.density, 0.7 * 1200.0 + 0.3 * 1780.0, 1e-12);
    }
}
