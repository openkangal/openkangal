// SPDX-License-Identifier: AGPL-3.0-or-later
//! A component as two resistances, its sides closed
//! (docs/design/cooling-items.md, "Parts as two resistances").

use crate::Link;

/// It stands on a face, makes heat inside, and gives it down to the face and
/// up to the air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// W.
    pub power: f64,
    /// K/W from inside to the face.
    pub down: f64,
    /// K/W from inside through the top to the air at `around` K; none: the top
    /// is closed.
    pub up: Option<f64>,
    pub around: f64,
}

impl Part {
    /// What it is to the face; `None`: with a closed top just its power.
    pub fn link(&self) -> Option<Link> {
        let up = self.up?;
        Some(Link::through(self.down + up, self.around + self.power * up))
    }

    /// How warm it is inside while `into` W go into the face, which is at
    /// `face` K.
    pub fn inside(&self, face: f64, into: f64) -> f64 {
        face + self.down * into
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::near;

    /// 2 K/W up and 25 K/W to 40 °C, 8 K/W down and 6 K/W to 40 °C.
    #[test]
    fn it_splits_its_heat() {
        let part = Part {
            power: 5.0,
            down: 8.0,
            up: Some(2.0 + 25.0),
            around: 40.0,
        };
        let link = part.link().unwrap();
        // The face gives everything it gets to 40 °C through 6 K/W.
        let into = (link.around - 40.0) / (1.0 / link.conducts + 6.0);
        let face = 40.0 + 6.0 * into;
        near(into, 3.2927, 2e-5);
        near(face, 59.7561, 2e-6);
        near(part.inside(face, into), 86.0976, 2e-6);
        let up = part.power - into;
        near(up, 1.7073, 3e-5);
        near(40.0 + 25.0 * up, 82.6829, 2e-6);
        assert!(Part { up: None, ..part }.link().is_none());
    }
}
