// SPDX-License-Identifier: AGPL-3.0-or-later
//! Open end blind rivets with a protruding head, body of aluminium alloy,
//! mandrel of steel (ISO 15977). Drawn as bought, without the mandrel: what is
//! left of it after setting depends on the tool.

use super::lengths;
use super::shank::row;
use crate::family::{About, Choice, Family, Group, Lengths, Refusal, Source};
use crate::material::ALUMINIUM_SOFT;
use crate::part::{Data, Dimension, Rating, Reach, Seat};
use crate::shape::{Body, Outline, Shape};

/// A length and the thickness it holds, from least to most; mm.
type Grip = (f64, [f64; 2]);

/// A size; mm and N.
struct Row {
    size: &'static str,
    d: f64,
    /// Diameter and height of the head, at most.
    dk: f64,
    k: f64,
    /// The mandrel, at most.
    dm: f64,
    /// The hole, least and most.
    hole: [f64; 2],
    /// Least shear and tension it bears: class L, class H.
    loads: [[f64; 2]; 2],
    grips: &'static [Grip],
}

const fn rivet(
    size: &'static str,
    [d, dk, k, dm]: [f64; 4],
    hole: [f64; 2],
    loads: [[f64; 2]; 2],
    grips: &'static [Grip],
) -> Row {
    Row {
        size,
        d,
        dk,
        k,
        dm,
        hole,
        loads,
        grips,
    }
}

const GRIPS_2_4: &[Grip] = &[
    (4.0, [0.5, 2.0]),
    (6.0, [2.0, 4.0]),
    (8.0, [4.0, 6.0]),
    (10.0, [6.0, 8.0]),
    (12.0, [8.0, 9.5]),
];
const GRIPS_3: &[Grip] = &[
    (4.0, [0.5, 1.5]),
    (6.0, [1.5, 3.5]),
    (8.0, [3.5, 5.0]),
    (10.0, [5.0, 7.0]),
    (12.0, [7.0, 9.0]),
    (16.0, [9.0, 13.0]),
    (20.0, [13.0, 17.0]),
    (25.0, [17.0, 22.0]),
];
const GRIPS_3_2: &[Grip] = &[
    (6.0, [1.0, 3.0]),
    (8.0, [3.0, 5.0]),
    (10.0, [5.0, 6.5]),
    (12.0, [6.5, 8.5]),
    (16.0, [8.5, 12.5]),
    (20.0, [12.5, 16.5]),
    (25.0, [16.5, 21.0]),
];
/// Of 4 to 5 mm.
const GRIPS_4: &[Grip] = &[
    (6.0, [1.5, 2.5]),
    (8.0, [2.5, 4.0]),
    (10.0, [4.0, 6.0]),
    (12.0, [6.0, 8.0]),
    (16.0, [8.0, 12.0]),
    (20.0, [12.0, 15.0]),
    (25.0, [15.0, 20.0]),
    (30.0, [20.0, 25.0]),
];
const GRIPS_6: &[Grip] = &[
    (8.0, [2.0, 3.0]),
    (10.0, [3.0, 5.0]),
    (12.0, [5.0, 7.0]),
    (16.0, [7.0, 11.0]),
    (20.0, [11.0, 15.0]),
    (25.0, [15.0, 20.0]),
    (30.0, [20.0, 25.0]),
];
const GRIPS_6_4: &[Grip] = &[
    (12.0, [3.0, 6.0]),
    (16.0, [6.0, 10.0]),
    (20.0, [10.0, 14.0]),
    (25.0, [14.0, 18.0]),
    (30.0, [18.0, 23.0]),
];

#[rustfmt::skip]
const ROWS: &[Row] = &[
    //           d    dk    k    dm      hole          shear and tension, L and H
    rivet("2.4", [2.4, 5.0, 1.0, 1.55], [2.5, 2.6], [[250.0, 350.0], [350.0, 550.0]], GRIPS_2_4),
    rivet("3", [3.0, 6.3, 1.3, 2.0], [3.1, 3.2], [[400.0, 550.0], [550.0, 850.0]], GRIPS_3),
    rivet("3.2", [3.2, 6.7, 1.3, 2.0], [3.3, 3.4], [[500.0, 700.0], [750.0, 1100.0]], GRIPS_3_2),
    rivet("4", [4.0, 8.4, 1.7, 2.45], [4.1, 4.2], [[850.0, 1200.0], [1250.0, 1800.0]], GRIPS_4),
    rivet("4.8", [4.8, 10.1, 2.0, 2.95], [4.9, 5.0], [[1200.0, 1700.0], [1850.0, 2600.0]], GRIPS_4),
    rivet("5", [5.0, 10.5, 2.1, 2.95], [5.1, 5.2], [[1400.0, 2000.0], [2150.0, 3100.0]], GRIPS_4),
    rivet("6", [6.0, 12.6, 2.5, 3.4], [6.1, 6.2], [[2100.0, 3000.0], [3200.0, 4600.0]], GRIPS_6),
    rivet("6.4", [6.4, 13.4, 2.7, 3.9], [6.5, 6.6], [[2200.0, 3150.0], [3400.0, 4850.0]], GRIPS_6_4),
];

/// The two strengths of the body, the lower one first.
const CLASSES: &[&str] = &["L", "H"];

pub static BLIND_RIVET: BlindRivet = BlindRivet {
    about: About {
        id: "blind_rivet",
        name: "Open end blind rivet",
        standard: "ISO 15977",
        group: Group::Rivets,
        words: &["pop", "aluminium", "din 7337", "sheet"],
        source: Source {
            compared: &[
                "standards.iteh.ai, published pages of ISO 15977",
                "fasten.it, data of ISO 15977",
            ],
            // Holes, mandrel and forces are in the first one only.
            to_check: &["dm", "dh"],
        },
    },
};

pub struct BlindRivet {
    about: About,
}

fn find(size: &str) -> Result<&'static Row, Refusal> {
    row(ROWS, |r| r.size, size)
}

impl Family for BlindRivet {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn lengths(&self, choice: &Choice) -> Option<Lengths> {
        let grips = find(&choice.size).ok()?.grips;
        let usual: Vec<f64> = grips.iter().map(|g| g.0).collect();
        Some(lengths::listed(&usual))
    }

    fn classes(&self) -> &'static [&'static str] {
        CLASSES
    }

    /// Its own diameter; the hole is a little wider.
    fn number(&self, size: &str) -> Option<f64> {
        find(size).ok().map(|r| r.d)
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = find(&choice.size)?;
        let length = choice.length.unwrap_or_default();
        let class = choice.class.as_deref().unwrap_or(CLASSES[0]);
        let name = format!(
            "{} {} - {} x {length} - AlA/St - {class}",
            self.about.name, self.about.standard, r.size
        );
        let [least, most] = r.hole;
        let seat = Seat {
            up_to: most,
            ..Seat::into(least)
        };
        let mut data = Data::new(name, ALUMINIUM_SOFT, seat);
        data.dimensions = vec![
            Dimension::new("d", "Diameter", r.d),
            Dimension::new("l", "Length before setting", length),
            Dimension::new("dk", "Diameter of the head, at most", r.dk),
            Dimension::new("k", "Height of the head, at most", r.k),
            Dimension::new("dm", "Diameter of the mandrel, at most", r.dm),
            Dimension::new("dh", "Diameter of the hole", least).within(most - least, 0.0),
        ];
        let [shear, tension] = r.loads[usize::from(class == CLASSES[1])];
        let rating = |name, force| Rating {
            name,
            force,
            estimated: false,
        };
        data.ratings = vec![
            rating("Shear, at least", shear),
            rating("Tension, at least", tension),
        ];
        let listed = r.grips.iter().find(|(l, _)| (l - length).abs() < 1e-9);
        if let Some((_, grip)) = listed {
            data.reach = Reach::Grip(*grip);
        }
        Ok(data)
    }

    /// The head presses on z = 0.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = find(&choice.size)?;
        let length = choice.length.unwrap_or_default();
        let (edge, body, bore) = (0.5 * r.dk, 0.5 * r.d, 0.5 * r.dm);
        // A dome over a low edge; its centre on the axis is as far from the
        // edge as from the bore at the top.
        let low = 0.3 * r.k;
        let up = r.k - low;
        let below = (edge * edge - bore * bore - up * up) / (2.0 * up);
        let outline = Outline::start(bore, r.k)
            .arc([0.0, low - below], false, edge, low)
            .line(edge, 0.0)
            .line(body, 0.0)
            .line(body, -length)
            .line(bore, -length);
        Ok(Shape::new(Body::turned(0, outline)?, Vec::new()))
    }
}
