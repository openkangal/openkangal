// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal that goes by its skin, and thin coats of metal, in an alternating
//! field (docs/design/electro.md, "Metal by its skin, and coats").

use super::conductors::{refused, triangles};
use super::magnetic::MagneticCase;
use super::space::Space;
use crate::structure::BodyFace;
use crate::AnalysisError;
use kangal_electro::magnetic::{skin_depth, Coat};

/// Bodies whose faces stand for them.
#[derive(Clone, Debug, PartialEq)]
pub struct SkinRule {
    pub name: String,
    pub on: Vec<BodyFace>,
}

/// A thin sheet or layer of metal on faces of bodies in which no currents go
/// around.
#[derive(Clone, Debug, PartialEq)]
pub struct MetalCoat {
    pub name: String,
    pub on: Vec<BodyFace>,
    /// mm.
    pub thickness: f64,
    /// Ω·mm.
    pub resistivity: f64,
}

/// How a body that goes by its skin fits that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinRuleResult {
    /// mm.
    pub depth: f64,
    /// Twice its volume over its faces: the thickness of a plate, the radius
    /// of a wire, mm.
    pub thickness: f64,
}

/// A coat may be so many skins thick for its current to be even in it.
const EVEN: f64 = 1.0 / 3.0;

/// The regions that go by their skin. `conducts`: do currents go around in a
/// body?
pub(super) fn by_skin(
    rules: &[SkinRule],
    field: &MagneticCase,
    conducts: &dyn Fn(usize) -> bool,
) -> Result<Vec<u32>, AnalysisError> {
    let mut out = Vec::new();
    for r in rules {
        if r.on.is_empty() {
            return refused(&r.name, "it stands on no face");
        }
        for on in &r.on {
            if !conducts(on.body) {
                let body = &field.bodies[on.body].name;
                let why = format!("in {body} no currents go around, so it has no skin");
                return refused(&r.name, &why);
            }
            out.push(on.body as u32 + 1);
        }
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

/// The coats as the solver takes them, and what there is to say about them.
pub(super) fn coats(
    all: &[MetalCoat],
    space: &Space,
    frequency: f64,
) -> Result<(Vec<Coat>, Vec<String>), AnalysisError> {
    let (mut out, mut notes) = (Vec::new(), Vec::new());
    for c in all {
        if c.on.is_empty() {
            return refused(&c.name, "it stands on no face");
        }
        let usable = |v: f64| v > 0.0 && v.is_finite();
        if !usable(c.thickness) || !usable(c.resistivity) {
            return refused(&c.name, "its thickness or resistivity is not above 0");
        }
        let skins = c.thickness / skin_depth(frequency, 1.0, 1.0 / c.resistivity);
        if skins > EVEN {
            notes.push(format!(
                "{} is {skins:.2} skins thick; it is taken as metal so thin that its current is \
                 even across it, which holds up to a third of a skin: draw it as a body",
                c.name
            ));
        }
        let mut bodies: Vec<usize> = c.on.iter().map(|f| f.body).collect();
        bodies.sort_unstable();
        bodies.dedup();
        for body in bodies {
            let own: Vec<BodyFace> = c.on.iter().copied().filter(|f| f.body == body).collect();
            out.push(Coat {
                region: body as u32 + 1,
                faces: triangles(space, &own),
                sheet: c.thickness / c.resistivity,
            });
        }
    }
    Ok((out, notes))
}
