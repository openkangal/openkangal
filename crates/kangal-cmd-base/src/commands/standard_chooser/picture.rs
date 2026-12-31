// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small pictures of the families, drawn from their solids: a new family
//! needs no drawing of its own.

use crate::command::Picture;
use crate::standard_part::library::{self, Choice};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::tessellate;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

/// Pixels along a side.
const SIDE: usize = 72;
/// Clear pixels at the border.
const BORDER: f64 = 3.0;
/// The pieces a long part is cut to: length over the width of the rest.
const LONGEST: f64 = 3.0;

static MADE: LazyLock<Mutex<HashMap<String, Arc<Picture>>>> = LazyLock::new(Mutex::default);

/// The picture of a family, drawn once while the program runs. An empty
/// one if the part cannot be drawn.
pub fn of_family(id: &str) -> Arc<Picture> {
    made(id).unwrap_or_else(|| keep(id, draw(&typical(id)).unwrap_or_default()))
}

/// The picture kept under `key`.
pub fn made(key: &str) -> Option<Arc<Picture>> {
    MADE.lock().ok()?.get(key).cloned()
}

/// Keeps `picture` under `key` while the program runs.
pub fn keep(key: &str, picture: Picture) -> Arc<Picture> {
    let picture = Arc::new(picture);
    if let Ok(mut made) = MADE.lock() {
        made.insert(key.to_owned(), picture.clone());
    }
    picture
}

/// A stout one of the family: a beam is not drawn a metre long.
fn typical(id: &str) -> Choice {
    let usual = Choice::new(id, "");
    let Ok((family, full)) = library::catalogue::complete(&usual) else {
        return usual;
    };
    let Some(lengths) = family.lengths(&full) else {
        return full;
    };
    let width = library::data(&full).map_or(0.0, |d| {
        let wide = d
            .dimensions
            .iter()
            .filter(|d| !d.symbol.eq_ignore_ascii_case("l") && d.unit.is_empty());
        wide.map(|d| d.value).fold(0.0, f64::max)
    });
    let length = full.length.unwrap_or(lengths.least);
    let stout = length.min((LONGEST * width).max(lengths.least));
    full.long(stout)
}

fn draw(choice: &Choice) -> Option<Picture> {
    let shape = library::shape(choice).ok()?;
    Some(shaded(&tessellate(&shape.solid)))
}

/// The mesh seen from the front, the right and above, in greys on a clear
/// ground: light and dark themes take the same picture.
pub fn shaded(mesh: &Mesh) -> Picture {
    let toward = DVec3::new(1.0, 0.7, 0.8).normalize();
    let right = DVec3::Z.cross(toward).normalize();
    let up = toward.cross(right);
    let flat = |p: DVec3| DVec2::new(p.dot(right), -p.dot(up));
    let points = || mesh.tris.iter().flat_map(|t| t.p).map(flat);
    let low = points().fold(DVec2::INFINITY, DVec2::min);
    let high = points().fold(DVec2::NEG_INFINITY, DVec2::max);
    let span = (high - low).max_element();
    let mut picture = Picture::clear(SIDE);
    if !span.is_finite() || span <= 0.0 {
        return picture;
    }
    let scale = (SIDE as f64 - 2.0 * BORDER) / span;
    let middle = (low + high) / 2.0;
    let on = |p: DVec3| {
        let at = (flat(p) - middle) * scale + DVec2::splat(SIDE as f64 / 2.0);
        DVec3::new(at.x, at.y, p.dot(toward))
    };
    let mut depth = vec![f64::NEG_INFINITY; SIDE * SIDE];
    let light = (toward + up * 0.8 - right * 0.4).normalize();
    for t in mesh.tris.iter().filter(|t| t.normal.dot(toward) > 0.0) {
        let grey = 95.0 + 125.0 * t.normal.dot(light).max(0.0);
        fill(t.p.map(on), |k, z| {
            if z > depth[k] {
                depth[k] = z;
                picture.set(k, [grey as u8, grey as u8, (grey + 12.0) as u8, 255]);
            }
        });
    }
    picture
}

/// Calls `paint` with every pixel whose middle lies in the triangle and
/// the depth there.
fn fill([a, b, c]: [DVec3; 3], mut paint: impl FnMut(usize, f64)) {
    let area = (b - a).truncate().perp_dot((c - a).truncate());
    if area.abs() < 1e-12 {
        return;
    }
    let low = a.min(b).min(c).floor().max(DVec3::ZERO);
    let high = a.max(b).max(c).ceil().min(DVec3::splat(SIDE as f64));
    for y in low.y as usize..high.y.max(0.0) as usize {
        for x in low.x as usize..high.x.max(0.0) as usize {
            let p = DVec2::new(x as f64 + 0.5, y as f64 + 0.5);
            let part = |q: DVec3, r: DVec3| (q.truncate() - p).perp_dot(r.truncate() - p) / area;
            let (u, v, w) = (part(b, c), part(c, a), part(a, b));
            if u >= 0.0 && v >= 0.0 && w >= 0.0 {
                paint(y * SIDE + x, u * a.z + v * b.z + w * c.z);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Every family shows something, not a full square, and quickly.
    #[test]
    fn every_family_has_a_picture() {
        for family in library::catalogue::all() {
            let id = family.about().id;
            let t = Instant::now();
            let picture = of_family(id);
            let drawn = picture.rgba.chunks(4).filter(|c| c[3] > 0).count();
            let share = drawn as f64 / (SIDE * SIDE) as f64;
            println!("{id}: {:?}, {share:.2} of the square", t.elapsed());
            assert!((0.02..0.98).contains(&share), "{id}: {share}");
        }
    }
}
