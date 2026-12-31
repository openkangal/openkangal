// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list with computations that only pretend.

use crate::command::Cx;
use crate::i18n::Lang;
use crate::runs::{time_text, Ended, Ready, Rules, Share, State, Work};
use crate::workspace::Workspace;
use std::sync::{Arc, Mutex};

/// Is over at once; ends as told, one after the other.
struct Pretended {
    subject: u64,
    after: Option<u64>,
    ends: Vec<Ended>,
    log: Arc<Mutex<Vec<String>>>,
}

impl Work for Pretended {
    fn subject(&self) -> u64 {
        self.subject
    }

    fn ready(&self, _cx: &Cx, open: &[u64]) -> Ready {
        match self.after.filter(|a| open.contains(a)) {
            Some(a) => Ready::Waits(a.to_string()),
            None => Ready::Now,
        }
    }

    fn begin(&mut self, _cx: &Cx, share: &Share) -> Result<(), String> {
        let mut whole = if share.is_whole { " whole" } else { "" }.to_owned();
        if let Some(on) = &share.on {
            whole = format!(" on {on}");
        }
        self.log
            .lock()
            .unwrap()
            .push(format!("{}{whole}", self.subject));
        Ok(())
    }

    fn look(&mut self) -> Option<String> {
        None
    }

    fn can_leave(&self) -> bool {
        self.subject != 9
    }

    fn stop(&mut self) {}

    fn finish(&mut self, _cx: &mut Cx) -> Ended {
        self.ends.remove(0)
    }
}

type Log = Arc<Mutex<Vec<String>>>;

fn add(ws: &Workspace, log: &Log, subject: u64, after: Option<u64>, ends: Vec<Ended>) {
    let work = Pretended {
        subject,
        after,
        ends,
        log: log.clone(),
    };
    let name = format!("Study.{subject}");
    ws.cx.runs.list().add(&ws.cx, name, Box::new(work));
}

fn follow(ws: &mut Workspace) {
    for _ in 0..50 {
        ws.follow_runs();
        assert!(ws.cx.runs.list().running() <= 2);
    }
}

fn states(ws: &Workspace) -> Vec<State> {
    let list = ws.cx.runs.list();
    list.runs.iter().map(|r| r.state.clone()).collect()
}

#[test]
fn a_failure_in_the_middle_does_not_stop_the_others() {
    let (mut ws, log) = (Workspace::new(), Log::default());
    add(&ws, &log, 1, None, vec![Ended::Done]);
    add(&ws, &log, 2, None, vec![Ended::Failed("why".into())]);
    add(&ws, &log, 3, None, vec![Ended::Done]);
    follow(&mut ws);
    let failed = State::Failed("why".into());
    assert_eq!(states(&ws), [State::Done, failed, State::Done]);
    assert!(!ws.runs_go());
}

#[test]
fn a_failure_holds_the_list_when_asked_to() {
    let (mut ws, log) = (Workspace::new(), Log::default());
    ws.cx.runs.list().rules = Rules {
        at_once: 1,
        goes_on: false,
        ..Rules::default()
    };
    add(&ws, &log, 1, None, vec![Ended::Failed("why".into())]);
    add(&ws, &log, 2, None, vec![Ended::Done]);
    follow(&mut ws);
    assert_eq!(states(&ws)[1], State::Waiting);
    ws.cx.runs.list().held = false;
    follow(&mut ws);
    assert_eq!(states(&ws)[1], State::Done);
}

/// What needs another one comes after it wherever it stands, one held back is
/// passed over, and one whose share was too small is computed alone.
#[test]
fn the_order_is_kept_as_far_as_it_can_be() {
    let (mut ws, log) = (Workspace::new(), Log::default());
    add(&ws, &log, 1, Some(4), vec![Ended::Done]);
    add(&ws, &log, 2, None, vec![Ended::Done]);
    add(&ws, &log, 3, None, vec![Ended::Alone, Ended::Done]);
    add(&ws, &log, 4, None, vec![Ended::Done]);
    ws.cx.runs.list().runs[1].held = true;
    follow(&mut ws);
    assert_eq!(states(&ws)[1], State::Waiting);
    ws.cx.runs.list().runs[1].held = false;
    follow(&mut ws);
    assert!(states(&ws).iter().all(|s| *s == State::Done));
    let log = log.lock().unwrap();
    assert_eq!(*log, ["3", "4", "1", "3 whole", "2"]);
}

/// The same study is not twice in it, rows move and go, and a stopped one can
/// be computed again.
#[test]
fn rows_are_changed_by_hand() {
    let (mut ws, log) = (Workspace::new(), Log::default());
    add(&ws, &log, 1, None, vec![Ended::Done]);
    add(&ws, &log, 1, None, vec![Ended::Done]);
    add(&ws, &log, 2, None, vec![Ended::Done]);
    {
        let mut list = ws.cx.runs.list();
        assert_eq!(list.runs.len(), 2);
        assert_eq!(list.shift(0, true), None);
        assert_eq!(list.shift(0, false), Some(1));
        assert_eq!(list.runs[0].subject(), 2);
        list.stop(0);
        assert_eq!(list.runs[0].state, State::Stopped);
    }
    follow(&mut ws);
    assert_eq!(states(&ws), [State::Stopped, State::Done]);
    ws.cx.runs.list().again(0);
    follow(&mut ws);
    assert_eq!(states(&ws), [State::Done, State::Done]);
    ws.cx.runs.list().remove(0);
    assert_eq!(states(&ws).len(), 1);
}

#[test]
fn a_time_is_read_at_a_glance() {
    assert_eq!(time_text(12.9), "12 s");
    assert_eq!(time_text(185.0), "3 min 05 s");
    assert_eq!(time_text(7630.0), "2 h 07 min");
}

/// Never comes to its end.
struct Endless(Arc<Mutex<Vec<String>>>);

impl Work for Endless {
    fn subject(&self) -> u64 {
        1
    }

    fn ready(&self, _cx: &Cx, _open: &[u64]) -> Ready {
        Ready::Now
    }

    fn begin(&mut self, _cx: &Cx, _share: &Share) -> Result<(), String> {
        Ok(())
    }

    fn look(&mut self) -> Option<String> {
        Some("goes on".into())
    }

    fn not_alone(&mut self) {
        self.0.lock().unwrap().push("not alone".into());
    }

    fn stop(&mut self) {
        self.0.lock().unwrap().push("stopped".into());
    }

    fn finish(&mut self, _cx: &mut Cx) -> Ended {
        unreachable!("it has no end")
    }
}

/// One that takes longer than it may is stopped and says so; what is computed
/// at the same time is told that it is not alone.
#[test]
fn the_longest_time_ends_a_run() {
    let (mut ws, log) = (Workspace::new(), Log::default());
    let work = Box::new(Endless(log.clone()));
    ws.cx.runs.list().add(&ws.cx, "Endless".into(), work);
    ws.cx.runs.list().rules.longest = Some(2);
    ws.follow_runs();
    ws.follow_runs();
    assert_eq!(states(&ws), [State::Running]);
    assert!(log.lock().unwrap().is_empty());
    assert!(ws.cx.runs.list().shares());
    {
        let mut list = ws.cx.runs.list();
        let began = list.runs[0].began.unwrap();
        list.runs[0].began = Some(began - 121_000.0);
    }
    ws.follow_runs();
    assert!(matches!(&states(&ws)[0], State::Failed(why) if why.contains("2 min")));
    assert_eq!(*log.lock().unwrap(), ["not alone", "stopped"]);
    assert!(!ws.cx.runs.list().shares());
}

/// A row on another computer takes no place in the list of this one; one that
/// comes back is computed here and says why.
#[test]
fn another_computer_takes_nothing_of_this_one() {
    let (mut ws, log) = (Workspace::new(), Log::default());
    ws.cx.runs.list().rules.at_once = 1;
    add(&ws, &log, 1, None, vec![Ended::Done]);
    add(&ws, &log, 2, None, vec![Ended::Done]);
    let back = vec![Ended::Here("it is asleep".into()), Ended::Done];
    add(&ws, &log, 3, None, back);
    add(&ws, &log, 9, None, vec![Ended::Done]);
    {
        let mut list = ws.cx.runs.list();
        for at in [1, 2] {
            assert!(list.send_to(at, Some("Tower".into())));
        }
        assert!(!list.send_to(3, Some("Tower".into())), "it cannot leave");
    }
    ws.follow_runs();
    // One here and one there; the second for there waits for it.
    let running = [State::Running, State::Running, State::Waiting];
    assert_eq!(states(&ws)[..3], running);
    follow(&mut ws);
    assert!(states(&ws).iter().all(|s| *s == State::Done));
    let log = log.lock().unwrap();
    assert!(log.contains(&"2 on Tower".into()) && log.contains(&"3 on Tower".into()));
    assert!(log.contains(&"3".into()) || log.contains(&"3 whole".into()));
    let list = ws.cx.runs.list();
    assert_eq!(list.runs[1].on.as_deref(), Some("Tower"));
    assert_eq!(list.runs[2].on, None);
    let text = list.runs[2].text(Lang::default());
    assert!(text.contains("it is asleep"), "{text}");
}
