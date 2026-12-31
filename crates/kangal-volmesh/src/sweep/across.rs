// SPDX-License-Identifier: AGPL-3.0-or-later
//! Says it by name when a wall of a swept body has too few elements across it
//! (docs/design/swept-mesh.md, "Few across a wall").

use super::links;
use super::section::{four_sides, Section};
use super::way::{area, Way};
use kangal_geom::brep::Solid;

/// From so many elements across a wall on nothing is said: two under pressure or
/// bending leave the stresses about 4 % off.
const ENOUGH: usize = 3;
/// A direction is across a wall when the body is at least so many times as long in
/// another one; a block has no wall.
const WALL: f64 = 2.0;

/// What to say of `layers` layers and of the rows on the start, if anything.
pub(super) fn said(solid: &Solid, way: &Way, layers: usize, section: &Section) -> Option<String> {
    let high = kangal_field::largest(way.ups().map(|e| links::length(solid, e)));
    let mut all = vec![(high, layers, "layer")];
    let mut longest = high;
    // Only a start with four sides has rows that can be counted.
    match four_sides(solid, way.from) {
        Some(sides) => {
            let (own, rims) = (&way.loops[0], &section.rims[0]);
            let long = |side: &Vec<usize>| -> f64 {
                let each = side.iter().map(|&i| links::length(solid, own[i].low.edge));
                each.sum()
            };
            let pieces = |side: &Vec<usize>| -> usize {
                let each = side.iter().map(|&i| rims[i].nodes.len());
                each.map(|n| n.saturating_sub(1)).sum()
            };
            for [a, b] in [[0, 2], [1, 3]] {
                let (a, b) = (&sides[a], &sides[b]);
                // The rows are as far apart as the shorter of the two sides is long.
                let size = long(a).min(long(b));
                all.push((size, pieces(a).min(pieces(b)), "element"));
                // How far a bent wall goes on is told by its middle: by its bore a
                // quarter ring twice as wide as its wall is thick would be a block.
                longest = longest.max(0.5 * (long(a) + long(b)));
            }
        }
        None => longest = longest.max(area(solid, way.from).sqrt()),
    }
    told(&all, longest)
}

/// `all`: the size of the body in a direction, how many elements it has there, and
/// what they are called; `longest`: how long the body is where it is longest.
fn told(all: &[(f64, usize, &str)], longest: f64) -> Option<String> {
    let few = all
        .iter()
        .filter(|(size, count, _)| *count < ENOUGH && WALL * size <= longest);
    let few: Vec<String> = few
        .map(|(size, count, what)| {
            let more = if *count == 1 { "" } else { "s" };
            format!("{count} {what}{more} across {size:.3} mm")
        })
        .collect();
    (!few.is_empty()).then(|| {
        format!(
            "only {}: in a wall under pressure or bending two leave the stresses about 4 % off, \
             and one more than that; take three or four there",
            few.join(" and ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_wall_with_fewer_than_three_across_is_told() {
        let plate = [
            (10.0, 2, "layer"),
            (40.0, 8, "element"),
            (20.0, 4, "element"),
        ];
        let text = told(&plate, 40.0);
        assert!(text
            .unwrap()
            .starts_with("only 2 layers across 10.000 mm: "));
        let text = told(
            &[(5.0, 1, "layer"), (9.0, 2, "element"), (40.0, 8, "element")],
            40.0,
        );
        let text = text.unwrap();
        assert!(text.contains("1 layer across 5.000 mm and 2 elements across 9.000 mm"));
        // Three will do, and a cube of two by two by two has no wall.
        assert!(told(&[(10.0, 3, "layer"), (40.0, 8, "element")], 40.0).is_none());
        assert!(told(
            &[(4.0, 2, "layer"), (4.0, 2, "element"), (4.0, 2, "element")],
            4.0
        )
        .is_none());
    }
}
