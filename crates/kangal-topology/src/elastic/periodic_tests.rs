// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::elastic::stiffness::isotropic;

fn never() -> bool {
    false
}

#[test]
fn a_full_cell_is_its_material() {
    let d = isotropic(210.0, 0.3);
    let even = repeated([5, 4, 3], &[1.0; 60], &d, &never).unwrap();
    for (a, b) in even.stiffness.iter().flatten().zip(d.iter().flatten()) {
        assert!((a - b).abs() < 1e-9 * 210.0);
    }
    assert!((even.young() - 210.0).abs() < 1e-9 && (even.zener() - 1.0).abs() < 1e-9);
}

/// Layers of a stiff and a soft material across z. Closed form (Backus
/// 1962): with `M` for `c11` and the mean `<·>`:
/// `C33 = 1 / <1/M>`, `C44 = 1 / <1/G>`, `C66 = <G>`,
/// `C13 = <λ/M> C33`, `C11 = <M − λ²/M> + <λ/M>² C33`.
#[test]
fn layers_have_their_closed_form() {
    let d = isotropic(100.0, 0.25);
    let soft = 0.1;
    let parts = [1.0, 1.0, 1.0, soft, soft, soft, soft, soft];
    let share: Vec<f32> = (0..3 * 3 * 8).map(|e| parts[e / 9] as f32).collect();
    let even = repeated([3, 3, 8], &share, &d, &never).unwrap();
    let mean = |f: &dyn Fn(f64) -> f64| parts.iter().map(|s| f(*s)).sum::<f64>() / 8.0;
    let (m, l, g) = (d[0][0], d[0][1], d[3][3]);
    let c33 = 1.0 / mean(&|s| 1.0 / (s * m));
    let ratio = l / m;
    for ((r, c), want) in [
        ((2, 2), c33),
        ((3, 3), 1.0 / mean(&|s| 1.0 / (s * g))),
        ((5, 5), mean(&|s| s * g)),
        ((0, 2), ratio * c33),
        ((0, 0), mean(&|s| s * (m - l * l / m)) + ratio * ratio * c33),
    ] {
        let got = even.stiffness[r][c];
        assert!((got / want - 1.0).abs() < 1e-5, "{r}{c}: {got} for {want}");
    }
}

/// Two materials with ratios of their own, layered across z (Backus 1962).
#[test]
fn layers_of_two_materials() {
    let both = [isotropic(100.0, 0.25), isotropic(12.0, 0.4)];
    let first: Vec<f32> = (0..3 * 3 * 8)
        .map(|e| f32::from(u8::from(e / 9 < 3)))
        .collect();
    let second = first.iter().map(|v| 1.0 - v).collect();
    let even = repeated_mix([3, 3, 8], &[first, second], &both, &never).unwrap();
    assert!((even.density - 0.375).abs() < 1e-12);
    let mean = |f: &dyn Fn(&Matrix6) -> f64| 0.375 * f(&both[0]) + 0.625 * f(&both[1]);
    let c33 = 1.0 / mean(&|d| 1.0 / d[0][0]);
    let ratio = mean(&|d| d[0][1] / d[0][0]);
    for ((r, c), want) in [
        ((2, 2), c33),
        ((3, 3), 1.0 / mean(&|d| 1.0 / d[3][3])),
        ((5, 5), mean(&|d| d[5][5])),
        ((0, 2), ratio * c33),
        (
            (0, 0),
            mean(&|d| d[0][0] - d[0][1] * d[0][1] / d[0][0]) + ratio * ratio * c33,
        ),
    ] {
        let got = even.stiffness[r][c];
        assert!((got / want - 1.0).abs() < 1e-5, "{r}{c}: {got} for {want}");
    }
}

/// Closed boxes reach the stiffness of plates between the bounds of Hashin
/// and Shtrikman (1963); an open grid stays below the upper one.
#[test]
fn no_cell_is_stiffer_than_can_be() {
    let d = isotropic(1.0, 0.3);
    let n = 16;
    let grid = |thick: usize, along: usize| -> Vec<f32> {
        (0..n * n * n)
            .map(|e| {
                let at = [e % n, e / n % n, e / (n * n)];
                let walls = at.iter().filter(|v| **v < thick).count();
                f32::from(u8::from(walls >= along))
            })
            .collect()
    };
    for (thick, along) in [(2, 1), (4, 2)] {
        let even = repeated([n; 3], &grid(thick, along), &d, &never).unwrap();
        let [a, b, _] = even.cubic();
        let bulk = (a + 2.0 * b) / 3.0;
        let (k, g, part) = (1.0 / (3.0 * 0.4), 1.0 / 2.6, even.density);
        let most = part * 4.0 * g * k / (4.0 * g + 3.0 * (1.0 - part) * k);
        println!(
            "{thick} {along}: density {part}, bulk {bulk} of {most}, zener {}",
            even.zener()
        );
        assert!(bulk < most * 1.0001);
        // Closed boxes nearly reach it.
        assert!(along == 2 || bulk > 0.93 * most);
    }
}
