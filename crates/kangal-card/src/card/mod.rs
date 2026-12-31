// SPDX-License-Identifier: AGPL-3.0-or-later
//! The graphics card as something that computes: a device and a queue of its
//! own, apart from those of the window, and what went wrong with them.
//! Design: `docs/design/card.md`, "The card".

mod kernels;

pub use kernels::{state, End, Kernel, Params, RUN, STATE};

use kangal_linsolve::place::Declined;
use std::collections::HashMap;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

/// Of the memory the system lets this program have on the card; the rest is
/// for the window.
const SHARE: u8 = 80;
/// A piece of work takes some milliseconds; after so long the card hangs.
const HANGS: Duration = Duration::from_secs(20);

pub struct Card {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub name: String,
    /// A card with memory of its own, not a built-in one.
    pub own: bool,
    /// Something failed outside of a question for memory.
    lost: Arc<Mutex<Option<String>>>,
    kernels: Mutex<HashMap<Kernel, wgpu::ComputePipeline>>,
}

/// What wgpu gives as futures is there at once, or as soon as the thread that
/// waits comes back: only a browser has more to do in between.
fn wait<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(out) = future.as_mut().poll(&mut context) {
            return out;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Best first: a card of its own, then a built-in one. `None`: it is no card.
fn rank(info: &wgpu::AdapterInfo) -> Option<u8> {
    match info.device_type {
        wgpu::DeviceType::DiscreteGpu => Some(0),
        wgpu::DeviceType::IntegratedGpu => Some(1),
        wgpu::DeviceType::VirtualGpu => Some(2),
        wgpu::DeviceType::Other => Some(3),
        wgpu::DeviceType::Cpu => None,
    }
}

impl Card {
    /// Opens the best card there is. The interface of the platform is asked
    /// alone first: every other one loads drivers of its own, which takes
    /// seconds on a computer that is busy.
    pub fn open() -> Option<Card> {
        let own = wgpu::Backends::DX12 | wgpu::Backends::METAL;
        match wgpu::Backends::from_env() {
            Some(chosen) => Card::through(chosen),
            None => Card::through(own).or_else(|| Card::through(wgpu::Backends::VULKAN)),
        }
    }

    fn through(backends: wgpu::Backends) -> Option<Card> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds {
                for_resource_creation: Some(SHARE),
                for_device_loss: None,
            },
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapters = wait(instance.enumerate_adapters(backends));
        let mut ranked: Vec<_> = (adapters.into_iter())
            .filter_map(|a| Some((rank(&a.get_info())?, a)))
            .collect();
        ranked.sort_by_key(|(rank, _)| *rank);
        ranked.into_iter().find_map(|(_, a)| Card::on(&a))
    }

    fn on(adapter: &wgpu::Adapter) -> Option<Card> {
        let computes = wgpu::DownlevelFlags::COMPUTE_SHADERS;
        if !(adapter.get_downlevel_capabilities().flags).contains(computes) {
            return None;
        }
        // The usual limits, which every card has: matrices come in pieces.
        let (device, queue) = wait(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("solver"),
            ..Default::default()
        }))
        .ok()?;
        let lost = Arc::new(Mutex::new(None));
        let tell = |lost: &Arc<Mutex<Option<String>>>, what: String| {
            let mut lost = lost.lock().unwrap_or_else(PoisonError::into_inner);
            lost.get_or_insert(what);
        };
        let one = lost.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| tell(&one, e.to_string())));
        let one = lost.clone();
        device.set_device_lost_callback(move |_, what| tell(&one, what));
        let info = adapter.get_info();
        Some(Card {
            device,
            queue,
            name: info.name,
            own: info.device_type == wgpu::DeviceType::DiscreteGpu,
            lost,
            kernels: Mutex::default(),
        })
    }

    /// Nothing went wrong so far.
    pub fn check(&self) -> Result<(), Declined> {
        let lost = self.lost.lock().unwrap_or_else(PoisonError::into_inner);
        match *lost {
            Some(_) => Err(Declined::Lost),
            None => Ok(()),
        }
    }

    /// Notes that the card does not answer, so that the next system opens it
    /// anew.
    fn gone(&self, why: &str) -> Declined {
        let mut lost = self.lost.lock().unwrap_or_else(PoisonError::into_inner);
        lost.get_or_insert_with(|| why.to_owned());
        Declined::Lost
    }

    /// What went wrong, for a test.
    #[cfg(test)]
    pub fn trouble(&self) -> Option<String> {
        self.lost.lock().unwrap().clone()
    }

    pub fn pipeline(&self, kernel: Kernel) -> wgpu::ComputePipeline {
        let mut kernels = self.kernels.lock().unwrap_or_else(PoisonError::into_inner);
        let make = || {
            let source = wgpu::ShaderSource::Wgsl(kernel.source().into());
            let module = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("solver"),
                    source,
                });
            (self.device).create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("solver"),
                layout: None,
                module: &module,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    zero_initialize_workgroup_memory: false,
                    ..Default::default()
                },
                cache: None,
            })
        };
        kernels.entry(kernel).or_insert_with(make).clone()
    }

    /// Does one buffer hold so many numbers of four bytes?
    pub fn holds(&self, count: usize) -> bool {
        let limits = self.device.limits();
        let most = (limits.max_buffer_size).min(limits.max_storage_buffer_binding_size);
        4 * count as u64 <= most
    }

    /// A buffer of `count` numbers of four bytes. One the card has no room for
    /// is there all the same and good for nothing; [`Card::with_memory`] says
    /// so. Never mapped as it is made: the memory of such a one is not there,
    /// and wgpu panics.
    fn buffer(&self, count: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("solver"),
            // Whole groups of four, never nothing.
            size: 16 * count.div_ceil(4).max(1) as u64,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// An empty buffer of `count` numbers of four bytes.
    pub fn empty(&self, count: usize) -> wgpu::Buffer {
        let usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        self.buffer(count, usage)
    }

    pub fn filled<T: bytemuck::NoUninit>(&self, values: &[T]) -> wgpu::Buffer {
        let buffer = self.empty(values.len());
        self.queue
            .write_buffer(&buffer, 0, bytemuck::cast_slice(values));
        buffer
    }

    pub fn uniform(&self, params: &Params) -> wgpu::Buffer {
        let bytes = bytemuck::bytes_of(params);
        let buffer = self.buffer(bytes.len() / 4, wgpu::BufferUsages::UNIFORM);
        self.queue.write_buffer(&buffer, 0, bytes);
        buffer
    }

    /// Runs `make`; `Err` when the card has too little memory for it, of
    /// which it takes `bytes`.
    pub fn with_memory<T>(&self, bytes: usize, make: impl FnOnce() -> T) -> Result<T, Declined> {
        // What is done with a buffer that could not be made is wrong as well:
        // that follows from the memory and is no loss of the card.
        let wrong = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let memory = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let made = make();
        let memory = wait(memory.pop());
        let wrong = wait(wrong.pop());
        if memory.is_some() {
            // One of them may be what could not be made.
            let mut kernels = self.kernels.lock().unwrap_or_else(PoisonError::into_inner);
            kernels.clear();
            return Err(Declined::Memory(bytes));
        }
        if let Some(wrong) = wrong {
            return Err(self.gone(&wrong.to_string()));
        }
        self.check().map(|()| made)
    }

    /// Asks for `bytes` and gives them back. It ends with the first part that
    /// is refused: the window and other programs want memory in the meantime.
    pub fn has_room(&self, bytes: usize) -> Result<(), Declined> {
        const PART: usize = 128 << 20;
        let mut parts = (0..bytes.div_ceil(PART)).map(|k| (bytes - k * PART).min(PART));
        let mut all = Vec::new();
        let asked: Result<(), Declined> = parts.try_for_each(|part| {
            let made = self.with_memory(bytes, || self.empty(part.div_ceil(4)))?;
            all.push(made);
            Ok(())
        });
        all.iter().for_each(wgpu::Buffer::destroy);
        let settled = self.settle(None);
        asked.and(settled)
    }

    /// Waits for a submission, or for all.
    pub fn settle(&self, submission: Option<wgpu::SubmissionIndex>) -> Result<(), Declined> {
        let wait = wgpu::PollType::Wait {
            submission_index: submission,
            timeout: Some(HANGS),
        };
        // wgpu panics here, and only here, when the driver was started anew
        // under it. That is a card that is gone, not the end of the program.
        match catch_unwind(AssertUnwindSafe(|| self.device.poll(wait))) {
            Ok(Ok(_)) => self.check(),
            Ok(Err(why)) => Err(self.gone(&why.to_string())),
            Err(_) => Err(self.gone("the driver gave up")),
        }
    }

    /// The first `count` numbers of `buffer`.
    pub fn read(&self, buffer: &wgpu::Buffer, count: usize) -> Result<Vec<f32>, Declined> {
        let size = 4 * count as u64;
        let shown = self.with_memory(4 * count, || {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("solver, read"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        })?;
        let mut commands = self.device.create_command_encoder(&Default::default());
        commands.copy_buffer_to_buffer(buffer, 0, &shown, 0, size);
        let index = self.queue.submit([commands.finish()]);
        shown.map_async(wgpu::MapMode::Read, .., |_| {});
        self.settle(Some(index))?;
        let view = shown
            .get_mapped_range(..)
            .map_err(|e| self.gone(&e.to_string()))?;
        Ok(bytemuck::cast_slice(&view).to_vec())
    }
}
