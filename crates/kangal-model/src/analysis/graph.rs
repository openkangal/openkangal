// SPDX-License-Identifier: AGPL-3.0-or-later
//! The links between the studies of an analysis: a study can take results
//! of others (`Study::inputs`). What a kind takes stands in its description
//! ([`Feed`]); a file with an input its study cannot take is refused with
//! its name instead of being computed without it.

use super::forms::PRINTING;
use super::slice::slices_fit;
use super::{Analysis, Input, ItemId, Load, Study, StudyKind};
use serde::{Deserialize, Serialize};

/// The displacements and stresses of a study, for a combined case.
pub const SOLUTION: &str = "solution";

/// A static case with its loads: the state another study starts from. That
/// one works it out again on the same mesh, with what touches and parts.
pub const LOADED: &str = "loaded";

/// How a part swings at every frequency of a sweep.
pub const SWINGING: &str = "swinging";

/// The temperatures of a study of heat.
pub const TEMPERATURE: &str = "temperature";

/// A study of any kind as it was computed, for what looks at how its results
/// change with the shape.
pub const SOLVED: &str = "solved";

/// Stresses that are in a part before anything loads it: they balance each
/// other.
pub const RESIDUAL: &str = "residual_stress";

/// The residual stresses of a printed part.
pub(super) const RESIDUAL_FEED: Feed = Feed {
    what: RESIDUAL,
    name: "ana_feed_residual",
    row: "f_ana_feed_residual",
    needed: None,
    from: |s| s.kind.form().is_some_and(|f| f.of.id == PRINTING.id),
    same_mesh: false,
    adds_up: false,
    choice: FeedChoice::Whole,
};

/// The displacements of a study that sees a detail only roughly, at the cut
/// through its body.
pub const CUT_FROM: &str = "cut_from";

/// A static case as it is computed, refined or not: the detail has a body and a
/// mesh of its own. Its stresses are held against those of the detail, so
/// none may be in them that the motions do not cause.
pub(super) const CUT_FEED: Feed = Feed {
    what: CUT_FROM,
    name: "ana_feed_cut",
    row: "f_ana_feed_cut",
    needed: None,
    from: |s| s.kind == StudyKind::Static && s.stress_follows_loads(),
    same_mesh: false,
    adds_up: false,
    choice: FeedChoice::Whole,
};

/// What grains or a liquid do to the walls of the parts, as a load: the mean
/// over the time measured, or the time they pushed hardest.
pub const MEAN_PUSH: &str = "mean_push";
pub const HARDEST_PUSH: &str = "hardest_push";

/// What a flow does to the walls of the parts, as a load: its pressure over that around,
/// and its friction.
pub const FLOW_PUSH: &str = "flow_push";

/// The film coefficients and the fluid at the walls of a flow.
pub const FILM: &str = "film";

/// The unbalance an Impact study leaves behind.
pub const LEFT: &str = "left";
/// The heat an alternating field or an electromagnetic wave makes in the
/// bodies.
pub const LOSSES: &str = "losses";

/// A result a kind of study can take from another one.
#[derive(Clone, Copy, Debug)]
pub struct Feed {
    /// Its name in files ([`Input::what`]).
    pub what: &'static str,
    /// The text key of what travels (`Temperature`).
    pub name: &'static str,
    /// The row of the dialog it is chosen in.
    pub row: &'static str,
    /// The text key that says it is missing, when the study cannot be
    /// computed without it.
    pub needed: Option<&'static str>,
    /// The studies it can come from.
    pub from: fn(&Study) -> bool,
    /// Does it go from node to node, so that both need the same mesh?
    pub same_mesh: bool,
    /// Several can be taken, each times a factor, and are added up.
    pub adds_up: bool,
    /// Which part of the result can be chosen.
    pub choice: FeedChoice,
}

/// A static case whose loads act while something else is looked at.
pub(super) const LOADED_FEED: Feed = Feed {
    what: LOADED,
    name: "ana_feed_loaded",
    row: "f_ana_feed_loaded",
    needed: None,
    from: |s| {
        // Residual stresses, the push of particles and the motions of a cut
        // would be left behind.
        let pushed = [MEAN_PUSH, HARDEST_PUSH, FLOW_PUSH, CUT_FROM]
            .iter()
            .any(|p| s.input(p).is_some());
        s.kind == StudyKind::Static && s.refine.is_none() && s.stress_follows_loads() && !pushed
    },
    same_mesh: true,
    adds_up: false,
    choice: FeedChoice::Whole,
};

/// The same, for a blow that starts from that state.
pub(super) const STARTED_FEED: Feed = Feed {
    row: "f_ana_feed_started",
    ..LOADED_FEED
};

/// The same, for a study that is nothing without.
pub(super) const LOADED_NEEDED: Feed = Feed {
    needed: Some("ana_missing_loaded"),
    ..LOADED_FEED
};

/// The push of particles on the walls.
pub(super) const MEAN_PUSH_FEED: Feed = Feed {
    what: MEAN_PUSH,
    name: "ana_feed_mean_push",
    row: "f_ana_feed_mean_push",
    needed: None,
    from: |s| {
        let ids = [super::BULK_FLOW.id, super::SPLASHING.id];
        s.kind.form().is_some_and(|f| ids.contains(&f.of.id))
    },
    same_mesh: false,
    adds_up: false,
    choice: FeedChoice::Whole,
};
pub(super) const HARDEST_PUSH_FEED: Feed = Feed {
    what: HARDEST_PUSH,
    name: "ana_feed_hardest_push",
    row: "f_ana_feed_hardest_push",
    ..MEAN_PUSH_FEED
};

/// The speeds and pressures of another flow, for one to begin from: near its own end when little
/// was changed.
pub const BEGUN: &str = "begun";
pub(super) const BEGUN_FEED: Feed = Feed {
    what: BEGUN,
    name: "ana_feed_begun",
    row: "f_ana_feed_begun",
    needed: None,
    from: |s| s.kind.flowing().is_some(),
    same_mesh: false,
    adds_up: false,
    choice: FeedChoice::Whole,
};

/// The push of a flow on the walls; of a body that is the fluid itself there are none.
pub(super) const FLOW_PUSH_FEED: Feed = Feed {
    what: FLOW_PUSH,
    name: "ana_feed_flow_push",
    row: "f_ana_feed_flow_push",
    from: |s| match s.kind {
        StudyKind::FlowThrough(p) => !p.is_fluid,
        StudyKind::FlowAround(_) => true,
        // Of a free surface what they bore at the hardest moment.
        _ => {
            let form = s.kind.form();
            form.is_some_and(|f| match f.of.id {
                id if id == super::FREE_SURFACE.id => !f.settings.is_on("is_room"),
                id => id == super::CAVITATION.id,
            })
        }
    },
    ..MEAN_PUSH_FEED
};

/// A Harmonic Response study whose part sends out sound: its modes are worked out again
/// on the same mesh, and its sweep is run through.
pub(super) const SWINGING_NEEDED: Feed = Feed {
    what: SWINGING,
    name: "ana_feed_swinging",
    row: "f_ana_feed_swinging",
    needed: Some("ana_missing_swinging"),
    from: |s| matches!(s.kind, StudyKind::Harmonic(_)),
    same_mesh: true,
    adds_up: false,
    choice: FeedChoice::Whole,
};

/// The unbalance a body has without the pieces it let go, for a case that
/// turns it.
pub(super) const LEFT_FEED: Feed = Feed {
    what: LEFT,
    name: "ana_feed_left",
    row: "f_ana_feed_left",
    needed: None,
    from: |s| matches!(s.kind, StudyKind::Impact(h) if h.thrown.is_some()),
    same_mesh: false,
    adds_up: false,
    choice: FeedChoice::Whole,
};

/// How loud it is over the frequency, to be listened to.
pub const SOUNDING: &str = "sounding";

/// A study of sound whose result is made audible.
pub(super) const SOUNDING_FEED: Feed = Feed {
    what: SOUNDING,
    name: "ana_feed_sounding",
    row: "f_ana_feed_sounding",
    needed: None,
    from: |s| {
        let of = ["room_sound", "sent_sound", "flow_noise"];
        s.kind.form().is_some_and(|f| of.contains(&f.of.id))
    },
    same_mesh: false,
    adds_up: false,
    choice: FeedChoice::Whole,
};

/// What can be chosen of a result that goes into another study.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedChoice {
    /// It goes in as it is.
    Whole,
    /// How many times it counts.
    Factor,
    /// Of a result over time, the moment.
    Moment,
    /// Whether the other one is computed again with what comes out here,
    /// until both agree.
    BothWays,
}

/// Which step of a result over time goes in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Moment {
    /// The only one, or the last.
    #[default]
    Last,
    /// The one at this time, s.
    At(f64),
}

impl Moment {
    pub(super) fn is_last(&self) -> bool {
        *self == Moment::Last
    }

    fn is_usable(&self) -> bool {
        match self {
            Moment::Last => true,
            Moment::At(t) => t.is_finite() && *t >= 0.0,
        }
    }
}

impl Feed {
    /// What travels, whatever part it plays where it goes in: the stresses of
    /// a case are the same thing as the first, the second or the constant ones
    /// of a fatigue case.
    pub fn carries(&self) -> &'static str {
        match self.what {
            super::SECOND | super::CONSTANT => SOLUTION,
            super::CONDENSED_SECOND | super::CONDENSED_THIRD => super::CONDENSED_PART,
            super::burst::WARMTH | super::creep_life::COURSE_OF_HEAT => TEMPERATURE,
            own => own,
        }
    }

    /// Can `into`, or a study on its mesh, take it from `from`?
    pub fn fits(&self, from: &Study, mesh: ItemId) -> bool {
        (self.from)(from) && (!self.same_mesh || from.mesh == mesh)
    }

    /// The result of study `from`, as it usually goes in.
    pub fn input(&self, from: ItemId) -> Input {
        Input {
            both_ways: self.choice == FeedChoice::BothWays,
            ..Input::new(from, self.what)
        }
    }
}

impl Input {
    /// The whole of result `what` of study `from`.
    pub fn new(from: ItemId, what: &str) -> Input {
        Input {
            from,
            what: what.to_owned(),
            factor: 1.0,
            moment: Moment::Last,
            free_at: None,
            by_place: false,
            both_ways: false,
            to: None,
            course: None,
        }
    }

    pub(super) fn is_usable(&self) -> bool {
        let free_at = self.free_at.is_none_or(f64::is_finite);
        let course = self.course.is_some() == (self.what == super::COURSE);
        self.factor.is_finite() && self.moment.is_usable() && free_at && course
    }
}

impl StudyKind {
    /// Can the pressure and the temperatures another analysis found load its
    /// bodies? A kind that takes temperatures from a study beside it and has
    /// a pressure among its loads brings both in the same way.
    pub fn is_loaded_from_elsewhere(self) -> bool {
        let about = self.about();
        let pressed = |takes: fn(&Load) -> bool| takes(&Load::Pressure(1.0));
        let fed = about.feeds.iter().any(|f| f.what == TEMPERATURE);
        // The push of a flow on one sector is not that of the whole wheel.
        fed && about.loads.is_some_and(pressed) && !self.is_on_sector()
    }

    /// Do the axes of the material of a body ([`super::Grain`]) count in it?
    pub fn follows_the_axes(self) -> bool {
        matches!(
            self,
            StudyKind::Static
                | StudyKind::Frequency { .. }
                | StudyKind::Buckling { .. }
                | StudyKind::Harmonic(_)
                | StudyKind::Random(_)
                | StudyKind::Shock(_)
                | StudyKind::HeatSteady
                | StudyKind::HeatOverTime(_)
        )
    }

    /// Can its bodies be stiffer in one place than in another, or carry a stress
    /// before the loads?
    pub fn takes_own_state(self) -> bool {
        let warm = matches!(self, StudyKind::HeatSteady | StudyKind::HeatOverTime(_));
        (self.follows_the_axes() || matches!(self, StudyKind::Nonlinear(_))) && !warm
    }

    /// Can the stiffness of its bodies be that of the temperature of the
    /// place ([`Input::by_place`])?
    pub fn follows_the_place(self) -> bool {
        let on_sector = [super::WHEEL.id, super::WHEEL_STRENGTH.id];
        matches!(self, StudyKind::Static)
            || self.form().is_some_and(|f| on_sector.contains(&f.of.id))
    }
}

impl Study {
    /// The description of `input`; none when this kind takes nothing like it.
    pub fn feed_of(&self, input: &Input) -> Option<&'static Feed> {
        let feeds = self.kind.about().feeds;
        feeds.iter().find(|f| f.what == input.what)
    }

    /// What it takes as `what`, if it does.
    pub fn input(&self, what: &str) -> Option<&Input> {
        self.inputs.iter().find(|i| i.what == what)
    }
}

impl Analysis {
    /// Is `study` study `on`, or made with its result, directly or not?
    pub fn depends(&self, study: &Study, on: ItemId) -> bool {
        let mut from = study.inputs.iter().filter_map(|i| self.study(i.from));
        study.id == on || from.any(|f| self.depends(f, on))
    }

    /// `ids` with every study whose result goes into them, directly or not, or
    /// comes back into one of these.
    pub fn with_inputs(&self, ids: &[ItemId]) -> Vec<ItemId> {
        let mut found: Vec<ItemId> = Vec::new();
        let mut next = ids.to_vec();
        while let Some(id) = next.pop() {
            let Some(study) = self.study(id).filter(|_| !found.contains(&id)) else {
                continue;
            };
            found.push(id);
            next.extend(study.inputs.iter().map(|i| i.from));
            next.extend(study.back.iter().map(|b| b.from));
        }
        let own = self.studies.iter().map(|s| s.id);
        own.filter(|id| found.contains(id)).collect()
    }

    /// The studies that take a result of study `id`.
    pub fn fed_by(&self, id: ItemId) -> impl Iterator<Item = &Study> {
        self.studies.iter().filter(move |s| s.takes(id))
    }

    /// The temperatures that go into the static case `study` is about.
    pub fn warmth_behind(&self, study: &Study) -> Option<&Input> {
        let about = study.input(LOADED)?;
        self.study(about.from)?.input(TEMPERATURE)
    }

    /// Are the stiffness and the strength in `study`, or in one whose solution
    /// goes into it, those of the temperature of the place, or of plies, bars and
    /// coats?
    pub fn has_values_by_place(&self, study: &Study) -> bool {
        let made_of = study.loads.iter().any(|l| l.what.is_of_body());
        made_of
            || study.inputs.iter().any(|i| {
                let passed_on = [SOLUTION, LOADED].contains(&i.what.as_str());
                let from = self.study(i.from).filter(|_| passed_on);
                i.by_place || from.is_some_and(|s| self.has_values_by_place(s))
            })
    }

    /// Does result `what` of another study go into `study`, or into one whose
    /// solution it adds up?
    pub fn takes_in(&self, study: &Study, what: &str) -> bool {
        study.inputs.iter().any(|i| {
            let from = self.study(i.from).filter(|_| i.what == SOLUTION);
            i.what == what || from.is_some_and(|s| self.takes_in(s, what))
        })
    }

    /// Do the links between the studies hold? Else the i18n key of the reason.
    pub fn links_hold(&self) -> Result<(), &'static str> {
        check_inputs(&self.studies)
            .and_then(|()| self.check_back())
            .map_err(|e| e.0)
    }
}

/// Can `into` take `input` from `from`?
fn fits(input: &Input, from: &Study, into: &Study) -> bool {
    let feed = into.feed_of(input);
    let by_place = input.what == TEMPERATURE && into.kind.follows_the_place();
    feed.is_some_and(|f| f.fits(from, into.mesh))
        && into.is_placed_well(input)
        && (by_place || !input.by_place)
}

/// Do the inputs of `studies` hold together: known studies, no circle, and
/// results their studies take? Else the i18n key and what it is about.
pub(super) fn check_inputs(studies: &[Study]) -> Result<(), (&'static str, String)> {
    let find = |id: ItemId| studies.iter().find(|s| s.id == id);
    for s in studies {
        if s.inputs.iter().any(|i| find(i.from).is_none()) {
            return Err(("err_ana_input_unknown", s.name.clone()));
        }
    }
    for s in studies {
        // Everything that goes into `s`, directly or not.
        let mut above: Vec<ItemId> = Vec::new();
        let mut next: Vec<ItemId> = s.inputs.iter().map(|i| i.from).collect();
        while let Some(id) = next.pop() {
            if id == s.id {
                return Err(("err_ana_input_cycle", s.name.clone()));
            }
            if !above.contains(&id) {
                above.push(id);
                let inputs = find(id).map_or(&[][..], |s| &s.inputs);
                next.extend(inputs.iter().map(|i| i.from));
            }
        }
    }
    for s in studies {
        let apart = |i: &&Input| {
            let both = find(i.from).zip(s.feed_of(i));
            both.is_some_and(|(from, feed)| !slices_fit(feed, from, s))
        };
        if let Some(i) = s.inputs.iter().find(apart) {
            let from = find(i.from).map_or("", |f| f.name.as_str());
            return Err(("err_ana_slice_input", format!("{} ({from})", s.name)));
        }
        let unfit = |i: &&Input| find(i.from).is_none_or(|from| !fits(i, from, s));
        if let Some(i) = s.inputs.iter().find(unfit) {
            let from = find(i.from).map_or("", |f| f.name.as_str());
            let detail = format!("{} ({from}, {})", s.name, i.what);
            return Err(("err_ana_input_kind", detail));
        }
    }
    Ok(())
}
