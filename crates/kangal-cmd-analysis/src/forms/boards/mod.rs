// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of circuit boards (docs/design/boards.md): Circuit Board study,
//! Board Vibration study and Board Bending study. What they ask for and give is
//! `kangal_model::analysis::{BOARD, BOARD_SHAKEN, BOARD_PRESSED}`; the physics is `kangal-boards`.

mod blown;
mod body;
mod cooling;
mod help;
mod icons;
mod life;
mod limits;
mod picture;
mod pressing;
mod pulsed;
mod shaking;
mod solder;
mod table;
mod texts;

use crate::analysis::{BOARD, BOARD_PRESSED, BOARD_SHAKEN};
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis;

const GROUP: &str = "tb_ana_board";

/// The table of the parts, a command no form describes.
pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(table::ID)
            .on(Analysis)
            .create(|_| Box::new(table::PartsTable::default())),
    );
    r.item(GROUP, 5, table::ID);
    r.strings(texts::TABLE);
    r.help(help::TABLE);
    r.icons(icons::TABLE);
}

pub(super) static COOLED: Window = Window {
    form: &BOARD,
    engine: Engine::Own(&cooling::CoolingEngine),
    entries: None,
    create: |_| study(&BOARD),
    loads: &[
        |_| load(BOARD.loads[0]),
        |_| load(BOARD.loads[1]),
        |_| load(BOARD.loads[2]),
        |_| load(BOARD.loads[3]),
        |_| load(BOARD.loads[4]),
    ],
    group: GROUP,
    texts: texts::COOLED,
    help: help::COOLED,
    icons: icons::COOLED,
};

pub(super) static SHAKEN: Window = Window {
    form: &BOARD_SHAKEN,
    engine: Engine::Own(&shaking::ShakingEngine),
    entries: None,
    create: |_| study(&BOARD_SHAKEN),
    // Its loads are made by the Circuit Board study.
    loads: &[],
    group: GROUP,
    texts: texts::SHAKEN,
    help: help::SHAKEN,
    icons: icons::SHAKEN,
};

pub(super) static PRESSED: Window = Window {
    form: &BOARD_PRESSED,
    engine: Engine::Own(&pressing::PressingEngine),
    entries: None,
    create: |_| study(&BOARD_PRESSED),
    // Its parts are made by the Circuit Board study.
    loads: &[|_| load(BOARD_PRESSED.loads[0])],
    group: GROUP,
    texts: texts::PRESSED,
    help: help::PRESSED,
    icons: icons::PRESSED,
};
