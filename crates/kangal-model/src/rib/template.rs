// SPDX-License-Identifier: AGPL-3.0-or-later
//! Templates in true size to wrap round a tube for its cuts
//! (docs/design/tubes.md §5), as a picture whose units are millimetres.

use std::f64::consts::TAU;
use std::fmt::Write;

/// Places round the tube a curve is drawn through.
const PLACES: usize = 72;
/// The thickness of the paper (mm).
const PAPER: f64 = 0.1;
/// White round the drawing (mm).
const EDGE: f64 = 10.0;
/// The paper kept behind the lowest point of the curve (mm).
const BAND: f64 = 30.0;

/// How far the cut lies from the middle of the tube, along it, at the angle
/// `phi` round it: `cut` is the angle between the cut and a square one, and the
/// longest line lies at 0.
pub fn mitre(radius: f64, cut: f64, phi: f64) -> f64 {
    radius * cut.tan() * phi.cos()
}

/// The sheet with one template for each different corner of `turns` (radians,
/// each cut by `turn / 2`) of a tube of `diameter`, called `name`.
pub fn sheet(name: &str, diameter: f64, turns: &[f64]) -> String {
    let mut kinds: Vec<(f64, usize)> = Vec::new();
    for &t in turns {
        match kinds.iter_mut().find(|k| (k.0 - t).abs() < 1e-6) {
            Some(k) => k.1 += 1,
            None => kinds.push((t, 1)),
        }
    }
    let radius = diameter / 2.0;
    let round = TAU * (radius + PAPER / 2.0);
    let name = name.replace('&', "&amp;").replace('<', "&lt;");
    let mut body = String::new();
    let mut top = EDGE;
    for (turn, count) in &kinds {
        let cut = turn / 2.0;
        let high = mitre(radius, cut, 0.0);
        let middle = top + 6.0 + high;
        let mut path = String::new();
        for k in 0..=PLACES {
            let phi = TAU * k as f64 / PLACES as f64;
            let x = EDGE + round * k as f64 / PLACES as f64;
            let y = middle - mitre(radius, cut, phi);
            let _ = write!(path, "{}{x:.3},{y:.3} ", if k == 0 { "M" } else { "L" });
        }
        let low = middle + high + BAND;
        let (left, right) = (EDGE, EDGE + round);
        let _ = write!(path, "L{right:.3},{low:.3} L{left:.3},{low:.3} Z");
        let _ = writeln!(
            body,
            r#"<path d="{path}" fill="none" stroke="black" stroke-width="0.2"/>"#
        );
        let _ = writeln!(
            body,
            r#"<text x="{:.3}" y="{:.3}" font-size="4">{name}: D {diameter:.2}, cut {:.2} deg, {count} corners, 2 ends each. Longest line at both edges. Cut along the outer line.</text>"#,
            left,
            top + 4.0,
            cut.to_degrees()
        );
        top = low + EDGE;
    }
    let _ = writeln!(
        body,
        r#"<path d="M{EDGE},{0:.3} h100 m0,-2 v4 m-100,-4 v4" fill="none" stroke="black" stroke-width="0.2"/><text x="{1}" y="{2:.3}" font-size="4">100 mm: check the size of the print here</text>"#,
        top,
        EDGE + 105.0,
        top + 1.5
    );
    let (w, h) = ((round + 2.0 * EDGE).max(200.0), top + EDGE);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.3}mm\" height=\"{h:.3}mm\" viewBox=\"0 0 {w:.3} {h:.3}\">\n{body}</svg>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_of_a_45_degree_corner() {
        let cut = 22.5f64.to_radians();
        for (deg, y) in [(0.0, 12.4264), (45.0, 8.7868), (90.0, 0.0)] {
            assert!((mitre(30.0, cut, f64::to_radians(deg)) - y).abs() < 1e-4);
        }
        let text = sheet("Tube.1", 60.0, &[2.0 * cut, 2.0 * cut, 1.0]);
        assert_eq!(text.matches("<path").count(), 3);
        assert!(text.contains("2 corners"));
    }
}
