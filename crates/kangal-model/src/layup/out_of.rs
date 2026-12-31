// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies that fill a solid body from the surface on
//! (docs/design/composites.md, "Out of a solid").

use super::build::{failed, Laid};
use super::Layup;
use crate::body::{Body, Detail, Failure};
use crate::doc::FeatureId;
use crate::surface_sweep::BodyOf;
use kangal_composite::{Layer, Stack};
use kangal_layup::out_of::{core_body, fill, Cored, Filled, Rule, Squeezed, Told};
use kangal_layup::skin::Skin;
use kangal_layup::{solid, LayupError};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

fn not(v: &bool) -> bool {
    !v
}

fn nothing(v: &f64) -> bool {
    *v == 0.0
}

/// The plies follow from a solid: how.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutOf {
    /// The body whose shape is wanted; `None` until one is picked.
    pub solid: Option<FeatureId>,
    /// The layers from the surface up, over and over: `[45/-45/0/90]`; stacks of
    /// [`Layup::stacks`] may stand in it by their names.
    pub laminate: String,
    /// How much of its thickness has to lie in the solid for a ply to reach a
    /// place, from 0 to 1.
    pub inside: f64,
    /// Pieces narrower than this are left out, mm.
    pub smallest: f64,
    /// Plies that reach farther lie over those that end sooner.
    #[serde(default, skip_serializing_if = "not")]
    pub covered: bool,
    /// How much a ply may be thinner or thicker to come out even, as a share.
    #[serde(default, skip_serializing_if = "nothing")]
    pub squeeze: f64,
    /// Thickness that is laid from the other side, mm.
    #[serde(default, skip_serializing_if = "nothing")]
    pub left: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<OutOfCore>,
}

/// A core between the plies of both sides.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutOfCore {
    /// Plies between the surface and the core.
    pub under: usize,
    /// It ends where it would be thinner, mm.
    pub least: f64,
    /// The feature makes the core in place of the plies.
    #[serde(default, skip_serializing_if = "not")]
    pub body: bool,
}

impl Default for OutOf {
    fn default() -> OutOf {
        let rule = Rule::default();
        OutOf {
            solid: None,
            laminate: String::new(),
            inside: rule.inside,
            smallest: rule.smallest,
            covered: false,
            squeeze: 0.0,
            left: 0.0,
            core: None,
        }
    }
}

impl Default for OutOfCore {
    fn default() -> OutOfCore {
        OutOfCore {
            under: 4,
            least: 3.0,
            body: false,
        }
    }
}

impl OutOf {
    fn rule(&self) -> Rule {
        Rule {
            inside: self.inside,
            smallest: self.smallest,
            left: self.left,
            covered: self.covered,
            squeeze: self.squeeze,
            core: self.core.map(|c| Cored {
                under: c.under,
                least: c.least,
            }),
        }
    }
}

/// The solid the plies of a layup come from, and what is known of them.
#[derive(Clone, Debug)]
pub struct Source {
    pub solid: Arc<Body>,
    pub told: Told,
    left: f64,
    makes_core: bool,
}

impl Source {
    /// Is the core the body of the feature?
    pub(super) fn core(&self, skin: &Skin) -> Option<Result<solid::Body, LayupError>> {
        if !self.makes_core {
            return None;
        }
        let none = "the solid is nowhere high enough for a core";
        Some(match &self.told.core {
            Some(core) => core_body(skin, &self.solid.solid, core, self.left),
            None => Err(LayupError::Value(none)),
        })
    }

    /// What the plies leave out without having been asked to.
    fn remark(&self) -> Option<Failure> {
        // What the net makes of rounded edges is none.
        let hollow = self.told.beyond > 1e-3 * self.told.solid;
        let (key, detail) = match self.told.squeezed {
            _ if hollow => ("warn_layup_beyond", format!("{:.0} mm³", self.told.beyond)),
            Squeezed::TooMuch(by) => (
                "warn_layup_squeeze",
                format!("{:+.1} %", 100.0 * (by - 1.0)),
            ),
            Squeezed::Uneven => return Some("warn_layup_uneven".into()),
            _ => return None,
        };
        Some(Failure {
            key,
            detail: Some(Detail::raw(detail)),
        })
    }
}

impl Laid {
    /// What is worth a warning at the feature.
    pub fn remark(&self) -> Option<Failure> {
        self.source.as_ref().and_then(|s| s.remark())
    }
}

/// The last solid that was filled: a dialog, the core sample and the ply book
/// ask for the same one again and again.
struct Last {
    solid: Arc<Body>,
    sheet: Arc<Body>,
    flip: bool,
    def: OutOf,
    /// As the laminate reads with the named stacks.
    layers: Vec<Layer>,
    thick: Vec<f64>,
    made: Arc<Filled>,
}

static LAST: Mutex<Option<Last>> = Mutex::new(None);

pub(crate) fn forget() {
    crate::implicit::last::take(&LAST);
}

/// The plies of `def`, and where they come from.
pub(super) fn filled(
    layup: &Layup,
    def: &OutOf,
    sheet: &Arc<Body>,
    skin: &Skin,
    body_of: BodyOf,
) -> Result<(Arc<Filled>, Source), Failure> {
    let id = def.solid.ok_or("err_layup_no_solid")?;
    if def.laminate.trim().is_empty() {
        return Err("err_layup_no_layers".into());
    }
    let solid = body_of(id).ok_or("err_layup_no_solid")?;
    let stack = Stack::read_with(&def.laminate, 0, &layup.stacks).map_err(|e| failed(e.into()))?;
    if stack
        .layers
        .iter()
        .any(|l| l.material >= layup.materials.len())
    {
        return Err("err_layup_material".into());
    }
    let source = |made: &Filled| Source {
        solid: solid.clone(),
        told: made.told.clone(),
        left: def.left,
        makes_core: def.core.is_some_and(|c| c.body),
    };
    let thick: Vec<f64> = layup.materials.iter().map(|m| m.thickness).collect();
    if let Ok(last) = LAST.lock() {
        let same = |l: &&Last| {
            Arc::ptr_eq(&l.solid, &solid)
                && Arc::ptr_eq(&l.sheet, sheet)
                && l.flip == layup.flip
                && l.def == *def
                && l.layers == stack.layers
                && l.thick == thick
        };
        if let Some(l) = last.as_ref().filter(same) {
            return Ok((l.made.clone(), source(&l.made)));
        }
    }
    let made = fill(
        skin,
        &solid.solid,
        &stack.layers,
        &layup.materials,
        &def.rule(),
    );
    let made = Arc::new(made.map_err(failed)?);
    let source = source(&made);
    if let Ok(mut last) = LAST.lock() {
        *last = Some(Last {
            solid,
            sheet: sheet.clone(),
            flip: layup.flip,
            def: def.clone(),
            layers: stack.layers,
            thick,
            made: made.clone(),
        });
    }
    Ok((made, source))
}
