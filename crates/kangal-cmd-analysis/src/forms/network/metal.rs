// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal parts, the ways heat takes to them, and the clearances that follow
//! them.

use super::asked::{find, per_second, Asked, Component, Numbers, SQUARE_MM};
use kangal_analysis::AnalysisError;
use kangal_network::part::Follow;
use kangal_network::{Body, Contact, Curve, Film, Part, With};
use std::ops::RangeInclusive;

/// m in a mm.
const M: f64 = 1e-3;
/// 1/K in 1e-6/K.
const MICRO: f64 = 1e-6;

pub(super) fn body(c: &Component) -> Result<Body, AnalysisError> {
    let s = c.settings;
    let heat = match s.chosen("capacity") {
        "table" => c.course(1.0)?,
        _ => Curve::constant(s.get("cp")),
    };
    Ok(Body {
        name: c.name.to_owned(),
        mass: s.get("mass"),
        heat,
        start: s.get("temperature"),
        made: Curve::constant(s.get("made")),
    })
}

/// The body number `id` of `c` names; none for 0.
pub(super) fn named(
    c: &Component,
    id: &str,
    metals: &Numbers,
) -> Result<Option<usize>, AnalysisError> {
    find(metals, c.settings.count(id), c, "metal part")
}

fn needed(c: &Component, id: &str, metals: &Numbers) -> Result<usize, AnalysisError> {
    named(c, id, metals)?.ok_or_else(|| c.refuse("it needs a metal part"))
}

/// What the clearance of seal `c` follows, when it does.
pub(super) fn follows(
    c: &Component,
    shafts: &Numbers,
    metals: &Numbers,
) -> Result<Option<Follow>, AnalysisError> {
    let s = c.settings;
    if !s.is_on("follows") {
        return Ok(None);
    }
    let radius = 0.5 * s.get("diameter") * M;
    let shaft = find(shafts, s.count("shaft"), c, "shaft")?;
    let stretch = match shaft {
        Some(_) => s.get("grows") * M / per_second(s.get("grows_at")).powi(2),
        None => 0.0,
    };
    Ok(Some(Follow {
        rotor: named(c, "rotor", metals)?,
        housing: named(c, "housing", metals)?,
        grows: ["rotor_expands", "housing_expands"].map(|id| s.get(id) * MICRO * radius),
        cold: s.get("cold"),
        shaft,
        stretch,
        least: s.get("worn") * M,
    }))
}

fn film(c: &Component) -> Film {
    let s = c.settings;
    match s.chosen("film") {
        "even" => Film::Even(s.get("transfer")),
        "channel" => Film::Channel,
        "disc" => Film::Disc,
        "opposite" => Film::Wall,
        _ => Film::WithFlow {
            transfer: s.get("transfer"),
            flow: s.get("known_at"),
            power: s.get("power"),
        },
    }
}

/// The stream through the links `first` to `last`, each with its part of the
/// area.
fn streams(
    out: &mut Asked,
    c: &Component,
    body: usize,
    links: RangeInclusive<usize>,
) -> Result<(), AnalysisError> {
    let film = film(c);
    // A pipe of pieces has its wall along all of them.
    let pieces = links.clone().count() as f64;
    let area = c.settings.get("area") * SQUARE_MM / pieces;
    for link in links {
        let part = &out.net.links[link].part;
        let lacks = match film {
            Film::Disc | Film::Wall if !matches!(part, Part::Cavity(_)) => {
                Some("only a room beside a disc has such a film")
            }
            Film::Channel if !matches!(part, Part::Passage(_) | Part::Heater(_)) => {
                Some("only a pipe, a fitting or a heater has such a film")
            }
            _ => None,
        };
        if let Some(why) = lacks {
            return Err(c.refuse(why));
        }
        out.net.contacts.push(Contact {
            name: c.name.to_owned(),
            body,
            with: With::Stream { link, area, film },
        });
    }
    Ok(())
}

/// Adds heat path `c`. The components it names are there by now.
pub(super) fn path(out: &mut Asked, c: &Component, metals: &Numbers) -> Result<(), AnalysisError> {
    let s = c.settings;
    let body = needed(c, "metal", metals)?;
    let begin = out.net.contacts.len();
    let conductance = s.get("conductance");
    let shines = s.get("shines") * SQUARE_MM;
    let with = match s.chosen("with") {
        "metal" => {
            let other = needed(c, "other", metals)?;
            if other == body {
                return Err(c.refuse("it joins a metal part to itself"));
            }
            Some(With::Body {
                other,
                conductance,
                shines,
            })
        }
        "outside" => Some(With::Outside {
            temperature: c.value("outside", 1.0)?,
            conductance,
            shines,
        }),
        "point" => Some(With::Room {
            node: out.places.known(c, "point")?,
            conductance,
        }),
        _ => None,
    };
    match with {
        Some(with) => out.net.contacts.push(Contact {
            name: c.name.to_owned(),
            body,
            with,
        }),
        None => {
            let (first, last) = out.between(c)?;
            streams(out, c, body, first..=last)?;
        }
    }
    out.paths.push(begin..out.net.contacts.len());
    Ok(())
}
