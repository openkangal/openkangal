// SPDX-License-Identifier: AGPL-3.0-or-later
//! Writer of the open VTK XML unstructured grid format (`.vtu`), from its
//! public description. See docs/design/field-exchange.md.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use super::xml::escape;
use super::{
    check_name, label, section, split_label, unsupported, ExchangeError, CELL_TYPES, ELEMENT_SET,
    NODE_SET, STEP_VALUE, TENSOR_NAMES, TENSOR_ORDER, VECTOR_NAMES,
};
use crate::{check_elements, FieldKind, FieldLocation, Mesh};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VtuEncoding {
    /// Numbers as text; every value reads back exactly.
    Ascii,
    /// Little-endian binary after the XML part: small and fast.
    Raw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VtuOptions {
    pub encoding: VtuEncoding,
    /// Write node and element sets as arrays of 0 and 1, one byte per node or
    /// element and set.
    pub sets: bool,
}

/// A field to write beside those stored on the mesh.
#[derive(Clone, Copy, Debug)]
pub struct NamedField<'a> {
    pub name: &'a str,
    /// Written after the name in square brackets; empty for none.
    pub unit: &'a str,
    pub location: FieldLocation,
    pub kind: FieldKind,
    pub values: &'a [f64],
}

/// The mesh with its own fields and `fields` as one file. Side sets have no
/// place in this format and are left out; the text form keeps them.
pub fn write_vtu(
    mesh: &Mesh,
    fields: &[NamedField],
    step_value: Option<f64>,
    options: &VtuOptions,
) -> Result<Vec<u8>, ExchangeError> {
    check_elements(mesh)?;
    let all: Vec<NamedField> = mesh
        .fields
        .iter()
        .map(|(name, f)| NamedField {
            name,
            unit: "",
            location: f.location,
            kind: f.kind,
            values: &f.data,
        })
        .chain(fields.iter().copied())
        .collect();
    check_fields(mesh, &all)?;

    let (nodes, cells) = (mesh.nodes.len(), mesh.element_count());
    let mut out = Body::new(options.encoding);
    out.xml.push_str(concat!(
        "<?xml version=\"1.0\"?>\n",
        "<VTKFile type=\"UnstructuredGrid\" version=\"1.0\" ",
        "byte_order=\"LittleEndian\" header_type=\"UInt64\">\n",
        "<UnstructuredGrid>\n"
    ));
    if let Some(v) = step_value {
        if !v.is_finite() {
            return Err(ExchangeError::NotFinite {
                name: STEP_VALUE.to_string(),
            });
        }
        let _ = writeln!(
            out.xml,
            "<FieldData>\n<DataArray type=\"Float64\" Name=\"{STEP_VALUE}\" \
             NumberOfTuples=\"1\" format=\"ascii\">{v:e}</DataArray>\n</FieldData>"
        );
    }
    let _ = writeln!(
        out.xml,
        "<Piece NumberOfPoints=\"{nodes}\" NumberOfCells=\"{cells}\">"
    );
    for (location, sets, prefix, count) in [
        (FieldLocation::Node, &mesh.node_sets, NODE_SET, nodes),
        (
            FieldLocation::Element,
            &mesh.element_sets,
            ELEMENT_SET,
            cells,
        ),
    ] {
        let _ = writeln!(out.xml, "<{}>", section(location));
        for f in all.iter().filter(|f| f.location == location) {
            out.field(f);
        }
        if options.sets {
            write_sets(&mut out, sets, prefix, count)?;
        }
        let _ = writeln!(out.xml, "</{}>", section(location));
    }

    out.xml.push_str("<Points>\n");
    out.array(
        "Float64",
        "Name=\"Points\" NumberOfComponents=\"3\"",
        mesh.nodes.iter().flatten().copied(),
    );
    out.xml.push_str("</Points>\n<Cells>\n");
    out.array(
        "Int64",
        "Name=\"connectivity\"",
        mesh.blocks
            .iter()
            .flat_map(|b| b.conn.iter().map(|&n| i64::from(n))),
    );
    let per_cell = mesh
        .blocks
        .iter()
        .flat_map(|b| std::iter::repeat_n(b.ty, b.len()));
    let mut end = 0;
    out.array(
        "Int64",
        "Name=\"offsets\"",
        per_cell.clone().map(|ty| {
            end += ty.node_count() as i64;
            end
        }),
    );
    let mut types = Vec::with_capacity(cells);
    for ty in per_cell {
        let cell = CELL_TYPES
            .iter()
            .find(|c| c.1 == ty)
            .ok_or_else(|| unsupported(format!("elements of type {ty:?}")))?;
        types.push(cell.0);
    }
    out.array("UInt8", "Name=\"types\"", types.into_iter());
    out.xml
        .push_str("</Cells>\n</Piece>\n</UnstructuredGrid>\n");
    Ok(out.finish())
}

fn check_fields(mesh: &Mesh, fields: &[NamedField]) -> Result<(), ExchangeError> {
    let mut seen = BTreeSet::new();
    for f in fields {
        check_name(f.name)?;
        if !f.unit.is_empty() {
            check_name(f.unit)?;
        }
        let whole = label(f.name, f.unit);
        let (base, unit) = split_label(&whole);
        // A unit with brackets of its own would come back as another name.
        if !f.unit.is_empty() && (base, unit) != (f.name, f.unit) {
            return Err(ExchangeError::BadName(whole));
        }
        if !seen.insert(base.to_string()) {
            return Err(ExchangeError::DuplicateName(base.to_string()));
        }
        let count = match f.location {
            FieldLocation::Node => mesh.nodes.len(),
            FieldLocation::Element if mesh.blocks.len() > 1 => {
                return Err(unsupported("element fields on several element blocks"))
            }
            FieldLocation::Element => mesh.element_count(),
        };
        let expected = count * f.kind.components();
        if f.values.len() != expected {
            return Err(ExchangeError::WrongSize {
                name: f.name.to_string(),
                expected,
                got: f.values.len(),
            });
        }
        if f.values.iter().any(|v| !v.is_finite()) {
            return Err(ExchangeError::NotFinite {
                name: f.name.to_string(),
            });
        }
    }
    Ok(())
}

fn write_sets(
    out: &mut Body,
    sets: &BTreeMap<String, Vec<u32>>,
    prefix: &str,
    count: usize,
) -> Result<(), ExchangeError> {
    for (name, ids) in sets {
        check_name(name)?;
        let mut member = vec![0u8; count];
        for &i in ids {
            *member
                .get_mut(i as usize)
                .ok_or_else(|| ExchangeError::BadSet(name.clone()))? = 1;
        }
        let attributes = format!("Name=\"{prefix}{}\"", escape(name));
        out.array("UInt8", &attributes, member.into_iter());
    }
    Ok(())
}

/// A number of an array, as text and as bytes.
trait Number: Copy {
    fn text(self, out: &mut String);
    fn bytes(self, out: &mut Vec<u8>);
}

impl Number for f64 {
    fn text(self, out: &mut String) {
        // Shortest form that reads back to the same number.
        let _ = write!(out, "{self:e}");
    }
    fn bytes(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

impl Number for i64 {
    fn text(self, out: &mut String) {
        let _ = write!(out, "{self}");
    }
    fn bytes(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

impl Number for u8 {
    fn text(self, out: &mut String) {
        let _ = write!(out, "{self}");
    }
    fn bytes(self, out: &mut Vec<u8>) {
        out.push(self);
    }
}

/// The two parts of the file while they grow.
struct Body {
    encoding: VtuEncoding,
    xml: String,
    appended: Vec<u8>,
}

impl Body {
    fn new(encoding: VtuEncoding) -> Body {
        Body {
            encoding,
            xml: String::new(),
            appended: Vec::new(),
        }
    }

    fn array<T: Number>(&mut self, ty: &str, attributes: &str, values: impl Iterator<Item = T>) {
        let _ = write!(self.xml, "<DataArray type=\"{ty}\" {attributes} ");
        match self.encoding {
            VtuEncoding::Ascii => {
                self.xml.push_str("format=\"ascii\">\n");
                for (i, v) in values.enumerate() {
                    if i > 0 {
                        self.xml.push(if i % 12 == 0 { '\n' } else { ' ' });
                    }
                    v.text(&mut self.xml);
                }
                self.xml.push_str("\n</DataArray>\n");
            }
            VtuEncoding::Raw => {
                // The offset counts from the byte after the underscore; the
                // length in bytes stands before the values.
                let start = self.appended.len();
                let _ = writeln!(self.xml, "format=\"appended\" offset=\"{start}\"/>");
                self.appended.extend_from_slice(&[0; 8]);
                for v in values {
                    v.bytes(&mut self.appended);
                }
                let length = (self.appended.len() - start - 8) as u64;
                self.appended[start..start + 8].copy_from_slice(&length.to_le_bytes());
            }
        }
    }

    fn field(&mut self, f: &NamedField) {
        let n = f.kind.components();
        let names: &[&str] = match f.kind {
            FieldKind::Scalar => &[],
            FieldKind::Vector => &VECTOR_NAMES,
            FieldKind::Tensor => &TENSOR_NAMES,
        };
        let mut attributes = format!(
            "Name=\"{}\" NumberOfComponents=\"{n}\"",
            escape(&label(f.name, f.unit))
        );
        for (k, name) in names.iter().enumerate() {
            let _ = write!(attributes, " ComponentName{k}=\"{name}\"");
        }
        let place = |k: usize| {
            if f.kind == FieldKind::Tensor {
                TENSOR_ORDER[k]
            } else {
                k
            }
        };
        let values = f
            .values
            .chunks_exact(n)
            .flat_map(|item| (0..n).map(move |k| item[place(k)]));
        self.array("Float64", &attributes, values);
    }

    fn finish(self) -> Vec<u8> {
        let mut out = self.xml.into_bytes();
        if self.encoding == VtuEncoding::Raw {
            out.extend_from_slice(b"<AppendedData encoding=\"raw\">\n_");
            out.extend_from_slice(&self.appended);
            out.extend_from_slice(b"\n</AppendedData>\n");
        }
        out.extend_from_slice(b"</VTKFile>\n");
        out
    }
}
