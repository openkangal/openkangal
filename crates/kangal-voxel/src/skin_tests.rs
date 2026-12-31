// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

/// A box from `lo` to `hi`, facing out, or in for a hole.
fn block(lo: [f64; 3], hi: [f64; 3], out: bool) -> Vec<Triangle> {
    let mut all = Vec::new();
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for up in [false, true] {
            let at = |du: bool, dv: bool| {
                let mut p = [0.0; 3];
                p[axis] = if up { hi[axis] } else { lo[axis] };
                p[u] = if du { hi[u] } else { lo[u] };
                p[v] = if dv { hi[v] } else { lo[v] };
                DVec3::from(p)
            };
            let [a, b, c, d] = [
                at(false, false),
                at(true, false),
                at(true, true),
                at(false, true),
            ];
            match up == out {
                true => all.extend([[a, b, c], [a, c, d]]),
                false => all.extend([[a, c, b], [a, d, c]]),
            }
        }
    }
    all
}

fn quad(all: &mut Vec<Triangle>, q: [[f64; 3]; 4]) {
    let q = q.map(DVec3::from);
    all.push([q[0], q[1], q[2]]);
    all.push([q[0], q[2], q[3]]);
}

/// A box of 40 with walls of 4 and a port of 6 × 6 through the wall at the
/// greatest x, and a block of 10 inside. Returned apart: the box, the block.
fn housing() -> (Vec<Triangle>, Vec<Triangle>) {
    let (y, z) = ([17.0, 23.0], [17.0, 23.0]);
    let not_x_wall = |t: &Triangle, x: f64| !t.iter().all(|p| p.x == x);
    let mut all = block([0.0; 3], [40.0; 3], true);
    all.retain(|t| not_x_wall(t, 40.0));
    let mut inner = block([4.0; 3], [36.0; 3], false);
    inner.retain(|t| not_x_wall(t, 36.0));
    all.extend(inner);
    // The wall about the port, outside (facing +x) and inside (facing −x).
    for (x, lo, hi, out) in [(40.0, 0.0, 40.0, true), (36.0, 4.0, 36.0, false)] {
        for (a, b) in [
            ([lo, lo], [hi, z[0]]),
            ([lo, z[1]], [hi, hi]),
            ([lo, z[0]], [y[0], z[1]]),
            ([y[1], z[0]], [hi, z[1]]),
        ] {
            let mut q = [
                [x, a[0], a[1]],
                [x, b[0], a[1]],
                [x, b[0], b[1]],
                [x, a[0], b[1]],
            ];
            if !out {
                q.reverse();
            }
            quad(&mut all, q);
        }
    }
    // The sides of the port face into it.
    let hole = block([36.0, y[0], z[0]], [40.0, y[1], z[1]], false);
    let ends = |t: &Triangle| t.iter().all(|p| p.x == 36.0) || t.iter().all(|p| p.x == 40.0);
    all.extend(hole.into_iter().filter(|t| !ends(t)));
    (all, block([15.0; 3], [25.0; 3], true))
}

fn both() -> Vec<Triangle> {
    let (mut all, inside) = housing();
    all.extend(inside);
    all
}

#[test]
fn an_open_port_lets_the_flood_in() {
    // 40³ − 32³ − 6·6·4 + 10³.
    let skin = Skin::new(&both(), 1.0, 0.0).unwrap();
    assert_eq!(skin.volume(), 32088.0);
    let (_, inside) = housing();
    assert!(inside.iter().all(|t| skin.shows(t, 0.0)));
}

#[test]
fn a_port_that_is_shut_fills_the_inside() {
    let skin = Skin::new(&both(), 1.0, 4.0).unwrap();
    let full = 64000.0;
    assert!(
        skin.volume() > full - 100.0 && skin.volume() <= full,
        "{}",
        skin.volume()
    );
    // Nothing sticks out.
    let frame = skin.body.frame();
    for at in (0..frame.len()).filter(|at| skin.body.values()[*at]) {
        let c = frame.centre(frame.cube(at));
        assert!(
            c.cmpgt(DVec3::ZERO).all() && c.cmplt(DVec3::splat(40.0)).all(),
            "{c}"
        );
    }
    let (_, inside) = housing();
    assert!(!inside.iter().any(|t| skin.shows(t, 4.0)));
    let outer = block([0.0; 3], [40.0; 3], true);
    assert!(outer.iter().all(|t| skin.shows(t, 4.0)));
}

#[test]
fn the_border_encloses_the_volume() {
    let skin = Skin::new(&both(), 1.0, 4.0).unwrap();
    let (points, triangles) = skin.border();
    let volume: f64 = triangles
        .iter()
        .map(|t| t.map(|v| points[v as usize]))
        .map(|[a, b, c]| a.dot(b.cross(c)) / 6.0)
        .sum();
    assert!((volume - skin.volume()).abs() < 1e-6, "{volume}");
}

#[test]
fn distances_are_those_to_the_nearest() {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 1.0,
        dims: [7, 6, 5],
    };
    let marks = [[1, 1, 1], [5, 4, 3], [6, 0, 4]];
    let mut marked = Dense::filled(frame, false).unwrap();
    marks.iter().for_each(|m| marked.set(*m, true));
    let away = away_from(&marked);
    for at in 0..frame.len() {
        let c = frame.cube(at);
        let to = |m: &[usize; 3]| (0..3).map(|k| c[k].abs_diff(m[k]).pow(2)).sum::<usize>();
        let nearest = marks.iter().map(to).min().unwrap();
        assert_eq!(away.values()[at], nearest as f32, "{c:?}");
    }
}

#[test]
fn a_grid_that_is_too_fine_is_refused() {
    let all = block([0.0; 3], [1000.0; 3], true);
    assert!(matches!(
        Skin::new(&all, 0.1, 0.0),
        Err(FrameError::TooMany { .. })
    ));
    assert!(Skin::new(&[], 1.0, 0.0).is_err());
}
