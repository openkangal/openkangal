// SPDX-License-Identifier: AGPL-3.0-or-later
//! Short events: impacts, drops, blows. Bodies move far, flow plastically,
//! meet each other and rigid floors, and may break.
//!
//! The motion is followed in small steps without solving equations (explicit
//! central differences): a step is as long as a wave of sound needs through
//! the smallest element, about 1e-7 s for a millimetre of metal. It suits
//! events of some milliseconds; slower ones belong to
//! `kangal_fe::nonlinear::motion`.
//!
//! 1. A [`Study`] holds the bodies with their materials and velocities, the
//!    [`Floor`]s, what holds and loads them, and when to end. [`Drop`] makes
//!    one from a height.
//!    Thin bodies are [`Wall`]s: triangles in their middle with a thickness. Long
//!    ones are [`Bar`]s, a line with a section, and ropes.
//! 2. [`run`] follows it.
//! 3. The [`Outcome`] has the history of all energies and forces, the largest
//!    stress of every element with its time, some [`Frame`]s, and a
//!    [`Verdict`] from the balance of the energy.
//!
//! Units: mm, N, s, MPa, t (density in t/mm³), or any that go together. The
//! same input gives the same numbers for any number of threads.
//! Design: `docs/design/impact.md`.

mod bar;
mod bars;
mod bodies;
mod bond;
mod contact;
mod drop;
mod edges;
mod energy;
mod error;
mod fixed;
mod floor;
mod friction;
mod giving_back;
mod glue;
pub mod hand;
mod heavier;
mod inner;
mod joints;
mod letting_go;
mod limits;
mod link;
mod loads;
mod parallel;
mod quality;
mod record;
mod result;
mod rigid;
mod rod;
mod rooms;
mod run;
mod search;
mod shares;
mod skin;
mod step;
mod study;
mod thin;
mod through;
mod turn;
mod vec3;
mod wall;
mod wall_contact;
mod walls;

pub use bar::{Bar, BarSection, Meet};
pub use drop::{Drop, DropReport};
pub use energy::Energies;
pub use error::ImpactError;
pub use friction::Sliding;
pub use kangal_fe::nonlinear::Balance;
pub use quality::{Doubt, Trust, Verdict};
pub use result::{
    Ending, Fields, Frame, HistoryPoint, LayerMost, LinkMost, MostStress, Outcome, Peak, RoomMost,
};
pub use rooms::Room;
pub use run::run;
pub use study::{
    Body, Bond, End, Failure, Floor, Follow, Hold, Layer, Link, LinkBreak, LinkEnd, LinkLaw, Load,
    NodeRef, Progress, Settings, Spin, Study, Watch,
};
pub use through::Through;
pub use wall::Wall;
