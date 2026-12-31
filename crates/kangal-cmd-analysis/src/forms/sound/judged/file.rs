// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound File (docs/design/heard-sound.md, "Files"): writes the sound of a
//! Judged Sound study for any player; the front end asks where it goes.

use super::made::made;
use crate::analysis::{Study, JUDGED_SOUND};
use crate::analysis_state::{status, Status};
use crate::command::{Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request};
use crate::commands::analysis_cases::{Cases, KEY as CASES};
use kangal_sound::heard::write_wave;

const REFUSED: &str = "err_ana_sound_file";

fn fits(s: &Study) -> bool {
    s.kind.form().is_some_and(|f| f.of.id == JUDGED_SOUND.id)
}

#[derive(Default)]
pub(super) struct SoundFile(Cases);

impl Command for SoundFile {
    fn id(&self) -> &'static str {
        "ana_sound_file"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_sound_file"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.0 = Cases::of(cx, fits);
        match self.0.chosen() {
            Some(_) => Ok(Flow::Continue),
            None => Err("err_ana_no_judged_sound"),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.0.follow(cx, fits);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.0.push_field(&mut out);
        out.push(Field {
            key: "f_ana_sound_file_note",
            value: FieldValue::Info("ana_sound_file_note"),
        });
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.0.rows()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == CASES {
            self.0.select(row);
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let chosen = self.0.chosen().and_then(|id| a.study(id));
        let study = chosen.ok_or("err_ana_no_judged_sound")?;
        if status(a, study, &cx.analysis) != Status::UpToDate {
            return Err("err_ana_sound_file_old");
        }
        let input = study.inputs.first().and_then(|i| a.study(i.from));
        let from = input.and_then(|s| Some((s, &s.solution.as_ref()?.values)));
        let sound = made(study, from).map_err(|why| {
            log::warn!(target: "kangal_core::analysis", "no sound: {why}");
            REFUSED
        })?;
        let (bytes, full) = write_wave(&sound).map_err(|_| REFUSED)?;
        // Without it nobody knows how loud the file is to be played.
        let name = format!("{}, full {full:.3} Pa", study.name);
        cx.file_request = Some(FileRequest::Export {
            name,
            extension: "wav",
            bytes,
        });
        Ok(Flow::Finish)
    }
}
