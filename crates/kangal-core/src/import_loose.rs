// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skins, curves and points of an imported file (docs/design/import.md,
//! "Skins and curves"): each becomes a `Surface.n`, `Curve.n` or `Point.n` in
//! a geometrical set named after its product and its layer.

use crate::doc::{Document, FeatureId, FeatureKind};
use crate::import::{step, DatumShape, ImportError, StoredSolid};
use crate::session_import::{file_name, paint};
use kangal_kernel::brep::Solid;

/// A loose body ready to go into a part.
pub(crate) struct Prepared<'a> {
    /// The name of the geometrical set it goes into.
    set: String,
    name: Option<&'a str>,
    pub kind: DatumShape,
    pub look: &'a step::Look,
}

/// The loose bodies of `model` read from `file`: a part's as they are; of an
/// assembly those of every placed part.
pub(crate) fn of_model<'a>(
    file: &str,
    model: &'a step::Model,
) -> Result<Vec<Prepared<'a>>, ImportError> {
    if model.instances.is_empty() {
        return of_parts(file, &model.parts);
    }
    let mut out = Vec::new();
    for i in &model.instances {
        for l in &model.parts[i.part].loose {
            out.push(prepared(
                file,
                &i.name,
                l,
                &l.body.transformed(&i.placement),
            )?);
        }
    }
    Ok(out)
}

/// The loose bodies of `parts`, each where it is.
pub(crate) fn of_parts<'a>(
    file: &str,
    parts: &'a [step::Part],
) -> Result<Vec<Prepared<'a>>, ImportError> {
    let all = parts
        .iter()
        .flat_map(|p| p.loose.iter().map(move |l| (p, l)));
    all.map(|(p, l)| prepared(file, &p.name, l, &l.body))
        .collect()
}

fn prepared<'a>(
    file: &str,
    product: &str,
    loose: &'a step::Loose,
    body: &Solid,
) -> Result<Prepared<'a>, ImportError> {
    let stored = StoredSolid::of(body)
        .ok_or_else(|| ImportError::new("err_step_bad_solid", "it cannot be stored".into()))?;
    Ok(Prepared {
        set: match &loose.layer {
            Some(layer) => format!("{product}, {layer}"),
            None => product.to_owned(),
        },
        name: loose.name.as_deref(),
        kind: DatumShape {
            source: file_name(file),
            shape: stored.into(),
            link: None,
        },
        look: &loose.look,
    })
}

/// Adds `loose` to `doc`, a geometrical set for each name of one, inside
/// `father` if there is one. What is in work stays so. The last set made.
pub(crate) fn add(
    doc: &mut Document,
    father: Option<FeatureId>,
    loose: Vec<Prepared>,
) -> Option<FeatureId> {
    let in_work = doc.state.in_work;
    let mut sets: Vec<(String, FeatureId)> = Vec::new();
    for l in loose {
        let set = match sets.iter().find(|s| s.0 == l.set) {
            Some(s) => s.1,
            None => {
                let id = doc.add_set_in(father);
                doc.name_body(id, Some(&l.set));
                sets.push((l.set, id));
                id
            }
        };
        let base = l.kind.base_name();
        let id = doc.add_to(Some(set), base, FeatureKind::DatumShape(l.kind));
        doc.name_body(id, l.name);
        paint(doc, id, l.look);
    }
    doc.state.in_work = in_work;
    sets.last().map(|s| s.1)
}
