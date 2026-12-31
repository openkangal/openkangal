// SPDX-License-Identifier: AGPL-3.0-or-later
//! Long operations away from the window (docs/design/long-operations.md).
//!
//! Opening a file (a part, a product's parts), Update, Finish Sketch and
//! the OK or Preview of a feature dialog may update many features, and so
//! may a call of an agent. On the
//! desktop they run on a worker thread with the whole workspace; the
//! window keeps painting and shows what is done (waiting_panel.rs) until the
//! workspace comes back. So does what a person asks for in the ribbon, the
//! menus, the tree and the dialogs ([`App::event`]). An operation
//! that ends within a few hundredths of a second comes back in the same
//! frame, so short ones look as before. In the web build, and in the
//! behaviour tests unless a test asks otherwise, they run at once on the
//! window's thread (`Mode::Inline`).

use super::still_picture::Still;
use super::waiting_panel::{self, Heard};
use super::App;
use eframe::egui;
use kangal_core::i18n::{tr, Lang};
use kangal_core::progress::Progress;
use kangal_core::workspace::Workspace;
use std::sync::Arc;
use std::time::{Duration, Instant};

type Op = Box<dyn FnOnce(&mut Workspace) + Send>;
/// The workspace after the operations, and whether none ended by a panic.
type Back = (Workspace, bool);

/// What a long operation is, for the title of its dialog and for Cancel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// File > Open (a part, a product, a foreign file).
    Open,
    /// A document a product opens with it (`FileRequest::Find`).
    Find,
    /// Update, Finish Sketch, OK or Preview of a dialog.
    Update,
    /// A check started by a button of a dialog (Apply of Clash).
    Check,
    /// The running command follows the last event (`Session::finish_preview`):
    /// no dialog, the window stays as it is.
    Preview,
    /// A call of an agent (remote.rs). The window stays as it is while it is
    /// short, as most are.
    Call,
    /// What was computed beside the window is shown (filling_ui.rs): brief,
    /// and never a dialog.
    Fill,
    /// A value typed into a dialog, or a click on a row of a tree.
    Value,
    /// Any other thing asked for: a command, a button. It may open a dialog.
    Command,
    /// The part follows a value being dragged (a slider of a graph): no
    /// dialog either, and it runs to its end; the drag goes on from where
    /// the pointer is then.
    Live,
}

/// Where long operations run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// At once, on the window's thread (web build, behaviour tests).
    Inline,
    /// On a worker thread; the frame that starts one waits up to `wait`
    /// for it before showing the progress dialog. Not on the web, which
    /// has no threads (only the tests build it there).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Worker { wait: Duration },
}

/// How long the frame that starts an operation waits for it: below a
/// frame or two, so a short operation never shows the dialog.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) const WAIT: Duration = Duration::from_millis(40);

/// How often the progress dialog is drawn again while it waits.
const POLL: Duration = Duration::from_millis(50);

/// How long the window only stays as it is before it says what it waits for
/// (seconds): what is short changes nothing on the screen.
const QUIET: f64 = 0.3;

/// How long after a call another one is expected (seconds).
const AGENT: f64 = 10.0;

/// How long the hands must rest before a preview they stopped is computed
/// again (seconds): between two digits it would only be stopped once more.
const REST: f64 = 0.35;

/// The long operations of the window.
pub(crate) struct Jobs {
    pub(crate) mode: Mode,
    /// Asked for in this frame; started at its end, in order.
    queued: Vec<(Kind, Op)>,
    running: Option<Running>,
    /// Cancel stopped an open: the documents a product still opens with it
    /// are opened without updating them (their features wait for Update).
    open_cancelled: bool,
    /// What the operation asked for next is called.
    named: Option<String>,
    /// [`QUIET`], or what a test sets in its place.
    pub(crate) quiet: f64,
    /// Closing the window was asked while busy: Exit runs once it is done.
    exit_after: bool,
    /// See [`Jobs::take_unshown_result`].
    unshown_result: bool,
    /// A preview was stopped by what the user did: when that was last, in
    /// the window's time. It is computed again after [`REST`].
    put_off: Option<f64>,
    /// The last picture of the window, kept while an agent works: its calls
    /// come before a frame is painted, not after.
    picture: Option<Still>,
    /// A document was opened and nobody has touched the window since: the
    /// view takes in what still comes.
    pub(crate) view_follows: bool,
    /// When an agent last made a call, in the window's time.
    agent: Option<f64>,
    /// Tests: a pause before each feature, each preview and each call, to
    /// watch and interrupt.
    pub(crate) pace: Option<Duration>,
    /// Frames drawn with the progress dialog (tests read it).
    pub(crate) busy_frames: u64,
}

impl Default for Jobs {
    fn default() -> Self {
        Jobs {
            mode: Mode::Inline,
            queued: Vec::new(),
            running: None,
            open_cancelled: false,
            named: None,
            quiet: QUIET,
            exit_after: false,
            unshown_result: false,
            put_off: None,
            picture: None,
            agent: None,
            view_follows: false,
            pace: None,
            busy_frames: 0,
        }
    }
}

impl Jobs {
    /// The desktop's: on a worker thread.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn worker() -> Jobs {
        Jobs {
            mode: Mode::Worker { wait: WAIT },
            ..Jobs::default()
        }
    }

    /// Whether an operation is waiting to start or running: the workspace
    /// is away, or about to go.
    pub(crate) fn busy(&self) -> bool {
        self.running.is_some() || !self.queued.is_empty()
    }

    /// Where the running operation stands (the tests read it).
    #[cfg(test)]
    pub(crate) fn status(&self) -> Option<kangal_core::progress::Status> {
        self.running.as_ref().map(|r| r.progress.status())
    }

    /// The user typed or clicked at `now`. A preview being computed is
    /// stopped (its values may be old ones by then), one put off waits on.
    pub(crate) fn hands_at_work(&mut self, now: f64) {
        if self.previewing() {
            self.cancel();
            self.put_off = Some(now);
        } else if self.put_off.is_some() {
            self.put_off = Some(now);
        }
    }

    /// Previews start a rest after `now`.
    pub(crate) fn rest_from(&mut self, now: f64) {
        self.put_off = Some(now);
    }

    /// Another window takes over: its clock starts anew, and the picture of
    /// the one before is not on its device.
    pub(crate) fn leave_window(&mut self) {
        self.put_off = None;
        self.picture = None;
        if let Some(r) = &mut self.running {
            r.still = None;
        }
    }

    /// Whether the workspace is away.
    pub(crate) fn away(&self) -> bool {
        self.running.is_some()
    }

    /// Whether something runs and no panel says so yet: what is typed and
    /// clicked meanwhile waits for the workspace.
    ///
    /// Decision: for commands too. Fluent hands type the value right after the
    /// shortcut and cannot know that the program is not ready.
    pub(crate) fn waits_unseen(&self) -> bool {
        let unseen = |r: &Running| r.kind != Kind::Live && !r.shown;
        self.running.as_ref().is_some_and(unseen)
    }

    /// Whether what is pressed now is lost but for the panel: the person sees
    /// that the window is at work.
    pub(crate) fn drops_input(&self) -> bool {
        self.running.as_ref().is_some_and(|r| r.shown)
    }

    /// Whether Esc stops what runs, before the panel offers it too. For a
    /// command, a value and a call Esc waits: it is meant for what they open.
    pub(crate) fn esc_stops(&self) -> bool {
        let long =
            |r: &Running| matches!(r.kind, Kind::Open | Kind::Find | Kind::Update | Kind::Check);
        self.running.as_ref().is_some_and(long)
    }

    /// Whether a command has come back and no frame showed since what it
    /// opened: a digit would find no field yet.
    pub(crate) fn take_unshown_result(&mut self) -> bool {
        std::mem::take(&mut self.unshown_result)
    }

    /// An agent made a call at `now`.
    pub(crate) fn agent_at_work(&mut self, now: f64) {
        self.agent = Some(now);
    }

    /// The end of a frame: its picture is kept while an agent works, for the
    /// call that may come next.
    pub(crate) fn keep_picture(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let works = self.on_worker() && self.agent.is_some_and(|at| now - at < AGENT);
        self.picture = works.then(|| Still::take(ctx));
    }

    /// Whether long operations run on a worker.
    pub(crate) fn on_worker(&self) -> bool {
        matches!(self.mode, Mode::Worker { .. })
    }

    /// Whether a preview is being computed: what is typed and clicked
    /// meanwhile stops it, and waits for the workspace to be back.
    pub(crate) fn previewing(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|r| r.kind == Kind::Preview)
    }

    /// Cancel: the running operation stops as soon as it can.
    pub(crate) fn cancel(&mut self) {
        if let Some(r) = &self.running {
            r.progress.cancel();
        }
    }

    /// The chain of documents a product opened ended.
    pub(crate) fn opens_done(&mut self) {
        self.open_cancelled = false;
    }
}

struct Running {
    kind: Kind,
    since: Instant,
    progress: Arc<Progress>,
    lang: Lang,
    /// What it is called, until it tells more.
    name: String,
    heard: Heard,
    /// The panel was seen.
    shown: bool,
    /// The window as it was when the operation started.
    still: Option<Still>,
    done: std::sync::mpsc::Receiver<Back>,
}

impl App {
    /// Runs `op` on the workspace as a long operation of `kind`: at once
    /// in `Mode::Inline`, else at the end of this frame on a worker.
    pub(crate) fn long(&mut self, kind: Kind, op: impl FnOnce(&mut Workspace) + Send + 'static) {
        match self.jobs.mode {
            Mode::Inline => {
                let started = kangal_core::platform::now_ms();
                op(&mut self.session);
                let taken = started.zip(kangal_core::platform::now_ms());
                if let (Kind::Live | Kind::Update, Some((from, to))) = (kind, taken) {
                    self.artisan_canvas.note_update((to - from) / 1000.0);
                }
            }
            Mode::Worker { .. } => {
                self.jobs.view_follows |= kind == Kind::Open;
                self.jobs
                    .queued
                    .push((kind, Box::new(with_whole(kind, op))));
            }
        }
    }

    /// What a person asks for that changes the document or the dialog: the
    /// one door for all of it. On a worker the workspace goes there at the end
    /// of this frame, with what else was asked for in it, in that order; most
    /// comes back in the same frame.
    ///
    /// Decision: the preview it leaves due stays due, or the next value typed
    /// could not stop it. Dragging, hovering and clicks into the view stay on
    /// the window's thread: they are shown in the frame they are made in.
    pub(crate) fn event(
        &mut self,
        kind: Kind,
        name: &str,
        op: impl FnOnce(&mut Workspace) + Send + 'static,
    ) {
        if !self.jobs.on_worker() {
            op(&mut self.session);
            return;
        }
        if !name.is_empty() {
            self.jobs.named = Some(tr(self.session.lang, name).to_owned());
        }
        self.long(kind, move |ws| {
            ws.set_previews_later(true);
            op(ws);
            ws.set_previews_later(false);
        });
    }

    /// Ends the running command: after what this frame asked for before.
    pub(crate) fn cancel_command(&mut self) {
        match self.jobs.queued.is_empty() {
            true => self.session.cancel(),
            false => self.event(Kind::Command, "", |ws| ws.cancel()),
        }
    }

    /// The definition of `feature`: the dialog that made it.
    pub(crate) fn open_feature(&mut self, feature: kangal_core::doc::FeatureId) {
        self.event(Kind::Command, "definition", move |ws| {
            ws.activate(feature);
        });
    }

    /// Makes another open document the active one.
    pub(crate) fn show_other_document(&mut self, id: kangal_core::workspace::DocumentId) {
        self.event(Kind::Command, "", move |ws| {
            ws.activate_document(id);
        });
    }

    /// Runs command `id`: Update and Finish Sketch, which may update many
    /// features, as long operations.
    pub(crate) fn run_command(&mut self, id: &str) {
        if kangal_core::progress::is_long_command(id) {
            let id = id.to_owned();
            self.long(Kind::Update, move |ws| {
                ws.run(&id);
            });
        } else {
            let own = id.to_owned();
            self.event(Kind::Command, id, move |ws| {
                ws.run(&own);
            });
        }
    }

    /// The start of a frame: the previews of its events wait for its end,
    /// when they can be computed on a worker.
    pub(crate) fn hold_previews(&mut self) {
        let later = self.jobs.on_worker();
        self.session.set_previews_later(later);
    }

    /// The end of a frame: the preview its events left due is computed on a
    /// worker. Outside the frame (agents' calls, the worker) previews are
    /// part of the event again.
    pub(crate) fn queue_preview(&mut self, ctx: &egui::Context) {
        self.session.set_previews_later(false);
        if !self.session.preview_due() {
            self.jobs.put_off = None;
            return;
        }
        // What was typed during the last preview is not all taken yet: a new
        // one would only keep the rest of it waiting.
        if self.held_input.waits() {
            self.jobs.put_off = Some(ctx.input(|i| i.time));
            ctx.request_repaint();
            return;
        }
        if let Some(since) = self.jobs.put_off {
            let (now, down) = ctx.input(|i| (i.time, i.pointer.any_down()));
            if down || now - since < REST {
                ctx.request_repaint_after(POLL);
                return;
            }
            self.jobs.put_off = None;
        }
        // What this frame asked for goes first, and may change it.
        let asked = |k: &(Kind, Op)| matches!(k.0, Kind::Value | Kind::Command);
        if self.jobs.queued.iter().any(asked) {
            ctx.request_repaint();
            return;
        }
        let pace = self.jobs.pace;
        self.long(Kind::Preview, move |ws| {
            if let Some(pace) = pace {
                linger(pace);
            }
            ws.finish_preview_unless_cancelled();
        });
    }

    /// Starts what this frame asked for (the end of `root`): the workspace
    /// goes to a worker, and comes back in this frame when it is quick.
    pub(crate) fn start_jobs(&mut self, ctx: &egui::Context) {
        if self.jobs.running.is_some() || self.jobs.queued.is_empty() {
            return;
        }
        let Mode::Worker { wait } = self.jobs.mode else {
            return;
        };
        let ops = std::mem::take(&mut self.jobs.queued);
        let kind = kind_of(&ops);
        if !matches!(kind, Kind::Find | Kind::Value | Kind::Command) {
            self.jobs.open_cancelled = false;
        }
        let progress = Arc::new(match self.jobs.pace {
            Some(pace) => Progress::paced(pace),
            None => Progress::new(),
        });
        if kind == Kind::Find && self.jobs.open_cancelled {
            progress.cancel();
        }
        self.send_away(ctx, ops, progress);
        if self.poll_jobs(ctx, wait) {
            if let Some(r) = &mut self.jobs.running {
                r.still = Some(Still::take(ctx));
            }
            ctx.request_repaint();
        }
    }

    /// The next call of an agent, when it is one that may take long and a
    /// worker is there: it is handled there, with the workspace. `None` when
    /// there is no such call, else whether it still runs.
    pub(crate) fn call_away(&mut self, ctx: &egui::Context) -> Option<bool> {
        let Mode::Worker { wait } = self.jobs.mode else {
            return None;
        };
        if self.jobs.busy() {
            return None;
        }
        let call = self.remote.as_mut()?.take_away()?;
        self.jobs.view_follows |= call.opens();
        let progress = call.progress();
        let pace = self.jobs.pace;
        let op: Op = Box::new(move |ws| {
            if let Some(pace) = pace {
                linger(pace);
            }
            call.run(ws);
        });
        self.send_away(ctx, vec![(Kind::Call, op)], progress);
        if let Some(r) = &mut self.jobs.running {
            r.still = self.jobs.picture.take();
        }
        let runs = self.poll_jobs(ctx, wait);
        ctx.request_repaint();
        Some(runs)
    }

    /// Gives the workspace to a worker that runs `ops`.
    fn send_away(&mut self, ctx: &egui::Context, ops: Vec<(Kind, Op)>, progress: Arc<Progress>) {
        let kind = kind_of(&ops);
        let lang = self.session.lang;
        let title = match kind {
            Kind::Open | Kind::Find | Kind::Fill => "progress_reading",
            Kind::Update => "progress_updating",
            Kind::Check => "progress_checking",
            Kind::Call => "progress_call",
            Kind::Preview | Kind::Live => "progress_preview",
            Kind::Value | Kind::Command => "progress_working",
        };
        // The command that runs says more than what kind of work it is.
        let general = matches!(
            kind,
            Kind::Update | Kind::Check | Kind::Value | Kind::Command
        );
        let command = self.session.active_id().filter(|_| general);
        let name = self.jobs.named.take();
        let name = name.unwrap_or_else(|| tr(lang, command.unwrap_or(title)).to_owned());
        if let Some(remote) = &self.remote {
            remote.work_begins(lang, &name, &progress);
        }
        let now = Instant::now();
        let workspace = std::mem::replace(&mut self.session, Workspace::empty());
        let done = spawn(workspace, ops, progress.clone(), ctx.clone());
        self.jobs.running = Some(Running {
            kind,
            since: now,
            progress,
            lang,
            name,
            heard: Heard::new(now),
            shown: false,
            still: None,
            done,
        });
    }

    /// Takes the workspace back when the operation is done, waiting up to
    /// `wait`. True while it still runs.
    pub(crate) fn poll_jobs(&mut self, ctx: &egui::Context, wait: Duration) -> bool {
        let Some(r) = &self.jobs.running else {
            return false;
        };
        let (back, whole) = match r.done.recv_timeout(wait) {
            Ok(back) => back,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return true,
            // The worker ended without giving it back (it cannot: it
            // catches panics); start again with an empty window.
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                log::error!("a long operation lost the open documents");
                (Workspace::new(), false)
            }
        };
        let r = self.jobs.running.take().expect("running");
        self.session = back;
        if !whole {
            self.session.tell_work_failed();
        }
        if let Some(remote) = &self.remote {
            remote.work_ends();
        }
        self.jobs.unshown_result |= matches!(r.kind, Kind::Command | Kind::Update);
        if matches!(r.kind, Kind::Call | Kind::Fill) {
            // For the next call, which may come before a frame does.
            self.jobs.picture = r.still;
        }
        if matches!(r.kind, Kind::Live | Kind::Update) {
            self.artisan_canvas
                .note_update(r.since.elapsed().as_secs_f64());
        }
        if r.progress.interrupted() && matches!(r.kind, Kind::Open | Kind::Find) {
            self.jobs.open_cancelled = true;
        }
        ctx.request_repaint();
        if std::mem::take(&mut self.jobs.exit_after) {
            self.session.run("exit");
        }
        false
    }

    /// A frame while an operation runs: the progress dialog over the window
    /// as it was. Esc and Cancel stop the operation; closing
    /// the window stops it and then asks about unsaved work (Exit).
    pub(crate) fn busy_frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.jobs.busy_frames += 1;
        if !self.jobs.previewing() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.stop_work();
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.stop_work();
            self.jobs.exit_after = true;
        }
        let quiet = self.jobs.quiet;
        let Some(r) = &mut self.jobs.running else {
            return;
        };
        r.heard.listen(&r.progress, Instant::now());
        let lang = r.lang;
        match &r.still {
            Some(still) => still.show(&ctx),
            None => {
                egui::CentralPanel::default().show(ui, |_| {});
            }
        }
        if matches!(r.kind, Kind::Preview | Kind::Live) {
            let since = r.still.as_ref().map_or(0.0, |s| s.taken);
            if ctx.input(|i| i.time) - since > QUIET {
                preview_note(&ctx, tr(lang, "progress_preview"));
            }
            ctx.request_repaint_after(POLL);
            return;
        }
        if r.kind == Kind::Fill || r.since.elapsed().as_secs_f64() <= quiet {
            ctx.request_repaint_after(POLL);
            return;
        }
        let told = waiting_panel::Told {
            lang,
            name: &r.name,
            progress: &r.progress,
            since: r.since,
            heard: &r.heard,
        };
        let panel = waiting_panel::show(&ctx, &told);
        r.shown |= panel.seen;
        if panel.stop {
            self.stop_work();
        }
        ctx.request_repaint_after(POLL);
    }

    /// Stops what runs. What was typed ahead for its result goes with it.
    pub(crate) fn stop_work(&mut self) {
        self.jobs.cancel();
        self.held_input.forget();
    }
}

/// What `ops` are as one: a value with an OK after it is an OK.
fn kind_of(ops: &[(Kind, Op)]) -> Kind {
    let more = ops.iter().map(|o| o.0).find(|k| *k != Kind::Value);
    more.unwrap_or(Kind::Value)
}

/// How long an opening waits for what has to be computed: what is quick is
/// there when the document is first shown.
const BRIEF: Duration = Duration::from_millis(150);

/// `op` with the geometry it reads: an operation on the active document waits
/// for what is still computed of it, under its own progress and Cancel.
fn with_whole(
    kind: Kind,
    op: impl FnOnce(&mut Workspace) + Send,
) -> impl FnOnce(&mut Workspace) + Send {
    move |ws| {
        if matches!(kind, Kind::Update | Kind::Check) {
            ws.wait_filling(false, None);
        }
        op(ws);
        if matches!(kind, Kind::Open | Kind::Find) {
            ws.wait_filling(true, Some(BRIEF));
        }
    }
}

/// The pause of the tests before a preview: ends with its Cancel, as the
/// long loops of the kernel do.
fn linger(pace: Duration) {
    let step = Duration::from_millis(5);
    let mut left = pace;
    while !left.is_zero() && !kangal_core::progress::cancelled() {
        std::thread::sleep(step.min(left));
        left = left.saturating_sub(step);
    }
}

/// Says at the bottom of the window that a preview is on its way.
fn preview_note(ctx: &egui::Context, text: &str) {
    egui::Area::new(egui::Id::unique("preview_note"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -90.0))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(text);
                });
            });
        });
    ctx.set_cursor_icon(egui::CursorIcon::Progress);
}

/// Runs `ops` on `workspace` on a worker thread with `progress` installed;
/// the workspace comes back through the channel, also after a panic (the
/// operations after it are left out).
#[cfg(not(target_arch = "wasm32"))]
fn spawn(
    workspace: Workspace,
    ops: Vec<(Kind, Op)>,
    progress: Arc<Progress>,
    ctx: egui::Context,
) -> std::sync::mpsc::Receiver<Back> {
    use std::sync::Mutex;
    let (send, done) = std::sync::mpsc::channel();
    // What the worker takes: kept here too, so that a thread that cannot be
    // made leaves them to this one.
    let given = Arc::new(Mutex::new(Some((workspace, ops))));
    let taken = given.clone();
    let back = send.clone();
    let worker_progress = progress.clone();
    let work = move || {
        let Some((workspace, ops)) = taken.lock().ok().and_then(|mut g| g.take()) else {
            return;
        };
        let _installed = kangal_core::progress::install(worker_progress);
        let _ = back.send(run_all(workspace, ops));
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    };
    // The kernel recurses deeply on some inputs: a stack as large as the
    // window thread's is never too much.
    let spawned = std::thread::Builder::new()
        .name("update".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(work);
    if let Err(e) = spawned {
        log::error!("no thread for a long operation, running it here: {e}");
        if let Some((workspace, ops)) = given.lock().ok().and_then(|mut g| g.take()) {
            let _installed = kangal_core::progress::install(progress);
            let _ = send.send(run_all(workspace, ops));
        }
    }
    done
}

/// Runs `ops` in order; a panic leaves out the ones after it, and the
/// workspace is given back as it is.
#[cfg(not(target_arch = "wasm32"))]
fn run_all(mut workspace: Workspace, ops: Vec<(Kind, Op)>) -> Back {
    let mut whole = true;
    for (_, op) in ops {
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| op(&mut workspace)));
        if run.is_err() {
            log::error!("a long operation failed; the operations after it were left out");
            whole = false;
            break;
        }
    }
    (workspace, whole)
}

/// The web build has no threads: never reached (its mode is inline).
#[cfg(target_arch = "wasm32")]
fn spawn(
    mut workspace: Workspace,
    ops: Vec<(Kind, Op)>,
    progress: Arc<Progress>,
    _ctx: egui::Context,
) -> std::sync::mpsc::Receiver<Back> {
    let (send, done) = std::sync::mpsc::channel();
    let _installed = kangal_core::progress::install(progress);
    for (_, op) in ops {
        op(&mut workspace);
    }
    let _ = send.send((workspace, true));
    done
}
