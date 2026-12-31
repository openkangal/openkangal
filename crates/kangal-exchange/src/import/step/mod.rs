// SPDX-License-Identifier: AGPL-3.0-or-later
//! STEP import (ISO 10303-21; AP203, AP214, AP242): parts and assemblies of
//! analytic B-rep solids.
//!
//! - [`parse`]: the tokenizer and the entity graph.
//! - [`brep`]: the B-rep entities to kernel solids, with cheap healing.
//! - this file: units, and the product structure: which product
//!   definitions hold solids (parts), and where the next assembly usage
//!   occurrences place them in the root product (flattened: a
//!   sub-assembly's parts are placed in the root directly).
//! - [`loose`]: skins, curves and points that are no solid.
//! - [`free_curves`]: where a curve without an edge begins and ends.
//! - [`style`]: the colours a file gives faces and solids.
//! - [`damage`]: records that cannot be read, a file that was cut off.

pub mod analytic;
pub mod brep;
pub mod damage;
mod free_curves;
pub mod gaps;
pub(crate) mod loose;
mod outline;
pub mod parse;
mod remark;
pub mod spline;
mod stated;
pub mod style;

use super::taken::{Limit, Taking};
use super::ImportError;
use gaps::Healed;
use glam::DMat3;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Frame;
use kangal_kernel::transform::Transform;
pub use loose::Loose;
use loose::Wanted;
pub use outline::{outline, Listed};
use parse::{Graph, Param};
pub use remark::Lacking;
use std::collections::{HashMap, HashSet};

/// The units of a representation context, as factors to millimetres and
/// radians, its distance uncertainty in mm and the one the file states.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Units {
    pub length: f64,
    pub angle: f64,
    pub uncertainty: f64,
    pub stated: Option<f64>,
    /// Does the file say the length unit?
    pub named: bool,
}

impl Default for Units {
    fn default() -> Self {
        Units {
            length: 1.0,
            angle: 1.0,
            uncertainty: kangal_kernel::tol::LINEAR,
            stated: None,
            named: false,
        }
    }
}

fn si_prefix(p: &str) -> f64 {
    match p {
        "EXA" => 1e18,
        "PETA" => 1e15,
        "TERA" => 1e12,
        "GIGA" => 1e9,
        "MEGA" => 1e6,
        "KILO" => 1e3,
        "HECTO" => 1e2,
        "DECA" => 1e1,
        "DECI" => 1e-1,
        "CENTI" => 1e-2,
        "MILLI" => 1e-3,
        "MICRO" => 1e-6,
        "NANO" => 1e-9,
        "PICO" => 1e-12,
        "FEMTO" => 1e-15,
        "ATTO" => 1e-18,
        _ => 1.0,
    }
}

/// The factor of unit `id`: to millimetres for a length unit, to radians
/// for a plane angle unit (`depth` guards against loops).
fn unit_factor(g: &Graph, id: u64, depth: usize) -> Option<f64> {
    let e = g.get(id)?;
    if depth > 8 {
        return None;
    }
    if let Some(si) = e.record("SI_UNIT") {
        let prefix = si
            .params
            .first()
            .and_then(Param::as_enum)
            .map_or(1.0, si_prefix);
        let name = si.params.get(1).and_then(Param::as_enum)?;
        return Some(match name {
            "METRE" => prefix * 1000.0,
            "RADIAN" => prefix,
            _ => prefix,
        });
    }
    if let Some(c) = e.record("CONVERSION_BASED_UNIT") {
        let m = g.get(c.params.get(1)?.as_ref_id()?)?;
        let r = m
            .records
            .iter()
            .find(|r| r.name.ends_with("MEASURE_WITH_UNIT") && r.params.len() >= 2)?;
        let value = r.params[0].as_f64()?;
        let base = unit_factor(g, r.params[1].as_ref_id()?, depth + 1)?;
        return Some(value * base);
    }
    None
}

/// The units of a file that names none: the length in the one asked for.
fn no_units(g: &Graph) -> Units {
    Units {
        length: g.unnamed,
        ..Units::default()
    }
}

/// The units of representation context `ctx`.
pub fn units_of(g: &Graph, ctx: u64) -> Units {
    let mut u = no_units(g);
    let Some(e) = g.get(ctx) else { return u };
    if let Some(r) = e.record("GLOBAL_UNIT_ASSIGNED_CONTEXT") {
        for id in r
            .params
            .first()
            .and_then(Param::as_list)
            .unwrap_or(&[])
            .iter()
            .filter_map(Param::as_ref_id)
        {
            let Some(unit) = g.get(id) else { continue };
            if unit.is("LENGTH_UNIT") {
                if let Some(f) = unit_factor(g, id, 0) {
                    u.length = f;
                    u.named = true;
                }
            } else if unit.is("PLANE_ANGLE_UNIT") {
                if let Some(f) = unit_factor(g, id, 0) {
                    u.angle = f;
                }
            }
        }
    }
    if let Some(r) = e.record("GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT") {
        let first = r
            .params
            .first()
            .and_then(Param::as_list)
            .and_then(|l| l.first())
            .and_then(Param::as_ref_id)
            .and_then(|id| g.get(id))
            .and_then(|m| m.record("UNCERTAINTY_MEASURE_WITH_UNIT"))
            .and_then(|m| m.params.first())
            .and_then(Param::as_f64);
        if let Some(v) = first {
            u.uncertainty = v * u.length;
            u.stated = Some(u.uncertainty);
        }
    }
    u
}

/// A part of the file: a product definition and its solids.
#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    /// The first solid, the only one of most parts, and its own name. Without
    /// a face when the part has loose bodies alone.
    pub solid: Solid,
    pub body_name: Option<String>,
    /// The colours the file paints it with, and the material of the part.
    pub look: Look,
    /// The other solids: bodies beside the first.
    pub more: Vec<PartBody>,
    /// Its skins, curves and points that are no solid.
    pub loose: Vec<Loose>,
    /// What there is to know about them, a sentence each.
    pub notes: Vec<String>,
    /// What was done to its edges and surfaces to hold it together.
    pub healed: Healed,
    /// How far its edges were allowed to lie off their faces.
    pub limit: Limit,
}

/// A solid of a part, with its name in the file and its colours.
#[derive(Clone, Debug, Default)]
pub struct PartBody {
    pub name: Option<String>,
    pub solid: Solid,
    pub look: Look,
}

impl Part {
    /// Every solid of the part: its own name in the file, and its colours.
    pub fn bodies(&self) -> impl Iterator<Item = (Option<&str>, &Solid, &Look)> {
        let first = (self.body_name.as_deref(), &self.solid, &self.look);
        let more = self.more.iter();
        (std::iter::once(first).filter(|b| !b.1.faces.is_empty()))
            .chain(more.map(|b| (b.name.as_deref(), &b.solid, &b.look)))
    }

    /// Its solids as one, a lump for each.
    pub fn whole(&self) -> Solid {
        Solid::side_by_side(&self.bodies().map(|b| b.1).collect::<Vec<_>>())
    }
}

/// A solid of the file that does not hold together: the others open without
/// it.
#[derive(Clone, Debug, PartialEq)]
pub struct Refused {
    /// Its name in the file, that of its product when it has none.
    pub name: String,
    pub why: ImportError,
}

/// How far the reading of a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reached<'a> {
    /// The solid being read.
    pub solid: &'a str,
    /// Its faces read so far, and all of them.
    pub done: usize,
    pub faces: usize,
}

/// Who hears how far the reading is.
pub type Tell<'a> = &'a dyn Fn(Reached);

/// The colours of a part's solid, as the file gives them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// The whole solid's colour (a styled solid, or every lump styled alike).
    pub body: Option<[u8; 3]>,
    /// Faces painted otherwise: (face index in the solid, colour).
    pub faces: Vec<(usize, [u8; 3])>,
    /// The name of its material (a `MATERIAL_DESIGNATION` of its product).
    pub material: Option<String>,
}

/// A placed part of an assembly.
#[derive(Clone, Debug)]
pub struct Instance {
    /// The instance name the file gives (`Pin.2`).
    pub name: String,
    pub part: usize,
    /// From the part's frame to the root product's.
    pub placement: Transform,
}

/// What a STEP file holds.
#[derive(Clone, Debug)]
pub struct Model {
    /// The root product's name (the part's, for a part).
    pub name: String,
    pub parts: Vec<Part>,
    /// Empty for a file of one part (no assembly).
    pub instances: Vec<Instance>,
    /// The product structure as the file nests it: the root product first,
    /// then its sub-products (empty for a file of one part). `instances`
    /// is the same structure flattened.
    pub assemblies: Vec<Assembly>,
    /// The solids left out, with the reason.
    pub refused: Vec<Refused>,
    /// What the file says less than it should.
    pub lacking: Lacking,
}

/// A product of the file that holds others (the root or a sub-product).
#[derive(Clone, Debug)]
pub struct Assembly {
    pub name: String,
    pub children: Vec<Child>,
}

/// One instance in an [`Assembly`]: its name, where it is in its parent
/// and what it is.
#[derive(Clone, Debug)]
pub struct Child {
    /// The instance name the file gives (`Pin.2`).
    pub name: String,
    /// From the child's frame to the parent's.
    pub placement: Transform,
    pub of: Of,
}

/// What an instance is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    /// `Model::parts[i]`.
    Part(usize),
    /// `Model::assemblies[i]`.
    Assembly(usize),
}

fn ref_at(g: &Graph, id: u64, name: &str, i: usize) -> Option<u64> {
    g.get(id)?.record(name)?.params.get(i)?.as_ref_id()
}

/// The product definitions in the file: any entity with a record whose
/// name starts so (with associated documents, ...).
fn product_definitions(g: &Graph) -> Vec<u64> {
    let mut ids: Vec<u64> = g
        .entities
        .iter()
        .filter(|(_, e)| e.records.iter().any(|r| is_pd(&r.name)))
        .map(|(id, _)| *id)
        .collect();
    ids.sort_unstable();
    ids
}

fn is_pd(name: &str) -> bool {
    name == "PRODUCT_DEFINITION" || name == "PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS"
}

fn pd_params(g: &Graph, id: u64) -> Option<&[Param]> {
    g.get(id)?
        .records
        .iter()
        .find(|r| is_pd(&r.name))
        .map(|r| r.params.as_slice())
}

/// The name of product definition `pd`: its product's id, else its name.
fn pd_name(g: &Graph, pd: u64) -> Option<String> {
    let formation = pd_params(g, pd)?.get(2)?.as_ref_id()?;
    let f = g.get(formation)?;
    let product = f.records.first()?.params.get(2)?.as_ref_id()?;
    let p = g.get(product)?.record("PRODUCT")?;
    let id = p.params.first()?.as_str()?.trim();
    let name = p.params.get(1).and_then(Param::as_str).unwrap_or("").trim();
    Some(if id.is_empty() { name } else { id }.to_owned()).filter(|s| !s.is_empty())
}

/// The shape representations of a product definition (or of a next
/// assembly usage occurrence): through PRODUCT_DEFINITION_SHAPE and
/// SHAPE_DEFINITION_REPRESENTATION.
fn shape_reps(g: &Graph, of: u64) -> Vec<u64> {
    let pds: HashSet<u64> = g
        .all("PRODUCT_DEFINITION_SHAPE")
        .into_iter()
        .filter(|&s| ref_at(g, s, "PRODUCT_DEFINITION_SHAPE", 2) == Some(of))
        .collect();
    g.all("SHAPE_DEFINITION_REPRESENTATION")
        .into_iter()
        .filter(|&d| {
            ref_at(g, d, "SHAPE_DEFINITION_REPRESENTATION", 0).is_some_and(|s| pds.contains(&s))
        })
        .filter_map(|d| ref_at(g, d, "SHAPE_DEFINITION_REPRESENTATION", 1))
        .collect()
}

/// The parameters of a representation (any `*_REPRESENTATION` record:
/// name, items, context).
fn rep_params(g: &Graph, id: u64) -> Option<&[Param]> {
    g.get(id)?
        .records
        .iter()
        .find(|r| r.name.ends_with("REPRESENTATION") && r.params.len() >= 3)
        .map(|r| r.params.as_slice())
}

const BREPS: [&str; 2] = ["MANIFOLD_SOLID_BREP", "BREP_WITH_VOIDS"];

fn is_brep(g: &Graph, id: u64) -> bool {
    g.get(id).is_some_and(|e| BREPS.iter().any(|b| e.is(b)))
}

/// The solid breps and the loose bodies of representation `rep` and of the
/// representations it is tied to without a transformation, with the units of
/// their context.
fn items_below(g: &Graph, rep: u64) -> Vec<(u64, Units)> {
    let asked = Taking::default();
    let shows = |item| is_brep(g, item) || loose::wanted(g, item, asked) == Wanted::Yes;
    items_of(g, rep, &shows)
}

/// The items of `rep` and of those it is tied to that are `wanted`.
fn items_of(g: &Graph, rep: u64, wanted: &dyn Fn(u64) -> bool) -> Vec<(u64, Units)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut todo = vec![rep];
    let plain: Vec<(u64, u64)> = g
        .all("REPRESENTATION_RELATIONSHIP")
        .into_iter()
        .chain(g.all("SHAPE_REPRESENTATION_RELATIONSHIP"))
        .filter(|&id| {
            let e = g.get(id).unwrap();
            !e.is("REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION")
        })
        .filter_map(|id| {
            let e = g.get(id)?;
            let r = e
                .record("REPRESENTATION_RELATIONSHIP")
                .or_else(|| e.record("SHAPE_REPRESENTATION_RELATIONSHIP"))?;
            Some((r.params.get(2)?.as_ref_id()?, r.params.get(3)?.as_ref_id()?))
        })
        .collect();
    while let Some(r) = todo.pop() {
        if !seen.insert(r) {
            continue;
        }
        if let Some(ps) = rep_params(g, r) {
            let units = ps
                .get(2)
                .and_then(Param::as_ref_id)
                .map_or_else(|| no_units(g), |c| units_of(g, c));
            for item in ps
                .get(1)
                .and_then(Param::as_list)
                .unwrap_or(&[])
                .iter()
                .filter_map(Param::as_ref_id)
            {
                if wanted(item) {
                    out.push((item, units));
                }
            }
        }
        for &(a, b) in &plain {
            if a == r {
                todo.push(b);
            }
            if b == r {
                todo.push(a);
            }
        }
    }
    out.sort_by_key(|b| b.0);
    out.dedup_by_key(|b| b.0);
    out
}

/// The frame of an `AXIS2_PLACEMENT_3D` as a transformation (local to
/// world).
fn frame_transform(g: &Graph, id: u64, units: Units) -> Option<Transform> {
    let r = brep::Reader::new(g, units, Taking::default());
    let f: Frame = r.placement(id).ok()?;
    Transform::from_parts(DMat3::from_cols(f.x, f.y, f.z), f.origin)
}

/// The placement of the child of NAUO `nauo` in its parent `parent` (a
/// product definition), from its CONTEXT_DEPENDENT_SHAPE_REPRESENTATION.
fn placement_of(g: &Graph, nauo: u64, parent: u64) -> Option<Transform> {
    let reps = shape_reps(g, parent);
    let pds: HashSet<u64> = g
        .all("PRODUCT_DEFINITION_SHAPE")
        .into_iter()
        .filter(|&s| ref_at(g, s, "PRODUCT_DEFINITION_SHAPE", 2) == Some(nauo))
        .collect();
    let cdsr = g
        .all("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION")
        .into_iter()
        .find(|&c| {
            ref_at(g, c, "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION", 1)
                .is_some_and(|s| pds.contains(&s))
        })?;
    let rel = ref_at(g, cdsr, "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION", 0)?;
    let rel_e = g.get(rel)?;
    let rr = rel_e.record("REPRESENTATION_RELATIONSHIP")?;
    let rep_1 = rr.params.get(2)?.as_ref_id()?;
    let rep_2 = rr.params.get(3)?.as_ref_id()?;
    let idt = rel_e
        .record("REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION")?
        .params
        .first()?
        .as_ref_id()?;
    let it = g.get(idt)?.record("ITEM_DEFINED_TRANSFORMATION")?;
    let mut item_child = it.params.get(2)?.as_ref_id()?;
    let mut item_parent = it.params.get(3)?.as_ref_id()?;
    let (mut child_rep, mut parent_rep) = (rep_1, rep_2);
    // rep_1 is the child's as a rule (the recommended practices);
    // some writers turn it round.
    if reps.contains(&rep_1) && !reps.contains(&rep_2) {
        std::mem::swap(&mut item_child, &mut item_parent);
        std::mem::swap(&mut child_rep, &mut parent_rep);
    }
    let units = |rep: u64| {
        rep_params(g, rep)
            .and_then(|ps| ps.get(2)?.as_ref_id())
            .map_or_else(|| no_units(g), |c| units_of(g, c))
    };
    let from = frame_transform(g, item_child, units(child_rep))?;
    let to = frame_transform(g, item_parent, units(parent_rep))?;
    Some(from.inverse().then(&to))
}

/// The most parts an assembly may place, those of its sub-assemblies counted
/// wherever they stand.
const MOST_INSTANCES: usize = 200_000;

/// Reads a STEP file.
pub fn read(bytes: &[u8], file_name: &str) -> Result<Model, ImportError> {
    read_telling(bytes, file_name, Taking::default(), &|_| ())
}

/// [`read`] as `how` asks, saying how far it is. It stops where the kernel's operations do
/// ([`kangal_kernel::interrupt`]). A solid that is refused is left out and named;
/// the file is refused when none is left.
pub fn read_telling(
    bytes: &[u8],
    file_name: &str,
    how: Taking,
    tell: Tell,
) -> Result<Model, ImportError> {
    read_without(bytes, file_name, how, &HashSet::new(), tell)
}

/// [`read_telling`] without the shapes of the products `leave` ([`Listed::id`]):
/// they are not translated. A product none of whose parts is wanted is not
/// there either.
pub fn read_without(
    bytes: &[u8],
    file_name: &str,
    how: Taking,
    leave: &HashSet<u64>,
    tell: Tell,
) -> Result<Model, ImportError> {
    let mut g = parse::parse(bytes)?;
    g.unnamed = how.unit.mm();
    let g = g;
    let mut lacking = Lacking {
        damage: g.damage.clone(),
        ..Lacking::default()
    };
    let nothing = |refused: Vec<Refused>| {
        // A file with a hole gives the hole as the reason.
        let damage = g.damage.refusal();
        damage.or(first(refused)).unwrap_or_else(|| no_solid(&g))
    };
    let marks = Marks {
        colours: style::colours(&g),
        layers: loose::layers(&g),
    };
    // Those the person does not want are counted and passed over.
    let mut skipped = HashSet::new();
    let mut unwanted = |items: &mut Vec<(u64, Units)>| {
        items.retain(|i| {
            let off = loose::wanted(&g, i.0, how) == Wanted::SwitchedOff;
            if off {
                skipped.insert(i.0);
            }
            !off
        })
    };
    let pds = product_definitions(&g);
    // The solids of every product definition that holds some.
    let mut part_of: HashMap<u64, usize> = HashMap::new();
    let mut parts = Vec::new();
    let mut used_breps = HashSet::new();
    let mut refused = Vec::new();
    // Products made of others: what their own shape lists are the places of those.
    const USED: &str = "NEXT_ASSEMBLY_USAGE_OCCURRENCE";
    let made_of_others: HashSet<u64> = (g.all(USED).into_iter())
        .filter_map(|n| ref_at(&g, n, USED, 3))
        .collect();
    for &pd in &pds {
        let mut breps = Vec::new();
        // Of its shape, but not in the file, or not to be read.
        let mut lost = Vec::new();
        for rep in shape_reps(&g, pd) {
            breps.extend(items_below(&g, rep));
            lost.extend(items_of(&g, rep, &|item| g.get(item).is_none()));
        }
        used_breps.extend(breps.iter().map(|b| b.0));
        if leave.contains(&pd) {
            continue;
        }
        let (all, refusals) = (breps.len(), refused.len());
        unwanted(&mut breps);
        let name = pd_name(&g, pd).unwrap_or_else(|| super::stem(file_name));
        let gone = |id: u64| format!("record #{id} of its shape cannot be read");
        if breps.is_empty() {
            if let Some(item) = lost.first().filter(|_| !made_of_others.contains(&pd)) {
                refused.push(Refused {
                    name,
                    why: ImportError::new("err_step_bad_entity", gone(item.0)),
                });
            }
            continue;
        }
        unnamed(&mut lacking, &breps, how);
        let Some(mut part) = part(&g, name.clone(), &breps, &marks, (how, tell), &mut refused)
        else {
            continue;
        };
        part.look.material = material_of(&g, pd);
        let said = lost.iter().map(|item| format!("{name}: {}", gone(item.0)));
        part.notes.extend(said);
        // Only of a part that is all there.
        if lost.is_empty() && (breps.len(), refused.len()) == (all, refusals) {
            let off = stated::difference(&g, pd, &part, &breps[0].1);
            part.notes.extend(off);
        }
        part_of.insert(pd, parts.len());
        parts.push(part);
    }
    // Breps no product points to (a file of bare geometry): one part.
    let mut loose: Vec<(u64, Units)> = BREPS
        .iter()
        .flat_map(|b| g.all(b))
        .chain(loose::all(&g))
        .filter(|id| !used_breps.contains(id))
        .map(|id| (id, context_units(&g, id)))
        .collect();
    unwanted(&mut loose);
    lacking.skipped = skipped.len();
    if parts.is_empty() {
        if loose.is_empty() {
            if refused.is_empty() && lacking.skipped > 0 {
                let count = lacking.skipped.to_string();
                return Err(ImportError::new("err_import_switched_off", count));
            }
            return Err(nothing(refused));
        }
        unnamed(&mut lacking, &loose, how);
        let name = pds
            .first()
            .and_then(|&pd| pd_name(&g, pd))
            .unwrap_or_else(|| super::stem(file_name));
        let Some(part) = part(&g, name.clone(), &loose, &marks, (how, tell), &mut refused) else {
            return Err(nothing(refused));
        };
        return Ok(Model {
            name,
            parts: vec![part],
            instances: Vec::new(),
            assemblies: Vec::new(),
            refused,
            lacking,
        });
    }
    // With products, a solid none of them has is said, not dropped.
    refused.extend(loose.iter().map(|&(id, _)| Refused {
        name: match is_brep(&g, id) {
            true => brep_name(&g, id).unwrap_or_else(|| format!("solid #{id}")),
            false => loose::name_of(&g, id).unwrap_or_else(|| format!("surface or curves #{id}")),
        },
        why: ImportError::new(
            "err_step_bad_entity",
            "no product of the file has it".into(),
        ),
    }));
    let nauos: Vec<(u64, String, u64, u64)> = g
        .all("NEXT_ASSEMBLY_USAGE_OCCURRENCE")
        .into_iter()
        .filter_map(|n| {
            let r = g.get(n)?.record("NEXT_ASSEMBLY_USAGE_OCCURRENCE")?;
            let id = r.params.first().and_then(Param::as_str).unwrap_or("");
            let name = r.params.get(1).and_then(Param::as_str).unwrap_or("");
            let shown = if id.trim().is_empty() { name } else { id };
            Some((
                n,
                shown.trim().to_owned(),
                r.params.get(3)?.as_ref_id()?,
                r.params.get(4)?.as_ref_id()?,
            ))
        })
        .collect();
    if nauos.is_empty() {
        let name = parts[0].name.clone();
        return Ok(Model {
            name,
            parts,
            instances: Vec::new(),
            assemblies: Vec::new(),
            refused,
            lacking,
        });
    }
    // Roots: product definitions that relate and are never related.
    let related: HashSet<u64> = nauos.iter().map(|n| n.3).collect();
    let root = nauos
        .iter()
        .map(|n| n.2)
        .find(|pd| !related.contains(pd))
        .ok_or_else(|| ImportError::new("err_step_bad_assembly", "no root product".into()))?;
    // Where each occurrence places its child, and the occurrences below each
    // product definition.
    let placed: Vec<Transform> = nauos
        .iter()
        .map(|n| {
            placement_of(&g, n.0, n.2).unwrap_or_else(|| {
                lacking.places.push(n.1.clone());
                Transform::identity()
            })
        })
        .collect();
    let mut below: HashMap<u64, Vec<usize>> = HashMap::new();
    for (k, n) in nauos.iter().enumerate() {
        below.entry(n.2).or_default().push(k);
    }
    // The root may have a shape of its own beside its components.
    let name = pd_name(&g, root).unwrap_or_else(|| super::stem(file_name));
    let mut instances: Vec<Instance> = (part_of.get(&root).iter())
        .map(|&&part| Instance {
            name: name.clone(),
            part,
            placement: Transform::identity(),
        })
        .collect();
    let mut steps = 0;
    // Walk down from the root, composing the placements.
    let mut todo = vec![(root, Transform::identity(), String::new(), 0usize)];
    while let Some((pd, at, prefix, depth)) = todo.pop() {
        if depth > 32 {
            return Err(ImportError::new(
                "err_step_bad_assembly",
                "the product structure has a cycle".into(),
            ));
        }
        for &k in below.get(&pd).into_iter().flatten() {
            // A few products that hold each other twice are millions of parts.
            steps += 1;
            if steps > MOST_INSTANCES {
                let why = format!("it places more than {MOST_INSTANCES} parts");
                return Err(ImportError::new("err_step_bad_assembly", why));
            }
            let (_, name, _, child) = &nauos[k];
            let world = placed[k].then(&at);
            let shown = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            if let Some(&part) = part_of.get(child) {
                instances.push(Instance {
                    name: shown.clone(),
                    part,
                    placement: world,
                });
            }
            if below.contains_key(child) {
                todo.push((*child, world, shown, depth + 1));
            }
        }
    }
    instances.sort_by(|a, b| a.name.cmp(&b.name));
    let kept = (!leave.is_empty()).then(|| outline::leading_to(&g, part_of.keys().copied()));
    let assemblies = nest(&g, (&nauos, &placed), root, &name, &part_of, kept.as_ref());
    Ok(Model {
        name,
        parts,
        instances,
        assemblies,
        refused,
        lacking,
    })
}

/// The product structure below `root` as the file nests it: every product
/// definition with children once (the root first), each child a part or
/// one of them. A child with neither shape nor children is left out; one with
/// both holds its own shape as a part, where it is itself. Of a file read in
/// part `kept` are the products that lead to something read.
fn nest(
    g: &Graph,
    (nauos, placed): (&[(u64, String, u64, u64)], &[Transform]),
    root: u64,
    root_name: &str,
    part_of: &HashMap<u64, usize>,
    kept: Option<&HashSet<u64>>,
) -> Vec<Assembly> {
    let has_children =
        |pd: u64| kept.is_none_or(|kept| kept.contains(&pd)) && nauos.iter().any(|n| n.2 == pd);
    let mut index: HashMap<u64, usize> = HashMap::new();
    let mut order = vec![root];
    index.insert(root, 0);
    let mut k = 0;
    while k < order.len() && k < 4096 {
        let pd = order[k];
        for n in nauos.iter().filter(|n| n.2 == pd) {
            if has_children(n.3) && !index.contains_key(&n.3) {
                index.insert(n.3, order.len());
                order.push(n.3);
            }
        }
        k += 1;
    }
    order
        .iter()
        .map(|&pd| Assembly {
            name: if pd == root {
                root_name.to_owned()
            } else {
                pd_name(g, pd).unwrap_or_default()
            },
            children: (nauos.iter().zip(placed))
                .filter(|(n, _)| n.2 == pd)
                .filter_map(|((_, name, _, child), at)| {
                    let of = match index.get(child) {
                        Some(&a) => Of::Assembly(a),
                        None => Of::Part(*part_of.get(child)?),
                    };
                    Some(Child {
                        name: name.clone(),
                        placement: *at,
                        of,
                    })
                })
                .chain(part_of.get(&pd).map(|&part| Child {
                    name: pd_name(g, pd).unwrap_or_default(),
                    placement: Transform::identity(),
                    of: Of::Part(part),
                }))
                .collect(),
        })
        .collect()
}

/// The material a `MATERIAL_DESIGNATION` gives product definition `pd`
/// (listed among its definitions, directly or by its shape).
fn material_of(g: &Graph, pd: u64) -> Option<String> {
    let shapes: HashSet<u64> = g
        .all("PRODUCT_DEFINITION_SHAPE")
        .into_iter()
        .filter(|&s| ref_at(g, s, "PRODUCT_DEFINITION_SHAPE", 2) == Some(pd))
        .collect();
    g.all("MATERIAL_DESIGNATION").into_iter().find_map(|m| {
        let r = g.get(m)?.record("MATERIAL_DESIGNATION")?;
        let name = r.params.first()?.as_str()?.trim();
        let defs = r.params.get(1)?;
        let mut ids = Vec::new();
        match defs {
            Param::List(items) => ids.extend(items.iter().filter_map(Param::as_ref_id)),
            p => ids.extend(p.as_ref_id()),
        }
        ids.iter()
            .any(|id| *id == pd || shapes.contains(id))
            .then(|| name.to_owned())
            .filter(|n| !n.is_empty())
    })
}

/// The units of the context of the representation that holds `brep`.
fn context_units(g: &Graph, brep: u64) -> Units {
    g.entities
        .iter()
        .filter_map(|(id, _)| {
            let ps = rep_params(g, *id)?;
            let holds = ps
                .get(1)?
                .as_list()?
                .iter()
                .any(|p| p.as_ref_id() == Some(brep));
            holds.then(|| ps.get(2)?.as_ref_id())?
        })
        .next()
        .map_or_else(|| no_units(g), |c| units_of(g, c))
}

/// Notes that solids are in no unit the file names.
fn unnamed(lacking: &mut Lacking, breps: &[(u64, Units)], how: Taking) {
    if breps.iter().any(|b| !b.1.named) {
        lacking.unit = Some(how.unit);
    }
}

/// Why nothing was read: what was wrong with the first solid.
fn first(refused: Vec<Refused>) -> Option<ImportError> {
    refused.into_iter().next().map(|r| r.why)
}

/// Solid `id`. One that does not hold together at the accuracy the file states
/// is tried once more at the usual one: many files state a far finer accuracy
/// than their points have. When that fails too, the first reason counts.
fn solid(
    g: &Graph,
    units: Units,
    id: u64,
    how: Taking,
    tell: &dyn Fn(usize, usize),
) -> Result<(Solid, Healed, Vec<u64>), ImportError> {
    let first = brep::solid(g, units, id, how, tell);
    let Some(uncertainty) = Limit::wider(units.uncertainty).filter(|_| first.is_err()) else {
        return first;
    };
    if kangal_kernel::interrupt::stopped() {
        return first;
    }
    let units = Units {
        uncertainty,
        ..units
    };
    brep::solid(g, units, id, how, tell).or(first)
}

/// The colours and the layers the file gives its entities.
struct Marks {
    colours: HashMap<u64, [u8; 3]>,
    layers: HashMap<u64, String>,
}

/// The part `name` of `items` (its solids all in the units of the first) and
/// its colours: a body for each solid, those of one name together, and its
/// loose bodies. Each is read by itself: those that do not hold together go to
/// `refused`; `None` when none does.
fn part(
    g: &Graph,
    name: String,
    items: &[(u64, Units)],
    marks: &Marks,
    (how, tell): (Taking, Tell),
    refused: &mut Vec<Refused>,
) -> Option<Part> {
    let (breps, others): (Vec<_>, Vec<_>) = items.iter().copied().partition(|i| is_brep(g, i.0));
    let units = (breps.first().or(others.first())).map_or_else(|| no_units(g), |b| b.1);
    let colours = &marks.colours;
    let mut groups: Vec<Group> = Vec::new();
    let mut healed = Healed::default();
    for &(id, _) in &breps {
        let own_name = brep_name(g, id);
        let shown = own_name.clone().unwrap_or_else(|| name.clone());
        let tell = |done, faces| {
            tell(Reached {
                solid: &shown,
                done,
                faces,
            })
        };
        match solid(g, units, id, how, &tell) {
            Ok((mut solid, mut done, own)) => {
                // Exact planes, cylinders and spheres written as B-splines.
                if !how.exact {
                    done.surfaces.recognised = analytic::recognise_faces(&mut solid);
                }
                healed = healed.and(done);
                let same = |x: &&mut Group| x.name.is_some() && x.name == own_name;
                let group = match groups.iter_mut().find(same) {
                    Some(group) => group,
                    None => {
                        groups.push(Group {
                            name: own_name,
                            ..Group::default()
                        });
                        groups.last_mut()?
                    }
                };
                group.breps.push(id);
                group.solids.push(solid);
                group.faces.extend(own);
            }
            Err(why) => refused.push(Refused { name: shown, why }),
        }
    }
    let mut bodies = groups.into_iter().filter_map(|x| x.body(g, colours));
    let first = bodies.next();
    let more = bodies.collect();
    let looks = (colours, &marks.layers);
    let found = loose::read(g, &name, &others, looks, how, refused);
    if first.is_none() && found.bodies.is_empty() {
        return None;
    }
    let first = first.unwrap_or_default();
    Some(Part {
        name,
        body_name: first.name,
        solid: first.solid,
        look: first.look,
        more,
        loose: found.bodies,
        notes: found.notes,
        healed: healed.and(found.healed),
        limit: Limit::of(units.stated),
    })
}

/// The breps of one name in a product: the pieces of one body.
#[derive(Default)]
struct Group {
    name: Option<String>,
    breps: Vec<u64>,
    solids: Vec<Solid>,
    /// The entity of every face, in the order of the faces of `solids`.
    faces: Vec<u64>,
}

impl Group {
    /// One solid, a lump for each brep, with its colours.
    fn body(mut self, g: &Graph, colours: &HashMap<u64, [u8; 3]>) -> Option<PartBody> {
        let solid = match &self.solids[..] {
            [] => return None,
            [_] => self.solids.pop()?,
            several => Solid::side_by_side(&several.iter().collect::<Vec<_>>()),
        };
        // The solid's colour: its breps', when every one is painted alike.
        let painted: Vec<Option<[u8; 3]>> =
            (self.breps.iter().map(|id| colours.get(id).copied())).collect();
        let body = match painted.first() {
            Some(Some(c)) if painted.iter().all(|p| *p == Some(*c)) => Some(*c),
            _ => None,
        };
        // A face takes its own colour, else its brep's (breps painted
        // differently: each keeps its colour on its faces).
        let brep_of = brep_faces(g, &self.breps);
        let faces = (self.faces.iter().enumerate())
            .filter_map(|(k, id)| {
                let own = colours.get(id).copied();
                let of_brep = || brep_of.get(id).and_then(|b| colours.get(b).copied());
                Some((k, own.or_else(of_brep)?))
            })
            .filter(|(_, c)| Some(*c) != body)
            .collect();
        Some(PartBody {
            name: self.name,
            solid,
            look: Look {
                body,
                faces,
                material: None,
            },
        })
    }
}

/// The name the file gives brep `id`, if any.
fn brep_name(g: &Graph, id: u64) -> Option<String> {
    let e = g.get(id)?;
    let r = BREPS.iter().find_map(|b| e.record(b))?;
    let name = r.params.first()?.as_str()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The brep each face of `breps` belongs to (through its shells).
fn brep_faces(g: &Graph, breps: &[u64]) -> HashMap<u64, u64> {
    let mut out = HashMap::new();
    for &b in breps {
        let mut todo = vec![(b, 0usize)];
        while let Some((id, depth)) = todo.pop() {
            let Some(e) = g.get(id) else { continue };
            if e.is("ADVANCED_FACE") || e.is("FACE_SURFACE") {
                out.entry(id).or_insert(b);
                continue;
            }
            let walk = depth == 0 || e.records.iter().any(|r| r.name.contains("SHELL"));
            if !walk || depth > 4 {
                continue;
            }
            fn refs(p: &Param, out: &mut Vec<u64>) {
                match p {
                    Param::Ref(id) => out.push(*id),
                    Param::List(items) => items.iter().for_each(|i| refs(i, out)),
                    _ => {}
                }
            }
            let mut next = Vec::new();
            for r in &e.records {
                r.params.iter().for_each(|p| refs(p, &mut next));
            }
            todo.extend(next.into_iter().map(|n| (n, depth + 1)));
        }
    }
    out
}

/// The refusal of a file with nothing in it that was read: what it holds
/// instead, by name.
fn no_solid(g: &Graph) -> ImportError {
    let shapes: Vec<(String, usize)> = [
        "SHELL_BASED_SURFACE_MODEL",
        "FACETED_BREP",
        "GEOMETRIC_CURVE_SET",
        "TESSELLATED_SOLID",
        "TESSELLATED_SHELL",
        "OPEN_SHELL",
        "GEOMETRIC_SET",
    ]
    .iter()
    .map(|n| (n.to_string(), g.all(n).len()))
    .filter(|(_, c)| *c > 0)
    .collect();
    if shapes.is_empty() {
        ImportError::new("err_step_no_solid", String::new())
    } else {
        brep::unmapped(&shapes)
    }
}

#[cfg(test)]
mod asks_tests;
#[cfg(test)]
mod damage_tests;
#[cfg(test)]
pub(crate) mod gap_tests;
#[cfg(test)]
mod gap_use_tests;
#[cfg(test)]
mod loose_tests;
