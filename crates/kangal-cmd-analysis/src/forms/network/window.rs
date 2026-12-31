// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow Network in the window: its commands. The words are in `texts.rs`,
//! the help in `help.rs`, the icons in `icons.rs`.

use super::{help::HELP, icons::ICONS, texts::TEXT, NetworkEngine};
use crate::analysis::NETWORK;
use crate::engines::Engine;
use crate::forms::{load, study, Window};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &NETWORK,
    engine: Engine::Own(&NetworkEngine),
    entries: None,
    create: |_| study(&NETWORK),
    loads: &[
        |_| load(NETWORK.loads[0]),
        |_| load(NETWORK.loads[1]),
        |_| load(NETWORK.loads[2]),
        |_| load(NETWORK.loads[3]),
        |_| load(NETWORK.loads[4]),
        |_| load(NETWORK.loads[5]),
        |_| load(NETWORK.loads[6]),
        |_| load(NETWORK.loads[7]),
        |_| load(NETWORK.loads[8]),
        |_| load(NETWORK.loads[9]),
        |_| load(NETWORK.loads[10]),
        |_| load(NETWORK.loads[11]),
        |_| load(NETWORK.loads[12]),
        |_| load(NETWORK.loads[13]),
        |_| load(NETWORK.loads[14]),
        |_| load(NETWORK.loads[15]),
        |_| load(NETWORK.loads[16]),
        |_| load(NETWORK.loads[17]),
        |_| load(NETWORK.loads[18]),
        |_| load(NETWORK.loads[19]),
        |_| load(NETWORK.loads[20]),
        |_| load(NETWORK.loads[21]),
        |_| load(NETWORK.loads[22]),
        |_| load(NETWORK.loads[23]),
        |_| load(NETWORK.loads[24]),
        |_| load(NETWORK.loads[25]),
        |_| load(NETWORK.loads[26]),
        |_| load(NETWORK.loads[27]),
        |_| load(NETWORK.loads[28]),
    ],
    group: "tb_ana_network",
    texts: TEXT,
    help: HELP,
    icons: ICONS,
};
