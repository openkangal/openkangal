// SPDX-License-Identifier: AGPL-3.0-or-later
//! The layers of a board and how well they conduct heat (docs/design/boards.md,
//! "Layers").

use crate::error::{bad, BoardError};

/// Conductivity of copper foil, W/(mm·K).
pub const COPPER: f64 = 0.385;

/// How the copper of a layer lies in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copper {
    /// A plane with gaps in it: the copper hangs together.
    Plane,
    /// Tracks, half of them along and half across.
    Tracks,
    /// Pads that do not touch each other.
    Islands,
}

/// A layer of copper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    /// mm.
    pub thickness: f64,
    /// The part of it that is copper, 0 to 1.
    pub share: f64,
    pub copper: Copper,
}

/// All layers from the top down, and what is between them.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub layers: Vec<Layer>,
    /// The thickness of the insulation under each layer but the last, mm; one
    /// layer has it below itself.
    pub between: Vec<f64>,
    /// Of the insulation along the board and through it, W/(mm·K).
    pub laminate: [f64; 2],
}

/// A slab of the board as the equations take it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Slab {
    pub thickness: f64,
    /// The number of its layer of copper; `None`: insulation.
    pub layer: Option<usize>,
}

impl Sheet {
    /// `layers` spread evenly over a board of `thickness`: the insulation
    /// between them is equally thick everywhere.
    pub fn even(
        layers: Vec<Layer>,
        thickness: f64,
        laminate: [f64; 2],
    ) -> Result<Sheet, BoardError> {
        let copper: f64 = layers.iter().map(|l| l.thickness).sum();
        let gaps = layers.len().saturating_sub(1).max(1);
        let between = (thickness - copper) / gaps as f64;
        if layers.is_empty() || between <= 0.0 || !between.is_finite() {
            return Err(bad(format!(
                "a board of {thickness:.2} mm has no room for {} layers of copper",
                layers.len()
            )));
        }
        let sheet = Sheet {
            layers,
            between: vec![between; gaps],
            laminate,
        };
        sheet.check()?;
        Ok(sheet)
    }

    pub(crate) fn check(&self) -> Result<(), BoardError> {
        let above = |v: f64| v > 0.0 && v.is_finite();
        let good = |l: &Layer| above(l.thickness) && (0.0..=1.0).contains(&l.share);
        let gaps = self.layers.len().saturating_sub(1).max(1);
        let sound = !self.layers.is_empty()
            && self.layers.iter().all(good)
            && self.between.len() == gaps
            && self.between.iter().all(|t| above(*t))
            && self.laminate.iter().all(|k| above(*k));
        sound
            .then_some(())
            .ok_or_else(|| bad("the layers of the board"))
    }

    pub fn thickness(&self) -> f64 {
        let copper: f64 = self.layers.iter().map(|l| l.thickness).sum();
        copper + self.between.iter().sum::<f64>()
    }

    /// From the top down.
    pub(crate) fn slabs(&self) -> Vec<Slab> {
        let mut out = Vec::new();
        for (i, l) in self.layers.iter().enumerate() {
            out.push(Slab {
                thickness: l.thickness,
                layer: Some(i),
            });
            out.extend(self.between.get(i).map(|t| Slab {
                thickness: *t,
                layer: None,
            }));
        }
        out
    }

    /// How well layer `l` conducts along the board where `share` of it is
    /// copper, W/(mm·K).
    pub fn along(&self, l: &Layer, share: f64) -> f64 {
        let [k, _] = self.laminate;
        match l.copper {
            Copper::Plane => holes(COPPER, k, 1.0 - share),
            Copper::Islands => holes(k, COPPER, share),
            // Those that run the way of the heat carry it side by side; the
            // others stand in its way one after the other.
            Copper::Tracks => {
                let with = share * COPPER + (1.0 - share) * k;
                let across = 1.0 / (share / COPPER + (1.0 - share) / k);
                0.5 * (with + across)
            }
        }
    }

    /// How well slab `s` conducts through the board where `share` of it is
    /// copper.
    pub(crate) fn through(&self, s: &Slab, share: f64) -> f64 {
        match s.layer {
            Some(_) => share * COPPER + (1.0 - share) * self.laminate[1],
            None => self.laminate[1],
        }
    }

    /// Of the whole board along itself and through it, as if it were one
    /// material, W/(mm·K).
    pub fn as_one(&self) -> [f64; 2] {
        let whole = self.thickness();
        let copper = self
            .layers
            .iter()
            .map(|l| l.thickness * self.along(l, l.share));
        let rest: f64 = self.between.iter().sum::<f64>() * self.laminate[0];
        let along = (copper.sum::<f64>() + rest) / whole;
        let slabs = self.slabs();
        let resist = slabs.iter().map(|s| {
            let share = s.layer.map_or(0.0, |l| self.layers[l].share);
            s.thickness / self.through(s, share)
        });
        [along, whole / resist.sum::<f64>()]
    }
}

/// A sheet of conductivity `sheet` with round spots of `spots`, which take the
/// part `share` of it: Maxwell's formula in the plane. No mixture whose sheet
/// hangs together conducts better (docs/design/boards.md, "Layers").
fn holes(sheet: f64, spots: f64, share: f64) -> f64 {
    let (sum, more) = (sheet + spots, share * (spots - sheet));
    sheet * (sum + more) / (sum - more)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(share: f64, copper: Copper) -> Layer {
        Layer {
            thickness: 0.035,
            share,
            copper,
        }
    }

    #[test]
    fn copper_conducts_by_how_it_hangs_together() {
        let sheet = Sheet::even(vec![layer(0.5, Copper::Plane); 2], 1.6, [8e-4, 3e-4]).unwrap();
        let of = |c| sheet.along(&layer(0.5, c), 0.5);
        let [plane, tracks, islands] = [Copper::Plane, Copper::Tracks, Copper::Islands].map(of);
        assert!(
            plane > tracks && tracks > islands,
            "{plane} {tracks} {islands}"
        );
        // A third of the copper for half of it: (1 - f) / (1 + f).
        assert!((plane / COPPER - 1.0 / 3.0).abs() < 0.01, "{plane}");
        for c in [Copper::Plane, Copper::Tracks, Copper::Islands] {
            let full = sheet.along(&layer(1.0, c), 1.0);
            let none = sheet.along(&layer(0.0, c), 0.0);
            assert!((full / COPPER - 1.0).abs() < 1e-12);
            assert!((none / 8e-4 - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn the_layers_fill_the_board() {
        let four = vec![layer(1.0, Copper::Plane); 4];
        let sheet = Sheet::even(four.clone(), 1.6, [8e-4, 3e-4]).unwrap();
        assert!((sheet.thickness() - 1.6).abs() < 1e-12);
        assert_eq!(sheet.slabs().len(), 7);
        let [along, through] = sheet.as_one();
        // Four full foils in 1.6 mm.
        let want = (0.14 * COPPER + 1.46 * 8e-4) / 1.6;
        assert!((along / want - 1.0).abs() < 1e-12);
        assert!(through > 3e-4 && through < 3.5e-4);
        assert!(Sheet::even(four, 0.1, [8e-4, 3e-4]).is_err());
        assert_eq!(
            Sheet::even(vec![layer(1.0, Copper::Plane)], 1.0, [1e-3; 2])
                .unwrap()
                .slabs()
                .len(),
            2
        );
    }
}
