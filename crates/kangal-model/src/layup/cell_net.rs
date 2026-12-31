// SPDX-License-Identifier: AGPL-3.0-or-later
//! Zones that are the cells of a net of curves (docs/design/composites.md,
//! "Cells of a net").

use super::build::{failed, CLOSE};
use super::Layup;
use crate::body::{Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, Reference};
use crate::surface_sweep::BodyOf;
use kangal_kernel::wireframe::Piece;
use kangal_layup::area::Area;
use kangal_layup::cells::{self, Cell};
use kangal_layup::divide::chains;
use kangal_layup::skin::Skin;
use serde::{Deserialize, Serialize};

/// Curves in two directions, each from edge to edge, such as ribs and spars.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CellNet {
    pub curves: [Option<Reference>; 2],
}

impl CellNet {
    pub fn is_empty(&self) -> bool {
        self.curves.iter().all(Option::is_none)
    }
}

pub(super) fn gone(zone: &str) -> Failure {
    Failure {
        key: "err_layup_cell",
        detail: Some(Detail::raw(zone.to_owned())),
    }
}

/// `read`: the curves of a reference, and what to say when there are none.
pub(super) fn cells(
    skin: &Skin,
    net: &CellNet,
    read: &dyn Fn(&Reference, &'static str) -> Result<Vec<Piece>, Failure>,
) -> Result<Vec<Cell>, Failure> {
    let of = |r: &Option<Reference>| match r {
        Some(r) => chains(skin, &read(r, "err_layup_net")?, CLOSE).map_err(failed),
        None => Ok(Vec::new()),
    };
    let curves = [of(&net.curves[0])?, of(&net.curves[1])?];
    if curves.iter().all(Vec::is_empty) {
        return Err("err_layup_net".into());
    }
    let whole = Area::whole(skin, CLOSE).map_err(failed)?;
    cells::cells(skin, &whole, &curves, CLOSE).map_err(failed)
}

/// The cells of the net of `def`, to make zones of them.
pub fn cells_of(
    doc: &Document,
    built: &Build,
    def: &Layup,
    body_of: BodyOf,
) -> Result<Vec<[usize; 2]>, Failure> {
    let surface = def.surface.as_ref().ok_or("err_layup_no_surface")?;
    let sheet = crate::cutting::element(doc, built, surface, body_of)?;
    let skin = Skin::new(&sheet.solid, def.flip).map_err(failed)?;
    let read = |r: &Reference, none: &'static str| -> Result<Vec<Piece>, Failure> {
        let mut geo = crate::wireframe::Geo::default();
        crate::wireframe::gather(doc, built, body_of, r, &mut geo)?;
        match geo.curves.is_empty() {
            true => Err(none.into()),
            false => Ok(geo.curves),
        }
    };
    let own = cells(&skin, &def.net, &read)?;
    Ok(own.iter().map(|c| c.at).collect())
}
