// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reader of the grid files [`super::write_vtu`] writes, and of others that
//! keep to the same part of the format. See docs/design/field-exchange.md.

use std::collections::BTreeMap;

use super::xml::{Event, Scanner, Tag};
use super::{
    kind_of, malformed, split_label, unsupported, ExchangeError, CELL_TYPES, ELEMENT_SET, NODE_SET,
    STEP_VALUE, TENSOR_ORDER,
};
use crate::{check_elements, ElementBlock, Field, FieldKind, FieldLocation, Mesh};

/// A grid file as a mesh. Neighbouring elements of one type form a block.
#[derive(Clone, Debug, Default)]
pub struct VtuFile {
    /// With the fields under their names without the unit, and the sets the
    /// file marks as such, in rising order.
    pub mesh: Mesh,
    /// Unit of each field that has one.
    pub units: BTreeMap<String, String>,
    /// Value of the step, when the file holds one.
    pub step_value: Option<f64>,
}

/// The arrays of a file may take this many times its bytes together.
const SHARED: usize = 8;

/// Where the values of an array are.
enum Values<'a> {
    Text(&'a [u8]),
    Appended(u64),
}

struct Array<'a> {
    /// The tag around it: `PointData`, `Points`, ...
    section: String,
    name: String,
    ty: String,
    components: usize,
    values: Values<'a>,
}

/// The arrays of a file before their numbers are read.
#[derive(Default)]
struct Outline<'a> {
    arrays: Vec<Array<'a>>,
    counts: Option<(usize, usize)>,
    appended: Option<&'a [u8]>,
    /// Bytes of the length before each appended array.
    header: usize,
}

pub fn read_vtu(data: &[u8]) -> Result<VtuFile, ExchangeError> {
    let outline = outline(data)?;
    let (points, cells) = outline
        .counts
        .ok_or_else(|| malformed("it has no <Piece>"))?;
    if points > u32::MAX as usize {
        return Err(unsupported("more points than node numbers"));
    }
    outline.check_appended()?;
    let named = |section: &str, name: &str| {
        outline
            .arrays
            .iter()
            .find(|a| a.section == section && (name.is_empty() || a.name == name))
            .ok_or_else(|| malformed(format!("<{section}> has no array {name}")))
    };

    let mut mesh = Mesh::default();
    let at = named("Points", "")?;
    if at.components != 3 {
        return Err(malformed("points need three coordinates"));
    }
    mesh.nodes = outline
        .read(at, Some(points))?
        .chunks_exact(3)
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    let types = outline.read(named("Cells", "types")?, Some(cells))?;
    let ends = outline.read(named("Cells", "offsets")?, Some(cells))?;
    let conn = outline.read(named("Cells", "connectivity")?, None)?;
    mesh.blocks = blocks(&types, &ends, &conn, points)?;
    check_elements(&mesh)?;

    let mut file = VtuFile {
        mesh,
        ..VtuFile::default()
    };
    for a in &outline.arrays {
        let (location, count) = match a.section.as_str() {
            "PointData" => (FieldLocation::Node, points),
            "CellData" => (FieldLocation::Element, cells),
            "FieldData" if a.name == STEP_VALUE => {
                file.step_value = outline.read(a, Some(1))?.first().copied();
                continue;
            }
            _ => continue,
        };
        let values = outline.read(a, Some(count))?;
        file.add(a, location, values)?;
    }
    Ok(file)
}

fn outline(data: &[u8]) -> Result<Outline<'_>, ExchangeError> {
    let mut scanner = Scanner::new(data);
    let mut out = Outline::default();
    let mut path: Vec<String> = Vec::new();
    let mut open_array: Option<(Tag, &[u8])> = None;
    while let Some(event) = scanner.next()? {
        match event {
            Event::Start(tag) => {
                if path.is_empty() {
                    check_header(&tag, &mut out)?;
                }
                match tag.name.as_str() {
                    "Piece" => {
                        if out.counts.is_some() {
                            return Err(unsupported("a grid in several pieces"));
                        }
                        out.counts =
                            Some((tag.number("NumberOfPoints")?, tag.number("NumberOfCells")?));
                    }
                    "AppendedData" => {
                        if tag.need("encoding")? != "raw" {
                            return Err(unsupported("appended data that is not raw"));
                        }
                        // What follows the underscore is not XML.
                        let rest = scanner.rest().trim_ascii_start();
                        out.appended = Some(
                            rest.strip_prefix(b"_")
                                .ok_or_else(|| malformed("appended data does not start with _"))?,
                        );
                        return Ok(out);
                    }
                    "DataArray" if tag.empty => {
                        out.add(&path, &tag, b"")?;
                        continue;
                    }
                    "DataArray" => {
                        open_array = Some((tag, b""));
                        continue;
                    }
                    _ => {}
                }
                if !tag.empty {
                    path.push(tag.name);
                }
            }
            Event::Text(text) => {
                if let Some((_, value)) = &mut open_array {
                    if value.is_empty() {
                        *value = text;
                    }
                }
            }
            Event::End(name) if name == "DataArray" => {
                let (tag, text) = open_array
                    .take()
                    .ok_or_else(|| malformed("an array ends that did not start"))?;
                out.add(&path, &tag, text)?;
            }
            Event::End(name) => {
                if path.pop().as_ref() != Some(&name) {
                    return Err(malformed(format!("</{name}> does not match")));
                }
            }
        }
    }
    if !path.is_empty() || open_array.is_some() {
        return Err(malformed("it ends too early"));
    }
    Ok(out)
}

fn check_header(tag: &Tag, out: &mut Outline) -> Result<(), ExchangeError> {
    if tag.name != "VTKFile" {
        return Err(malformed("it is not a VTK XML file"));
    }
    if tag.need("type")? != "UnstructuredGrid" {
        return Err(unsupported("a VTK file that is not an unstructured grid"));
    }
    if tag.get("compressor").is_some_and(|c| !c.is_empty()) {
        return Err(unsupported("compressed data"));
    }
    out.header = match tag.get("header_type").unwrap_or("UInt32") {
        "UInt32" => 4,
        "UInt64" => 8,
        other => return Err(unsupported(format!("header type {other}"))),
    };
    if tag.get("byte_order").unwrap_or("LittleEndian") != "LittleEndian" {
        return Err(unsupported("big-endian data"));
    }
    Ok(())
}

impl<'a> Outline<'a> {
    fn add(&mut self, path: &[String], tag: &Tag, text: &'a [u8]) -> Result<(), ExchangeError> {
        let components = match tag.get("NumberOfComponents") {
            Some(_) => tag.number("NumberOfComponents")?,
            None => 1,
        };
        if components == 0 {
            return Err(malformed("an array has no components"));
        }
        let values = match tag.get("format").unwrap_or("ascii") {
            "ascii" => Values::Text(text),
            "appended" => Values::Appended(tag.number("offset")?),
            other => return Err(unsupported(format!("arrays in the form {other}"))),
        };
        self.arrays.push(Array {
            section: path.last().cloned().unwrap_or_default(),
            name: tag.get("Name").unwrap_or_default().to_string(),
            ty: tag.need("type")?.to_string(),
            components,
            values,
        });
        Ok(())
    }

    /// The numbers of an array, `tuples` times its components when given.
    fn read(&self, a: &Array, tuples: Option<usize>) -> Result<Vec<f64>, ExchangeError> {
        let values = match a.values {
            Values::Text(text) => std::str::from_utf8(text)
                .map_err(|_| malformed(format!("array {} is not text", a.name)))?
                .split_ascii_whitespace()
                .map(str::parse)
                .collect::<Result<Vec<f64>, _>>()
                .map_err(|_| malformed(format!("array {} holds a word", a.name)))?,
            Values::Appended(offset) => decode(&a.ty, self.appended_bytes(a, offset)?)?,
        };
        let expected = match tuples {
            Some(t) => t
                .checked_mul(a.components)
                .ok_or_else(|| malformed("a count is too large"))?,
            None => values.len(),
        };
        if values.len() != expected {
            return Err(ExchangeError::WrongSize {
                name: a.name.clone(),
                expected,
                got: values.len(),
            });
        }
        Ok(values)
    }

    /// Arrays may stand on the same bytes, but a small file of many arrays
    /// must not ask for much more memory than it has bytes.
    fn check_appended(&self) -> Result<(), ExchangeError> {
        let whole = self.appended.map_or(0, <[u8]>::len);
        let mut asked = 0usize;
        for a in &self.arrays {
            if let Values::Appended(offset) = a.values {
                let own = self.appended_bytes(a, offset).map_or(0, <[u8]>::len);
                asked = asked.saturating_add(own);
            }
        }
        if asked > whole.saturating_mul(SHARED) {
            return Err(malformed("its arrays stand on each other"));
        }
        Ok(())
    }

    fn appended_bytes(&self, a: &Array, offset: u64) -> Result<&'a [u8], ExchangeError> {
        let short = || malformed(format!("array {} reaches past the end", a.name));
        let data = self
            .appended
            .ok_or_else(|| malformed("it has no appended data"))?;
        let from = usize::try_from(offset).map_err(|_| short())?;
        let tail = data.get(from..).ok_or_else(short)?;
        let head = tail.get(..self.header).ok_or_else(short)?;
        let mut wide = [0; 8];
        wide[..self.header].copy_from_slice(head);
        let length = usize::try_from(u64::from_le_bytes(wide)).map_err(|_| short())?;
        tail[self.header..].get(..length).ok_or_else(short)
    }
}

/// Little-endian numbers of a VTK type. Whole numbers up to 2^53 are exact.
fn decode(ty: &str, bytes: &[u8]) -> Result<Vec<f64>, ExchangeError> {
    fn each<const N: usize>(
        bytes: &[u8],
        value: impl Fn([u8; N]) -> f64,
    ) -> Result<Vec<f64>, ExchangeError> {
        let chunks = bytes.chunks_exact(N);
        if !chunks.remainder().is_empty() {
            return Err(malformed("an array ends inside a number"));
        }
        Ok(chunks
            .map(|c| {
                let mut b = [0; N];
                b.copy_from_slice(c);
                value(b)
            })
            .collect())
    }
    match ty {
        "Float64" => each(bytes, f64::from_le_bytes),
        "Float32" => each(bytes, |b| f64::from(f32::from_le_bytes(b))),
        "Int64" => each(bytes, |b| i64::from_le_bytes(b) as f64),
        "UInt64" => each(bytes, |b| u64::from_le_bytes(b) as f64),
        "Int32" => each(bytes, |b| f64::from(i32::from_le_bytes(b))),
        "UInt32" => each(bytes, |b| f64::from(u32::from_le_bytes(b))),
        "Int8" => each(bytes, |b| f64::from(i8::from_le_bytes(b))),
        "UInt8" => each(bytes, |b: [u8; 1]| f64::from(b[0])),
        other => Err(unsupported(format!("numbers of type {other}"))),
    }
}

fn whole(v: f64, below: usize, what: &str) -> Result<usize, ExchangeError> {
    if v >= 0.0 && v.fract() == 0.0 && v < below as f64 {
        Ok(v as usize)
    } else {
        Err(malformed(format!("{what} {v} does not exist")))
    }
}

fn blocks(
    types: &[f64],
    ends: &[f64],
    conn: &[f64],
    points: usize,
) -> Result<Vec<ElementBlock>, ExchangeError> {
    let mut out: Vec<ElementBlock> = Vec::new();
    let mut start = 0;
    for (&t, &end) in types.iter().zip(ends) {
        let ty = CELL_TYPES
            .iter()
            .find(|c| f64::from(c.0) == t)
            .map(|c| c.1)
            .ok_or_else(|| unsupported(format!("cells of VTK type {t}")))?;
        let end = whole(end, conn.len() + 1, "connectivity offset")?;
        if end != start + ty.node_count() {
            return Err(malformed("a cell has the wrong number of nodes"));
        }
        let ids = conn[start..end]
            .iter()
            .map(|&n| whole(n, points, "node").map(|n| n as u32))
            .collect::<Result<Vec<u32>, _>>()?;
        start = end;
        match out.last_mut() {
            Some(b) if b.ty == ty => b.conn.extend(ids),
            _ => out.push(ElementBlock { ty, conn: ids }),
        }
    }
    if start != conn.len() {
        return Err(malformed("there are nodes left after the last cell"));
    }
    Ok(out)
}

impl VtuFile {
    fn add(
        &mut self,
        a: &Array,
        location: FieldLocation,
        mut values: Vec<f64>,
    ) -> Result<(), ExchangeError> {
        let duplicate = |name: &str| Err(ExchangeError::DuplicateName(name.to_string()));
        let (prefix, sets) = match location {
            FieldLocation::Node => (NODE_SET, &mut self.mesh.node_sets),
            FieldLocation::Element => (ELEMENT_SET, &mut self.mesh.element_sets),
        };
        if let Some(name) = a.name.strip_prefix(prefix).filter(|_| a.ty == "UInt8") {
            let ids = (0u32..)
                .zip(&values)
                .filter(|(_, v)| **v != 0.0)
                .map(|(i, _)| i)
                .collect();
            if sets.insert(name.to_string(), ids).is_some() {
                return duplicate(name);
            }
            return Ok(());
        }
        let kind = kind_of(a.components).ok_or_else(|| {
            unsupported(format!("array {} with {} components", a.name, a.components))
        })?;
        if location == FieldLocation::Element && self.mesh.blocks.len() > 1 {
            return Err(unsupported("element fields on several element blocks"));
        }
        if kind == FieldKind::Tensor {
            for item in values.chunks_exact_mut(6) {
                let given: [f64; 6] = std::array::from_fn(|k| item[k]);
                for (v, ours) in given.iter().zip(TENSOR_ORDER) {
                    item[ours] = *v;
                }
            }
        }
        let (name, unit) = split_label(&a.name);
        if !unit.is_empty() {
            self.units.insert(name.to_string(), unit.to_string());
        }
        let field = Field {
            location,
            kind,
            data: values,
        };
        if self.mesh.fields.insert(name.to_string(), field).is_some() {
            return duplicate(name);
        }
        Ok(())
    }
}
