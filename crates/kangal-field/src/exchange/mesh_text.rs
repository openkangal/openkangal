// SPDX-License-Identifier: AGPL-3.0-or-later
//! The text form of a mesh with its sets: words, units and the writer. The
//! format is described in docs/design/field-exchange.md, the reader is in
//! `mesh_text_read.rs`.

use std::fmt::{Display, Write};

use super::{check_name, unsupported, ExchangeError};
use crate::{check_elements, ElementType, Mesh};

/// First word of the file and the version this code writes and reads.
pub(super) const HEADER: &str = "kangal-mesh";
pub(super) const VERSION: &str = "1";

/// Element types by their word in the file.
pub(super) const TYPES: [(&str, ElementType); 2] =
    [("tet4", ElementType::Tet4), ("tet10", ElementType::Tet10)];

/// Length unit of the coordinates in a file; a [`Mesh`] is always in mm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LengthUnit {
    Millimetre,
    Centimetre,
    Metre,
    Inch,
}

impl LengthUnit {
    pub(super) const ALL: [LengthUnit; 4] = [
        LengthUnit::Millimetre,
        LengthUnit::Centimetre,
        LengthUnit::Metre,
        LengthUnit::Inch,
    ];

    pub fn word(self) -> &'static str {
        match self {
            LengthUnit::Millimetre => "mm",
            LengthUnit::Centimetre => "cm",
            LengthUnit::Metre => "m",
            LengthUnit::Inch => "in",
        }
    }

    pub fn in_mm(self) -> f64 {
        match self {
            LengthUnit::Millimetre => 1.0,
            LengthUnit::Centimetre => 10.0,
            LengthUnit::Metre => 1000.0,
            LengthUnit::Inch => 25.4,
        }
    }
}

/// The mesh and all its sets as text, in mm. Nodes and elements are numbered
/// from one in their order. Fields are not part of this format.
pub fn write_mesh_text(mesh: &Mesh) -> Result<String, ExchangeError> {
    check_elements(mesh)?;
    let mut out = format!("{HEADER} {VERSION}\nunit mm\nnodes {}\n", mesh.nodes.len());
    for (i, p) in mesh.nodes.iter().enumerate() {
        let _ = writeln!(out, "{} {:e} {:e} {:e}", i + 1, p[0], p[1], p[2]);
    }
    let mut number = 1;
    for b in &mesh.blocks {
        let word = TYPES
            .iter()
            .find(|t| t.1 == b.ty)
            .ok_or_else(|| unsupported(b.ty.words()))?
            .0;
        let _ = writeln!(out, "elements {word} {}", b.len());
        for e in 0..b.len() {
            let _ = write!(out, "{number}");
            for n in b.element(e) {
                let _ = write!(out, " {}", n + 1);
            }
            out.push('\n');
            number += 1;
        }
    }
    for (word, sets, count) in [
        ("node_set", &mesh.node_sets, mesh.nodes.len()),
        ("element_set", &mesh.element_sets, mesh.element_count()),
    ] {
        for (name, ids) in sets {
            if ids.iter().any(|&i| i as usize >= count) {
                return Err(ExchangeError::BadSet(name.clone()));
            }
            set(&mut out, word, name, ids.iter().map(|i| i + 1))?;
        }
    }
    let first_block = mesh.blocks.first().map_or(0, |b| b.len());
    for (name, faces) in &mesh.side_sets {
        if faces
            .iter()
            .any(|&(e, f)| e as usize >= first_block || f > 3)
        {
            return Err(ExchangeError::BadSet(name.clone()));
        }
        let pairs = faces.iter().map(|&(e, f)| format!("{} {}", e + 1, f + 1));
        set(&mut out, "side_set", name, pairs)?;
    }
    out.push_str("end\n");
    Ok(out)
}

fn set<T: Display>(
    out: &mut String,
    word: &str,
    name: &str,
    items: impl ExactSizeIterator<Item = T>,
) -> Result<(), ExchangeError> {
    check_name(name)?;
    let quoted = name.replace('\\', "\\\\").replace('"', "\\\"");
    let _ = writeln!(out, "{word} \"{quoted}\" {}", items.len());
    // Eight to a line keeps the file easy to read.
    let mut in_line = 0;
    for item in items {
        let _ = write!(out, "{}{item}", if in_line == 0 { "" } else { " " });
        in_line += 1;
        if in_line == 8 {
            out.push('\n');
            in_line = 0;
        }
    }
    if in_line > 0 {
        out.push('\n');
    }
    Ok(())
}
