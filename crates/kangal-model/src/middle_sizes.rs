// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sizes of a part that carry a tolerance, and the part with each of them
//! at the middle of its limits (docs/design/middle-sizes.md).

use crate::doc::{Document, FeatureKind, HoleTolerance};
use crate::params::{fields, ParamError, ParamKind, ParamRef};
use crate::sketch::Tolerance;

/// A size with a tolerance of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Toleranced {
    pub parameter: ParamRef,
    /// A length or an angle.
    pub kind: ParamKind,
    /// mm or radians, as the deviations.
    pub nominal: f64,
    pub upper: f64,
    pub lower: f64,
    /// The class of ISO 286 it carries, else empty.
    pub class: String,
}

impl Toleranced {
    /// Halfway between the two limits.
    pub fn middle(&self) -> f64 {
        self.nominal + (self.upper + self.lower) / 2.0
    }
}

/// The sizes of `doc` that carry a tolerance: dimensions of sketches and
/// diameters of holes.
pub fn toleranced(doc: &Document) -> Vec<Toleranced> {
    let mut out = Vec::new();
    for f in &doc.state.features {
        match &f.kind {
            FeatureKind::Sketch(s) => {
                for c in &s.constraints {
                    let parameter = ParamRef::feature(f.id, fields::dimension_path(c.id));
                    let Some((t, (nominal, kind))) = c.tolerance.zip(doc.param_value(&parameter))
                    else {
                        continue;
                    };
                    out.push(Toleranced {
                        parameter,
                        kind,
                        nominal,
                        upper: t.upper,
                        lower: t.lower,
                        class: String::new(),
                    });
                }
            }
            FeatureKind::Hole(h) => {
                let Some(t) = &h.tolerance else { continue };
                let Ok((upper, lower)) = t.deviations(h.diameter) else {
                    continue;
                };
                out.push(Toleranced {
                    parameter: ParamRef::feature(f.id, "Diameter"),
                    kind: ParamKind::Length,
                    nominal: h.diameter,
                    upper,
                    lower,
                    class: match t {
                        HoleTolerance::Class(class) => class.clone(),
                        HoleTolerance::Deviations { .. } => String::new(),
                    },
                });
            }
            _ => {}
        }
    }
    out
}

/// A part with its sizes in the middle.
pub struct AtMiddle {
    pub document: Document,
    /// The sizes that stay as typed, each with the reason.
    pub left: Vec<(Toleranced, ParamError)>,
}

/// A copy of `doc` in which every size with a tolerance is at the middle of its
/// limits. `doc` itself does not change.
pub fn at_middle(doc: &Document) -> AtMiddle {
    let mut document = doc.without_history();
    let mut left = Vec::new();
    for t in toleranced(doc) {
        // A size that a formula, a table or a rule sets stays: it follows what
        // drives it, and a value of its own would break that.
        match document.set_param_value(&t.parameter, t.middle()) {
            Ok(()) => set_even(&mut document, &t),
            Err(why) => left.push((t, why)),
        }
    }
    AtMiddle { document, left }
}

/// Gives the size plus-minus half its tolerance: the limits stay those of the
/// typed size, so the copy says of the made part what the original does.
fn set_even(doc: &mut Document, t: &Toleranced) {
    let half = (t.upper - t.lower) / 2.0;
    let ParamRef::Feature { feature, path } = &t.parameter else {
        return;
    };
    match doc.feature_mut(*feature).map(|f| &mut f.kind) {
        Some(FeatureKind::Sketch(s)) => {
            let id = fields::dimension_of(path);
            if let Some(c) = s.constraints.iter_mut().find(|c| Some(c.id) == id) {
                c.tolerance = Some(Tolerance {
                    upper: half,
                    lower: -half,
                });
            }
        }
        Some(FeatureKind::Hole(h)) => {
            h.tolerance = Some(HoleTolerance::Deviations {
                upper: half,
                lower: -half,
            });
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_lies_between_the_limits() {
        let of = |nominal, upper, lower| {
            Toleranced {
                parameter: ParamRef::feature(crate::doc::FeatureId(1), "Diameter"),
                kind: ParamKind::Length,
                nominal,
                upper,
                lower,
                class: String::new(),
            }
            .middle()
        };
        for (got, known) in [
            (of(20.0, 0.3, 0.1), 20.2),
            (of(20.0, 0.021, 0.0), 20.0105),
            (of(20.0, -0.007, -0.020), 19.9865),
        ] {
            assert!((got - known).abs() < 1e-12, "{got}");
        }
    }
}
