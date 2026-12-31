// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blanks and tools for the tests.

use crate::{Blank, Metal, Mirror, Role, Tool, YieldLaw};
use std::f64::consts::PI;

pub(crate) fn near(got: f64, want: f64, part: f64) {
    assert!((got - want).abs() <= part * want.abs(), "{got}, not {want}");
}

/// Steel that goes on at `stress` once it yields.
pub(crate) fn plain(stress: f64) -> Metal {
    Metal {
        young: 200_000.0,
        poisson: 0.3,
        density: 7.85e-9,
        curve: vec![[0.0, stress]],
        yields: YieldLaw::even(),
    }
}

/// AA5754-O as in arXiv 1703.10126: Voce 102.75, 292.14, 13.5.
pub(crate) fn aluminium(yields: YieldLaw) -> Metal {
    let at = |k: i32| 1.5 * (f64::from(k) / 60.0).powi(2);
    Metal {
        young: 68_000.0,
        poisson: 0.33,
        density: 2.7e-9,
        curve: (0..=60)
            .map(|k| [at(k), 292.14 - (292.14 - 102.75) * (-13.5 * at(k)).exp()])
            .collect(),
        yields,
    }
}

/// `nx` by `ny` squares cut in two, from the origin on, no mirrors.
pub(crate) fn strip([length, width]: [f64; 2], [nx, ny]: [u32; 2], thickness: f64) -> Blank {
    let mut points = Vec::new();
    for i in 0..=nx {
        for j in 0..=ny {
            points.push([
                length * f64::from(i) / f64::from(nx),
                width * f64::from(j) / f64::from(ny),
            ]);
        }
    }
    let mut triangles = Vec::new();
    for i in 0..nx {
        for j in 0..ny {
            let n = |i: u32, j: u32| i * (ny + 1) + j;
            let [a, b, c, d] = [n(i, j), n(i + 1, j), n(i + 1, j + 1), n(i, j + 1)];
            match (i + j) % 2 {
                0 => triangles.extend([[a, b, c], [a, c, d]]),
                _ => triangles.extend([[a, b, d], [b, c, d]]),
            }
        }
    }
    Blank {
        points,
        triangles,
        thickness,
        mirrors: Vec::new(),
    }
}

/// A quarter of a disc in `n` rings, mirrored at x = 0 and y = 0: six equal
/// triangles around the middle, cut to a quarter.
pub(crate) fn quarter(radius: f64, n: u32, thickness: f64) -> Blank {
    let first = |i: u32| if i == 0 { 0 } else { 1 + i * (i - 1) + (i - 1) };
    // Ring i has 2 i sides over the quarter.
    let mut points = vec![[0.0, 0.0]];
    for i in 1..=n {
        for j in 0..=2 * i {
            let angle = 0.5 * PI * f64::from(j) / f64::from(2 * i);
            let r = radius * f64::from(i) / f64::from(n);
            let snap = |v: f64| if v.abs() < 1e-9 { 0.0 } else { v };
            points.push([snap(r * angle.cos()), snap(r * angle.sin())]);
        }
    }
    let mut triangles = Vec::new();
    for i in 0..n {
        // Two sectors, each with i + 1 sides outside and i inside.
        for sector in 0..2 {
            for k in 0..=i {
                let outside = first(i + 1) + sector * (i + 1) + k;
                let inside = if i == 0 { 0 } else { first(i) + sector * i + k };
                triangles.push([inside, outside, outside + 1]);
                if k < i {
                    triangles.push([inside, outside + 1, inside + 1]);
                }
            }
        }
    }
    let mirror = |normal| Mirror {
        point: [0.0; 2],
        normal,
    };
    Blank {
        points,
        triangles,
        thickness,
        mirrors: vec![mirror([1.0, 0.0]), mirror([0.0, 1.0])],
    }
}

/// `line`, `[radius, z]` from point to point, turned about z over more than a
/// quarter. Its left side, looking along it, is outside the tool.
pub(crate) fn turned(role: Role, line: &[[f64; 2]], sides: u32) -> Tool {
    let mut points = Vec::new();
    for j in 0..=sides {
        let angle = -0.1 + (0.5 * PI + 0.2) * f64::from(j) / f64::from(sides);
        points.extend(
            line.iter()
                .map(|[r, z]| [r * angle.cos(), r * angle.sin(), *z]),
        );
    }
    let (m, mut triangles) = (line.len() as u32, Vec::new());
    for j in 0..sides {
        for i in 0..m - 1 {
            let [a, b] = [j * m + i, j * m + i + 1];
            let [c, d] = [a + m, b + m];
            triangles.extend([[a, b, d], [a, d, c]]);
        }
    }
    Tool {
        role,
        points,
        triangles,
        friction: None,
    }
}

/// Points of a quarter turn about `middle` from angle `from` to `to`, in
/// degrees.
pub(crate) fn arc(middle: [f64; 2], radius: f64, from: f64, to: f64) -> Vec<[f64; 2]> {
    (0..=12)
        .map(|k| {
            let angle = (from + (to - from) * f64::from(k) / 12.0).to_radians();
            [
                middle[0] + radius * angle.cos(),
                middle[1] + radius * angle.sin(),
            ]
        })
        .collect()
}

/// Punch, die and blank holder of a round cup, the punch moving along +z.
pub(crate) fn cup_tools(
    [punch, punch_edge]: [f64; 2],
    [die, die_edge]: [f64; 2],
    [holder, outside]: [f64; 2],
) -> Vec<Tool> {
    // The end of the punch points along +z; looking from its middle outwards
    // the left side is above it.
    let mut end = vec![[0.0, 0.0]];
    end.extend(arc(
        [punch - punch_edge, -punch_edge],
        punch_edge,
        90.0,
        0.0,
    ));
    end.push([punch, -60.0]);
    // The die stands above the blank; walked from outside in, its left side
    // is below it.
    let mut ring = vec![[outside, 0.0]];
    ring.extend(arc([die + die_edge, die_edge], die_edge, 270.0, 180.0));
    ring.push([die, 60.0]);
    let plate = vec![[holder, 0.0], [outside, 0.0]];
    vec![
        turned(Role::Punch, &end, 60),
        turned(Role::Die, &ring, 60),
        turned(Role::Holder, &plate, 30),
    ]
}

/// `line`, `[x, z]` from point to point, drawn out over `width` along y and a little
/// beyond. Its left side, looking along it, is outside the tool.
pub(crate) fn drawn_out(role: Role, line: &[[f64; 2]], width: f64) -> Tool {
    let mut tool = Tool {
        role,
        points: Vec::new(),
        triangles: Vec::new(),
        friction: None,
    };
    for y in [-1.0, width + 1.0] {
        tool.points.extend(line.iter().map(|[x, z]| [*x, y, *z]));
    }
    let m = line.len() as u32;
    for a in 0..m - 1 {
        let [b, c, d] = [a + 1, a + m, a + m + 1];
        tool.triangles.extend([[a, b, d], [a, d, c]]);
    }
    tool
}
