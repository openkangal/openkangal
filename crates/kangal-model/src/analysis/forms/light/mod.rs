// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of light (docs/design/optics.md), and what they have in
//! common: what a body is made of for light, and what its faces do with it.

mod bent;
mod grating;
mod guide;
mod lighting;
mod loads;
mod path;
mod rooms;
mod thin;

pub use bent::{LIGHT_BENT, RULED_LINES, TURNING_MIRROR};
pub use grating::LIGHT_GRATING;
pub use guide::LIGHT_GUIDE;
pub use lighting::{LIGHTING, LIGHT_ERROR, LIGHT_ON_FACES, LIGHT_SEEN};
pub use loads::{LIGHT_FINISH, LIGHT_GLASS, LIGHT_IN, LIGHT_SOURCE, LIGHT_STOP};
pub use path::{LIGHT_ANGLE, LIGHT_PATH};
pub(super) use rooms::{later, ROWS};
pub use rooms::{LIGHT_EYE, LIGHT_PLANE, LIGHT_SKY};
pub(super) use thin::ROWS as LAYER_ROWS;
pub use thin::{LIGHT_LAYERS, THIN_LAYERS};

use super::{always, Setting, Takes};
use crate::analysis::forms::{ChartForm, TableForm};
use crate::units::Quantity as Q;

pub(super) const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity,
            usual,
            least,
            most,
        },
        when: always,
    }
}

type Axis = (&'static str, Q);

const fn over(id: &'static str, name: &'static str, x: Axis, y: Axis) -> ChartForm {
    ChartForm {
        id,
        name,
        x,
        y,
        logarithmic: [false; 2],
    }
}

const fn table(id: &'static str, name: &'static str, columns: &'static [Axis]) -> TableForm {
    TableForm {
        id,
        name,
        columns,
        of_steps: false,
    }
}

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

const fn choice(
    id: &'static str,
    key: &'static str,
    ids: &'static [&'static str],
    keys: &'static [&'static str],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Choice {
            ids,
            keys,
            usual: 0,
        },
        when: always,
    }
}
