// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corners of laminates close as they cool and shrink: across the plies they get
//! thinner by more than they get shorter along them.

use crate::error::WoundError;

/// The strains free of stress from the moment the shape is held to the end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    /// The angle the wall turns by, in any unit: 180 degrees less the inside angle.
    pub turn: f64,
    /// Along the bend and through the wall, 1/K.
    pub expands: [f64; 2],
    /// Below 0 when it cools, K.
    pub warmer: f64,
    /// Below 0 when it shrinks, likewise.
    pub shrinks: [f64; 2],
}

impl Corner {
    fn sizes(&self) -> Result<[f64; 2], WoundError> {
        let of = |k: usize| (1.0 + self.expands[k] * self.warmer) * (1.0 + self.shrinks[k]);
        let out = [of(0), of(1)];
        match out.iter().all(|s| *s > 0.5 && *s < 2.0) && self.turn > 0.0 {
            true => Ok(out),
            false => Err(WoundError::bad("the strains of the corner cannot be used")),
        }
    }

    /// By how much more the wall turns then; above 0 the corner closes.
    pub fn closes(&self) -> Result<f64, WoundError> {
        let [along, through] = self.sizes()?;
        Ok(self.turn * (along / through - 1.0))
    }

    /// The turn of the tool that gives the turn drawn.
    pub fn tool(&self) -> Result<f64, WoundError> {
        let [along, through] = self.sizes()?;
        Ok(self.turn * through / along)
    }
}

/// The strains of a ply, along and across its fibres, when its resin loses the part
/// `lost` of its volume after it has set. `young`: of fibre and resin, MPa; `fibres`:
/// their share.
pub fn ply_shrinks(lost: f64, young: [f64; 2], fibres: f64) -> Result<[f64; 2], WoundError> {
    let good = (0.0..0.5).contains(&lost)
        && young.iter().all(|e| *e > 0.0)
        && (0.0..1.0).contains(&fibres);
    if !good {
        return Err(WoundError::bad("the shrinking of the resin cannot be used"));
    }
    let resin = 1.0 - fibres;
    let own = (1.0 - lost).cbrt() - 1.0;
    let stiff = young[1] * resin;
    let along = own * stiff / (young[0] * fibres + stiff);
    Ok([along, (resin * (1.0 - lost) + fibres).sqrt() - 1.0])
}
