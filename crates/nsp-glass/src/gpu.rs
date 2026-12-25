//! The engine for Direct3D 12 and Metal.

use crate::{Area, MAX_LEVELS, Pane, Placement, Uniforms, areas, blur_steps, room_for, uniforms};
use egui::{PaintCallbackInfo, Shape};
use egui_wgpu::{BackdropCallback, BackdropTrait, CallbackResources, wgpu};

/// Draws panes.
#[derive(Clone, Default)]
pub struct Glass;

impl Glass {
    /// Whether this computer has a graphics card to draw glass with. Without one, each pane
    /// takes longer than the whole rest of the window.
    pub fn supported(state: &egui_wgpu::RenderState) -> Result<(), String> {
        let info = state.adapter.get_info();
        if info.device_type == wgpu::DeviceType::Cpu {
            Err(format!("{} draws without a graphics card", info.name))
        } else {
            Ok(())
        }
    }

    /// The panes as one shape. They look through each other's backs: what is behind them is
    /// read once, before the first one is drawn.
    pub fn shape(&self, panes: Vec<Pane>) -> Shape {
        let Some(rect) = panes.iter().map(|p| p.rect).reduce(egui::Rect::union) else {
            return Shape::Noop;
        };
        Shape::Callback(BackdropCallback::new_paint_callback(
            rect,
            Group { rect, panes },
        ))
    }
}

struct Group {
    rect: egui::Rect,
    panes: Vec<Pane>,
}

impl BackdropTrait for Group {
    fn paint(
        &self,
        info: &PaintCallbackInfo,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::Texture,
        resources: &mut CallbackResources,
    ) {
        if resources
            .get::<Engine>()
            .is_none_or(|e| e.format != frame.format())
        {
            resources.insert(Engine::new(device, frame.format()));
        }
        let Some(engine) = resources.get_mut::<Engine>() else {
            return;
        };
        let at = Placement {
            from: self.rect,
            to: info.viewport,
            pixels_per_point: info.pixels_per_point,
        };
        // While the window is being resized, the frame can still have the old size.
        let window = [
            info.screen_size_px[0].min(frame.width()),
            info.screen_size_px[1].min(frame.height()),
        ];
        let c = info.clip_rect_in_pixels();
        let clip = Area::around(
            [c.left_px as f32, c.top_px as f32],
            [
                (c.left_px + c.width_px) as f32,
                (c.top_px + c.height_px) as f32,
            ],
            window,
        );
        let mut on = Canvas {
            device,
            queue,
            encoder,
        };
        engine.paint(&mut on, frame, &self.panes, &at, clip, window);
    }
}

struct Canvas<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    encoder: &'a mut wgpu::CommandEncoder,
}

/// What a draw needs to know lies in one buffer that is used in turn. A frame never needs so
/// many slots, and the next frame may write over them.
const SLOTS: u32 = 256;
const SLOT: u32 = 256;

struct Engine {
    format: wgpu::TextureFormat,
    blur: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    pane: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    slots: wgpu::Buffer,
    next: u32,
    layers: Option<Layers>,
}

struct Layers {
    room: [u32; 2],
    sharp: wgpu::Texture,
    /// The sharp copy, then each smaller picture.
    views: Vec<wgpu::TextureView>,
    /// For reading each of them, to make the next one.
    from: Vec<wgpu::BindGroup>,
    /// For reading the sharp and the blurred picture together.
    both: wgpu::BindGroup,
}

impl Engine {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let picture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(size_of::<Uniforms>() as u64),
                    },
                    count: None,
                },
                picture(1),
                picture(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipelines = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |name: &str, text: &str, blend| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(name),
                source: wgpu::ShaderSource::Wgsl(text.into()),
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(name),
                layout: Some(&pipelines),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("screen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(name),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let blur = concat!(include_str!("screen.wgsl"), include_str!("blur.wgsl"));
        let pane = concat!(include_str!("screen.wgsl"), include_str!("pane.wgsl"));
        let over = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        Self {
            format,
            blur: pipeline("blur", blur, None),
            shadow: pipeline("shadow", pane, Some(over)),
            // Panes are not blended. The shader mixes with what it reads, which also keeps the
            // alpha of a window that shows the desktop.
            pane: pipeline("pane", pane, None),
            layout,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("glass"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            slots: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glass"),
                size: u64::from(SLOTS * SLOT),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            next: 0,
            layers: None,
        }
    }

    fn make_room(&self, device: &wgpu::Device, room: [u32; 2]) -> Layers {
        let textures: Vec<_> = (0..=MAX_LEVELS)
            .map(|level| {
                let other = if level == 0 {
                    wgpu::TextureUsages::COPY_DST
                } else {
                    wgpu::TextureUsages::RENDER_ATTACHMENT
                };
                device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("glass"),
                    size: wgpu::Extent3d {
                        width: room[0] >> level,
                        height: room[1] >> level,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | other,
                    view_formats: &[],
                })
            })
            .collect();
        let views: Vec<_> = textures
            .iter()
            .map(|t| t.create_view(&Default::default()))
            .collect();
        let group = |a: &wgpu::TextureView, b: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glass"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &self.slots,
                            offset: 0,
                            size: wgpu::BufferSize::new(size_of::<Uniforms>() as u64),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(a),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(b),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };
        Layers {
            room,
            sharp: textures[0].clone(),
            from: views.iter().map(|v| group(v, v)).collect(),
            both: group(&views[0], &views[1]),
            views,
        }
    }

    /// Stores what the next draw needs to know, and returns where.
    fn put(&mut self, queue: &wgpu::Queue, u: &Uniforms) -> u32 {
        let at = self.next * SLOT;
        self.next = (self.next + 1) % SLOTS;
        let bytes: Vec<u8> = u
            .as_flattened()
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        queue.write_buffer(&self.slots, u64::from(at), &bytes);
        at
    }

    fn paint(
        &mut self,
        on: &mut Canvas<'_>,
        frame: &wgpu::Texture,
        panes: &[Pane],
        at: &Placement,
        clip: Area,
        window: [u32; 2],
    ) {
        let (inner, outer, blur) = areas(panes, at, window);
        if inner.is_empty() || clip.is_empty() {
            return;
        }
        let room = room_for(window);
        let layers = match self.layers.take() {
            Some(l) if l.room == room => l,
            _ => self.make_room(on.device, room),
        };

        let corner = wgpu::Origin3d {
            x: outer.x,
            y: outer.y,
            z: 0,
        };
        let part = |texture| wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: corner,
            aspect: wgpu::TextureAspect::All,
        };
        on.encoder.copy_texture_to_texture(
            part(frame),
            part(&layers.sharp),
            wgpu::Extent3d {
                width: outer.w,
                height: outer.h,
                depth_or_array_layers: 1,
            },
        );

        let (levels, spacing) = blur_steps(blur);
        for i in 1..=levels {
            self.smooth(on, &layers, i - 1, i, outer, spacing);
        }
        for i in (1..levels).rev() {
            self.smooth(on, &layers, i + 1, i, outer, spacing);
        }

        let draws: Vec<_> = panes
            .iter()
            .filter_map(|p| {
                // Only what this pane changes, inside of what egui allows.
                let part = areas(std::slice::from_ref(p), at, window).0.within(clip);
                let u = uniforms(p, at, window, room);
                (!part.is_empty()).then(|| (part, self.put(on.queue, &u)))
            })
            .collect();
        let view = frame.create_view(&Default::default());
        let mut pass = pass(on.encoder, &view, wgpu::LoadOp::Load);
        for pipeline in [&self.shadow, &self.pane] {
            pass.set_pipeline(pipeline);
            for (part, slot) in &draws {
                pass.set_bind_group(0, &layers.both, &[*slot]);
                pass.set_scissor_rect(part.x, part.y, part.w, part.h);
                pass.draw(0..3, 0..1);
            }
        }
        drop(pass);
        self.layers = Some(layers);
    }

    /// Draws one picture into the next smaller or larger one.
    fn smooth(
        &mut self,
        on: &mut Canvas<'_>,
        layers: &Layers,
        from: usize,
        to: usize,
        area: Area,
        spacing: f32,
    ) {
        let slot = self.put(on.queue, &smoothing(layers.room, from, to, area, spacing));
        let part = area.halved(to);
        // Going up, the picture still holds what going down left there. It is only replaced.
        let mut pass = pass(on.encoder, &layers.views[to], wgpu::LoadOp::Load);
        pass.set_pipeline(&self.blur);
        pass.set_bind_group(0, &layers.from[from], &[slot]);
        pass.set_scissor_rect(part.x, part.y, part.w, part.h);
        pass.draw(0..3, 0..1);
    }
}

/// What the shader for blurring needs to know.
fn smoothing(room: [u32; 2], from: usize, to: usize, area: Area, spacing: f32) -> Uniforms {
    let up = from > to;
    let size = |level: usize| room.map(|v| (v >> level) as f32);
    let (source, target) = (size(from), size(to));
    let read = area.halved(from);
    let step = if up { 0.5 } else { 1.0 } * spacing;
    let mut u = Uniforms::default();
    u[0] = [
        1.0 / target[0],
        1.0 / target[1],
        step / source[0],
        step / source[1],
    ];
    // Between the middles of the outermost pixels, so nothing old gets in from outside.
    u[1] = [
        (read.x as f32 + 0.5) / source[0],
        (read.y as f32 + 0.5) / source[1],
        ((read.x + read.w) as f32 - 0.5) / source[0],
        ((read.y + read.h) as f32 - 0.5) / source[1],
    ];
    u[2][0] = f32::from(u8::from(up));
    u
}

fn pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("glass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::LOOK;
    use egui::{Rect, pos2, vec2};

    const SIZE: u32 = 256;

    /// Paints one pane over black and white stripes and returns the picture, or nothing where
    /// nothing can draw.
    fn picture(alpha: u8) -> Option<Vec<[u8; 4]>> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).ok()?;
        let extent = wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        };
        let frame = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let stripes: Vec<u8> = (0..SIZE * SIZE)
            .flat_map(|i| {
                let v = if ((i % SIZE) / 4).is_multiple_of(2) {
                    0
                } else {
                    alpha
                };
                [v, v, v, alpha]
            })
            .collect();
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(SIZE * 4),
            rows_per_image: None,
        };
        queue.write_texture(frame.as_image_copy(), &stripes, layout, extent);

        let rect = Rect::from_min_size(pos2(64.0, 64.0), vec2(128.0, 128.0));
        let group = Group {
            rect,
            panes: vec![Pane {
                rect,
                radius: 16.0,
                look: LOOK,
                opacity: 1.0,
                lamp: pos2(0.0, 0.0),
            }],
        };
        let info = PaintCallbackInfo {
            viewport: rect,
            clip_rect: Rect::from_min_size(pos2(0.0, 0.0), vec2(256.0, 256.0)),
            pixels_per_point: 1.0,
            screen_size_px: [SIZE, SIZE],
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut resources = CallbackResources::default();
        group.paint(&info, &device, &queue, &mut encoder, &frame, &mut resources);
        let out = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(SIZE * SIZE * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let to = wgpu::TexelCopyBufferInfo {
            buffer: &out,
            layout,
        };
        encoder.copy_texture_to_buffer(frame.as_image_copy(), to, extent);
        queue.submit([encoder.finish()]);
        out.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let bytes = out.slice(..).get_mapped_range().unwrap();
        Some(bytes.as_chunks::<4>().0.to_vec())
    }

    fn at(p: &[[u8; 4]], x: u32, y: u32) -> [u8; 4] {
        p[(y * SIZE + x) as usize]
    }

    #[test]
    fn blurs_inside_and_leaves_the_rest_alone() {
        let Some(p) = picture(255) else {
            eprintln!("nothing here can draw");
            return;
        };
        let row = |y: u32, xs: std::ops::Range<u32>| {
            let v: Vec<u8> = xs.map(|x| at(&p, x, y)[0]).collect();
            v.iter().max().unwrap() - v.iter().min().unwrap()
        };
        // The stripes are gone in the middle, and as sharp as before far outside.
        assert!(row(128, 110..146) < 24, "{}", row(128, 110..146));
        assert_eq!(row(8, 0..256), 255);
        // The shadow falls downwards.
        assert!(at(&p, 129, 196)[0] <= at(&p, 129, 60)[0]);
        assert!(p.iter().all(|c| c[3] == 255));
    }

    /// A window that shows the desktop stays that way under glass, and never gets a colour
    /// brighter than its alpha.
    #[test]
    fn keeps_the_window_see_through() {
        let Some(p) = picture(128) else {
            return;
        };
        assert_eq!(at(&p, 8, 8)[3], 128);
        let middle = at(&p, 128, 128)[3];
        assert!((160..=235).contains(&middle), "{middle}");
        assert!(p.iter().all(|c| c[0] <= c[3].saturating_add(1)));
    }
}
