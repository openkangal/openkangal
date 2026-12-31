// SPDX-License-Identifier: AGPL-3.0-or-later
//! A moulded wall whose fibres lie another way in each layer: what cooling
//! does to a flat piece of it that is free to bend (docs/design/mixtures.md,
//! "A wall of layers").

use super::{asked, refuse};
use crate::analysis::{Load, Study, MIXTURE_LAYERS};
use kangal_analysis::AnalysisError;
use kangal_composite::{Kind, Lamina, Laminate, Layer, Loads, PlyMaterial, Stack, Surroundings};
use kangal_mixture::Stuff;

/// mm: the strip whose bow is told.
pub(super) const STRIP: f64 = 100.0;

pub(super) struct Wall {
    /// Of its middle plane, along X and Y.
    pub strain: [f64; 2],
    /// Along X and Y, 1/mm.
    pub curvature: [f64; 2],
    pub thick: f64,
    /// Kelvin.
    pub cooled: f64,
}

fn all(study: &Study) -> impl Iterator<Item = &crate::analysis::Item<Load>> {
    study.loads.iter().filter(|l| match l.what {
        Load::Form(f) => f.of.id == MIXTURE_LAYERS.id,
        _ => false,
    })
}

pub(super) fn are_typed(study: &Study) -> bool {
    all(study).next().is_some()
}

/// The layer as a ply: its axes are those of the wall.
fn ply(stuff: &Stuff, name: &str, thick: f64) -> Option<PlyMaterial> {
    let own = stuff.constants()?;
    let [yz, xz, xy] = own.shear;
    let grows = stuff.grows()?;
    let lamina = Lamina {
        e1: own.young[0],
        e2: own.young[1],
        nu12: own.poisson[2],
        g12: xy,
        g13: xz,
        g23: yz,
        heat: [grows[0], grows[1]],
        moisture: [0.0; 2],
        shrink: [0.0; 2],
    };
    Some(PlyMaterial::new(name, Kind::Even, thick, lamina))
}

/// The wall of the study's Fibre Layers, made of `one_way`; none: it has no
/// such table.
pub(super) fn wall(study: &Study, one_way: &Stuff) -> Result<Option<Wall>, AnalysisError> {
    let typed: Vec<_> = all(study).collect();
    let one = match typed.as_slice() {
        [] => return Ok(None),
        [one] => *one,
        _ => {
            return Err(refuse(
                "one table holds all layers of the wall: leave one Fibre Layers in the case",
            ))
        }
    };
    let Load::Form(own) = one.what else {
        return Ok(None);
    };
    if one.rows.is_empty() {
        return Err(refuse(format!("{} has no table: type one", one.name)));
    }
    if one_way.growth.is_none() {
        return Err(refuse(
            "what cooling does to the wall needs the expansion of the resin and of the fibre: one \
             of them is not known",
        ));
    }
    let (thick, cooled) = (own.settings.get("thick"), own.settings.get("cooled"));
    let whole: f64 = one.rows.iter().map(|r| r[0]).sum();
    let odd = || refuse("a layer of the wall has a stiffness no body has");
    let mut plies = Vec::with_capacity(one.rows.len());
    for (n, row) in one.rows.iter().enumerate() {
        let mean = asked::table(row[1], row[2]).mean(one_way).ok_or_else(odd)?;
        let name = format!("Layer {}", n + 1);
        plies.push(ply(&mean, &name, thick * row[0] / whole).ok_or_else(odd)?);
    }
    let stack = Stack::new((0..plies.len()).map(|n| Layer::new(n, 0.0)).collect());
    let around = Surroundings {
        warmer: -cooled,
        moisture: 0.0,
        shrunk: false,
    };
    let own = Laminate::new(&stack, &plies)
        .and_then(|l| l.response(&Loads::default(), &around))
        .map_err(|e| refuse(e.to_string()))?;
    Ok(Some(Wall {
        strain: [own.strain[0], own.strain[1]],
        curvature: [own.curvature[0], own.curvature[1]],
        thick,
        cooled,
    }))
}

impl Wall {
    /// How high the strip bows along X and Y, mm.
    pub(super) fn bows(&self) -> [f64; 2] {
        self.curvature.map(|k| k.abs() * STRIP * STRIP / 8.0)
    }
}
