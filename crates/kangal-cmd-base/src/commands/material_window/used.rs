// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where materials are used in the document, and giving the chosen one to the
//! part, to a body, or to the analysis alone.

use super::super::absent_rows::AbsentRows;
use crate::absent::{Missed, Why};
use crate::analysis::Shared;
use crate::analysis_state::current;
use crate::command::{Cell, Cx, Sheet, SheetRow};
use crate::doc::Document;
use crate::material::{self, Library, Material, Target};
use kangal_matdata::Material as Full;

/// A thing with a material: what it is called and what it has.
struct Use {
    of: String,
    material: Material,
    /// Where it can be changed from here.
    target: Option<Target>,
}

/// Where the document uses materials.
#[derive(Default)]
pub(super) struct Used {
    uses: Vec<Use>,
    /// Of a product: the components whose materials are not known.
    absent: Vec<Missed>,
}

fn of_part(doc: &Document) -> Vec<Use> {
    let table = &doc.state.materials;
    let part = table.part.iter().map(|m| Use {
        of: "Part".into(),
        material: m.clone(),
        target: Some(Target::Part),
    });
    let body = |e: &material::BodyMaterial| {
        // An entry whose body no longer exists is kept in the file and is no
        // use of the material.
        let feature = doc.feature(e.body)?;
        Some(Use {
            of: feature.name.clone(),
            material: e.material.clone(),
            target: Some(Target::Body(e.body)),
        })
    };
    part.chain(table.bodies.iter().filter_map(body)).collect()
}

fn of_analysis(cx: &Cx) -> Vec<Use> {
    let Some(a) = cx.doc.analysis() else {
        return Vec::new();
    };
    let of = |s: &crate::analysis::Study| {
        let (material, of) = match a.material_of(s) {
            Some(m) => (m.clone(), format!("{} (only here)", s.name)),
            None => {
                let source = cx.analysis.source.as_ref()?;
                let body = source.solid(a.mesh_of(s).body)?.feature;
                (source.material(body)?.clone(), s.name.clone())
            }
        };
        Some(Use {
            of,
            material,
            target: None,
        })
    };
    let has = |s: &&crate::analysis::Study| s.base(Shared::Material).is_some();
    a.studies.iter().filter(has).filter_map(of).collect()
}

/// The materials of a product with the number of solids of each.
fn of_product(cx: &Cx) -> Vec<Use> {
    let mut found: Vec<(Material, usize)> = Vec::new();
    for (_, m) in &cx.build.materials {
        match found.iter_mut().find(|f| f.0 == *m) {
            Some(f) => f.1 += 1,
            None => found.push((m.clone(), 1)),
        }
    }
    let of = |(material, count)| Use {
        of: format!("{count} solids"),
        material,
        target: None,
    };
    found.into_iter().map(of).collect()
}

impl Used {
    /// Looks through the document.
    pub fn of(cx: &Cx) -> Used {
        let mut uses = match cx.doc.is_part() {
            true => of_part(&cx.doc),
            false => of_analysis(cx),
        };
        if uses.is_empty() {
            uses = of_product(cx);
        }
        let away = AbsentRows::which(cx, &[], |a| a.why != Why::NoSolid);
        Used {
            uses,
            absent: away.list(),
        }
    }

    pub fn len(&self) -> usize {
        self.uses.len() + self.absent.len()
    }

    pub fn sheet(&self, library: &Library) -> Sheet {
        let row = |u: &Use| {
            let state = match library.find(&u.material.name) {
                None => "Not in a library",
                Some(m) if m.is_same_as(&u.material) => "As in the library",
                Some(_) => "Other values than in the library",
            };
            SheetRow::of(
                [u.of.as_str(), &u.material.name, state]
                    .map(Cell::text)
                    .to_vec(),
            )
        };
        let away = self.absent.iter().map(|m| {
            let cells = [m.component.as_str(), "", m.reason.as_str()];
            SheetRow::of(cells.map(Cell::text).to_vec())
        });
        Sheet {
            columns: ["Used by", "Material", "Values"].map(String::from).to_vec(),
            rows: self.uses.iter().map(row).chain(away).collect(),
        }
    }

    /// The material used by row `at`.
    pub fn material(&self, at: usize) -> Option<&Material> {
        self.uses.get(at).map(|u| &u.material)
    }

    /// Gives every use of a changed material the values of the library, as
    /// one undo step; false when there is none here.
    pub fn renew(&self, cx: &mut Cx, library: &Library) -> bool {
        let mut any = false;
        for u in &self.uses {
            let Some(target) = u.target else { continue };
            let Some(now) = library.find(&u.material.name) else {
                continue;
            };
            if now.is_same_as(&u.material) || !now.is_valid() {
                continue;
            }
            if !any {
                cx.doc.checkpoint();
                any = true;
            }
            cx.doc.state.materials.set(target, Some(now));
        }
        any
    }
}

/// Gives `m` to the part or a body of it; in an analysis to the current study
/// alone.
pub(super) fn assign(cx: &mut Cx, m: &Full, target: Target) -> Result<(), &'static str> {
    let m = Material::from_data(m);
    if !m.is_valid() {
        return Err("err_matw_no_density");
    }
    if cx.doc.is_part() {
        if cx.doc.state.materials.own(target) != Some(&m) {
            material::apply(&mut cx.doc, &[target], Some(&m));
        }
        return Ok(());
    }
    let Some(a) = cx.doc.analysis() else {
        return Err("err_material_part_only");
    };
    let mut next = a.clone();
    let study = current(a, &cx.analysis).ok_or("err_ana_no_study")?.id;
    next.set_material(study, Some(m));
    if *a != next {
        cx.doc.checkpoint();
        if let Some(a) = cx.doc.analysis_mut() {
            *a = next;
        }
    }
    Ok(())
}
