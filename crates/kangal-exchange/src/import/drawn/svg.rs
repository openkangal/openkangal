// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outlines of an SVG picture: paths, lines, rectangles, circles,
//! ellipses and polygons, through the transforms of their groups. Fills,
//! texts and pictures are not outlines and are counted.

use super::curves::{conic_piece, sketch_spline};
use super::svg_path::{numbers, pieces, Piece};
use super::xml::{self, Node};
use super::{Drawn, Line2, Unit, MOST_CURVES, PIXEL};
use glam::{DAffine2, DMat2, DVec2};
use kangal_kernel::bspline::BsplineCurve2;
use kangal_kernel::profile::Curve2;
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::{FRAC_PI_2, TAU};

/// A length with its unit in pixels, and whether the unit is one of the
/// paper (mm, in) and not of the screen.
fn length(text: &str) -> Option<(f64, bool)> {
    let text = text.trim();
    let cut = text
        .find(|c: char| c == '%' || (c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E')))
        .unwrap_or(text.len());
    let v: f64 = text[..cut].trim().parse().ok()?;
    let mm = match text[cut..].trim().to_ascii_lowercase().as_str() {
        "" | "px" => return v.is_finite().then_some((v, false)),
        "mm" => 1.0,
        "cm" => 10.0,
        "in" => 25.4,
        "pt" => 25.4 / 72.0,
        "pc" => 25.4 / 6.0,
        "q" => 0.25,
        _ => return None,
    };
    v.is_finite().then_some((v * mm / PIXEL, true))
}

/// The transform list of an element.
fn transform(text: &str) -> DAffine2 {
    let mut m = DAffine2::IDENTITY;
    for part in text.split(')') {
        let Some((name, list)) = part.split_once('(') else {
            continue;
        };
        let v = numbers(list);
        let get = |i: usize| v.get(i).copied();
        let name = name.trim().trim_start_matches(',').trim();
        let step = match (name, v.len()) {
            ("matrix", 6) => DAffine2::from_cols_array(&[v[0], v[1], v[2], v[3], v[4], v[5]]),
            ("translate", 1 | 2) => {
                DAffine2::from_translation(DVec2::new(v[0], get(1).unwrap_or(0.0)))
            }
            ("scale", 1 | 2) => DAffine2::from_scale(DVec2::new(v[0], get(1).unwrap_or(v[0]))),
            ("rotate", 1 | 3) => {
                let about = DVec2::new(get(1).unwrap_or(0.0), get(2).unwrap_or(0.0));
                DAffine2::from_translation(about)
                    * DAffine2::from_angle(v[0].to_radians())
                    * DAffine2::from_translation(-about)
            }
            ("skewX", 1) => DAffine2::from_mat2(DMat2::from_cols(
                DVec2::X,
                DVec2::new(v[0].to_radians().tan(), 1.0),
            )),
            ("skewY", 1) => DAffine2::from_mat2(DMat2::from_cols(
                DVec2::new(1.0, v[0].to_radians().tan()),
                DVec2::Y,
            )),
            _ => continue,
        };
        m = m * step;
    }
    m
}

struct Reader<'a> {
    nodes: &'a [Node],
    ids: HashMap<&'a str, usize>,
    out: Vec<Line2>,
    skipped: BTreeMap<String, usize>,
    /// The elements that may still be visited: one used many times counts
    /// each time.
    left: usize,
}

impl Reader<'_> {
    fn skip(&mut self, what: &str) {
        *self.skipped.entry(what.to_owned()).or_default() += 1;
    }

    fn put(&mut self, curve: Option<Curve2>, help: bool) {
        self.out.extend(curve.map(|curve| Line2 { curve, help }));
    }

    fn piece(&mut self, m: &DAffine2, piece: Piece, help: bool) {
        let on = |p: DVec2| m.transform_point2(p);
        let curve = match piece {
            Piece::Line(a, b) => Some(Curve2::Line { a: on(a), b: on(b) }),
            Piece::Bezier(points) => {
                let points = points.into_iter().map(on).collect();
                BsplineCurve2::bezier(points, None)
                    .ok()
                    .and_then(|c| sketch_spline(&c))
            }
            Piece::Arc {
                centre,
                p,
                q,
                start,
                sweep,
            } => {
                let turn = |v: DVec2| m.transform_vector2(v);
                conic_piece(on(centre), turn(p), turn(q), start, sweep)
            }
        };
        self.put(curve, help);
    }

    fn polygon(&mut self, m: &DAffine2, points: &[DVec2], closed: bool, help: bool) {
        for w in points.windows(2) {
            self.piece(m, Piece::Line(w[0], w[1]), help);
        }
        if let ([first, .., last], true) = (points, closed) {
            if first != last {
                self.piece(m, Piece::Line(*last, *first), help);
            }
        }
    }

    fn rectangle(&mut self, m: &DAffine2, at: DVec2, size: DVec2, r: DVec2, help: bool) {
        let r = r.min(size / 2.0);
        if !(r.x > 0.0 && r.y > 0.0) {
            let corner = |x: f64, y: f64| at + size * DVec2::new(x, y);
            let all = [
                corner(0.0, 0.0),
                corner(1.0, 0.0),
                corner(1.0, 1.0),
                corner(0.0, 1.0),
            ];
            return self.polygon(m, &all, true, help);
        }
        // Each side from the corner's round to the next, then the round.
        let sides = [
            (DVec2::ZERO, DVec2::X),
            (DVec2::X, DVec2::Y),
            (DVec2::ONE, -DVec2::X),
            (DVec2::Y, -DVec2::Y),
        ];
        for (k, (corner, way)) in sides.into_iter().enumerate() {
            let a = at + corner * size + way * r;
            let b = at + (corner + way) * size - way * r;
            self.piece(m, Piece::Line(a, b), help);
            let inward = way.perp();
            self.piece(
                m,
                Piece::Arc {
                    centre: b + inward * r,
                    p: DVec2::new(r.x, 0.0),
                    q: DVec2::new(0.0, r.y),
                    start: (k as f64 - 1.0) * FRAC_PI_2,
                    sweep: FRAC_PI_2,
                },
                help,
            );
        }
    }

    fn node(&mut self, place: usize, m: DAffine2, dashed: bool, depth: usize) {
        let nodes = self.nodes;
        let node = &nodes[place];
        if self.left == 0 || depth > 250 || self.out.len() > 4 * MOST_CURVES {
            self.left = 0;
            return;
        }
        self.left -= 1;
        // A property stands as an attribute or in the style.
        let style = |name: &str| {
            let own = node.get("style").and_then(|s| {
                s.split(';')
                    .filter_map(|p| p.split_once(':'))
                    .find(|(n, _)| n.trim() == name)
                    .map(|(_, v)| v.trim())
            });
            own.or_else(|| node.get(name))
        };
        if style("display") == Some("none") {
            return;
        }
        let help = match style("stroke-dasharray") {
            None | Some("inherit") => dashed,
            Some(dashes) => numbers(dashes).iter().any(|d| *d > 0.0),
        };
        let m = m * node.get("transform").map_or(DAffine2::IDENTITY, transform);
        let real = |name: &str| node.get(name).and_then(length).map(|l| l.0);
        let or0 = |name: &str| real(name).unwrap_or(0.0);
        let at = |x: &str, y: &str| DVec2::new(or0(x), or0(y));
        match node.name.as_str() {
            "svg" | "g" | "a" | "switch" => {
                let m = if node.name == "svg" && depth > 0 {
                    m * DAffine2::from_translation(at("x", "y"))
                } else {
                    m
                };
                for child in &node.children {
                    self.node(*child, m, help, depth + 1);
                }
            }
            "use" => {
                let id = node.get("href").and_then(|h| h.strip_prefix('#'));
                let Some(target) = id.and_then(|id| self.ids.get(id).copied()) else {
                    return self.skip("use");
                };
                let m = m * DAffine2::from_translation(at("x", "y"));
                if nodes[target].name == "symbol" {
                    for child in &nodes[target].children {
                        self.node(*child, m, help, depth + 1);
                    }
                } else {
                    self.node(target, m, help, depth + 1);
                }
            }
            "path" => {
                let (all, broken) = pieces(node.get("d").unwrap_or(""));
                for p in all {
                    self.piece(&m, p, help);
                }
                if broken {
                    self.skip("path");
                }
            }
            "line" => self.piece(&m, Piece::Line(at("x1", "y1"), at("x2", "y2")), help),
            "polyline" | "polygon" => {
                let v = numbers(node.get("points").unwrap_or(""));
                let points: Vec<DVec2> =
                    v.chunks_exact(2).map(|p| DVec2::new(p[0], p[1])).collect();
                self.polygon(&m, &points, node.name == "polygon", help);
            }
            "rect" => {
                let size = at("width", "height");
                if size.min_element() > 0.0 {
                    let (x, y) = (real("rx"), real("ry"));
                    let r = DVec2::new(x.or(y).unwrap_or(0.0), y.or(x).unwrap_or(0.0));
                    self.rectangle(&m, at("x", "y"), size, r, help);
                }
            }
            kind @ ("circle" | "ellipse") => {
                let r = match kind {
                    "circle" => DVec2::splat(or0("r")),
                    _ => at("rx", "ry"),
                };
                if r.min_element() > 0.0 {
                    let whole = Piece::Arc {
                        centre: at("cx", "cy"),
                        p: DVec2::new(r.x, 0.0),
                        q: DVec2::new(0.0, r.y),
                        start: 0.0,
                        sweep: TAU,
                    };
                    self.piece(&m, whole, help);
                }
            }
            what @ ("text" | "image" | "foreignObject") => self.skip(what),
            // Definitions, styles, names: nothing drawn.
            _ => {}
        }
    }
}

/// Reads an SVG picture; its page has its lower left corner at the origin.
pub fn read(text: &str) -> Result<Drawn, &'static str> {
    let nodes = xml::read(text).ok_or("err_di_not_svg")?;
    let root = &nodes[0];
    if root.name != "svg" {
        return Err("err_di_not_svg");
    }
    let side = |name: &str| root.get(name).and_then(length).filter(|l| l.0 > 0.0);
    let (width, height) = (side("width"), side("height"));
    let view = numbers(root.get("viewBox").unwrap_or(""));
    let view = match view[..] {
        [x, y, w, h] if w > 0.0 && h > 0.0 => Some((DVec2::new(x, y), DVec2::new(w, h))),
        _ => None,
    };
    // Pixels of one unit of the drawing: the picture fits into its page.
    let fit = |l: Option<(f64, bool)>, own: fn(DVec2) -> f64| {
        let (l, (_, size)) = (l?, view?);
        Some((l.0 / own(size), l.1))
    };
    let (x, y) = (fit(width, |v| v.x), fit(height, |v| v.y));
    let scale = match (x, y) {
        (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
        (one, other) => one.or(other),
    };
    let paper = |l: Option<(f64, bool)>| l.is_some_and(|l| l.1);
    let unit = match scale {
        Some((k, true)) => Unit::Stated(k * PIXEL),
        Some((k, false)) => Unit::Guessed(k * PIXEL),
        // Without a view box a unit is a pixel, of a page told in mm surely.
        None if view.is_none() && (paper(width) || paper(height)) => Unit::Stated(PIXEL),
        None => Unit::Guessed(PIXEL),
    };
    let (corner, tall) = match view {
        Some((corner, size)) => (corner, size.y),
        None => (DVec2::ZERO, height.map_or(0.0, |h| h.0)),
    };
    // y runs down the page.
    let up = DAffine2::from_scale(DVec2::new(1.0, -1.0))
        * DAffine2::from_translation(-corner - DVec2::new(0.0, tall));
    let mut ids = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if let Some(id) = n.get("id") {
            ids.entry(id).or_insert(i);
        }
    }
    let mut reader = Reader {
        nodes: &nodes,
        ids,
        out: Vec::new(),
        skipped: BTreeMap::new(),
        left: 200_000,
    };
    reader.node(0, up, false, 0);
    if reader.left == 0 {
        return Err("err_di_many");
    }
    Ok(Drawn {
        lines: reader.out,
        unit,
        skipped: reader.skipped.into_iter().collect(),
    })
}
