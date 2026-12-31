// SPDX-License-Identifier: AGPL-3.0-or-later
//! The twisting of a shaft line about its axis: motor, couplings, gears and
//! load as discs with springs between them
//! (docs/design/shaft-line-twisting.md; J. P. Den Hartog, Mechanical
//! Vibrations, chapter 5).
//!
//! All angles are looked at from one shaft, the one `ratio` 1 stands for: a
//! disc that turns `r` times as fast counts with `r²` times its inertia, a
//! shaft with `r²` times its stiffness and its damping, a torque with `r`
//! times itself. With `f` these angles
//!
//! `J f'' + C f' + K f = T`.
//!
//! The line can turn as a whole without twisting: that motion has no
//! frequency and is left out.

mod line;
mod modes;
mod swing;

pub use line::{Coupled, LineDisc, LineLink, ShaftLine};
pub use modes::TwistMode;
pub use swing::{SwingingTorque, Twisted};
