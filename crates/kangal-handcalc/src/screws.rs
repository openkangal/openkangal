// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several screws that share a load: one in the plane of the plate beside
//! their middle, and one that tilts the plate off its ground.

use crate::bolt::stress_area;
use crate::{choice, doubts, output, value, Against, Formula, Given, Proposed, Unit};

/// More rows than this one behind the other share unevenly.
const ROWS: f64 = 6.0;

/// What each of the screws at `places` carries of `force` that goes through
/// `at`, all in the plane of a stiff plate; `None`: they cannot hold it.
pub(crate) fn shared(places: &[[f64; 2]], force: [f64; 2], at: [f64; 2]) -> Option<Vec<[f64; 2]>> {
    let count = places.len() as f64;
    let middle = [0, 1].map(|k| places.iter().map(|p| p[k]).sum::<f64>() / count);
    let from = |p: &[f64; 2]| [p[0] - middle[0], p[1] - middle[1]];
    let arm = from(&at);
    let moment = arm[0] * force[1] - arm[1] * force[0];
    let spread: f64 = places
        .iter()
        .map(from)
        .map(|r| r[0] * r[0] + r[1] * r[1])
        .sum();
    if places.is_empty() || (spread <= 0.0 && moment != 0.0) {
        return None;
    }
    let turn = if moment == 0.0 { 0.0 } else { moment / spread };
    let own = places.iter().map(from);
    let own = own.map(|r| {
        [
            force[0] / count - turn * r[1],
            force[1] / count + turn * r[0],
        ]
    });
    Some(own.collect())
}

/// A whole number of at least one.
fn count(g: &Given, id: &str) -> usize {
    g.get(id).round().max(1.0) as usize
}

fn grid(g: &Given) -> Vec<[f64; 2]> {
    let (columns, rows) = (count(g, "columns"), count(g, "rows"));
    let (across, along) = (g.get("across"), g.get("along"));
    let at = |i: usize, j: usize| [across * i as f64, along * j as f64];
    let line = |j: usize| (0..columns).map(move |i| at(i, j));
    (0..rows).flat_map(line).collect()
}

fn beside(g: &Given) -> Vec<f64> {
    let places = grid(g);
    let middle = [0, 1].map(|k| 0.5 * (places[0][k] + places[places.len() - 1][k]));
    let (force, area) = (
        g.get("force"),
        stress_area(g.get("diameter"), g.get("pitch")),
    );
    let at = [middle[0] + g.get("arm"), middle[1]];
    let (Some(own), Some(area)) = (shared(&places, [0.0, -force], at), area) else {
        return Vec::new();
    };
    let sizes = own.iter().map(|f| f[0].hypot(f[1]));
    let most = sizes.clone().fold(0.0, kangal_field::larger);
    let least = sizes.fold(f64::INFINITY, f64::min);
    let shear = most / area;
    let safe = g.get("yield") / (3.0_f64.sqrt() * shear);
    vec![most, least, shear, safe]
}

fn tilting(g: &Given) -> Vec<f64> {
    let (rows, each) = (count(g, "rows"), count(g, "each") as f64);
    // About the lower edge, or a little above it where the plate gives way.
    let edge = match g.choice("edge") {
        0 => 0.0,
        _ => g.get("depth") / 6.0,
    };
    let own = (0..rows).map(|n| g.get("first") + g.get("along") * n as f64 - edge);
    let arms: Vec<f64> = own.map(|h| h.max(0.0)).collect();
    let square: f64 = arms.iter().map(|h| h * h).sum();
    let Some(area) = stress_area(g.get("diameter"), g.get("pitch")) else {
        return Vec::new();
    };
    if square <= 0.0 {
        return Vec::new();
    }
    let moment = g.get("force") * g.get("arm");
    let pull = |h: f64| moment * h / (each * square);
    let last = pull(arms[rows - 1]);
    let tension = last / area;
    let shear = g.get("force") / (each * rows as f64) / area;
    let whole = (tension * tension + 3.0 * shear * shear).sqrt();
    vec![last, pull(arms[0]), whole, g.get("yield") / whole]
}

fn is_whole(g: &Given, ids: &[&str]) -> bool {
    ids.iter()
        .all(|id| (g.get(id) - g.get(id).round()).abs() < 1e-9)
}

const SOURCE: &str = "Satish Kumar and Santha Kumar, Design of Steel Structures, IIT Madras, bolt groups; ISO 898-1 for the stress area";

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "screws_beside",
        name: "Group of screws, load beside its middle",
        written: "each: F / n, and square to its way from the middle  M r / sum(r^2),  M = F arm;  both added as arrows;  shear = R / As",
        source: SOURCE,
        assumes: &[
            "The plates are stiff and the screws alike: they share the load by their places",
            "Every screw carries by shear through its thread; friction is left out",
            "Before a mesh: no check by a code",
        ],
        inputs: &[
            value("force", "Force along the plate", Unit::Force, 6000.0, Proposed::Force),
            value("arm", "From the middle of the screws to the force", Unit::Length, 150.0, Proposed::Usual).or_zero(),
            value("columns", "Screws beside each other", Unit::Number, 2.0, Proposed::Usual),
            value("across", "Distance between them", Unit::Length, 60.0, Proposed::Usual),
            value("rows", "Rows along the force", Unit::Number, 2.0, Proposed::Usual),
            value("along", "Distance between the rows", Unit::Length, 60.0, Proposed::Usual),
            value("diameter", "Thread diameter", Unit::Length, 10.0, Proposed::Usual),
            value("pitch", "Pitch", Unit::Length, 1.5, Proposed::Usual),
            value("yield", "Yield strength of the screw", Unit::Stress, 640.0, Proposed::Usual),
        ],
        outputs: &[
            output("Most a screw carries", Unit::Force, Against::Nothing),
            output("Least a screw carries", Unit::Force, Against::Nothing),
            output("Shear stress of the worst", Unit::Stress, Against::Nothing),
            output("Safety factor", Unit::Number, Against::Nothing),
        ],
        usual_difference: 20.0,
        compute: beside,
        broken: |g| {
            doubts(&[
                (!is_whole(g, &["columns", "rows"]), "A number of screws is not whole: it is rounded"),
                (
                    g.get("rows") > ROWS,
                    "Many rows one behind the other share the load unevenly: the ends carry more",
                ),
            ])
        },
    },
    Formula {
        id: "screws_tilting",
        name: "Group of screws, plate that tilts",
        written: "pull of a screw = F arm h / (screws of a row  sum(h^2)),  h: height of its row over the edge the plate tilts about;  shear = F / n;  von Mises of both",
        source: SOURCE,
        assumes: &[
            "The plate is stiff and tilts about its lower edge",
            "The tightening of the screws is left out",
            "Before a mesh: no check by a code",
        ],
        inputs: &[
            value("force", "Force along the wall", Unit::Force, 9000.0, Proposed::Force),
            value("arm", "From the wall to the force", Unit::Length, 100.0, Proposed::Usual),
            choice("edge", "It tilts about", &["The lower edge of the plate", "A sixth of its height above that"]),
            value("depth", "Height of the plate", Unit::Length, 160.0, Proposed::Usual).only("edge", &[1]),
            value("first", "Lowest row over the lower edge", Unit::Length, 20.0, Proposed::Usual),
            value("rows", "Rows one above the other", Unit::Number, 3.0, Proposed::Usual),
            value("along", "Distance between the rows", Unit::Length, 60.0, Proposed::Usual),
            value("each", "Screws in a row", Unit::Number, 2.0, Proposed::Usual),
            value("diameter", "Thread diameter", Unit::Length, 10.0, Proposed::Usual),
            value("pitch", "Pitch", Unit::Length, 1.5, Proposed::Usual),
            value("yield", "Yield strength of the screw", Unit::Stress, 640.0, Proposed::Usual),
        ],
        outputs: &[
            output("Pull of a screw at the top", Unit::Force, Against::Nothing),
            output("Pull of a screw at the bottom", Unit::Force, Against::Nothing),
            output("Von Mises stress at the top", Unit::Stress, Against::Nothing),
            output("Safety factor", Unit::Number, Against::Nothing),
        ],
        usual_difference: 20.0,
        compute: tilting,
        broken: |g| {
            doubts(&[(
                !is_whole(g, &["rows", "each"]),
                "A number of screws is not whole: it is rounded",
            )])
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{near, solved};

    #[test]
    fn four_screws_beside_a_load_and_three_rows_that_tilt() {
        let out = solved("screws_beside", &[]);
        near(out[0], 6451.74, 1e-4);
        near(out[1], 4373.21, 1e-4);
        let places = [[-30.0, -30.0], [30.0, -30.0], [30.0, 30.0], [-30.0, 30.0]];
        let own = shared(&places, [0.0, -6000.0], [150.0, 0.0]).unwrap();
        let sum = own
            .iter()
            .fold([0.0, 0.0], |s, f| [s[0] + f[0], s[1] + f[1]]);
        assert!(sum[0].abs() < 1e-9 && (sum[1] + 6000.0).abs() < 1e-9);
        // One screw holds no turning.
        assert!(shared(&places[..1], [0.0, -1.0], [10.0, -30.0]).is_none());
        let out = solved("screws_tilting", &[]);
        near(out[0], 2386.36, 1e-4);
        near(out[1], 340.91, 1e-4);
        // About a higher edge the same moment pulls harder.
        assert!(solved("screws_tilting", &[("edge", 1.0), ("depth", 60.0)])[0] > out[0]);
    }
}
