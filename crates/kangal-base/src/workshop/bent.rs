// SPDX-License-Identifier: AGPL-3.0-or-later
//! What bending does to a sheet (docs/design/manufacturability.md, "The metal
//! of a bend"): how far it is stretched, how thick it stays, and how it springs
//! back. Wide sheet, whose width stays. `radius` is the inside one, `k` where
//! the fibre lies that keeps its length, as a part of the thickness.

/// The stretch of the fibre at the height `y` over the inner skin, as a part of
/// its length.
pub fn stretch(radius: f64, thick: f64, k: f64, y: f64) -> f64 {
    (y - k * thick) / (radius + k * thick)
}

/// The thickness of the wall of the bend: its volume stays.
pub fn wall(radius: f64, thick: f64, k: f64) -> f64 {
    (radius * radius + 2.0 * thick * (radius + k * thick)).sqrt() - radius
}

/// The equal strain of a fibre that is stretched so while the width stays.
pub fn equal_strain(stretch: f64) -> f64 {
    2.0 / 3.0_f64.sqrt() * (1.0 + stretch).ln().abs()
}

/// The inside radius before letting go over that after it, for pure bending
/// without hardening: a first guess. `None`: the bend stays elastic, or
/// something is not known.
pub fn springback(radius: f64, thick: f64, yield_strength: f64, young: f64) -> Option<f64> {
    let x = radius * yield_strength / (young * thick);
    (x > 0.0 && x < 0.5).then(|| 4.0 * x.powi(3) - 3.0 * x + 1.0)
}

/// The angle the press has to turn the sheet so that `angle` is left.
pub fn press_to(
    angle: f64,
    radius_after: f64,
    thick: f64,
    yield_strength: f64,
    young: f64,
) -> Option<f64> {
    // The radius in the press, from that which is left: a few rounds do.
    let mut inside = radius_after;
    for _ in 0..40 {
        inside = radius_after * springback(inside, thick, yield_strength, young)?;
    }
    Some(angle * (radius_after + 0.5 * thick) / (inside + 0.5 * thick))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, part: f64) {
        assert!((a - b).abs() <= part * b.abs(), "{a}, expected {b}");
    }

    #[test]
    fn the_skin_the_wall_and_the_springback_of_bends_worked_out_by_hand() {
        let skins = [(1.0, 0.3333), (2.0, 0.2), (4.0, 0.1111), (8.0, 0.0588)];
        for (ratio, skin) in skins {
            near(stretch(ratio, 1.0, 0.5, 1.0), skin, 1e-3);
            // The middle fibre keeps its length: so does the wall.
            near(wall(ratio, 1.0, 0.5), 1.0, 1e-12);
        }
        let walls = [(1.0, 0.9596), (2.0, 0.9732), (4.0, 0.9840), (8.0, 0.9911)];
        for (ratio, left) in walls {
            near(wall(ratio, 1.0, 0.42), left, 1e-3);
        }
        let p = equal_strain(stretch(4.0, 1.0, 0.5, 1.0));
        near(p, 0.1217, 1e-3);
        near(530.0 * p.powf(0.2), 347.8, 1e-3);
        near(
            springback(20.0, 2.0, 250.0, 210_000.0).unwrap(),
            0.964_29,
            1e-4,
        );
        assert_eq!(springback(2000.0, 1.0, 250.0, 210_000.0), None);
    }

    #[test]
    fn the_press_turns_further_than_the_angle_that_is_left() {
        let to = press_to(90.0, 20.0 / 0.964_29, 2.0, 250.0, 210_000.0).unwrap();
        near(to, 90.0 * (20.0 / 0.964_29 + 1.0) / 21.0, 1e-4);
    }
}
