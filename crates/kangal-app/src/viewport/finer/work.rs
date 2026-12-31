// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes for drawing made beside the window (docs/design/view-display.md
//! §7, "Smooth by itself"): one batch at a time, the bodies of it beside
//! each other on the threads that are free. A batch nobody wants any more
//! is stopped. Where there are no threads (the web), one mesh a frame.

use super::{Fineness, Of, HEAVY};
use kangal_core::kernel::bvh::PickIndex;
use kangal_core::kernel::geom::Mesh;
#[cfg(not(target_arch = "wasm32"))]
use kangal_core::kernel::interrupt;
use kangal_core::kernel::shading::{crease_normals, shading_normals};
use kangal_core::view_settings::Drawn;
use kangal_core::DVec3;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

/// A mesh to be made.
#[derive(Clone)]
pub(super) struct Job {
    pub key: usize,
    pub of: Of,
    pub how: Fineness,
    /// About how many triangles it may have.
    pub most: usize,
}

/// What came of a job.
pub(super) struct Done {
    pub key: usize,
    pub how: Fineness,
    pub made: What,
}

pub(super) enum What {
    /// The own mesh of the body is as fine.
    Own,
    /// There is no other mesh of it (a texture).
    None,
    Mesh(Arc<Finer>),
}

/// A mesh to draw a body with, in the place the body was made in.
pub(in crate::viewport) struct Finer {
    pub mesh: Mesh,
    /// The normals it is lit with.
    pub normals: Arc<Vec<[DVec3; 3]>>,
    /// What the cursor is on, found in what is drawn.
    pub index: PickIndex,
    /// How far it stands off the exact shape, mm.
    pub sag: f64,
    /// About how many triangles it was allowed.
    pub most: usize,
}

/// The stack of the thread: a free-form face is cut in halves many times.
#[cfg(not(target_arch = "wasm32"))]
const STACK: usize = 64 * 1024 * 1024;

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
struct Batch {
    /// The jobs not back yet.
    open: Vec<(usize, Fineness)>,
    from: Receiver<Done>,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
pub(super) struct Work {
    batch: Option<Batch>,
}

impl Drop for Work {
    fn drop(&mut self) {
        self.stop();
    }
}

fn make(job: &Job) -> Done {
    let drawn = match job.of.drawn(job.how, job.most) {
        // A heavy one is lit here too, and not on the thread of the window.
        Some(Drawn::Own) if job.of.triangles() > HEAVY => {
            Some(Drawn::Made(job.of.mesh().into_owned(), 0.0))
        }
        other => other,
    };
    let what = match drawn {
        None => What::None,
        Some(Drawn::Own) => What::Own,
        Some(Drawn::Made(mesh, sag)) => {
            let of_a_file = matches!(&job.of, Of::Shape(s) if s.is_mesh());
            let normals = Arc::new(if of_a_file {
                let tris: Vec<[DVec3; 3]> = mesh.tris.iter().map(|t| t.p).collect();
                crease_normals(&tris)
            } else {
                shading_normals(job.of.solid(), &mesh)
            });
            let index = PickIndex::new(&mesh, &[]);
            What::Mesh(Arc::new(Finer {
                mesh,
                normals,
                index,
                sag,
                most: job.most,
            }))
        }
    };
    Done {
        key: job.key,
        how: job.how,
        made: what,
    }
}

impl Work {
    pub fn busy(&self) -> bool {
        self.batch.is_some()
    }

    /// Whether what is wanted most is being made. What was back before is
    /// not made again.
    pub fn serves(&self, wanted: &[Job]) -> bool {
        let Some(batch) = &self.batch else {
            return false;
        };
        let first = wanted.first().map(|j| (j.key, j.how));
        batch.open.is_empty() || first.is_some_and(|f| batch.open.contains(&f))
    }

    /// The batch ends as soon as it notices.
    pub fn stop(&mut self) {
        if let Some(b) = &self.batch {
            b.stop.store(true, Ordering::Relaxed);
        }
    }

    /// What is back by now. Jobs that were stopped, or failed, end with
    /// their batch; `lost` are those of a batch nobody stopped.
    pub fn take(&mut self) -> (Vec<Done>, Vec<(usize, Fineness)>) {
        let mut done = Vec::new();
        let Some(batch) = &mut self.batch else {
            return (done, Vec::new());
        };
        loop {
            match batch.from.try_recv() {
                Ok(d) => {
                    batch.open.retain(|(key, _)| *key != d.key);
                    done.push(d);
                }
                Err(TryRecvError::Empty) => return (done, Vec::new()),
                Err(TryRecvError::Disconnected) => break,
            }
        }
        let stopped = batch.stop.load(Ordering::Relaxed);
        let lost = match stopped {
            true => Vec::new(),
            false => std::mem::take(&mut batch.open),
        };
        self.batch = None;
        (done, lost)
    }

    /// Makes `jobs` on this thread, now.
    pub fn at_once(jobs: &[Job]) -> Vec<Done> {
        jobs.iter().map(make).collect()
    }

    /// Makes `jobs`, the first first, beside the window, and calls for a
    /// frame whenever one is there.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn start(&mut self, jobs: Vec<Job>, ctx: &eframe::egui::Context) {
        let (to, from) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let open = jobs.iter().map(|j| (j.key, j.how)).collect();
        let (asked, ctx) = (stop.clone(), ctx.clone());
        let run = move || {
            let check: interrupt::Check = Arc::new(move || asked.load(Ordering::Relaxed));
            let to = std::sync::Mutex::new(to);
            let order: Vec<usize> = (0..jobs.len()).collect();
            // Stopped: what is not back is wanted no more.
            let _ = interrupt::run(Some(check), || {
                kangal_core::kernel::parallel::map_in_order(&order, |k| {
                    if interrupt::stopped() {
                        return;
                    }
                    let done = make(&jobs[k]);
                    if let Ok(to) = to.lock() {
                        let _ = to.send(done);
                    }
                    ctx.request_repaint();
                })
            });
            // The end of the batch is news too.
            drop(to);
            ctx.request_repaint();
        };
        let thread = std::thread::Builder::new()
            .name("smooth view".into())
            .stack_size(STACK);
        if thread.spawn(run).is_ok() {
            self.batch = Some(Batch { open, from, stop });
        }
    }
}
