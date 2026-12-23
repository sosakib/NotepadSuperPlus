//! TEMPORARY: draws ten layers with simple shaders to see what is slow on Windows.
use eframe::egui_wgpu::{CallbackResources, CallbackTrait, RenderState};
use eframe::{egui, wgpu};

const CODE: &str = "
struct V { @builtin(position) at: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) color: vec4<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    var v: V;
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    v.at = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    v.uv = p * 0.001;
    v.color = vec4<f32>(0.0, 0.0, 0.0, 0.02);
    return v;
}
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@fragment fn plain(v: V) -> @location(0) vec4<f32> { return v.color; }
@fragment fn sampled(v: V) -> @location(0) vec4<f32> { return v.color * textureSample(tex, samp, v.uv); }
@fragment fn level(v: V) -> @location(0) vec4<f32> { return v.color * textureSampleLevel(tex, samp, v.uv, 0.0); }
@fragment fn loaded(v: V) -> @location(0) vec4<f32> { return v.color * textureLoad(tex, vec2<i32>(v.uv), 0); }
";

struct Kept(wgpu::RenderPipeline, Option<wgpu::BindGroup>);

pub struct Layers;

impl CallbackTrait for Layers {
    fn paint(
        &self,
        _: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        kept: &CallbackResources,
    ) {
        let Some(Kept(pipeline, group)) = kept.get::<Kept>() else {
            return;
        };
        pass.set_pipeline(pipeline);
        if let Some(g) = group {
            pass.set_bind_group(0, g, &[]);
        }
        for _ in 0..10 {
            pass.draw(0..3, 0..1);
        }
    }
}

pub fn prepare(state: &RenderState) {
    let Some(entry) = ["plain", "sampled", "level", "loaded"]
        .into_iter()
        .find(|e| crate::probe(e))
    else {
        return;
    };
    let d = &state.device;
    let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(CODE.into()),
    });
    let blend = (!crate::probe("opaque")).then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
    let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: state.target_format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    let texture = d.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 64,
            height: 64,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let sampler = d.create_sampler(&Default::default());
    let mut entries = vec![wgpu::BindGroupEntry {
        binding: 0,
        resource: wgpu::BindingResource::TextureView(&view),
    }];
    if entry != "loaded" {
        entries.push(wgpu::BindGroupEntry {
            binding: 1,
            resource: wgpu::BindingResource::Sampler(&sampler),
        });
    }
    let group = (entry != "plain").then(|| {
        d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        })
    });
    state
        .renderer
        .write()
        .callback_resources
        .insert(Kept(pipeline, group));
}
