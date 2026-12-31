// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures for the report (docs/design/analysis-results-kept.md,
//! "Report"), drawn here so that every front end has them: a scene from an
//! isometric direction, with hidden surfaces removed by a depth buffer, as a
//! PNG file, and where its labels stand.

use crate::analysis::CutAt;
use crate::picture::Scene;
use glam::DVec3;
use image::ImageEncoder as _;

pub(crate) const WIDTH: usize = 720;
pub(crate) const HEIGHT: usize = 480;
/// Each side of a pixel is sampled this often, for smooth outlines.
const FINE: usize = 2;
/// The free margin, as a part of the picture.
const MARGIN: f64 = 0.06;
/// Lines lie this part of the picture's depth before what they are on.
const LIFT: f64 = 2e-3;
const LINE: [u8; 3] = [60, 66, 78];
const DOT: [u8; 3] = [0, 0, 0];

/// A picture as a file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shot {
    pub(crate) png: Vec<u8>,
    /// Texts, and where they stand: parts of the width and the height from
    /// the upper left corner.
    pub(crate) labels: Vec<([f64; 2], String)>,
}

/// Where the eye is, so that the face a cut makes is seen; without one in
/// front, right and above.
fn eye(cut: Option<CutAt>) -> DVec3 {
    let mut eye = DVec3::new(1.0, -1.0, 1.0);
    if let Some(cut) = cut.filter(|c| c.normal.is_some()) {
        let [_, toward] = cut.plane();
        eye = eye.reject_from_normalized(toward) + toward;
    } else if let Some(cut) = cut {
        eye[usize::from(cut.axis.min(2))] = if cut.far { -1.0 } else { 1.0 };
    }
    eye.normalize()
}

/// From the part to the pixels; z is towards the eye.
struct View {
    right: DVec3,
    up: DVec3,
    eye: DVec3,
    middle: DVec3,
    zoom: f64,
}

impl View {
    /// Shows all of `points`.
    fn of(eye: DVec3, points: impl Iterator<Item = DVec3>) -> Option<View> {
        let right = DVec3::Z.cross(eye).normalize();
        let mut view = View {
            right,
            up: eye.cross(right),
            eye,
            middle: DVec3::ZERO,
            zoom: 1.0,
        };
        let mut points = points.map(|p| view.turned(p));
        let first = points.next()?;
        let (lo, hi) = points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let size = (hi - lo).max(DVec3::splat(1e-9));
        let room = (1.0 - 2.0 * MARGIN) * FINE as f64;
        view.middle = (lo + hi) / 2.0;
        view.zoom = (room * WIDTH as f64 / size.x).min(room * HEIGHT as f64 / size.y);
        Some(view)
    }

    fn turned(&self, p: DVec3) -> DVec3 {
        DVec3::new(p.dot(self.right), p.dot(self.up), p.dot(self.eye))
    }

    fn pixel(&self, p: DVec3) -> DVec3 {
        let q = (self.turned(p) - self.middle) * self.zoom;
        let half = [WIDTH, HEIGHT].map(|n| (n * FINE) as f64 / 2.0);
        DVec3::new(half[0] + q.x, half[1] - q.y, q.z)
    }
}

/// The picture while it is drawn.
struct Canvas {
    pixels: Vec<[u8; 3]>,
    depth: Vec<f64>,
}

impl Canvas {
    const W: usize = WIDTH * FINE;
    const H: usize = HEIGHT * FINE;

    fn new() -> Canvas {
        Canvas {
            pixels: vec![[255; 3]; Self::W * Self::H],
            depth: vec![f64::NEG_INFINITY; Self::W * Self::H],
        }
    }

    fn dot(&mut self, x: usize, y: usize, z: f64, colour: [u8; 3]) {
        let i = y * Self::W + x;
        if z > self.depth[i] {
            (self.depth[i], self.pixels[i]) = (z, colour);
        }
    }

    fn triangle(&mut self, [a, b, c]: [DVec3; 3], colours: [[u8; 3]; 3], light: f64) {
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if area.abs() < 1e-12 {
            return;
        }
        let span = |least: f64, most: f64, end: usize| {
            let from = least.floor().clamp(0.0, end as f64) as usize;
            from..(most.ceil().clamp(0.0, end as f64) as usize)
        };
        let columns = span(a.x.min(b.x).min(c.x), a.x.max(b.x).max(c.x), Self::W);
        for y in span(a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y), Self::H) {
            for x in columns.clone() {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let wb = ((px - a.x) * (c.y - a.y) - (py - a.y) * (c.x - a.x)) / area;
                let wc = ((b.x - a.x) * (py - a.y) - (b.y - a.y) * (px - a.x)) / area;
                let w = [1.0 - wb - wc, wb, wc];
                if w.iter().any(|w| *w < -1e-9) {
                    continue;
                }
                let mix =
                    |k: usize| -> f64 { (0..3).map(|i| w[i] * f64::from(colours[i][k])).sum() };
                let colour = [0, 1, 2].map(|k| (mix(k) * light).round() as u8);
                self.dot(x, y, w[0] * a.z + w[1] * b.z + w[2] * c.z, colour);
            }
        }
    }

    /// A line two samples wide.
    fn line(&mut self, [a, b]: [DVec3; 2], lift: f64) {
        let steps = (b - a).truncate().abs().max_element().ceil().max(1.0) as usize;
        for i in 0..=steps {
            let p = a.lerp(b, i as f64 / steps as f64);
            self.spot(p, 1, lift, LINE);
        }
    }

    /// A square of `2 half` samples around `p`.
    fn spot(&mut self, p: DVec3, half: i64, lift: f64, colour: [u8; 3]) {
        let (x, y) = (p.x.floor() as i64, p.y.floor() as i64);
        for y in y - half + 1..=y + half {
            for x in x - half + 1..=x + half {
                let inside = (0..Self::W as i64).contains(&x) && (0..Self::H as i64).contains(&y);
                if inside {
                    self.dot(x as usize, y as usize, p.z + lift, colour);
                }
            }
        }
    }

    /// Made smaller by [`FINE`], as a PNG file.
    fn png(&self) -> Option<Vec<u8>> {
        let mut small = Vec::with_capacity(WIDTH * HEIGHT * 3);
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                for channel in 0..3 {
                    let samples = (0..FINE * FINE).map(|i| {
                        let row = y * FINE + i / FINE;
                        usize::from(self.pixels[row * Self::W + x * FINE + i % FINE][channel])
                    });
                    small.push((samples.sum::<usize>() / (FINE * FINE)) as u8);
                }
            }
        }
        let mut out = Vec::new();
        image::codecs::png::PngEncoder::new(&mut out)
            .write_image(
                &small,
                WIDTH as u32,
                HEIGHT as u32,
                image::ExtendedColorType::Rgb8,
            )
            .ok()?;
        Some(out)
    }
}

/// `scene` amplified `times`; seen so that the face of `cut` is in view.
/// `None` when it is empty.
pub(crate) fn shot(scene: &Scene, times: f64, cut: Option<CutAt>) -> Option<Shot> {
    let faces = scene.faces(times);
    let lines: Vec<[DVec3; 2]> = scene.all_lines(times).collect();
    let eye = eye(cut);
    let corners = faces.iter().flat_map(|f| f.0);
    let view = View::of(eye, corners.chain(lines.iter().flatten().copied()))?;
    let mut canvas = Canvas::new();
    for (corners, colours) in &faces {
        let [a, b, c] = *corners;
        let Some(normal) = (b - a).cross(c - a).try_normalize() else {
            continue;
        };
        let light = 0.45 + 0.55 * normal.dot(eye).abs();
        canvas.triangle(corners.map(|p| view.pixel(p)), *colours, light);
    }
    let lift = LIFT * (WIDTH * FINE) as f64;
    for line in &lines {
        canvas.line(line.map(|p| view.pixel(p)), lift);
    }
    let mut labels = Vec::new();
    for mark in &scene.marks {
        let p = view.pixel(mark.place.to(times));
        // A label is read even when its place is on the far side.
        canvas.spot(p, 3, f64::INFINITY, DOT);
        let part = [p.x / Canvas::W as f64, p.y / Canvas::H as f64];
        labels.push((part, mark.text.clone()));
    }
    Some(Shot {
        png: canvas.png()?,
        labels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Picture;
    use crate::analysis_fields::{Fields, Skin, Step};
    use crate::picture::{draw, Ground, Solved};
    use std::sync::Arc;

    #[test]
    fn the_nearer_face_hides_the_one_behind() {
        // Two triangles facing the eye, the hotter one behind.
        let eye = eye(None);
        let (r, u) = (DVec3::new(1.0, 1.0, 0.0), DVec3::new(-1.0, 1.0, 2.0));
        let near = [DVec3::ZERO, r * 10.0, u * 10.0].map(|p| p + eye * 5.0);
        let far = [DVec3::ZERO, r * 10.0, u * 10.0].map(|p| p - eye * 5.0);
        let fields = Fields {
            skin: Arc::new(Skin {
                nodes: near.into_iter().chain(far).collect(),
                triangles: vec![[0, 1, 2], [3, 4, 5]],
                ..Skin::default()
            }),
            steps: vec![Step {
                displacement: vec![DVec3::ZERO; 6],
                von_mises: vec![0.0, 0.0, 0.0, 9.0, 9.0, 9.0],
                ..Step::default()
            }],
        };
        let solved = Solved {
            fields: Arc::new(fields),
            ..Solved::default()
        };
        let words = crate::test_words::words();
        let mut picture = Picture::default();
        let scene = draw(&solved, &picture, None, &words, Ground::Light).unwrap();
        assert_eq!(scene.scale.range, [0.0, 9.0]);
        let file = shot(&scene, 1.0, None).unwrap();
        let read = image::load_from_memory(&file.png).unwrap().to_rgb8();
        assert_eq!(read.dimensions(), (WIDTH as u32, HEIGHT as u32));
        let blue = read.pixels().filter(|p| p.0[2] > 150 && p.0[0] < 80);
        assert!(blue.count() > 1000, "the near face is drawn");
        let red = read.pixels().filter(|p| p.0[0] > 150 && p.0[2] < 80);
        assert!(red.count() < 20, "the far one is hidden");
        assert!(file.labels.is_empty());
        picture.extremes = true;
        let marked = draw(&solved, &picture, None, &words, Ground::Light).unwrap();
        let labels = shot(&marked, 1.0, None).unwrap().labels;
        assert_eq!(labels.len(), 2);
        assert!(labels
            .iter()
            .all(|l| l.0.iter().all(|p| (0.0..=1.0).contains(p))));
        assert!(shot(&Scene::default(), 1.0, None).is_none());
    }
}
