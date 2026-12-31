// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which equations tell of the turbulence of a flow (docs/design/flow-turbulence.md).

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turbulence {
    Laminar,
    /// The usual one: two equations, k and omega, with shear stress transport.
    Sst,
    /// One equation for the added viscosity: for bodies in a stream.
    Quick,
    /// Two equations with free factors.
    Tunable(Tuning),
    /// One equation for each of the six stresses: for strong swirl. A steady flow begins from
    /// that of the usual one.
    Stresses,
    /// No equations: the large eddies are followed in time, and only what is too small for the
    /// cells is told by a formula.
    Followed(Followed),
}

impl Turbulence {
    /// Has it equations for the mean of its eddies?
    pub fn is_averaged(&self) -> bool {
        !matches!(self, Turbulence::Laminar | Turbulence::Followed(_))
    }
}

/// How the large eddies of a flow are followed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Followed {
    /// How far the small eddies mix, over the size of a cell.
    pub small: f64,
    /// Where a known velocity enters, eddies are made that swing by [`super::Entering`]'s
    /// `turbulence`; their speed goes together over this length, m. `None`: it enters calm.
    pub enters: Option<f64>,
    /// Another one makes other eddies.
    pub seed: u64,
}

impl Followed {
    pub const USUAL: Followed = Followed {
        small: 0.325,
        enters: None,
        seed: 0,
    };
}

/// The free factors of [`Turbulence::Tunable`]. None of them changes the layer on an even
/// wall. With 1, 1, 0 and 0 it behaves as a model of k and epsilon does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// 0.7 to 2.5: the larger, the sooner a layer leaves its wall.
    pub leaves: f64,
    /// -2 to 2: heat at walls where a flow comes back to them.
    pub wall_heat: f64,
    /// -0.2 to 1: how strongly free layers mix.
    pub mixes: f64,
    /// 0 to 1.2: how far that is taken back in round jets.
    pub jets: f64,
}

impl Tuning {
    pub const USUAL: Tuning = Tuning {
        leaves: 1.75,
        wall_heat: 0.5,
        mixes: 0.0,
        jets: 1.0,
    };
    /// As a model of k and epsilon.
    pub const PLAIN: Tuning = Tuning {
        leaves: 1.0,
        wall_heat: 1.0,
        mixes: 0.0,
        jets: 0.0,
    };

    /// The name of the first factor that is outside its range.
    pub fn wrong(&self) -> Option<&'static str> {
        let all = [
            (self.leaves, 0.7..=2.5, "the factor for separation"),
            (self.wall_heat, -2.0..=2.0, "the factor for heat at walls"),
            (self.mixes, -0.2..=1.0, "the factor for mixing"),
            (self.jets, 0.0..=1.2, "the factor for jets"),
        ];
        let mut out = all.into_iter().filter(|(v, range, _)| !range.contains(v));
        out.next().map(|(.., name)| name)
    }
}

/// What more the equations take in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corrections {
    /// Swirl and bent walls damp the fluctuations or feed them. Not with the single stresses,
    /// which know it by themselves.
    pub bends: bool,
    /// The stresses that drive the flow into the corners of ducts. Not with the single
    /// stresses, and not of a gas that is pressed together.
    pub corners: bool,
    /// Warm layers over cold ones damp the fluctuations, those below feed them; only where
    /// warm fluid rises.
    pub warm_layers: bool,
    /// Where layers turn turbulent; with the usual equations only.
    pub onset: Onset,
}

/// Where the layers at walls turn from calm to turbulent. All but the first need cells that
/// resolve the film: a law of the wall is that of a turbulent layer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Onset {
    /// They are turbulent from the front edge on.
    #[default]
    Everywhere,
    /// On walls less than `calm` m behind `from` along `toward`, where the front edge is, they
    /// are calm.
    At {
        from: glam::DVec3,
        toward: glam::DVec3,
        calm: f64,
    },
    /// Found, by two equations more, one of them for what the stream brings along. It sees the
    /// speed from outside, so not beside walls that turn.
    ByStream,
    /// Found, by one equation more that looks at each place alone.
    InPlace,
}

impl Onset {
    fn wrong(&self) -> bool {
        match self {
            Onset::At { from, toward, calm } => {
                !(from.is_finite() && toward.length() > 0.0 && *calm >= 0.0)
            }
            _ => false,
        }
    }

    /// Why it cannot be computed so. `turns`: walls or zones turn; `rough`: walls are.
    pub(crate) fn refused(&self, by: Turbulence, turns: bool, rough: bool) -> Option<&'static str> {
        if *self == Onset::Everywhere {
            return None;
        }
        if self.wrong() {
            Some("the line from which layers are turbulent")
        } else if by != Turbulence::Sst {
            Some("where layers turn turbulent, with other equations than the usual ones")
        } else if rough {
            Some("where layers turn turbulent on rough walls")
        } else if turns && *self == Onset::ByStream {
            Some("where layers turn turbulent by what the stream brings, beside a part that turns")
        } else {
            None
        }
    }
}
