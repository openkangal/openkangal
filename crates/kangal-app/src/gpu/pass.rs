// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawing one picture of the 3D view into its target and putting it into
//! egui's frame (docs/design/renderer.md).

use super::pipelines::Pipelines;
use super::runs::Part;
use super::*;
use eframe::egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor};

impl Slot {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Slot {
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kangal_uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("kangal_uniform_group"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        Slot {
            uniforms,
            uniform_group,
            target: None,
            lines: None,
            line_count: 0,
        }
    }

    /// Uploads this frame's lines, reusing the buffer while they fit.
    fn write_lines(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, lines: &[LineVertex]) {
        // Symbols and sketches: past the limit of the device the rest is left out.
        let most = whole_shapes(
            device.limits().max_buffer_size,
            std::mem::size_of::<LineVertex>(),
        );
        let lines = &lines[..lines.len().min(most)];
        self.line_count = lines.len() as u32;
        if lines.is_empty() {
            return;
        }
        upload::write_lines(device, queue, &mut self.lines, lines);
    }

    /// Makes the target of `size` with `samples` ready.
    fn aim(
        &mut self,
        device: &wgpu::Device,
        blit: (&wgpu::BindGroupLayout, &wgpu::Sampler),
        size: [u32; 2],
        (samples, cut): (u32, bool),
    ) {
        let fits = |t: &Target| t.size == size && t.msaa.is_some() == (samples > 1) && t.cut == cut;
        if self.target.as_ref().is_some_and(fits) {
            return;
        }
        let extent = wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        };
        let texture = |label, format, samples, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: extent,
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let attach = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let msaa = (samples > 1).then(|| texture("kangal_msaa", COLOR_FORMAT, samples, attach));
        let depth = texture("kangal_depth", depth_format(cut), samples, attach);
        let resolve = texture(
            "kangal_resolve",
            COLOR_FORMAT,
            1,
            attach | wgpu::TextureUsages::TEXTURE_BINDING | READ_BACK,
        );
        let blit_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("kangal_blit_group"),
            layout: blit.0,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&resolve),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(blit.1),
                },
            ],
        });
        self.target = Some(Target {
            size,
            msaa,
            depth,
            cut,
            blit_group,
            resolve,
        });
    }
}

impl Resources {
    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame) {
        let to = (device, queue);
        self.faces.update(to, &frame.faces, "kangal_faces");
        self.sheets.update(to, &frame.sheets, "kangal_sheets");
        self.edges.update(to, &frame.edges, "kangal_edges");
        self.curves.update(to, &frame.curves, "kangal_curves");
        self.preview.update(to, &frame.preview, "kangal_preview");
        self.clear.update(to, &frame.clear, "kangal_clear");
        self.preview_edges
            .update(to, &frame.preview_edges, "kangal_preview_edges");
        self.points.update(to, &frame.points, "kangal_points");
        self.outline.update(to, &frame.outline, "kangal_outline");
        self.fills.update(to, &frame.fills.vertices, "kangal_fills");
        self.contours.update(to, &frame.contours, "kangal_contours");
    }

    /// Makes and fills all that `frame` is drawn with.
    fn make_ready(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame) {
        let samples = if frame.rough { 1 } else { SAMPLES };
        let cut = frame.layers.cut;
        if self.pipelines.samples != samples || self.pipelines.cut.is_some() != cut {
            let (module, layout) = (&self.module, &self.scene_layout);
            self.pipelines = Pipelines::new(device, module, layout, samples, cut);
        }
        while self.slots.len() <= frame.slot {
            self.slots.push(Slot::new(device, &self.uniform_layout));
        }
        self.upload(device, queue, frame);
        let slot = &mut self.slots[frame.slot];
        queue.write_buffer(&slot.uniforms, 0, bytemuck::bytes_of(&frame.uniforms));
        slot.write_lines(device, queue, &frame.lines);
        // A view larger than the device allows (a very large or very dense
        // screen) is drawn smaller and stretched by the composite.
        let size = clamp_size(frame.size, self.max_size);
        slot.aim(
            device,
            (&self.blit_layout, &self.sampler),
            size,
            (samples, cut),
        );
    }

    /// Lets go of everything a frame made: some of it was refused, and the
    /// rest only takes room. The next frame begins anew.
    fn let_go(&mut self) {
        self.slots.clear();
        self.faces = Cached::default();
        self.sheets = Cached::default();
        self.edges = Cached::default();
        self.curves = Cached::default();
        self.preview = Cached::default();
        self.clear = Cached::default();
        self.preview_edges = Cached::default();
        self.points = Cached::default();
        self.outline = Cached::default();
        self.fills = Cached::default();
        self.contours = Cached::default();
        // No number of samples: the pipelines are made again.
        self.pipelines.samples = 0;
    }

    /// The scene of `frame`, in the order things cover each other.
    fn draw(&self, pass: &mut wgpu::RenderPass, frame: &Frame, slot: &Slot) {
        let p: &Pipelines = &self.pipelines;
        let layers = frame.layers;
        fn list<T>(pass: &mut wgpu::RenderPass, pipeline: &wgpu::RenderPipeline, of: Part<T>) {
            for (buffer, runs) in of.buffers() {
                pass.set_pipeline(pipeline);
                pass.set_vertex_buffer(0, buffer.slice(..));
                for run in runs {
                    pass.draw(run, 0..1);
                }
            }
        }
        // Strips: four corners for each instance of `per` vertices.
        fn strips(
            pass: &mut wgpu::RenderPass,
            pipeline: &wgpu::RenderPipeline,
            of: Part<LineVertex>,
            per: u32,
        ) {
            for (buffer, runs) in of.buffers() {
                pass.set_pipeline(pipeline);
                pass.set_vertex_buffer(0, buffer.slice(..));
                for run in runs {
                    pass.draw(0..4, run.start / per..run.end / per);
                }
            }
        }
        let wide = frame.uniforms.screen[2] > 1.0;
        let edges = |pass: &mut wgpu::RenderPass, of: Part<LineVertex>, hidden: bool| match (
            wide, hidden,
        ) {
            (false, false) => list(pass, &p.edges, of),
            (false, true) => list(pass, &p.hidden_edges, of),
            (true, false) => strips(pass, &p.wide_edges, of, 2),
            (true, true) => strips(pass, &p.wide_hidden_edges, of, 2),
        };

        let runs = frame.runs.as_ref();
        let model = self.faces.only(runs.map(|r| &r.faces));
        let model_edges = self.edges.only(runs.map(|r| &r.edges));
        let curves = self.curves.only(runs.map(|r| &r.curves));

        if layers.faces {
            let (faces, sheets) = match (layers.hiding, layers.cut) {
                (false, false) => (&p.faces, &p.sheets),
                // An open cut shows the inside of the faces.
                (false, true) if !layers.caps => (&p.sheets_cut, &p.sheets_cut),
                (false, true) => (&p.faces_cut, &p.sheets_cut),
                (true, false) => (&p.hiding, &p.hiding),
                (true, true) => (&p.hiding_cut, &p.hiding_cut),
            };
            list(pass, faces, model);
            list(pass, sheets, self.sheets.only(runs.map(|r| &r.sheets)));
            if layers.cut && layers.caps {
                self.draw_fills(pass, frame, false);
            }
        }
        if layers.hidden_edges {
            edges(pass, model_edges, true);
            edges(pass, self.contours.all(), true);
            edges(pass, curves, true);
        }
        // Wires are drawn in every style: they have no faces to show them.
        edges(pass, curves, false);
        if layers.edges {
            edges(pass, model_edges, false);
            edges(pass, self.contours.all(), false);
        }
        if layers.cut {
            list(pass, &p.outline, self.outline.all());
        }
        let points = self.points.only(runs.map(|r| &r.points));
        strips(pass, &p.points, points, 1);
        // A body preview draws its edges with the model's, under its faces.
        if layers.edges && !frame.preview_through {
            list(pass, &p.edges, self.preview_edges.all());
        }
        if let (true, Some(buffer)) = (slot.line_count > 0, &slot.lines) {
            pass.set_pipeline(&p.lines);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..slot.line_count, 0..1);
        }
        // Transparent faces of the model, over everything opaque.
        if layers.faces {
            let clear = if layers.cut { &p.clear_cut } else { &p.preview };
            list(pass, clear, self.clear.only(runs.map(|r| &r.clear)));
        }
        // A section cuts the preview as it cuts the model. A body preview
        // shows its filled cut: what is nearest first, so that the far
        // faces lie over each other nowhere.
        if layers.cut && layers.caps && !frame.preview_through {
            list(pass, &p.hiding_cut, self.preview.all());
            self.draw_fills(pass, frame, true);
        }
        let preview = match (frame.preview_through, layers.cut) {
            (true, false) => &p.preview_through,
            (true, true) => &p.preview_through_cut,
            (false, false) => &p.preview,
            (false, true) => &p.clear_cut,
        };
        list(pass, preview, self.preview.all());
        // A tool seen through the model draws its edges on top.
        if layers.edges && frame.preview_through {
            list(pass, &p.lines_through, self.preview_edges.all());
        }
    }
}

/// The paint callback of the 3D view.
pub struct ViewCallback(pub Arc<Frame>);

impl CallbackTrait for ViewCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(res) = resources.get_mut::<Resources>() else {
            return Vec::new();
        };
        let frame = &self.0;
        if frame.size[0] == 0 || frame.size[1] == 0 {
            return Vec::new();
        }
        // Decision: nothing is drawn with what the card refused. The frame stays
        // empty; the next one has less in it, or the painter draws it.
        let health = res.health.clone();
        if !upload::all_made(device, &health, || res.make_ready(device, queue, frame)) {
            res.let_go();
            return Vec::new();
        }

        let slot = &res.slots[frame.slot];
        let target = slot.target.as_ref().expect("the target was just made");
        let (view, resolve_target, store) = match &target.msaa {
            Some(msaa) => (msaa, Some(&target.resolve), wgpu::StoreOp::Discard),
            None => (&target.resolve, None, wgpu::StoreOp::Store),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("kangal_scene_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: target.cut.then_some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(super::fill::FREE),
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &slot.uniform_group, &[]);
        res.draw(&mut pass, frame, slot);
        Vec::new()
    }

    fn paint(
        &self,
        _info: eframe::egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        let Some(res) = resources.get::<Resources>() else {
            return;
        };
        let slot = res.slots.get(self.0.slot);
        let Some(target) = slot.and_then(|s| s.target.as_ref()) else {
            return;
        };
        pass.set_pipeline(&res.blit_pipeline);
        pass.set_bind_group(0, &target.blit_group, &[]);
        pass.draw(0..4, 0..1);
    }
}
