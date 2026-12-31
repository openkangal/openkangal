// SPDX-License-Identifier: AGPL-3.0-or-later
//! Refuses what cannot be computed, with the name of what is wrong.
//! Design: `docs/design/heat.md`.

use crate::coat::Coat;
use crate::error::HeatError;
use crate::model::{
    Conductivity, Face, FaceAction, HeatBody, HeatMaterial, HeatModel, Pass, Rubbing, Strength,
};
use crate::pressed::MEASURED;
use crate::switch::Switch;
use crate::switch::{Rule, Sensor};
use crate::vec3::{dot, norm};
use kangal_field::check_shapes;

type Checked = Result<(), HeatError>;

fn value(good: bool, of: &str, what: &str) -> Checked {
    if good {
        Ok(())
    } else {
        Err(HeatError::BadValue(format!("{of}: {what}")))
    }
}

fn positive(v: f64) -> bool {
    v > 0.0 && v.is_finite()
}

pub(crate) fn check(model: &HeatModel) -> Checked {
    check_signed(model)?;
    model.conditions.iter().try_for_each(|c| match &c.action {
        FaceAction::Temperature(t) => value(t.all(|t| t >= 0.0), &c.name, "its temperature"),
        _ => Ok(()),
    })
}

/// The same, but what is held may be below zero, as a voltage can.
pub(crate) fn check_signed(model: &HeatModel) -> Checked {
    if model.bodies.is_empty() {
        return Err(HeatError::BadReference("a body".into()));
    }
    model.bodies.iter().try_for_each(body)?;
    for c in &model.conditions {
        faces(model, &c.name, &c.faces)?;
        action(&c.name, &c.action)?;
    }
    for s in &model.sources {
        if s.bodies.is_empty() || s.bodies.iter().any(|b| *b >= model.bodies.len()) {
            return Err(HeatError::BadReference(format!("{}: a body", s.name)));
        }
        let good = match &s.strength {
            Strength::PerVolume(a) | Strength::Total(a) => a.is_usable(),
            Strength::ByTemperature(_) => true,
            Strength::AtNodes(all) => {
                let nodes = s.bodies.iter().map(|b| model.bodies[*b].mesh.nodes.len());
                nodes.eq(all.iter().map(Vec::len)) && all.iter().flatten().all(|q| q.is_finite())
            }
        };
        value(good, &s.name, "its strength")?;
    }
    for c in &model.contacts {
        faces(model, &c.name, &c.first)?;
        faces(model, &c.name, &c.second)?;
        value(
            c.reach.is_none_or(|r| r >= 0.0 && r.is_finite()),
            &c.name,
            "the distance up to which heat passes",
        )?;
        match &c.pass {
            Pass::Perfect => {}
            Pass::Conductance(h) => value(positive(*h), &c.name, "its conductance")?,
            Pass::Pressed(p) => {
                value(p.is_usable(), &c.name, "how its faces are pressed")?;
                let [least, most] = MEASURED;
                let words = format!(
                    "a pressing of {:.1e} of the hardness: how such faces touch is known from \
                     {least:.0e} to {most:.1e}; a joint outside of that",
                    p.touching()
                );
                value(p.is_measured(), &c.name, &words)?;
            }
            Pass::Radiating {
                emissivity,
                filling,
                width,
            } => {
                let grey = |e: &crate::Curve| e.least() > 0.0 && e.most() <= 1.0;
                value(emissivity.iter().all(grey), &c.name, "its emissivity")?;
                let fills = filling.as_ref().is_none_or(|f| f.least() > 0.0);
                value(fills, &c.name, "what fills the gap")?;
                let wide = width.is_none_or(|w| w > 0.0 && w.is_finite());
                value(wide, &c.name, "the width of the gap")?;
            }
            Pass::Gap {
                filling,
                width,
                added,
            } => {
                value(filling.least() > 0.0, &c.name, "what fills the gap")?;
                let wide = |w: f64| w >= 0.0 && w.is_finite();
                value(
                    width.is_none_or(wide) && wide(*added),
                    &c.name,
                    "the width of the gap",
                )?;
            }
        }
    }
    for f in &model.frictions {
        if f.contact >= model.contacts.len() {
            return Err(HeatError::BadReference(format!("{}: its contact", f.name)));
        }
        let (Rubbing::PerArea(q) | Rubbing::Total(q)) = &f.heat;
        value(q.is_usable(), &f.name, "its heat")?;
    }
    for e in &model.enclosures {
        value(!e.faces.is_empty(), &e.name, "its faces")?;
        for r in &e.faces {
            faces(model, &e.name, &r.faces)?;
            let grey = r.emissivity.is_usable() && r.emissivity.all(|v| v > 0.0 && v <= 1.0);
            value(grey, &e.name, "its emissivity")?;
        }
        let warm = |a: &crate::Amount| a.is_usable() && a.all(|t| t >= 0.0);
        value(
            e.surroundings.as_ref().is_none_or(warm),
            &e.name,
            "the temperature of its surroundings",
        )?;
        let unit = |m: &crate::Mirror| (norm(m.normal) - 1.0).abs() < 1e-6;
        value(
            e.mirrors.iter().all(unit),
            &e.name,
            "its planes of symmetry",
        )?;
    }
    for r in &model.rods {
        for end in &r.ends {
            faces(model, &r.name, &end.faces)?;
            value(
                positive(end.conductance),
                &r.name,
                "the conductance of its ends",
            )?;
            let zone = end.zone.is_none_or(|z| {
                z.radius > 0.0 && z.reach > 0.0 && (norm(z.axis) - 1.0).abs() < 1e-6
            });
            value(zone, &r.name, "the zone at its end")?;
        }
        let sizes = [r.conductivity, r.section, r.length];
        value(
            sizes.into_iter().all(positive) && r.capacity >= 0.0 && r.capacity.is_finite(),
            &r.name,
            "its size or material",
        )?;
    }
    model.coats.iter().try_for_each(|c| coat(model, c))?;
    model.switches.iter().try_for_each(|s| switch(model, s))
}

fn coat(model: &HeatModel, c: &Coat) -> Checked {
    faces(model, &c.name, &c.faces)?;
    let good = |l: &crate::Layer| {
        let above = [l.thickness, l.through].into_iter().all(positive);
        let rest = [l.along, l.capacity];
        above && rest.iter().all(|v| *v >= 0.0 && v.is_finite())
    };
    value(
        !c.layers.is_empty() && c.layers.iter().all(good),
        &c.name,
        "its layers",
    )?;
    for i in &c.conditions {
        let on = model.conditions.get(*i);
        let on = on.ok_or(HeatError::BadReference(format!("{}: a condition", c.name)))?;
        let covered = on.faces.iter().all(|f| c.faces.contains(f));
        value(covered, &on.name, "faces that are layered in part")?;
    }
    Ok(())
}

fn switch(model: &HeatModel, s: &Switch) -> Checked {
    let bodies = model.bodies.len();
    let there = match &s.feels {
        Sensor::Point { body, place } => *body < bodies && place.iter().all(|v| v.is_finite()),
        Sensor::Highest(all) => !all.is_empty() && all.iter().all(|b| *b < bodies),
        Sensor::Mean(on) => {
            faces(model, &s.name, on)?;
            true
        }
    };
    if !there {
        return Err(HeatError::BadReference(format!(
            "{}: what it feels",
            s.name
        )));
    }
    let what = match &s.rule {
        Rule::OnOff(_) => "its two temperatures, the first below the second, or its times",
        Rule::By(_) => "its table",
    };
    value(s.rule.is_usable(), &s.name, what)?;
    let known = s.conditions.iter().all(|c| *c < model.conditions.len())
        && s.sources.iter().all(|c| *c < model.sources.len());
    if !known {
        return Err(HeatError::BadReference(format!(
            "{}: what it switches",
            s.name
        )));
    }
    let held = |c: &usize| model.conditions[*c].action.holds();
    let free = !s.conditions.iter().any(held);
    value(free, &s.name, "a given temperature that is switched")
}

fn body(b: &HeatBody) -> Checked {
    // Linear and parabolic elements do not fit together.
    let mut kinds = b.mesh.blocks.iter().map(|b| b.ty.is_parabolic());
    let first = kinds.next();
    let one = b.mesh.element_count() > 0 && kinds.all(|k| Some(k) == first);
    if !one || check_shapes(&b.mesh).is_err() {
        return Err(HeatError::BadMesh(b.name.clone()));
    }
    material(&b.name, &b.material)
}

/// Can the material of `name` be used?
pub(crate) fn material(name: &str, m: &HeatMaterial) -> Checked {
    let k = &m.conductivity;
    let above = k.curves().iter().all(|c| c.least() > 0.0);
    value(above, name, "its conductivity")?;
    let given = match k {
        Conductivity::Same(_) => None,
        Conductivity::Along { axes, .. } => Some(axes),
        Conductivity::Round {
            point,
            direction,
            turn,
            ..
        } => {
            let line = point.iter().chain(direction).all(|v| v.is_finite());
            let line = line && direction.iter().any(|v| *v != 0.0);
            value(line, name, "the axis of its conductivity")?;
            Some(turn)
        }
    };
    if let Some(axes) = given {
        let square = (0..3)
            .all(|i| (0..3).all(|j| (dot(axes[i], axes[j]) - f64::from(i == j)).abs() < 1e-6));
        value(square, name, "the directions of its conductivity")?;
    }
    let capacity = m.capacity.as_ref();
    let above = capacity.is_none_or(|c| c.least() > 0.0);
    value(above, name, "its heat capacity")
}

fn faces(model: &HeatModel, of: &str, faces: &[Face]) -> Checked {
    let missing = |what: &str| Err(HeatError::BadReference(format!("{of}: {what}")));
    if faces.is_empty() {
        return missing("a face");
    }
    for f in faces {
        let Some(body) = model.bodies.get(f.body) else {
            return missing("a body");
        };
        let there = body.mesh.side_sets.get(&f.set).is_some_and(|sides| {
            !sides.is_empty() && {
                let there = |s: &(u32, u8)| {
                    let element = body.mesh.find_element(s.0 as usize);
                    element.is_some_and(|(ty, _)| (s.1 as usize) < ty.faces().len())
                };
                sides.iter().all(there)
            }
        });
        if !there {
            return missing(&format!("the face {} of {}", f.set, body.name));
        }
    }
    Ok(())
}

/// Can what acts under the name `name` be used?
pub(crate) fn action(name: &str, action: &FaceAction) -> Checked {
    let absolute = |a: &crate::Amount| a.is_usable() && a.all(|t| t >= 0.0);
    match action {
        FaceAction::Temperature(t) => value(t.is_usable(), name, "its temperature"),
        FaceAction::Flow(q) | FaceAction::Flux(q) => value(q.is_usable(), name, "its heat"),
        // The values themselves are looked at where they are read.
        FaceAction::TemperatureBy(_, t) => value(t.is_usable(), name, "its temperature"),
        FaceAction::FluxBy(_, times) => value(times.is_usable(), name, "its heat"),
        FaceAction::Convection { film, around } => {
            value(film.is_usable(), name, "its film coefficient")?;
            value(absolute(around), name, "the temperature around it")
        }
        // Looked at where it is read.
        FaceAction::ConvectionBy(_) => Ok(()),
        FaceAction::ConvectionOver(fields) => {
            let rising = fields.windows(2).all(|w| w[1].0 > w[0].0);
            let good = !fields.is_empty() && fields.iter().all(|f| f.0.is_finite()) && rising;
            value(good, name, "the times of its film coefficients")
        }
        FaceAction::NaturalConvection {
            surface,
            fluid,
            around,
        } => {
            value(positive(surface.size()), name, "the size of its surface")?;
            value(fluid.is_usable(), name, "its fluid")?;
            value(absolute(around), name, "the temperature around it")
        }
        FaceAction::Spot(s) => value(s.is_usable(), name, "its spot"),
        FaceAction::Stream(s) => {
            value(s.is_usable(), name, "the way of its stream")?;
            let flows = s.carries.is_usable() && s.carries.all(|v| v > 0.0);
            value(flows, name, "how much flows")?;
            let film = s.film.is_usable() && s.film.all(|v| v >= 0.0);
            value(film, name, "its film coefficient")?;
            value(absolute(&s.enters), name, "the temperature it enters with")
        }
        FaceAction::Radiation { emissivity, around } => {
            let most = emissivity.all(|v| v <= 1.0);
            value(emissivity.is_usable() && most, name, "its emissivity")?;
            value(absolute(around), name, "the temperature around it")
        }
    }
}
