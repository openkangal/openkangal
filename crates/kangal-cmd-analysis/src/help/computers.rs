// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: other computers (docs/design/other-computers.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "ana_computers",
    summary: en("Lets computers of your house or office compute for each other: a long study runs on the strong one while you go on working on yours."),
    when: en("When a study takes long and another computer with the same build of the program stands idle."),
    steps: &[
        en("On the computer that shall compute: open Other Computers, click Let It Compute for Others, then Show a Code."),
        en("On yours: type its address and the code, and click Make Friends. You can go on meanwhile; the window says what it waits for, and Stop Waiting or closing it ends that. This is done once."),
        en("In the Run List choose a study, and under Compute it on the other computer. The answer comes in by itself."),
    ],
    inputs: &[
        en("Friends: who computes for you and who may send you computations. Forget ends it on this side at once."),
        en("Address: the name of the computer in your network or its number, such as 192.168.1.7; with :port when it is not the usual one."),
        en("Code: 32 signs, good for ten minutes, for one friend and five tries. Small letters and spaces do not matter."),
        en("Computations at the same time, Threads, Memory and Longest Time: what others may take of this computer, whatever they ask for. The whole program that computes may have twice the memory of the equations and 2 GB more. Friends take turns."),
    ],
    creates: en("Nothing in the document. The list of friends and the key of this computer are kept in your folder of the program."),
    shortcuts: NONE,
    tips: en("Nothing listens and nothing connects before you ask for it, and it ends with the program. Only addresses of a house network are heard, and only friends; the line is encrypted. The whole part travels with a study, so make friends only with computers you trust. What others send is computed in a closed room of the system: it sees none of your files, reaches no network and starts no program. A system without one computes for nobody and says so. Both programs must be the same build. The answer has the same digits when both processors are of the same kind; else the last ones may differ. When the line breaks the other one computes on and yours fetches the answer later; when it cannot do it, the study is computed here and the Run List says why. Closing your program ends what it sent."),
    dev: Dev {
        code: "commands::computers::Computers, apart::computers, kangal_remote::{Host, There, pair}, kangal_simjob::Launch::Elsewhere",
        files: &[
            "crates/kangal-remote/src/host.rs",
            "crates/kangal-remote/src/gate.rs",
            "crates/kangal-remote/src/pairing.rs",
            "crates/kangal-remote/src/there.rs",
            "crates/kangal-remote/src/line.rs",
            "crates/kangal-cmd-analysis/src/apart/computers.rs",
            "crates/kangal-cmd-analysis/src/commands/computers.rs",
        ],
        events: "run, set_field, set_field_text, press, ok",
        data: "runs::Run::on; computers.json and computer-key.pk8 in the user's folder",
        kernel: "",
        tests: &[
            "crates/kangal-remote/tests/two_programs.rs::a_friend_computes_the_same",
            "crates/kangal-remote/tests/two_programs.rs::making_friends_holds_nobody_up",
            "crates/kangal-commands/src/core_tests/runs_tests.rs::another_computer_takes_nothing_of_this_one",
        ],
        notes: &["docs/design/other-computers.md", "docs/design/run-list.md"],
    },
}];
