// SPDX-License-Identifier: AGPL-3.0-or-later
//! IGES import (IGES 5.3, the fixed 80-column ASCII form): solids, sheets
//! and wires of B-rep and trimmed-surface geometry.
//!
//! - [`parse`]: the sections, the global parameters and the entities.
//! - [`geom`]: curves and surfaces to kernel geometry.
//! - [`brep`]: manifold solid B-rep objects (186 with 514/510/508/504/502)
//!   and trimmed surfaces (144 with 142) to kernel bodies, sewn and healed
//!   as STEP's are.
//! - this file: units, and the solids as a model the import already
//!   places (one part per solid, no assembly: IGES has no product
//!   structure).
//!
//! The sheets and wires a file holds besides solids are the loose bodies of
//! the first part ([`step::Loose`]); free entities the kernel has no form for
//! are named in a notice. Blanked (hidden) and dependent entities are
//! read only through what uses them.

pub mod brep;
pub mod geom;
pub mod parse;

use super::bounds::Budget;
use super::step;
use super::step::gaps::Healed;
use super::taken::{Limit, Log, Taking};
use super::ImportError;
use kangal_kernel::brep::Solid;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};

/// What an IGES file holds.
#[derive(Clone, Debug)]
pub struct Model {
    /// The file's name, without its folders and extension.
    pub name: String,
    pub solids: Vec<Solid>,
    /// The colour of each solid, when the file gives one.
    pub colours: Vec<Option<[u8; 3]>>,
    pub sheets: Vec<Solid>,
    pub wires: Vec<Solid>,
    /// Free entities not read, by type.
    pub skipped: BTreeMap<u32, usize>,
    /// Sheets and wires passed over because the person switched them off.
    pub unwanted: usize,
    /// What was done to the edges and surfaces of all of them, and how far an
    /// edge was allowed to lie off its faces.
    pub healed: Healed,
    pub limit: Limit,
}

/// Millimetres per model unit: the units flag (and name, for flag 3)
/// over the model space scale.
pub fn unit_mm(g: &parse::Global) -> Result<f64, ImportError> {
    let named = |name: &str| -> Option<f64> {
        Some(match name.trim().to_ascii_uppercase().as_str() {
            "IN" | "INCH" => 25.4,
            "MM" => 1.0,
            "FT" => 304.8,
            "MI" => 1_609_344.0,
            "M" => 1000.0,
            "KM" => 1e6,
            "MIL" => 0.0254,
            "UM" | "MICRON" => 1e-3,
            "CM" => 10.0,
            "UIN" => 2.54e-5,
            _ => return None,
        })
    };
    let mm = match g.unit_flag {
        1 => 25.4,
        2 => 1.0,
        3 => named(&g.unit_name).ok_or_else(|| {
            ImportError::new(
                "err_iges_bad_entity",
                format!("the global section names an unknown unit: {}", g.unit_name),
            )
        })?,
        4 => 304.8,
        5 => 1_609_344.0,
        6 => 1000.0,
        7 => 1e6,
        8 => 0.0254,
        9 => 1e-3,
        10 => 10.0,
        11 => 2.54e-5,
        f => {
            return Err(ImportError::new(
                "err_iges_bad_entity",
                format!("the global section's units flag is {f}"),
            ))
        }
    };
    Ok(mm / g.scale)
}

/// Reads an IGES file.
pub fn read(bytes: &[u8], file_name: &str) -> Result<Model, ImportError> {
    read_as(bytes, file_name, Taking::default())
}

/// [`read`] as `how` asks.
pub fn read_as(bytes: &[u8], file_name: &str, how: Taking) -> Result<Model, ImportError> {
    let file = parse::parse(bytes)?;
    let unit = unit_mm(&file.global)?;
    let resolution = file.global.resolution.map(|r| r * unit);
    let limit = Limit::of(resolution);
    let merge = resolution
        .unwrap_or(1e-3)
        .clamp(kangal_kernel::tol::LINEAR, 1e-2);
    let entities = file.graph.entities.iter();
    let held = entities.map(|e| 1 + e.params.len()).sum();
    let reader = |merge: f64| geom::Reader {
        g: &file.graph,
        unit,
        merge,
        widest: limit.mm,
        how,
        log: Log::default(),
        used: RefCell::new(HashSet::new()),
        budget: Budget::of(held),
    };
    let mut r = reader(merge);
    let mut read = brep::bodies(&r);
    // Points that lie farther apart than the file states: once more with the
    // usual distance. When that fails too, the first reason counts.
    let bad = read.as_ref().is_err_and(|e| e.key == "err_iges_bad_solid");
    if let Some(merge) = Limit::wider(merge).filter(|_| bad && !kangal_kernel::interrupt::stopped())
    {
        let again = reader(merge);
        if let Ok(b) = brep::bodies(&again) {
            (r, read) = (again, Ok(b));
        }
    }
    let mut b = read.map_err(|mut e| {
        if e.key == "err_iges_bad_solid" {
            let more = r.log.why_open().into_iter().chain([limit.said()]);
            more.for_each(|why| e.detail = format!("{}; {why}", e.detail));
        }
        e
    })?;
    let mut unwanted = 0;
    if how.skip_surfaces {
        unwanted += std::mem::take(&mut b.sheets).len();
    }
    if how.skip_curves {
        unwanted += std::mem::take(&mut b.wires).len();
    }
    Ok(Model {
        unwanted,
        name: super::stem(file_name),
        colours: b.colours,
        solids: b.solids,
        sheets: b.sheets,
        wires: b.wires,
        skipped: b.skipped,
        healed: Healed {
            surfaces: r.log.get(),
            ..b.healed
        },
        limit,
    })
}

impl Model {
    /// The notice of what the import leaves out, had to heal or took
    /// otherwise than the file has it (`None`: nothing).
    pub fn remark(&self) -> Option<ImportError> {
        let healed = (self.healed.said(&self.limit)).map(|h| format!("{}: {h}", self.name));
        Some(match (self.left_out(), healed) {
            (None, None) => return None,
            (None, Some(healed)) => ImportError::new("note_step_healed", healed),
            (Some(out), None) => ImportError::new("note_iges_left_out", out),
            (Some(out), Some(healed)) => {
                let both = format!("{out}. {healed}");
                ImportError::new("note_iges_left_out_healed", both)
            }
        })
    }

    /// What the import leaves out, for the notice (`None`: nothing).
    pub fn left_out(&self) -> Option<String> {
        let b = brep::Bodies {
            solids: Vec::new(),
            colours: Vec::new(),
            sheets: Vec::new(),
            wires: Vec::new(),
            skipped: self.skipped.clone(),
            healed: Healed::default(),
        };
        let unread = (!b.skipped.is_empty()).then(|| brep::describe(&b, false));
        let off = (self.unwanted > 0).then(|| {
            format!(
                "{} surfaces or curves that Options > Files > Exchange leaves out",
                self.unwanted
            )
        });
        let all: Vec<String> = unread.into_iter().chain(off).collect();
        (!all.is_empty()).then(|| all.join(", "))
    }

    /// The bodies as a model of parts (one per solid, named
    /// `name`, `name.2`, ...; the sheets, and the wires that meet end to end
    /// as one, are loose bodies of the first), for the import's STEP path; a
    /// file with none is refused, naming what it holds instead.
    pub fn into_parts(self) -> Result<step::Model, ImportError> {
        let loose = |body| step::Loose {
            name: None,
            layer: None,
            body,
            look: step::Look::default(),
        };
        let bodies = (self.sheets.iter().cloned()).chain(step::loose::chained(self.wires.clone()));
        let loose = step::loose::gathered(bodies.map(loose).collect());
        if self.solids.is_empty() && loose.is_empty() {
            let what = self.left_out().unwrap_or_else(|| "nothing".into());
            return Err(ImportError::new("err_iges_no_solid", what));
        }
        let colours = self.colours;
        let limit = self.limit;
        // Without a solid one part holds the rest.
        let mut solids = self.solids;
        if solids.is_empty() {
            solids.push(Solid::default());
        }
        let mut parts: Vec<step::Part> = solids
            .into_iter()
            .enumerate()
            .map(|(i, solid)| step::Part {
                name: if i == 0 {
                    self.name.clone()
                } else {
                    format!("{}.{}", self.name, i + 1)
                },
                solid,
                body_name: None,
                more: Vec::new(),
                loose: Vec::new(),
                notes: Vec::new(),
                look: step::Look {
                    body: colours.get(i).copied().flatten(),
                    ..step::Look::default()
                },
                healed: Healed::default(),
                limit,
            })
            .collect();
        parts[0].loose = loose;
        Ok(step::Model {
            name: self.name,
            parts,
            instances: Vec::new(),
            assemblies: Vec::new(),
            refused: Vec::new(),
            lacking: Default::default(),
        })
    }
}

#[cfg(test)]
mod asks_tests;
#[cfg(test)]
mod tests;
