use std::collections::HashMap;

use eframe::egui_wgpu::{self, wgpu};

use crate::env::EnvState;

const BLOOM_TBL: [[u8; 12]; 44] = [
    [1, 0xFF, 0x40, 0x80, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [0, 0x28, 0x46, 0x87, 0xCF, 0xB1, 0x38, 0xD2, 0xFF, 0xFF, 0xFF, 0x60],
    [0, 0x2D, 0x46, 0x73, 0xCF, 0xB1, 0x38, 0xD2, 0xFF, 0xFF, 0xFF, 0x60], [0, 0x00, 0x40, 0x30, 0x60, 0xBA, 0xEC, 0xFF, 0xFF, 0xFF, 0xFF, 0x00],
    [1, 0x40, 0x50, 0x40, 0x86, 0x83, 0x96, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [1, 0x64, 0x50, 0x50, 0xFF, 0xD7, 0x96, 0xFF, 0xFF, 0xFF, 0xFF, 0x00],
    [1, 0xA0, 0x30, 0xC8, 0x81, 0x77, 0x6F, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [1, 0x64, 0x40, 0x60, 0xFF, 0x60, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x00],
    [1, 0x60, 0x5E, 0x60, 0x69, 0x86, 0xA5, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [1, 0x40, 0x60, 0x6E, 0x58, 0xA5, 0x8C, 0xFF, 0xFF, 0xFF, 0xFF, 0x00],
    [0, 0x23, 0x2F, 0x9B, 0x7D, 0x6E, 0x50, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [1, 0x30, 0x40, 0x80, 0x3C, 0xB7, 0xA0, 0xFF, 0xFF, 0xFF, 0xFF, 0x00],
    [1, 0x38, 0x5F, 0x82, 0x7D, 0x87, 0x93, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [1, 0x73, 0x6C, 0xFF, 0xED, 0xFF, 0xCA, 0xFF, 0xFF, 0xFF, 0xFF, 0x00],
    [1, 0x31, 0x30, 0xC8, 0x97, 0xAB, 0xA0, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [0, 0x28, 0x46, 0x78, 0x42, 0x2E, 0x30, 0xFF, 0x80, 0xFF, 0xFF, 0x54],
    [0, 0x28, 0x46, 0x87, 0x96, 0xB4, 0x64, 0xD2, 0xFF, 0xFF, 0xFF, 0x54], [1, 0x28, 0x46, 0x73, 0x78, 0x96, 0xA0, 0x0D, 0x00, 0x00, 0x00, 0x00],
    [1, 0x00, 0x7D, 0xFF, 0xFF, 0xFF, 0xFF, 0xEF, 0xFF, 0xFF, 0xFF, 0xFF], [0, 0x62, 0x69, 0x80, 0xB2, 0x5F, 0x00, 0xFF, 0xE4, 0xFF, 0xFF, 0x90],
    [1, 0x30, 0x40, 0x59, 0xFF, 0xEF, 0x86, 0xCE, 0xFF, 0xD5, 0x8C, 0xC8], [1, 0x6E, 0x46, 0x9A, 0xFF, 0xD7, 0x06, 0xE0, 0xFF, 0xDC, 0xA7, 0x49],
    [1, 0x40, 0x60, 0x40, 0x6E, 0x80, 0x80, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [0, 0x80, 0x40, 0x80, 0xFF, 0xFF, 0xFF, 0xF3, 0xFF, 0xFF, 0xFF, 0x00],
    [0, 0x80, 0x40, 0x80, 0xFF, 0xFF, 0xFF, 0xF3, 0xFF, 0xFF, 0xFF, 0x00], [1, 0x8C, 0x2D, 0xA0, 0x63, 0x55, 0x49, 0xFF, 0xFF, 0xFF, 0xFF, 0x00],
    [1, 0x5F, 0x59, 0x5A, 0x96, 0x91, 0x84, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [0, 0x52, 0x64, 0x3C, 0xFF, 0xC2, 0x70, 0xBA, 0xFF, 0xFF, 0xFF, 0x00],
    [0, 0x8C, 0x2D, 0xA0, 0x63, 0x55, 0x49, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [1, 0x46, 0x5A, 0x41, 0x3C, 0x50, 0x46, 0xFF, 0xFA, 0xFF, 0x9B, 0x78],
    [1, 0x2E, 0x60, 0x7D, 0x64, 0x96, 0x80, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [0, 0x00, 0x83, 0xFF, 0x72, 0xD1, 0xFF, 0xFF, 0xFF, 0xE2, 0xFE, 0x7D],
    [0, 0x5F, 0x14, 0xB4, 0x50, 0x96, 0xFA, 0xFF, 0xFF, 0xFF, 0xFF, 0x64], [0, 0x28, 0x46, 0x87, 0x82, 0xC8, 0xFA, 0xD2, 0xFF, 0xFF, 0xFF, 0x32],
    [0, 0x20, 0x10, 0x50, 0x64, 0x64, 0x32, 0xFF, 0x96, 0xFF, 0xFF, 0x82], [0, 0x00, 0x00, 0x30, 0x00, 0xBA, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00],
    [1, 0x40, 0x50, 0x40, 0x86, 0x83, 0x96, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [1, 0x64, 0x50, 0x50, 0xFF, 0xD7, 0x96, 0xFF, 0xFF, 0xFF, 0xFF, 0x00],
    [1, 0xA0, 0x30, 0xC8, 0x81, 0x77, 0x6F, 0xFF, 0xFF, 0xFF, 0xFF, 0x00], [1, 0x64, 0x40, 0x60, 0xFF, 0x60, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x00],
    [1, 0x30, 0x30, 0x60, 0x6F, 0x69, 0x52, 0xFF, 0xC0, 0xB9, 0xA1, 0x80], [1, 0x2D, 0x60, 0x87, 0xFF, 0xE0, 0x46, 0xFF, 0xFF, 0x85, 0x79, 0x60],
    [0, 0x00, 0x88, 0x6A, 0x85, 0x3E, 0x1F, 0xFF, 0xFF, 0xFF, 0xFF, 0x11], [0, 0x2E, 0x41, 0x64, 0xF9, 0xE7, 0x7C, 0xD0, 0xFF, 0xDA, 0x9A, 0xBB],
];

pub struct Params {
    pub point: f32,
    pub blur: f32,
    pub ratio: f32,
    pub blend: [f32; 4],
    pub mono: [f32; 4],
    pub soft: bool,
    pub enabled: bool,
}

pub fn params(s: &EnvState) -> Params {
    let row = |i: u8| BLOOM_TBL[(i as usize).min(BLOOM_TBL.len() - 1)];
    let (a, b) = (row(s.bloom_ids[0]), row(s.bloom_ids[1]));
    let l = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * s.ratio).floor();
    let soft = (s.bloom_ids[0] != 0 && a[0] != 0) || (s.bloom_ids[1] != 0 && b[0] != 0);
    Params {
        point: l(1),
        blur: l(2),
        ratio: l(3),
        blend: [l(4) / 255.0, l(5) / 255.0, l(6) / 255.0, l(7) / 255.0],
        mono: [l(8) / 255.0, l(9) / 255.0, l(10) / 255.0, l(11) / 255.0],
        soft,
        enabled: l(1) < 255.0,
    }
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const UNIFORM_FLOATS: usize = 4 + 4 + 16;

const VS: &str = r#"
struct U { c0: vec4<f32>, c1: vec4<f32>, off: array<vec4<f32>, 4> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var t: texture_2d<f32>;
@group(0) @binding(2) var s: sampler;
struct O { @builtin(position) p: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> O {
    var c = array<vec2<f32>, 6>(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0));
    var o: O;
    let a = c[i];
    o.p = vec4<f32>(a * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(a.x, 1.0 - a.y);
    return o;
}
fn tex(uv: vec2<f32>) -> vec4<f32> { return textureSampleLevel(t, s, uv, 0.0); }
fn offs(k: i32) -> vec2<f32> {
    let v = u.off[k / 2];
    if (k % 2 == 0) { return v.xy; }
    return v.zw;
}
"#;

const FS: [(&str, &str); 6] = [
    ("mono", "@fragment fn fs(i: O) -> @location(0) vec4<f32> { let x = tex(i.uv); return vec4<f32>(x.rrr * u.c0.rgb, u.c0.a); }"),
    ("thr", "@fragment fn fs(i: O) -> @location(0) vec4<f32> { let x = tex(i.uv); let p0 = mix(x.r, x.g, 0.5); let p1 = clamp(u.c0.r + mix(x.b, p0, 0.5), 0.0, 1.0); return vec4<f32>(clamp(x.rgb * p1, vec3<f32>(0.0), vec3<f32>(1.0)), 0.0); }"),
    ("blur", "@fragment fn fs(i: O) -> @location(0) vec4<f32> { var acc = vec3<f32>(0.0); for (var k = 0; k < 8; k++) { let o = offs(k); acc = clamp(acc + tex(i.uv + vec2<f32>(o.x, -o.y)).rgb * u.c1.a, vec3<f32>(0.0), vec3<f32>(1.0)); } return vec4<f32>(acc, u.c0.a); }"),
    ("up", "@fragment fn fs(i: O) -> @location(0) vec4<f32> { return vec4<f32>(tex(i.uv).rgb, u.c0.a); }"),
    ("copy", "@fragment fn fs(i: O) -> @location(0) vec4<f32> { return vec4<f32>(tex(i.uv).rgb, 1.0); }"),
    ("fin", "@fragment fn fs(i: O) -> @location(0) vec4<f32> { return vec4<f32>(tex(i.uv).rgb * u.c0.rgb, u.c0.a); }"),
];

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Bl {
    Off,
    Over,
    AddA,
    Soft,
    Clear,
}

fn blend(b: Bl) -> Option<wgpu::BlendState> {
    let c = |src, dst| {
        let comp = wgpu::BlendComponent { src_factor: src, dst_factor: dst, operation: wgpu::BlendOperation::Add };
        Some(wgpu::BlendState { color: comp, alpha: comp })
    };
    use wgpu::BlendFactor as F;
    match b {
        Bl::Off => None,
        Bl::Over => c(F::SrcAlpha, F::OneMinusSrcAlpha),
        Bl::AddA => c(F::SrcAlpha, F::One),
        Bl::Soft => c(F::OneMinusDst, F::SrcAlpha),
        Bl::Clear => c(F::One, F::SrcAlpha),
    }
}

struct Tex {
    _t: wgpu::Texture,
    view: wgpu::TextureView,

}

pub struct Bloom {
    layout: wgpu::BindGroupLayout,
    modules: HashMap<&'static str, wgpu::ShaderModule>,
    pipelines: HashMap<(&'static str, Bl), wgpu::RenderPipeline>,
    pipe_layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    textures: HashMap<String, Tex>,
    uniforms: Vec<wgpu::Buffer>,
}

fn new_tex(device: &wgpu::Device, size: [u32; 2], copy_dst: bool) -> Tex {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    if copy_dst {
        usage |= wgpu::TextureUsages::COPY_DST;
    }
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("bloom"),
        size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage,
        view_formats: &[],
    });
    let view = t.create_view(&Default::default());
    Tex { _t: t, view }
}

impl Bloom {
    pub fn new(rs: &egui_wgpu::RenderState) -> Self {
        let device = &rs.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("bloom"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let mut modules = HashMap::new();
        for (name, fs) in FS {
            let src = format!("{VS}\n{fs}\n");
            modules.insert(name, device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(name), source: wgpu::ShaderSource::Wgsl(src.into()) }));
        }
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self { layout, modules, pipelines: HashMap::new(), pipe_layout, sampler, textures: HashMap::new(), uniforms: Vec::new() }
    }

    fn pipeline(&mut self, device: &wgpu::Device, name: &'static str, b: Bl) {
        if self.pipelines.contains_key(&(name, b)) {
            return;
        }
        let m = &self.modules[name];
        let p = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(name),
            layout: Some(&self.pipe_layout),
            vertex: wgpu::VertexState { module: m, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: m,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: blend(b), write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        self.pipelines.insert((name, b), p);
    }

    fn tex(&mut self, device: &wgpu::Device, key: &str, size: [u32; 2], copy_dst: bool) {
        let k = format!("{key}:{}x{}", size[0], size[1]);
        if !self.textures.contains_key(&k) {
            self.textures.insert(k, new_tex(device, size, copy_dst));
        }
    }

    fn view(&self, key: &str, size: [u32; 2]) -> &wgpu::TextureView {
        &self.textures[&format!("{key}:{}x{}", size[0], size[1])].view
    }

    pub fn draw(&mut self, rs: &egui_wgpu::RenderState, encoder: &mut wgpu::CommandEncoder, color: &wgpu::Texture, color_view: &wgpu::TextureView, size: [u32; 2], p: &Params) {
        if p.mono[3] == 0.0 && !p.enabled {
            return;
        }
        let device = rs.device.clone();
        let (w, h) = (size[0], size[1]);
        let sz = |i: u32| [(w >> i).max(1), (h >> i).max(1)];
        self.tex(&device, "scene", [w, h], true);
        for i in 1..=6 {
            self.tex(&device, "div", sz(i), false);
            self.tex(&device, "cpy", sz(i), false);
        }
        type Src = (&'static str, [u32; 2]);
        let mut passes: Vec<(&'static str, Bl, Option<Src>, Option<Src>, [f32; 4], [f32; 4], [f32; 16], bool)> = Vec::new();
        let copy_first = true;
        let zero16 = [0.0f32; 16];
        if p.mono[3] != 0.0 {
            passes.push(("mono", Bl::Over, Some(("scene", [w, h])), None, p.mono, [0.0; 4], zero16, copy_first));
        }
        if p.enabled {
            passes.push(("thr", Bl::Off, Some(("scene", [w, h])), Some(("div", sz(1))), [-p.point / 255.0, 0.0, 0.0, 64.0 / 255.0], [0.0; 4], zero16, copy_first));
            passes.push(("copy", Bl::Off, Some(("div", sz(1))), Some(("cpy", sz(2))), [0.0; 4], [0.0; 4], zero16, false));
            let blur_scale = p.blur * ((448.0 / h as f32) / 6400.0);
            let inv = (h as f32 * 4.0 / 3.0) / w as f32;
            let mut off = [0.0f32; 16];
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::PI / 4.0;
                off[k * 2] = blur_scale * a.cos() * inv;
                off[k * 2 + 1] = blur_scale * a.sin();
            }
            let bright = p.ratio * 16.0 / 255.0;
            let per_pass = bright.powf(1.0 / 5.0);
            let mut src = ("cpy", sz(2));
            for i in 2..6 {
                passes.push(("blur", Bl::Off, Some(src), Some(("div", sz(i))), [0.0; 4], [0.0, 0.0, 0.0, per_pass / 8.0], off, false));
                passes.push(("copy", Bl::Off, Some(("div", sz(i))), Some(("cpy", sz(i + 1))), [0.0; 4], [0.0; 4], zero16, false));
                src = ("cpy", sz(i + 1));
            }
            passes.push(("blur", Bl::Off, Some(src), Some(("div", sz(6))), [0.0; 4], [0.0, 0.0, 0.0, per_pass / 8.0], off, false));
            for i in (3..=6).rev() {
                let a = 0.25f32.powf(1.0 / (i as f32 - 2.0 + 1.0));
                passes.push(("copy", Bl::Off, Some(("div", sz(i))), Some(("cpy", sz(i))), [0.0; 4], [0.0; 4], zero16, false));
                passes.push(("up", Bl::AddA, Some(("cpy", sz(i))), Some(("div", sz(i - 1))), [0.0, 0.0, 0.0, a], [0.0; 4], zero16, false));
            }
            passes.push(("fin", if p.soft { Bl::Soft } else { Bl::Clear }, Some(("div", sz(2))), None, p.blend, [0.0; 4], zero16, false));
        }
        while self.uniforms.len() < passes.len() {
            self.uniforms.push(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("bloom pass"),
                size: (UNIFORM_FLOATS * 4) as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        for (k, (name, b, src, dst, c0, c1, off, copy)) in passes.into_iter().enumerate() {
            self.pipeline(&device, name, b);
            if copy {
                encoder.copy_texture_to_texture(
                    color.as_image_copy(),
                    self.textures[&format!("scene:{w}x{h}")]._t.as_image_copy(),
                    wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                );
            }
            let mut u = Vec::with_capacity(UNIFORM_FLOATS);
            u.extend_from_slice(&c0);
            u.extend_from_slice(&c1);
            u.extend_from_slice(&off);
            let bytes: Vec<u8> = u.iter().flat_map(|f| f.to_ne_bytes()).collect();
            rs.queue.write_buffer(&self.uniforms[k], 0, &bytes);
            let (sk, ss) = src.expect("source");
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.uniforms[k].as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(self.view(sk, ss)) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            let target = match dst {
                Some((dk, ds)) => self.view(dk, ds),
                None => color_view,
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(name),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipelines[&(name, b)]);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..6, 0..1);
        }
    }
}
