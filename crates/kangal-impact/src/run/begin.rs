// SPDX-License-Identifier: AGPL-3.0-or-later
//! Everything made ready at the time 0, with the first step.

use super::Way;
use crate::bars::Met;
use crate::bodies::Bodies;
use crate::bond::Bound;
use crate::contact::Contact;
use crate::floor::Ground;
use crate::friction::Friction;
use crate::glue::{self, Layers};
use crate::heavier;
use crate::inner::Inner;
use crate::link::{self, Links};
use crate::loads::Loads;
use crate::parallel;
use crate::record::{Pushes, Record};
use crate::rigid::{step_of_rigid, Rigid};
use crate::rooms::Rooms;
use crate::skin::Skin;
use crate::step::Steps;
use crate::thin::Thin;
use crate::vec3::length;
use crate::wall_contact::WallContact;
use crate::{Energies, ImpactError, Study};

/// More steps than this are refused beforehand.
const MOST_STEPS: f64 = 5e7;

/// The times above 0 at which a table has a point, rising.
fn corners(study: &Study) -> Vec<f64> {
    let all = study.curves.iter().flat_map(|c| c.points());
    let mut out: Vec<f64> = all.map(|p| p[0]).filter(|t| *t > 0.0).collect();
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

impl<'a> Way<'a> {
    pub(super) fn new(study: &'a Study) -> Result<Way<'a>, ImpactError> {
        let (mut bodies, mut state) = Bodies::new(study)?;
        let work = (bodies.solids.iter())
            .map(|s| s.particles.all_points())
            .sum();
        let threads = parallel::threads(study.settings.threads, work);
        let laws = study.bodies.iter().map(|b| b.law.clone()).collect();
        let steps = Steps::new(laws, study.settings.viscosity, threads);
        let each = steps.each(&bodies, &state);
        let added = heavier::add(&mut bodies, &each, study.settings.added)?;
        let met = Met::new(study, &mut bodies)?;
        let mut bound = Bound::new(study, &mut bodies)?;
        let mut rigid = (study.rigid.iter())
            .map(|b| Rigid::new(study, &mut bodies, &state, *b))
            .collect::<Result<Vec<_>, _>>()?;
        let skin = Skin::new(&bodies, &state);
        let mut corners = corners(study);
        let ends = (&skin, bound.followers());
        let thin = Thin::new(study, &mut bodies, ends, met)?;
        let longest = steps.longest(&bodies, &state);
        let longest = thin.longest(&bodies, &state, bound.followers(), longest);
        let first = if longest == f64::INFINITY {
            // Nothing in it bends.
            let end = study.settings.end.most();
            let facet = skin.sizes(&bodies.places).into_iter();
            let speed = state
                .v
                .iter()
                .map(|v| length(*v))
                .fold(0.0, kangal_field::larger);
            let falls = length(study.gravity) * end;
            step_of_rigid(
                end,
                facet.fold(f64::INFINITY, f64::min),
                speed + falls,
                corners.len(),
            )
        } else {
            study.settings.safety * longest
        };
        let rooms = Rooms::new(study, &bodies, &state)?;
        let whole = first;
        let first = rooms.longest(&bodies, whole, study.settings.safety);
        corners.reverse();
        let count = study.settings.end.most() / first;
        if count.is_nan() || count > MOST_STEPS {
            return Err(ImpactError::TooManySteps(count));
        }
        let mut contact = Contact::new(
            &bodies,
            &skin,
            Friction::of(study, study.friction)?,
            &study.apart,
            study.itself,
        );
        let wraps = WallContact::new(
            &bodies,
            &skin,
            Friction::of(study, study.friction)?,
            &study.apart,
            study.itself,
        );
        let links = Links::new(study, &bodies, &state, first)?;
        contact.leave(links.nodes(), link::ROOM);
        let layers = Layers::new(study, &bodies, first)?;
        contact.leave_more(&layers.nodes(), glue::ROOM);
        let nodes = bodies.places.len();
        let floors = (study.floors.iter())
            .map(|f| Ground::new(study, f, nodes))
            .collect::<Result<Vec<_>, _>>()?;
        let begins = (0.0, [0.0, first]);
        bound.hold(&study.curves, begins, &bodies.mass, &mut state.v);
        for own in &mut rigid {
            own.hold(&study.curves, begins);
            own.tell(&mut state.v);
        }
        bound.follow(&bodies, &mut state);
        thin.bars.hold(&mut state);
        thin.bars.follow(&bodies, &mut state);
        let each = bodies.solids.iter();
        let smallest = each
            .flat_map(|s| (0..s.particles.elements()).map(|e| s.length(e)))
            .fold(thin.smallest(&bodies, &state), f64::min);
        Ok(Way {
            inner: Inner::new(&bodies, &state, threads, study.settings.viscosity),
            loads: Loads::new(study, &bodies)?,
            rooms,
            links,
            layers,
            record: Record::new(study),
            energies: Energies::default(),
            pushes: Pushes {
                floors: vec![[0.0; 3]; floors.len()],
                held: [0.0; 3],
            },
            pressed: vec![[0.0; 3]; floors.len()],
            force: vec![[0.0; 3]; nodes],
            time: 0.0,
            number: 0,
            last: 0.0,
            step: first,
            first,
            whole,
            since: 0,
            moved: 0.0,
            smallest,
            range: [first, first],
            short: 0,
            depth: 0.0,
            touched: None,
            study,
            bodies,
            thin,
            state,
            bound,
            rigid,
            added,
            corners,
            landing: None,
            steps,
            skin,
            contact,
            wraps,
            floors,
        })
    }
}
