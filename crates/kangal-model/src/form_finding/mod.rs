// SPDX-License-Identifier: AGPL-3.0-or-later
//! Form finding (docs/design/form-finding.md): the surface that forces give
//! between curves. A soap film, a membrane with its own tension along and
//! across a direction, a net that hangs under its own weight, or the same
//! turned over as a shell that stands.
//!
//! The curves are cut into places ([`laying`]), the net between them is
//! brought into balance (`kangal_form`), and a sheet goes through its points
//! (`kangal_kernel::gsd_surface::netted`).

mod laying;

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::gsd_surface::{curves, direction, failure, named};
use crate::wireframe::BodyOf;
use glam::DVec3;
use kangal_form::{film, hang, Cable, Film, Found, Hanging, NetError, Tension};
use kangal_kernel::gsd_surface::netted;
use kangal_kernel::interrupt;
use laying::Laid;
use serde::{Deserialize, Serialize};

/// The steps along the longest side a net may have.
pub const CELLS: [u32; 2] = [8, 64];

/// What gives the shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormKind {
    /// The same tension in all directions.
    #[default]
    Film,
    /// A tension along a direction and one across it.
    Membrane,
    /// The own weight, all pulled.
    Hanging,
    /// The hanging net turned over, all pressed.
    Standing,
}

impl FormKind {
    pub const ALL: [FormKind; 4] = [
        FormKind::Film,
        FormKind::Membrane,
        FormKind::Hanging,
        FormKind::Standing,
    ];

    /// The dialog's list, in the order of [`Self::ALL`].
    pub const LABELS: &'static [&'static str] = &[
        "opt_form_film",
        "opt_form_membrane",
        "opt_form_hanging",
        "opt_form_standing",
    ];

    /// The shape comes from a tension, not from a weight.
    pub fn is_tight(self) -> bool {
        matches!(self, FormKind::Film | FormKind::Membrane)
    }
}

/// A surface in balance between curves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FormFinding {
    #[serde(default)]
    pub kind: FormKind,
    /// One closed curve, or the first of two.
    #[serde(default)]
    pub boundary: Vec<Reference>,
    /// The curve opposite the first; both open or both closed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub second: Vec<Reference>,
    /// Without `second`: held at its four sharpest corners only, the edges
    /// between them free.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub corners_only: bool,
    /// Along which a membrane has `tension`; what is up for a net with a
    /// weight, else the part's Z.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    /// N/mm; parameter `Tension`.
    #[serde(default = "usual_tension")]
    pub tension: f64,
    /// N/mm across the direction; parameter `CrossTension`.
    #[serde(default = "usual_tension")]
    pub across: f64,
    /// MPa on one side, on the other when negative; parameter `Pressure`.
    #[serde(default)]
    pub pressure: f64,
    /// N in the cable along each free edge; parameter `Cable`.
    #[serde(default = "usual_cable")]
    pub cable: f64,
    /// mm; how far a net with a weight goes beyond its held curves;
    /// parameter `Rise`.
    #[serde(default = "usual_rise")]
    pub rise: f64,
    /// Steps of the net along the longest side; parameter `Cells`.
    #[serde(default = "usual_cells")]
    pub cells: u32,
}

fn usual_tension() -> f64 {
    1.0
}

fn usual_cable() -> f64 {
    500.0
}

fn usual_rise() -> f64 {
    20.0
}

fn usual_cells() -> u32 {
    24
}

impl Default for FormFinding {
    fn default() -> FormFinding {
        FormFinding {
            kind: FormKind::Film,
            boundary: Vec::new(),
            second: Vec::new(),
            corners_only: false,
            direction: None,
            tension: usual_tension(),
            across: usual_tension(),
            pressure: 0.0,
            cable: usual_cable(),
            rise: usual_rise(),
            cells: usual_cells(),
        }
    }
}

impl FormFinding {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        (self.boundary.iter())
            .chain(&self.second)
            .chain(&self.direction)
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        (self.boundary.iter_mut())
            .chain(&mut self.second)
            .chain(&mut self.direction)
    }

    /// Can the net have edges that nothing holds? Then a cable runs along
    /// them when it is tight.
    pub fn has_free_edges(&self) -> bool {
        self.corners_only || !self.second.is_empty()
    }
}

/// The surface of `def`.
pub fn form_finding(
    doc: &Document,
    built: &Build,
    def: &FormFinding,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    if !(CELLS[0]..=CELLS[1]).contains(&def.cells) {
        let [low, high] = CELLS;
        return Err(Failure {
            key: "err_form_cells",
            detail: Some(Detail::raw(format!("{low} - {high}"))),
        });
    }
    let chain = |refs: &[Reference]| {
        let refs: Vec<&Reference> = refs.iter().collect();
        curves(doc, built, body_of, &refs, "err_gsd_fill_curve")
    };
    let toward = match &def.direction {
        Some(r) => Some(direction(doc, built, body_of, feature, r)?),
        None => None,
    };
    let first = chain(&def.boundary)?;
    let cells = def.cells as usize;
    let laid = if def.second.is_empty() {
        laying::inside(&first, cells, def.corners_only)?
    } else {
        laying::between(&first, &chain(&def.second)?, cells)?
    };
    let found = balance(def, &laid, toward)?;
    let sheet = netted(&laid.netting(&found.net)).map_err(failure)?;
    Ok(named(feature, sheet))
}

/// The net of `laid` in balance.
fn balance(def: &FormFinding, laid: &Laid, toward: Option<DVec3>) -> Result<Found, Failure> {
    let stopped: &dyn Fn() -> bool = &interrupt::stopped;
    let up = toward.unwrap_or(DVec3::Z);
    let found = match def.kind {
        FormKind::Hanging => hang(&laid.net, &Hanging::new(-up, def.rise), stopped),
        FormKind::Standing => hang(&laid.net, &Hanging::new(up, def.rise), stopped),
        FormKind::Film | FormKind::Membrane => {
            let tension = if def.kind == FormKind::Film {
                Tension::Even(def.tension)
            } else {
                Tension::Woven {
                    direction: toward.ok_or("err_form_direction")?,
                    warp: def.tension,
                    weft: def.across,
                }
            };
            let cables = laid.free_edges().into_iter().map(|points| Cable {
                points,
                force: def.cable,
            });
            let own = Film {
                pressure: def.pressure,
                cables: cables.collect(),
                ..Film::new(tension)
            };
            film(&laid.net, &own, stopped)
        }
    };
    found.map_err(|e| unbalanced(e, def.kind))
}

/// Why no shape was found, in words. What a stopped update made is thrown
/// away, so its reason is never read.
fn unbalanced(e: NetError, kind: FormKind) -> Failure {
    match e {
        NetError::Value(what) => Failure {
            key: "err_form_value",
            detail: Some(Detail::raw(what.to_string())),
        },
        NetError::Collapses if kind.is_tight() => "err_form_collapses".into(),
        NetError::NotSettled | NetError::Stopped if kind.is_tight() => "err_form_no_balance".into(),
        NetError::NotSettled | NetError::Stopped => "err_form_no_hang".into(),
        NetError::ShortCurve
        | NetError::Unequal
        | NetError::Open
        | NetError::Fixed
        | NetError::Collapses => "err_gsd_surface_degenerate".into(),
    }
}
