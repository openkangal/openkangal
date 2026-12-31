// SPDX-License-Identifier: AGPL-3.0-or-later
//! The small picture of a document in the list of recent files
//! (docs/design/interface-customize.md, "Documents"): its visible solids in
//! grey levels from the standard isometric view, made on the processor so it
//! is the same with and without a graphics card.

use super::recent::PICTURE;
use crate::session::Session;
use crate::workspace::Workspace;
use crate::DVec3;

/// Empty pixels left around the model.
const MARGIN: f64 = 4.0;
/// The darkest grey of a face; 0 is no face.
const DARKEST: f64 = 80.0;

/// Screen right, screen up and the direction towards the viewer.
fn view() -> [DVec3; 3] {
    let right = DVec3::new(-1.0, 1.0, 0.0).normalize();
    let up = DVec3::new(-1.0, -1.0, 2.0).normalize();
    [right, up, right.cross(up)]
}

/// The picture of `triangles`, row by row from the top; `None` without any.
fn draw(triangles: impl Iterator<Item = [DVec3; 3]> + Clone) -> Option<Vec<u8>> {
    let mut picture = vec![0u8; PICTURE[0] * PICTURE[1]];
    raster(triangles, PICTURE, |pixel, _, _, lit| {
        picture[pixel] = (DARKEST + (255.0 - DARKEST) * lit) as u8;
    })?;
    Some(picture)
}

/// Draws `triangles` into a picture of `size` pixels, all of them in it. For
/// each point in sight so far `paint` gets the pixel (row by row from the
/// top), the number of the triangle, the weights of its corners there and
/// how brightly it is lit (0 to 1). `None` without a triangle.
pub(crate) fn raster(
    triangles: impl Iterator<Item = [DVec3; 3]> + Clone,
    [w, h]: [usize; 2],
    mut paint: impl FnMut(usize, usize, [f64; 3], f64),
) -> Option<()> {
    let axes = view();
    let seen = |p: DVec3| DVec3::new(p.dot(axes[0]), p.dot(axes[1]), p.dot(axes[2]));
    let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for p in triangles.clone().flatten() {
        lo = lo.min(seen(p));
        hi = hi.max(seen(p));
    }
    let size = hi - lo;
    if !size.is_finite() || size.x.max(size.y) <= 0.0 {
        return None;
    }
    let (wide, high) = (w as f64, h as f64);
    let fit = |room: f64, size: f64| (room - 2.0 * MARGIN) / size.max(1e-9);
    let scale = fit(wide, size.x).min(fit(high, size.y));
    let middle = (lo + hi) / 2.0;
    let pixel = |p: DVec3| {
        let d = (seen(p) - middle) * scale;
        DVec3::new(wide / 2.0 + d.x, high / 2.0 - d.y, d.z)
    };
    let mut depth = vec![f64::NEG_INFINITY; w * h];
    for (n, t) in triangles.enumerate() {
        let [a, b, c] = t.map(pixel);
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if area.abs() < 1e-9 {
            continue;
        }
        let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
        // Light from the upper left of the viewer.
        let light = (axes[2] + 0.6 * axes[1] - 0.5 * axes[0]).normalize();
        let lit = normal.dot(light).abs();
        let range = |a: f64, b: f64, c: f64, n: usize| {
            let from = a.min(b).min(c).floor().max(0.0) as usize;
            let to = a.max(b).max(c).ceil().clamp(0.0, n as f64) as usize;
            from..to
        };
        for y in range(a.y, b.y, c.y, h) {
            for x in range(a.x, b.x, c.x, w) {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let v = ((px - a.x) * (c.y - a.y) - (py - a.y) * (c.x - a.x)) / area;
                let u = ((b.x - a.x) * (py - a.y) - (b.y - a.y) * (px - a.x)) / area;
                if v < 0.0 || u < 0.0 || u + v > 1.0 {
                    continue;
                }
                let z = a.z + v * (b.z - a.z) + u * (c.z - a.z);
                let i = y * w + x;
                if z > depth[i] {
                    depth[i] = z;
                    paint(i, n, [1.0 - u - v, v, u], lit);
                }
            }
        }
    }
    Some(())
}

impl Session {
    /// The picture of the document for the list of recent files; `None` when
    /// it shows no solid.
    pub fn small_picture(&self) -> Option<Vec<u8>> {
        let shown = self.visible();
        draw(shown.solids.iter().flat_map(|s| s.mesh.each_corners()))
    }

    /// The document was opened from a place: it is on the list of recent
    /// files. Nothing for a document without a place.
    pub fn note_recent(&mut self) {
        if let Some(location) = self.location.clone() {
            self.note_recent_at(&location);
        }
    }

    /// [`Session::note_recent`] with the location written in full as `place`.
    pub fn note_recent_at(&mut self, place: &str) {
        if self.location.is_none() {
            return;
        }
        let name = self.cx.doc.state.name.clone();
        let picture = self.small_picture();
        self.interface_mut().note_file(place, &name, picture);
    }
}

impl Workspace {
    /// The document the save request came from was stored at `location`: it
    /// leads the recent files. Called before [`Workspace::saved`], which may
    /// close it.
    pub fn note_stored(&mut self, location: &str) {
        let s = self.file_session();
        let (name, picture) = (s.cx.doc.state.name.clone(), s.small_picture());
        self.interface_mut().note_file(location, &name, picture);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearer_triangle_is_the_one_seen_and_the_margin_stays_empty() {
        let [right, up, to] = view();
        let at = |x: f64, y: f64, z: f64| right * x + up * y + to * z;
        // Facing the viewer in front of a larger tilted one.
        let front = [at(-1.0, -1.0, 5.0), at(1.0, -1.0, 5.0), at(0.0, 1.0, 5.0)];
        let back = [at(-4.0, -3.0, 0.0), at(4.0, -3.0, 0.0), at(0.0, 3.0, -9.0)];
        let picture = draw([front, back].into_iter()).unwrap();
        let [w, h] = PICTURE;
        assert_eq!(picture.len(), w * h);
        let middle = picture[h / 2 * w + w / 2];
        let beside = picture[(h - 8) * w + w / 2];
        assert!(middle > 0 && beside > 0 && middle != beside);
        assert_eq!(picture, draw([back, front].into_iter()).unwrap());
        assert!(picture[..w].iter().all(|p| *p == 0));
        assert!(draw(std::iter::empty()).is_none());
    }
}
