// SPDX-License-Identifier: AGPL-3.0-or-later
//! A film of condensate that runs down an upright wall by its weight, smooth (after Nusselt).

const PULL: f64 = 9.80665;
/// 4 times what runs down for each metre of width over the viscosity: from here on the film
/// is turbulent and hands over more; from the first on it is wavy and hands over a little more.
const WAVY: f64 = 30.0;
const TURBULENT: f64 = 1800.0;

/// The liquid at the mean temperature of the film, and its vapour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Condensate {
    /// kg/m³.
    pub liquid: f64,
    pub vapour: f64,
    /// Pa s, W/(m K), J/(kg K).
    pub viscosity: f64,
    pub conductivity: f64,
    pub heat_capacity: f64,
    /// Heat of settling, J/kg.
    pub latent: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CondensateFilm {
    /// Mean over the height, W/(m² K).
    pub film: f64,
    /// At the foot, m.
    pub thick: f64,
    /// For each metre of width, kg/(s m).
    pub runs: f64,
    /// Four times that over the viscosity.
    pub reynolds: f64,
}

impl Condensate {
    /// On a wall `height` m high that is `colder` K colder than the vapour settles at. `None`
    /// without a height or a difference, or for no vapour lighter than its liquid.
    pub fn on_wall(&self, height: f64, colder: f64) -> Option<CondensateFilm> {
        let light = self.liquid - self.vapour;
        if !(height > 0.0 && colder > 0.0 && light > 0.0) {
            return None;
        }
        // With what the film gives off while it cools (Rohsenow).
        let latent = self.latent + 0.68 * self.heat_capacity * colder;
        let weight = self.liquid * light * PULL * latent;
        let slow = self.viscosity * self.conductivity * height * colder;
        let film = 0.943 * (weight * self.conductivity.powi(4) / slow).powf(0.25);
        let runs = film * height * colder / latent;
        let out = CondensateFilm {
            film,
            thick: (4.0 * slow / weight).powf(0.25),
            runs,
            reynolds: 4.0 * runs / self.viscosity,
        };
        out.film.is_finite().then_some(out)
    }
}

impl CondensateFilm {
    /// What to say of a film that is not smooth.
    pub fn remark(&self) -> Option<&'static str> {
        match self.reynolds {
            r if r > TURBULENT => Some(
                "the film is turbulent: it hands over more heat than the formula for a smooth \
                 one says",
            ),
            r if r > WAVY => Some("the film is wavy: it hands over up to a fifth more heat"),
            _ => None,
        }
    }
}
