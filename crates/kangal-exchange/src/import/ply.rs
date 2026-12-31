// SPDX-License-Identifier: AGPL-3.0-or-later
//! PLY reading: a head in words names the elements and their numbers, then they
//! follow as text or as bytes, either end first. Points, directions and faces are
//! taken; what else an element holds is read over.

use super::points::{sorted, Scanned};
use super::ImportError;
use glam::DVec3;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Number {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Number {
    fn of(word: &str) -> Option<Number> {
        Some(match word {
            "char" | "int8" => Number::I8,
            "uchar" | "uint8" => Number::U8,
            "short" | "int16" => Number::I16,
            "ushort" | "uint16" => Number::U16,
            "int" | "int32" => Number::I32,
            "uint" | "uint32" => Number::U32,
            "float" | "float32" => Number::F32,
            "double" | "float64" => Number::F64,
            _ => return None,
        })
    }
}

struct Property {
    name: String,
    /// Of a list: the kind of its count.
    count: Option<Number>,
    kind: Number,
}

struct Element {
    name: String,
    count: usize,
    properties: Vec<Property>,
}

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Text,
    Little,
    Big,
}

/// The numbers after the head, one after the other.
struct Body<'a> {
    bytes: &'a [u8],
    at: usize,
    form: Form,
}

impl Body<'_> {
    fn next(&mut self, kind: Number) -> Option<f64> {
        if self.form == Form::Text {
            let rest = self.bytes.get(self.at..)?;
            let from = rest.iter().position(|b| !b.is_ascii_whitespace())?;
            let long = rest[from..].iter().position(u8::is_ascii_whitespace);
            let to = long.map_or(rest.len(), |l| from + l);
            self.at += to;
            return std::str::from_utf8(&rest[from..to]).ok()?.parse().ok();
        }
        Some(match kind {
            Number::I8 => f64::from(i8::from_ne_bytes(self.take()?)),
            Number::U8 => f64::from(u8::from_ne_bytes(self.take()?)),
            Number::I16 => f64::from(i16::from_le_bytes(self.take()?)),
            Number::U16 => f64::from(u16::from_le_bytes(self.take()?)),
            Number::I32 => f64::from(i32::from_le_bytes(self.take()?)),
            Number::U32 => f64::from(u32::from_le_bytes(self.take()?)),
            Number::F32 => f64::from(f32::from_le_bytes(self.take()?)),
            Number::F64 => f64::from_le_bytes(self.take()?),
        })
    }

    /// The next bytes, the smallest first.
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let own = self.bytes.get(self.at..self.at + N)?;
        self.at += N;
        let mut out: [u8; N] = own.try_into().ok()?;
        if self.form == Form::Big {
            out.reverse();
        }
        Some(out)
    }
}

fn bad(detail: impl Into<String>) -> ImportError {
    ImportError::new("err_scan_head", detail.into())
}

/// The elements the head names, how they are written, and where they begin.
fn head(bytes: &[u8]) -> Result<(Vec<Element>, Form, usize), ImportError> {
    let (mut elements, mut form): (Vec<Element>, _) = (Vec::new(), None);
    let mut at = 0;
    for number in 1.. {
        let rest = &bytes[at..];
        let end = rest.iter().position(|b| *b == b'\n');
        let end = end.ok_or_else(|| bad(number.to_string()))?;
        let line = String::from_utf8_lossy(&rest[..end]).into_owned();
        at += end + 1;
        let words: Vec<&str> = line.split_whitespace().collect();
        let wrong = || bad(line.trim());
        match words[..] {
            ["ply"] if number == 1 => {}
            _ if number == 1 => return Err(wrong()),
            ["format", kind, _] => {
                form = Some(match kind {
                    "ascii" => Form::Text,
                    "binary_little_endian" => Form::Little,
                    "binary_big_endian" => Form::Big,
                    _ => return Err(wrong()),
                });
            }
            ["element", name, count] => elements.push(Element {
                name: name.to_owned(),
                count: count.parse().map_err(|_| wrong())?,
                properties: Vec::new(),
            }),
            ["property", "list", count, kind, name] => {
                let own = Property {
                    name: name.to_owned(),
                    count: Some(Number::of(count).ok_or_else(wrong)?),
                    kind: Number::of(kind).ok_or_else(wrong)?,
                };
                elements.last_mut().ok_or_else(wrong)?.properties.push(own);
            }
            ["property", kind, name] => {
                let own = Property {
                    name: name.to_owned(),
                    count: None,
                    kind: Number::of(kind).ok_or_else(wrong)?,
                };
                elements.last_mut().ok_or_else(wrong)?.properties.push(own);
            }
            ["end_header"] => break,
            // Remarks and what a program adds of its own.
            _ => {}
        }
    }
    Ok((elements, form.ok_or_else(|| bad("format"))?, at))
}

pub fn read(bytes: &[u8]) -> Result<Scanned, ImportError> {
    let (elements, form, at) = head(bytes)?;
    let mut body = Body { bytes, at, form };
    let (mut points, mut normals) = (Vec::new(), Vec::new());
    let mut faces: Vec<Vec<u32>> = Vec::new();
    // One without numbers takes no place, however many there are.
    for e in elements.iter().filter(|e| !e.properties.is_empty()) {
        let place = |name: &str| e.properties.iter().position(|p| p.name == name);
        let three = |names: [&str; 3]| -> Option<[usize; 3]> {
            Some([place(names[0])?, place(names[1])?, place(names[2])?])
        };
        let is_points = e.name == "vertex";
        let (xyz, sides) = match is_points {
            true => (three(["x", "y", "z"]), three(["nx", "ny", "nz"])),
            false => (None, None),
        };
        let corners = place("vertex_indices").or_else(|| place("vertex_index"));
        let corners = corners.filter(|_| e.name == "face");
        let mut row = vec![0.0; e.properties.len()];
        for n in 0..e.count {
            let short = || ImportError::new("err_scan_short", format!("{} {}", e.name, n + 1));
            for (k, p) in e.properties.iter().enumerate() {
                let Some(count) = p.count else {
                    row[k] = body.next(p.kind).ok_or_else(short)?;
                    continue;
                };
                let count = body.next(count).ok_or_else(short)?;
                let mut list = Vec::new();
                for _ in 0..count as usize {
                    list.push(body.next(p.kind).ok_or_else(short)?);
                }
                if corners == Some(k) {
                    // A number below 0 becomes one no point has.
                    let of = |v: &f64| if *v < 0.0 { u32::MAX - 1 } else { *v as u32 };
                    faces.push(list.iter().map(of).collect());
                }
            }
            let point = |[x, y, z]: [usize; 3]| DVec3::new(row[x], row[y], row[z]);
            points.extend(xyz.map(point));
            normals.extend(sides.map(point));
        }
    }
    sorted(points, normals, &faces)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "element vertex 4\nproperty float x\nproperty float y\n\
        property float z\nproperty uchar red\nelement extra 1\nproperty list uchar short own\n\
        element face 1\nproperty list uchar int vertex_indices\nend_header\n";

    fn square(found: Result<Scanned, ImportError>) {
        let Scanned::Mesh(m) = found.unwrap() else {
            panic!("a face");
        };
        assert_eq!((m.vertices.len(), m.triangles.len()), (4, 2));
        assert!((m.properties(1.0).area - 4.0).abs() < 1e-12);
    }

    #[test]
    fn text_and_bytes_of_either_order_give_the_same() {
        let text = format!(
            "ply\nformat ascii 1.0\ncomment made by hand\n{HEAD}\
             0 0 0 255\n2 0 0 255\n2 2 0 255\n0 2 0 255\n2 7 -8\n4 0 1 2 3\n"
        );
        square(read(text.as_bytes()));
        for big in [false, true] {
            let order = if big { "big" } else { "little" };
            let mut out = format!("ply\nformat binary_{order}_endian 1.0\n{HEAD}").into_bytes();
            let mut put = |mut b: Vec<u8>| {
                if big {
                    b.reverse();
                }
                out.extend(b);
            };
            for p in [[0.0f32, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]] {
                for v in [p[0], p[1], 0.0] {
                    put(v.to_le_bytes().to_vec());
                }
                put(vec![9]);
            }
            put(vec![2]);
            put(7i16.to_le_bytes().to_vec());
            put((-8i16).to_le_bytes().to_vec());
            put(vec![4]);
            for i in 0..4i32 {
                put(i.to_le_bytes().to_vec());
            }
            square(read(&out));
            out.truncate(out.len() - 3);
            let e = read(&out).unwrap_err();
            assert_eq!((e.key, e.detail.as_str()), ("err_scan_short", "face 1"));
        }
    }

    #[test]
    fn a_file_without_faces_is_points_and_a_wrong_head_is_told() {
        let text = "ply\nformat ascii 1.0\nelement vertex 1\nproperty double x\n\
                    property double y\nproperty double z\nend_header\n1 2 3";
        let found = read(text.as_bytes()).unwrap();
        assert!(matches!(found, Scanned::Points(c) if c.points == [DVec3::new(1.0, 2.0, 3.0)]));
        for text in [
            "solid x\n",
            "ply\nformat ascii 1.0\nelement vertex many\n",
            "ply\n",
        ] {
            assert_eq!(read(text.as_bytes()).unwrap_err().key, "err_scan_head");
        }
    }
}
