use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use cubify_formats::bmd::{Bmd, DrawPart};
use cubify_formats::gxtex;
use cubify_gx::layout::{FLOATS_PER_VERTEX, MATERIAL_FLOATS, SCENE_FLOATS};
use cubify_gx::state::{self, Blend, Compare, Cull, DrawState, Factor};
use cubify_gx::{shader, texmtx};
use eframe::egui;
use eframe::egui_wgpu::{self, wgpu};
use wgpu::util::DeviceExt;

use crate::camera::Camera;
use crate::env::{self, Env, EnvState, Kind, List};

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const COLOR_VIEW_SRGB: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PipeKey {
    shader: u64,
    state: DrawState,
    sky: bool,
}

pub struct GpuPart {
    vertices: wgpu::Buffer,
    count: u32,
    uniforms: wgpu::Buffer,
    slots: usize,
    bind: wgpu::BindGroup,
    pipe: PipeKey,
    pub material: usize,
    pub translucent: bool,
    pub shape: usize,
    di: usize,
    tris: Vec<[f32; 3]>,
    pub highlight: [f32; 4],
    pub hidden: bool,
    anim_bind: Option<wgpu::BindGroup>,
    fb_slots: [bool; 8],
    fb_bind: Option<wgpu::BindGroup>,
}

pub struct GpuModel {
    pub name: String,
    pub visible: bool,
    pub sky: bool,
    pub kind: Kind,
    pub bmd: Bmd,
    parts: Vec<GpuPart>,
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub triangles: usize,
    pub anim: crate::anim::AnimState,
    pub playing: Vec<usize>,
    textures: Vec<Option<(wgpu::TextureView, wgpu::Sampler, f32)>>,
    pub arc_base: Option<String>,
    pub file: std::sync::Arc<Vec<u8>>,
    pub attach: Option<(String, usize)>,
    pub stand: Option<[f32; 16]>,
}

impl GpuModel {
    pub fn drawn(&self) -> bool {
        self.visible && !self.sky
    }

    pub fn parts(&self) -> &[GpuPart] {
        &self.parts
    }

    pub fn parts_mut(&mut self) -> &mut [GpuPart] {
        &mut self.parts
    }
}

impl GpuPart {
    pub fn triangles(&self) -> &[[f32; 3]] {
        &self.tris
    }
}

pub struct Look<'a> {
    pub camera: &'a Camera,
    pub env: &'a Env,
    pub state: Option<&'a EnvState>,
    pub show_sky: bool,
    pub sky: Option<&'a crate::sky::SkyState>,
    pub bloom: Option<crate::bloom::Params>,
    pub cloud: [f32; 2],
    pub kumo: [f32; 4],
    pub fx_sky: Vec<crate::fx::FxBatch>,
    pub fx_world: Vec<crate::fx::FxBatch>,
    pub btis: &'a HashMap<String, gxtex::Texture>,
    /// The floor grid's lines (None = off).
    pub grid: Option<Vec<([f32; 3], [f32; 3], [f32; 4])>>,
}

pub struct Viewport {
    scene_layout: wgpu::BindGroupLayout,
    material_layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    shaders: HashMap<u64, wgpu::ShaderModule>,
    pipelines: HashMap<PipeKey, wgpu::RenderPipeline>,
    scene_buf: wgpu::Buffer,
    scene_group: wgpu::BindGroup,
    white: wgpu::TextureView,
    default_sampler: wgpu::Sampler,
    fb: Option<(wgpu::Texture, wgpu::TextureView, [u32; 2])>,
    fb_sampler: wgpu::Sampler,
    target: Option<Target>,
    pub inst: Vec<Vec<Inst>>,
    bloom: Option<crate::bloom::Bloom>,
    fx: Option<crate::fx::Fx>,
    marks: Option<crate::marks::Marks>,
    grid: Option<crate::grid::Grid>,
    colview: Option<crate::colview::ColView>,
    over_pipe: Option<wgpu::RenderPipeline>,
    pub models: Vec<GpuModel>,
    pub shade: bool,
    pub ambient: f32,
    pub background: [f64; 3],
}

/// Writes the picture's own values into an sRGB texture unchanged: undoes the encoding the texture puts on.
const OVER_WGSL: &str = "
@group(0) @binding(0) var pic: texture_2d<f32>;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0);
}
@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let c = textureLoad(pic, vec2<i32>(p.xy), 0);
    let lin = select(pow((c.rgb + 0.055) / 1.055, vec3<f32>(2.4)), c.rgb / 12.92, c.rgb <= vec3<f32>(0.04045));
    return vec4<f32>(lin, c.a);
}";

struct Target {
    size: [u32; 2],
    _color: wgpu::Texture,
    color_view: wgpu::TextureView,
    _depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
    egui_id: egui::TextureId,
    /// WebGL only: the picture drawn over into an sRGB texture (it can't look at one texture as two formats).
    over: Option<(wgpu::TextureView, wgpu::BindGroup)>,
}

fn gx_wrap(w: u8) -> wgpu::AddressMode {
    match w {
        0 => wgpu::AddressMode::ClampToEdge,
        2 => wgpu::AddressMode::MirrorRepeat,
        _ => wgpu::AddressMode::Repeat,
    }
}

fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}

fn hash_str(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn compare(c: Compare) -> wgpu::CompareFunction {
    match c {
        Compare::Never => wgpu::CompareFunction::Never,
        Compare::Less => wgpu::CompareFunction::Less,
        Compare::Equal => wgpu::CompareFunction::Equal,
        Compare::LessEqual => wgpu::CompareFunction::LessEqual,
        Compare::Greater => wgpu::CompareFunction::Greater,
        Compare::NotEqual => wgpu::CompareFunction::NotEqual,
        Compare::GreaterEqual => wgpu::CompareFunction::GreaterEqual,
        Compare::Always => wgpu::CompareFunction::Always,
    }
}

fn factor(f: Factor, is_src: bool) -> wgpu::BlendFactor {
    match f {
        Factor::Zero => wgpu::BlendFactor::Zero,
        Factor::One => wgpu::BlendFactor::One,
        Factor::OtherColor => {
            if is_src {
                wgpu::BlendFactor::Dst
            } else {
                wgpu::BlendFactor::Src
            }
        }
        Factor::InvOtherColor => {
            if is_src {
                wgpu::BlendFactor::OneMinusDst
            } else {
                wgpu::BlendFactor::OneMinusSrc
            }
        }
        Factor::SrcAlpha => wgpu::BlendFactor::SrcAlpha,
        Factor::InvSrcAlpha => wgpu::BlendFactor::OneMinusSrcAlpha,
        Factor::DstAlpha => wgpu::BlendFactor::DstAlpha,
        Factor::InvDstAlpha => wgpu::BlendFactor::OneMinusDstAlpha,
    }
}

fn blend_state(b: Blend) -> Option<wgpu::BlendState> {
    match b {
        Blend::Off => None,
        Blend::Add { src, dst } => {
            let c = wgpu::BlendComponent { src_factor: factor(src, true), dst_factor: factor(dst, false), operation: wgpu::BlendOperation::Add };
            Some(wgpu::BlendState { color: c, alpha: c })
        }
        Blend::ReverseSubtract => {
            let c = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::ReverseSubtract };
            Some(wgpu::BlendState { color: c, alpha: c })
        }
    }
}

fn floats_as_bytes(v: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

const UNI_STRIDE: u64 = ((MATERIAL_FLOATS * 4) as u64).div_ceil(256) * 256;

fn uniform_slots(device: &wgpu::Device, n: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("material"),
        size: UNI_STRIDE * n.max(1) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn uni_binding(b: &wgpu::Buffer) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: b, offset: 0, size: wgpu::BufferSize::new((MATERIAL_FLOATS * 4) as u64) })
}

#[derive(Clone, Copy, Debug)]
pub struct Inst {
    pub xf: Option<[f32; 16]>,
    pub light_from: Option<[f32; 3]>,
}

impl Viewport {
    pub fn new(rs: &egui_wgpu::RenderState) -> Self {
        let device = &rs.device;
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene"),
            entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        let mut entries = vec![wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new((MATERIAL_FLOATS * 4) as u64),
            },
            count: None,
        }];
        for k in 0..8 {
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: 1 + k,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            });
        }
        for k in 0..8 {
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: 9 + k,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            });
        }
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("material"), entries: &entries });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cubify"),
            bind_group_layouts: &[&scene_layout, &material_layout],
            push_constant_ranges: &[],
        });
        let scene_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene"),
            size: (SCENE_FLOATS * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let scene_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene"),
            layout: &scene_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: scene_buf.as_entire_binding() }],
        });
        let white = device
            .create_texture_with_data(
                &rs.queue,
                &wgpu::TextureDescriptor {
                    label: Some("white"),
                    size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                &[255, 255, 255, 255],
            )
            .create_view(&Default::default());
        let default_sampler = device.create_sampler(&wgpu::SamplerDescriptor::default());
        let fb_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("screen copy"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            scene_layout,
            material_layout,
            pipeline_layout,
            shaders: HashMap::new(),
            pipelines: HashMap::new(),
            scene_buf,
            scene_group,
            white,
            default_sampler,
            fb: None,
            fb_sampler,
            target: None,
            inst: Vec::new(),
            bloom: None,
            fx: None,
            marks: None,
            grid: None,
            colview: None,
            over_pipe: None,
            models: Vec::new(),
            shade: false,
            ambient: 1.0,
            background: [0.55, 0.75, 0.95],
        }
    }

    fn pipeline(&mut self, device: &wgpu::Device, wgsl: &str, st: DrawState, sky: bool) -> PipeKey {
        let key = PipeKey { shader: hash_str(wgsl), state: st, sky };
        if self.pipelines.contains_key(&key) {
            return key;
        }
        let module = self.shaders.entry(key.shader).or_insert_with(|| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("j3d material"), source: wgpu::ShaderSource::Wgsl(wgsl.into()) })
        });
        let stride = (FLOATS_PER_VERTEX * 4) as wgpu::BufferAddress;
        let attrs = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x4,
            4 => Float32x2, 5 => Float32x2, 6 => Float32x2, 7 => Float32x2,
            8 => Float32x2, 9 => Float32x2, 10 => Float32x2, 11 => Float32x2
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("j3d material"),
            layout: Some(&self.pipeline_layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout { array_stride: stride, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs }],
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend: blend_state(st.blend), write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Cw,
                cull_mode: match st.cull {
                    Cull::Front => Some(wgpu::Face::Front),
                    Cull::Back => Some(wgpu::Face::Back),
                    _ => None,
                },
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: !sky && st.depth_test.is_some() && st.depth_write,
                depth_compare: if sky { wgpu::CompareFunction::Always } else { st.depth_test.map(compare).unwrap_or(wgpu::CompareFunction::Always) },
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        self.pipelines.insert(key, pipeline);
        key
    }

    pub fn add_model(
        &mut self,
        rs: &egui_wgpu::RenderState,
        name: &str,
        model: Bmd,
        file: &[u8],
        stage_textures: &HashMap<String, gxtex::Texture>,
    ) -> Vec<String> {
        let device = rs.device.clone();
        let mut warnings = Vec::new();
        let textures: Vec<Option<(wgpu::TextureView, wgpu::Sampler, f32)>> = model
            .decode_textures(file)
            .into_iter()
            .enumerate()
            .map(|(i, t)| match model.texture_names.get(i).and_then(|n| stage_textures.get(&n.to_ascii_lowercase())) {
                Some(shared) if !shared.levels.is_empty() => Ok(shared.clone()),
                _ => t,
            })
            .map(|t| match t {
                Ok(t) if !t.levels.is_empty() => Some(upload_texture(rs, &t)),
                Ok(t) => {
                    warnings.push(format!("{name}: texture {} has no image data", t.name));
                    None
                }
                Err(e) => {
                    warnings.push(format!("{name}: a texture could not be decoded: {e}"));
                    None
                }
            })
            .collect();
        let shaders: Vec<String> = model.materials.iter().map(|m| shader::material_wgsl(m, &model.texture_names)).collect();
        let mut parts = Vec::new();
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        let mut triangles = 0;
        let sky = name.to_ascii_lowercase().contains("vrbox");
        for (di, part) in model.build_geometry().into_iter().enumerate() {
            let Some(mi) = part.material.filter(|&m| m < model.materials.len()) else { continue };
            if part.positions.is_empty() {
                continue;
            }
            let m = &model.materials[mi];
            let st = state::draw_state(m);
            if st.cull == Cull::All {
                continue;
            }
            for r in 0..3 {
                min[r] = min[r].min(part.min[r]);
                max[r] = max[r].max(part.max[r]);
            }
            triangles += part.positions.len() / 3;
            let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("vertices"),
                contents: floats_as_bytes(&interleave(&part)),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
            let uniforms = uniform_slots(&device, 1);
            let mut views: Vec<&wgpu::TextureView> = Vec::with_capacity(8);
            let mut samplers: Vec<&wgpu::Sampler> = Vec::with_capacity(8);
            for k in 0..8 {
                match m.tex_no[k].and_then(|t| textures.get(t as usize)).and_then(|t| t.as_ref()) {
                    Some((v, s, _)) => {
                        views.push(v);
                        samplers.push(s);
                    }
                    None => {
                        views.push(&self.white);
                        samplers.push(&self.default_sampler);
                    }
                }
            }
            let mut entries = vec![wgpu::BindGroupEntry { binding: 0, resource: uni_binding(&uniforms) }];
            for k in 0..8u32 {
                entries.push(wgpu::BindGroupEntry { binding: 1 + k, resource: wgpu::BindingResource::TextureView(views[k as usize]) });
            }
            for k in 0..8u32 {
                entries.push(wgpu::BindGroupEntry { binding: 9 + k, resource: wgpu::BindingResource::Sampler(samplers[k as usize]) });
            }
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("material"), layout: &self.material_layout, entries: &entries });
            let pipe = self.pipeline(&device, &shaders[mi], st, sky);
            parts.push(GpuPart {
                vertices,
                count: part.positions.len() as u32,
                uniforms,
                slots: 1,
                bind,
                pipe,
                material: mi,
                translucent: st.translucent,
                shape: part.shape,
                di,
                tris: part.positions.clone(),
                highlight: [0.0; 4],
                hidden: false,
                anim_bind: None,
                fb_slots: std::array::from_fn(|k| m.tex_no[k].and_then(|t| model.texture_names.get(t as usize)).is_some_and(|n| n.to_ascii_lowercase().starts_with("fbtex"))),
                fb_bind: None,
            });
        }
        let lod: Vec<f32> = textures.iter().map(|t| t.as_ref().map(|t| t.2).unwrap_or(0.0)).collect();
        let kind = env::model_kind(name, sky);
        let arc_base = name.contains(':').then(|| {
            let a = name.split(':').next().unwrap_or("");
            let a = a.rsplit(['/', '\\']).next().unwrap_or(a);
            let l = a.to_ascii_lowercase();
            if l.ends_with(".arc") || l.ends_with(".szs") { a[..a.len() - 4].to_string() } else { a.to_string() }
        });
        let mut gm = GpuModel { name: name.to_string(), visible: true, sky, kind, bmd: model, parts, min, max, triangles, anim: Default::default(), playing: Vec::new(), textures, arc_base, file: std::sync::Arc::new(file.to_vec()), attach: None, stand: None };
        gm.bmd.textures.iter_mut().zip(lod).for_each(|(h, b)| h.lod_bias = b);
        self.models.push(gm);
        warnings
    }

    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut any = false;
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for m in self.models.iter().filter(|m| m.drawn() && !m.parts.is_empty()) {
            any = true;
            for r in 0..3 {
                min[r] = min[r].min(m.min[r]);
                max[r] = max[r].max(m.max[r]);
            }
        }
        any.then_some((min, max))
    }

    fn update_anim(&mut self, rs: &egui_wgpu::RenderState) {
        let white = &self.white;
        let ds = &self.default_sampler;
        for gm in &mut self.models {
            if gm.anim.posed {
                gm.anim.posed = false;
                let geo = gm.bmd.build_geometry();
                for p in &mut gm.parts {
                    if let Some(g) = geo.get(p.di) {
                        if g.positions.len() as u32 == p.count {
                            rs.queue.write_buffer(&p.vertices, 0, floats_as_bytes(&interleave(g)));
                            p.tris = g.positions.clone();
                        }
                    }
                }
            }
            for p in &mut gm.parts {
                let m = &gm.bmd.materials[p.material];
                let swapped = (0..8).any(|k| gm.anim.tex.contains_key(&(p.material, k)));
                if !swapped {
                    p.anim_bind = None;
                    continue;
                }
                p.anim_bind = Some(material_bind(&rs.device, &self.material_layout, p, m, &gm.anim.tex, &gm.textures, (white, ds), None));
            }
        }
    }

    pub fn prepare(&mut self, rs: &egui_wgpu::RenderState, env: &Env) {
        let mut inst: Vec<Vec<Inst>> = vec![Vec::new(); self.models.len()];
        let key = |m: &GpuModel| format!("{}:{}", m.arc_base.as_deref().unwrap_or(""), m.name);
        let extras = crate::place::extra_placements(&env.extras);
        for e in &extras {
            for (mi, m) in self.models.iter().enumerate() {
                if (e.test)(&key(m)) {
                    inst[mi].push(Inst { xf: Some(e.mtx), light_from: None });
                }
            }
        }
        if env.place_show {
            for p in &env.place {
                for a in crate::place::actor_arcs(&p.name) {
                    let ms: Vec<usize> = (0..self.models.len()).filter(|&i| self.models[i].arc_base.as_deref().is_some_and(|b| b.eq_ignore_ascii_case(&a))).collect();
                    if ms.is_empty() {
                        continue;
                    }
                    let named = crate::place::actor_entry(&p.name).map(|e| e.bmds.clone()).unwrap_or_default();
                    let low = |i: usize| self.models[i].name.to_ascii_lowercase();
                    let pick = ms.iter().copied().find(|&i| named.iter().any(|n| low(i).ends_with(&n.to_ascii_lowercase())));
                    let pick = pick.unwrap_or_else(|| {
                        let mut best = ms[0];
                        for &i in &ms {
                            if self.models[i].triangles > self.models[best].triangles {
                                best = i;
                            }
                        }
                        best
                    });
                    inst[pick].push(Inst { xf: Some(crate::place::matrix(p.pos, p.rot, p.scale)), light_from: None });
                }
            }
        }
        for (mi, m) in self.models.iter().enumerate() {
            let lf = extras.iter().find(|e| e.light_from.is_some() && (e.test)(&key(m))).and_then(|e| e.light_from);
            if inst[mi].is_empty() {
                inst[mi].push(Inst { xf: None, light_from: lf });
            } else {
                for i in &mut inst[mi] {
                    i.light_from = lf;
                }
            }
        }
        for (mi, m) in self.models.iter().enumerate() {
            if let Some(s) = m.stand {
                let lf = inst[mi].first().and_then(|i| i.light_from);
                inst[mi] = vec![Inst { xf: Some(s), light_from: lf }];
            }
        }
        for mi in 0..self.models.len() {
            let Some((host, j)) = self.models[mi].attach.clone() else { continue };
            let Some(hi) = self.models.iter().position(|o| o.name == host) else { continue };
            let Some(w) = self.models[hi].bmd.world.get(j) else { continue };
            let joint = [w[0], w[4], w[8], 0.0, w[1], w[5], w[9], 0.0, w[2], w[6], w[10], 0.0, w[3], w[7], w[11], 1.0].map(|x| x as f32);
            let hosts: Vec<Option<[f32; 16]>> = inst[hi].iter().map(|i| i.xf).collect();
            let lf = inst[mi].first().and_then(|i| i.light_from);
            inst[mi] = hosts
                .into_iter()
                .map(|h| Inst {
                    xf: Some(match h {
                        Some(hm) => mul_col(&hm, &joint),
                        None => joint,
                    }),
                    light_from: lf,
                })
                .collect();
        }
        for (gm, ins) in self.models.iter_mut().zip(&inst) {
            let n = ins.len();
            for p in &mut gm.parts {
                if p.slots < n {
                    let cap = n.next_power_of_two();
                    p.uniforms = uniform_slots(&rs.device, cap);
                    p.slots = cap;
                    let m = &gm.bmd.materials[p.material];
                    p.bind = material_bind(&rs.device, &self.material_layout, p, m, &HashMap::new(), &gm.textures, (&self.white, &self.default_sampler), None);
                    p.anim_bind = None;
                }
            }
        }
        self.inst = inst;
    }

    fn write_uniforms(&self, rs: &egui_wgpu::RenderState, look: &Look, aspect: f32) {
        let camera = look.camera;
        let view = camera.view();
        let mut scene = Vec::with_capacity(SCENE_FLOATS);
        scene.extend_from_slice(&camera.view_proj(aspect));
        scene.extend_from_slice(&view);
        let eye = camera.eye();
        scene.extend_from_slice(&[eye[0], eye[1], eye[2], 1.0]);
        scene.extend_from_slice(&[if self.shade { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
        debug_assert_eq!(scene.len(), SCENE_FLOATS);
        rs.queue.write_buffer(&self.scene_buf, 0, floats_as_bytes(&scene));

        let view34 = texmtx::from_col_major(&view);
        let murky_fade = match look.sky {
            Some(k) if k.vis > 0.000001 => 1.0 - k.vis * (1.0 - k.dist_falloff.powi(3)),
            _ => 1.0,
        };
        let frame0 = env::Frame { eye, at: camera.target, origin: [0.0; 3], light: [self.ambient; 3], state: look.state, sun: look.sky.map(|k| &k.colors), murky_fade };
        let sky_mtx: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, eye[0], eye[1], eye[2], 1.0];
        let ident: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let one = [Inst { xf: None, light_from: None }];
        for (mi, gm) in self.models.iter().enumerate().filter(|(_, m)| m.visible) {
          let ins: &[Inst] = self.inst.get(mi).map(|v| v.as_slice()).unwrap_or(&one);
          for (slot, it) in ins.iter().enumerate() {
            let model = match (&gm.kind, look.sky) {
                (Kind::Sky(p), Some(k)) if p == "sun" => k.sun_mtx,
                _ if gm.sky => sky_mtx,
                _ => it.xf.unwrap_or(ident),
            };
            let origin = it.light_from.unwrap_or_else(|| it.xf.map_or([0.0; 3], |x| [x[12], x[13], x[14]]));
            let frame = env::Frame { origin, ..frame0 };
            let model34 = texmtx::from_col_major(&model);
            for p in &gm.parts {
                if slot >= p.slots {
                    continue;
                }
                let m = &gm.bmd.materials[p.material];
                let mut mu = look.env.material_uniforms(&gm.kind, m, &frame);
                for r in 0..4 {
                    if let Some(c) = gm.anim.tc.get(&(m.index, r)) {
                        for (j, v) in c.iter().enumerate() {
                            if let Some(v) = v {
                                mu.tc[r][j] = *v;
                            }
                        }
                    }
                    if let Some(c) = gm.anim.kc.get(&(m.index, r)) {
                        for (j, v) in c.iter().enumerate() {
                            if let Some(v) = v {
                                mu.kc[r][j] = *v;
                            }
                        }
                    }
                }
                let mut u = Vec::with_capacity(MATERIAL_FLOATS);
                u.extend_from_slice(&model);
                u.extend_from_slice(&mu.mat0);
                u.extend_from_slice(&mu.mat1);
                u.extend_from_slice(&mu.amb0);
                u.extend_from_slice(&mu.amb1);
                for l in &mu.lpos {
                    u.extend_from_slice(l);
                }
                for l in &mu.lcol {
                    u.extend_from_slice(l);
                }
                for l in &mu.latt {
                    u.extend_from_slice(&[l[0], l[1], l[2], 0.0]);
                }
                for l in &mu.lspot {
                    u.extend_from_slice(&[l[0], l[1], l[2], 0.0]);
                }
                for l in &mu.ldir {
                    u.extend_from_slice(&[l[0], l[1], l[2], 0.0]);
                }
                for c in &mu.tc {
                    u.extend_from_slice(c);
                }
                for c in &mu.kc {
                    u.extend_from_slice(c);
                }
                let tg = texmtx::texgen_matrices_with(m, &model34, &view34, &|ti, mut srt| {
                    if let Some(a) = gm.anim.texmtx.get(&(p.material, ti)) {
                        for (k, v) in a.iter().enumerate() {
                            if let Some(v) = v {
                                match k {
                                    0 => srt.sx = *v,
                                    1 => srt.sy = *v,
                                    2 => srt.rot = *v,
                                    3 => srt.tx = *v,
                                    _ => srt.ty = *v,
                                }
                            }
                        }
                    }
                    if let Kind::Sky(part) = &gm.kind {
                        if part == "kumo" && ti < 2 && m.index < 2 {
                            srt.tx += look.kumo[m.index * 2 + ti];
                        }
                    }
                    let n = m.name.as_bytes();
                    let tag = m.name.get(3..7).unwrap_or("");
                    if ti == 1 && matches!(gm.kind, Kind::Bg(_)) && (tag == "MA00" || tag == "MA01" || (n.len() >= 7 && &n[5..7] == b"16")) {
                        srt.tx = look.cloud[0];
                        srt.ty = look.cloud[1];
                    }
                    let mut eff = None;
                    if ti == 0 && tag == "MA11" && !look.env.twilight {
                        if let Some((p, sz)) = look.env.fog_avoid(camera.target) {
                            eff = Some(mul44(&light_perspective(sz * 2.8, 1.0, 0.5, 0.5, 0.0, 0.0), &do_look_at([p[0], -1000.0, p[2]], [p[0], 100.0, p[2]])));
                        }
                    }
                    if ti == 0 && (tag == "MA10" || tag == "MA02") {
                        let fov = camera.fovy.to_degrees();
                        eff = Some(if n.get(6) == Some(&b'2') { light_perspective(fov, aspect, 1.0, 1.0, -0.01, 0.0) } else { light_perspective(fov, aspect, 0.49, -0.49, 0.5, 0.5) });
                    }
                    if ti == 2 && tag == "MA20" && m.fog.is_some() {
                        let p = camera.target;
                        eff = Some(mul44(&light_perspective(170.0, 1.0, 1.5, 1.5, 0.0, 0.0), &do_look_at([p[0], -14570.0, p[2]], [p[0], -14770.0, p[2]])));
                    }
                    (srt, eff)
                });
                for t in tg {
                    u.extend_from_slice(&t);
                }
                let mut lod = [0f32; 8];
                for (k, l) in lod.iter_mut().enumerate() {
                    if let Some(t) = m.tex_no[k].and_then(|t| gm.bmd.textures.get(t as usize)) {
                        *l = t.lod_bias;
                    }
                }
                u.extend_from_slice(&lod);
                u.extend_from_slice(&[mu.fog_type as f32, mu.fog_se[0], mu.fog_se[1], 0.0]);
                u.extend_from_slice(&[mu.fog_col[0], mu.fog_col[1], mu.fog_col[2], 1.0]);
                u.extend_from_slice(&p.highlight);
                debug_assert_eq!(u.len(), MATERIAL_FLOATS);
                rs.queue.write_buffer(&p.uniforms, slot as u64 * UNI_STRIDE, floats_as_bytes(&u));
            }
          }
        }
    }

    fn mark_list(look: &Look) -> Vec<crate::marks::Mark> {
        let env = look.env;
        let mut out = Vec::new();
        if env.place_show {
            let sel = env.selected();
            for (k, p) in env.place.iter().enumerate() {
                let col = if sel == Some(k) { [1.0; 4] } else { crate::place::mark_col(&p.tag) };
                out.push(crate::marks::Mark { mtx: crate::place::matrix(p.pos, p.rot, None), col });
            }
        }
        let x = &env.extras;
        for f in &x.trace {
            out.push(crate::marks::Mark { mtx: crate::place::yaw_mtx(*f, 0, Some(1.5)), col: [1.0, 0.85, 0.1, 1.0] });
        }
        for f in &x.flags {
            out.push(crate::marks::Mark { mtx: crate::place::yaw_mtx(*f, 0, Some(2.0)), col: [1.0, 0.1, 0.1, 1.0] });
        }
        if x.light_check && !x.lights.is_empty() {
            let ge = x.game_cam.unwrap_or_else(|| look.camera.eye());
            let on = crate::place::wall_light_picks(x, ge);
            for (i, l) in x.lights.iter().enumerate() {
                let col = if on.contains(&i) { [1.0, 0.85, 0.1, 1.0] } else { [0.55, 0.55, 0.55, 1.0] };
                out.push(crate::marks::Mark { mtx: crate::place::yaw_mtx(l.pos, 0, None), col });
            }
            if let Some(g) = x.game_cam {
                out.push(crate::marks::Mark { mtx: crate::place::yaw_mtx(g, 0, None), col: [1.0; 4] });
            }
        }
        out
    }

    fn draw_marks(&mut self, rs: &egui_wgpu::RenderState, encoder: &mut wgpu::CommandEncoder, cv: &wgpu::TextureView, dv: &wgpu::TextureView, look: &Look, aspect: f32) {
        if look.env.collision.show && !look.env.collision.verts.is_empty() {
            let c = self.colview.get_or_insert_with(|| crate::colview::ColView::new(rs, COLOR_FORMAT, DEPTH_FORMAT));
            c.draw(rs, encoder, cv, dv, &look.camera.view_proj(aspect), &look.env.collision);
        }
        if let Some(lines) = look.grid.as_ref() {
            let g = self.grid.get_or_insert_with(|| crate::grid::Grid::new(rs, COLOR_FORMAT, DEPTH_FORMAT));
            g.draw(rs, encoder, cv, dv, &look.camera.view_proj(aspect), look.camera.target, crate::create::grid_step(look.camera.distance) * 55.0, lines);
        }
        let list = Self::mark_list(look);
        if list.is_empty() {
            return;
        }
        let m = self.marks.get_or_insert_with(|| crate::marks::Marks::new(rs, COLOR_FORMAT, DEPTH_FORMAT));
        m.draw(rs, encoder, cv, dv, &look.camera.view_proj(aspect), look.camera.eye(), &list);
    }

    pub fn render(&mut self, rs: &egui_wgpu::RenderState, size: [u32; 2], look: &Look) -> egui::TextureId {
        let size = [size[0].clamp(1, 8192), size[1].clamp(1, 8192)];
        self.ensure_target(rs, size);
        self.prepare(rs, look.env);
        self.update_anim(rs);
        self.write_uniforms(rs, look, size[0] as f32 / size[1] as f32);
        let t = self.target.as_ref().expect("target");
        let mut encoder = rs.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("cubify view") });
        let (cv, dv) = (t.color_view.clone(), t.depth_view.clone());
        let ct = t._color.clone();
        self.encode(rs, &mut encoder, &ct, &cv, &dv, look, size);
        if let Some(p) = look.bloom.as_ref() {
            let b = self.bloom.get_or_insert_with(|| crate::bloom::Bloom::new(rs));
            let t = self.target.as_ref().expect("target");
            b.draw(rs, &mut encoder, &t._color, &t.color_view, size, p);
        }
        self.draw_marks(rs, &mut encoder, &cv, &dv, look, size[0] as f32 / size[1] as f32);
        if let (Some((view, bind)), Some(pipe)) = (self.target.as_ref().and_then(|t| t.over.as_ref()), &self.over_pipe) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cubify to sRGB"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
        rs.queue.submit(Some(encoder.finish()));
        let t = self.target.as_ref().expect("target");
        t.egui_id
    }

    pub fn render_image(&mut self, rs: &egui_wgpu::RenderState, size: [u32; 2], look: &Look) -> Vec<u8> {
        let (w, h) = (size[0].clamp(1, 4096), size[1].clamp(1, 4096));
        let extent = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let color = rs.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cubify image"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let depth = rs.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cubify image depth"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let cv = color.create_view(&Default::default());
        let dv = depth.create_view(&Default::default());
        self.prepare(rs, look.env);
        self.update_anim(rs);
        self.write_uniforms(rs, look, w as f32 / h as f32);
        let row = (w * 4).div_ceil(256) * 256;
        let buf = rs.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cubify readback"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = rs.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("cubify image") });
        self.encode(rs, &mut encoder, &color, &cv, &dv, look, [w, h]);
        if let Some(p) = look.bloom.as_ref() {
            self.bloom.get_or_insert_with(|| crate::bloom::Bloom::new(rs)).draw(rs, &mut encoder, &color, &cv, [w, h], p);
        }
        self.draw_marks(rs, &mut encoder, &cv, &dv, look, w as f32 / h as f32);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &color, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
            extent,
        );
        rs.queue.submit(Some(encoder.finish()));
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = rs.device.poll(wgpu::Maintain::Wait);
        let data = slice.get_mapped_range();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            let start = y * row as usize;
            out.extend_from_slice(&data[start..start + w as usize * 4]);
        }
        drop(data);
        buf.unmap();
        for px in out.chunks_mut(4) {
            px[3] = 255;
        }
        out
    }

    pub fn pick(&self, origin: [f32; 3], dir: [f32; 3]) -> Option<(usize, usize, usize, f32)> {
        let mut best: Option<(usize, usize, usize, f32)> = None;
        let one = [Inst { xf: None, light_from: None }];
        for (mi, m) in self.models.iter().enumerate().filter(|(_, m)| m.drawn()) {
            let ins: &[Inst] = self.inst.get(mi).map(|v| v.as_slice()).unwrap_or(&one);
            for it in ins {
                let tf = |v: [f32; 3]| match it.xf {
                    None => v,
                    Some(x) => [
                        x[0] * v[0] + x[4] * v[1] + x[8] * v[2] + x[12],
                        x[1] * v[0] + x[5] * v[1] + x[9] * v[2] + x[13],
                        x[2] * v[0] + x[6] * v[1] + x[10] * v[2] + x[14],
                    ],
                };
                for (pi, p) in m.parts.iter().enumerate().filter(|(_, p)| !p.hidden) {
                    for (ti, t) in p.tris.chunks(3).enumerate() {
                        if t.len() < 3 {
                            continue;
                        }
                        if let Some(d) = ray_triangle(origin, dir, tf(t[0]), tf(t[1]), tf(t[2])) {
                            if best.is_none_or(|b| d < b.3) {
                                best = Some((mi, pi, ti, d));
                            }
                        }
                    }
                }
            }
        }
        best
    }

    fn draw_order(&self, look: &Look) -> Vec<(usize, usize, usize, bool)> {
        let eye = look.camera.eye();
        let mut g: Vec<Vec<(usize, usize, usize, f64, f32)>> = vec![Vec::new(); 9];
        let one = [Inst { xf: None, light_from: None }];
        for (mi, m) in self.models.iter().enumerate() {
            let draw_sun = look.sky.is_some_and(|k| k.draw_sun) && look.env.skyfx;
            if !m.visible || (m.sky && (!look.show_sky || (matches!(&m.kind, Kind::Sky(p) if p == "sun") && !draw_sun))) {
                continue;
            }
            let lst = env::model_list(&m.kind, &m.bmd.materials, look.env.twilight);
            let ins: &[Inst] = self.inst.get(mi).map(|v| v.as_slice()).unwrap_or(&one);
            for (ii, it) in ins.iter().enumerate() {
            let o = it.xf.map_or([0.0; 3], |x| [x[12], x[13], x[14]]);
            for (pi, p) in m.parts.iter().enumerate() {
                if ii >= p.slots || p.hidden {
                    continue;
                }
                let xlu = p.translucent;
                let me = m.bmd.material_entry.get(&p.material).copied().unwrap_or(0) as f64;
                let e = mi as f64 * 1e6 + me * 1000.0 + 999.0 - (p.di % 1000) as f64;
                let z = (o[0] - eye[0]).powi(2) + (o[1] - eye[1]).powi(2) + (o[2] - eye[2]).powi(2);
                let k = match lst {
                    List::Sky => usize::from(xlu),
                    List::Inv => if xlu { 8 } else { 7 },
                    List::Act => if xlu { 6 } else { 3 },
                    List::Dark => if xlu { 5 } else { 2 },
                    List::Bg => if xlu { 4 } else { 2 },
                };
                g[k].push((mi, pi, ii, e, z));
            }
            }
        }
        for k in [4, 5] {
            g[k].sort_by(|a, b| b.3.total_cmp(&a.3));
        }
        for k in [6, 8] {
            g[k].sort_by(|a, b| b.4.total_cmp(&a.4).then(b.3.total_cmp(&a.3)));
        }
        let rank = |mi: usize| match &self.models[mi].kind {
            Kind::Sky(p) => match p.as_str() {
                "sora" => 0,
                "kasumim" => 1,
                "kumo" => 2,
                "sun" => 3,
                _ => 4,
            },
            _ => 4,
        };
        for k in [0, 1] {
            g[k].sort_by(|a, b| rank(a.0).cmp(&rank(b.0)).then(a.3.total_cmp(&b.3)));
        }
        g.into_iter().enumerate().flat_map(|(k, l)| l.into_iter().map(move |(m, p, ii, _, _)| (m, p, ii, k >= 7))).collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn encode(&mut self, rs: &egui_wgpu::RenderState, encoder: &mut wgpu::CommandEncoder, color: &wgpu::Texture, color_view: &wgpu::TextureView, depth_view: &wgpu::TextureView, look: &Look, size: [u32; 2]) {
        let aspect = size[0] as f32 / size[1] as f32;
        if !look.fx_sky.is_empty() || !look.fx_world.is_empty() {
            let fx = self.fx.get_or_insert_with(|| crate::fx::Fx::new(rs));
            fx.prepare(rs, &look.fx_sky, look.btis);
            fx.prepare(rs, &look.fx_world, look.btis);
        }
        let order = self.draw_order(look);
        let vp = look.camera.view_proj(aspect);
        let uses_fb = order.iter().any(|&(mi, pi, _, _)| self.models[mi].parts[pi].fb_slots.iter().any(|&b| b));
        if uses_fb {
            if self.fb.as_ref().is_none_or(|f| f.2 != size) {
                let t = rs.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("screen copy"),
                    size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: COLOR_FORMAT,
                    usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let v = t.create_view(&Default::default());
                self.fb = Some((t, v, size));
            }
            let fb = self.fb.as_ref().map(|f| (&f.1, &self.fb_sampler));
            for gm in &mut self.models {
                for p in &mut gm.parts {
                    if p.fb_slots.iter().any(|&b| b) {
                        let m = &gm.bmd.materials[p.material];
                        p.fb_bind = Some(material_bind(&rs.device, &self.material_layout, p, m, &gm.anim.tex, &gm.textures, (&self.white, &self.default_sampler), fb));
                    }
                }
            }
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cubify view"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r: self.background[0], g: self.background[1], b: self.background[2], a: 1.0 }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_bind_group(0, &self.scene_group, &[]);
        let mut fx_done = look.fx_sky.is_empty();
        let mut fb_done = !uses_fb;
        for (mi, pi, ii, late) in order {
            if !fx_done && !self.models[mi].sky {
                fx_done = true;
                if let Some(fx) = self.fx.as_ref() {
                    fx.draw(rs, &mut pass, &vp, &look.fx_sky);
                }
                pass.set_bind_group(0, &self.scene_group, &[]);
            }
            if !fb_done && (late || self.models[mi].parts[pi].fb_slots.iter().any(|&b| b)) {
                fb_done = true;
                drop(pass);
                if let Some((t, _, _)) = self.fb.as_ref() {
                    encoder.copy_texture_to_texture(
                        wgpu::TexelCopyTextureInfo { texture: color, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                        wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                        wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                    );
                }
                pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("cubify view (after the screen copy)"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: color_view,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth_view,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                pass.set_bind_group(0, &self.scene_group, &[]);
            }
            let p = &self.models[mi].parts[pi];
            pass.set_pipeline(&self.pipelines[&p.pipe]);
            pass.set_bind_group(1, p.fb_bind.as_ref().or(p.anim_bind.as_ref()).unwrap_or(&p.bind), &[(ii as u64 * UNI_STRIDE) as u32]);
            pass.set_vertex_buffer(0, p.vertices.slice(..));
            pass.draw(0..p.count, 0..1);
        }
        if let Some(fx) = self.fx.as_ref() {
            if !fx_done {
                fx.draw(rs, &mut pass, &vp, &look.fx_sky);
            }
            fx.draw(rs, &mut pass, &vp, &look.fx_world);
        }
    }

    fn ensure_target(&mut self, rs: &egui_wgpu::RenderState, size: [u32; 2]) {
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let extent = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
        let two_formats = rs.adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::VIEW_FORMATS);
        let color = rs.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cubify colour"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: if two_formats { &[COLOR_VIEW_SRGB] } else { &[] },
        });
        let color_view = color.create_view(&Default::default());
        let over = (!two_formats).then(|| self.over(&rs.device, extent, &color_view));
        let show_view = match &over {
            Some((v, _)) => v.clone(),
            None => color.create_view(&wgpu::TextureViewDescriptor { format: Some(COLOR_VIEW_SRGB), ..Default::default() }),
        };
        let depth = rs.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cubify depth"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth.create_view(&Default::default());
        let mut renderer = rs.renderer.write();
        let egui_id = match self.target.take() {
            Some(old) => {
                renderer.update_egui_texture_from_wgpu_texture(&rs.device, &show_view, wgpu::FilterMode::Linear, old.egui_id);
                old.egui_id
            }
            None => renderer.register_native_texture(&rs.device, &show_view, wgpu::FilterMode::Linear),
        };
        self.target = Some(Target { size, _color: color, color_view, _depth: depth, depth_view, egui_id, over });
    }

    fn over(&mut self, device: &wgpu::Device, size: wgpu::Extent3d, from: &wgpu::TextureView) -> (wgpu::TextureView, wgpu::BindGroup) {
        let pipe = self.over_pipe.get_or_insert_with(|| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("to sRGB"), source: wgpu::ShaderSource::Wgsl(OVER_WGSL.into()) });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("to sRGB"),
                layout: None,
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(COLOR_VIEW_SRGB.into())] }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        });
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("cubify shown"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COLOR_VIEW_SRGB,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("to sRGB"),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(from) }],
        });
        (view, bind)
    }

    #[allow(dead_code)]
    fn layouts(&self) -> (&wgpu::BindGroupLayout, &wgpu::BindGroupLayout) {
        (&self.scene_layout, &self.material_layout)
    }
}

pub(crate) fn upload_texture(rs: &egui_wgpu::RenderState, t: &gxtex::Texture) -> (wgpu::TextureView, wgpu::Sampler, f32) {
    let mut data = Vec::new();
    for l in &t.levels {
        data.extend_from_slice(&l.rgba);
    }
    let tex = rs.device.create_texture_with_data(
        &rs.queue,
        &wgpu::TextureDescriptor {
            label: Some(&t.name),
            size: wgpu::Extent3d { width: t.levels[0].width, height: t.levels[0].height, depth_or_array_layers: 1 },
            mip_level_count: t.levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &data,
    );
    let h = &t.header;
    let mips = t.levels.len() > 1;
    let lin = |b: bool| if b { wgpu::FilterMode::Linear } else { wgpu::FilterMode::Nearest };
    let (mut min_f, mut mip_f) = match h.min_filter {
        0 => (false, false),
        2 => (false, false),
        3 => (true, false),
        4 => (false, true),
        5 => (true, true),
        _ => (true, false),
    };
    if !mips {
        min_f = h.min_filter != 0;
        mip_f = false;
    }
    let mut mag_f = h.mag_filter != 0;
    let an = match h.max_aniso {
        1 => 2,
        2 => 4,
        _ => 1,
    };
    let mut aniso = 1;
    if mips && an > 1 {
        min_f = true;
        mip_f = true;
        mag_f = true;
        aniso = an;
    }
    let sampler = rs.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("gx"),
        address_mode_u: gx_wrap(h.wrap_s),
        address_mode_v: gx_wrap(h.wrap_t),
        mag_filter: lin(mag_f),
        min_filter: lin(min_f),
        mipmap_filter: lin(mip_f),
        lod_min_clamp: if mips { h.min_lod.max(0.0) } else { 0.0 },
        lod_max_clamp: if mips { h.max_lod.max(h.min_lod.max(0.0)) } else { 32.0 },
        anisotropy_clamp: aniso,
        ..Default::default()
    });
    (tex.create_view(&Default::default()), sampler, h.lod_bias.clamp(-4.0, 3.99))
}

#[allow(clippy::too_many_arguments)]
fn material_bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    p: &GpuPart,
    m: &cubify_formats::bmd::Material,
    swaps: &HashMap<(usize, usize), u16>,
    textures: &[Option<(wgpu::TextureView, wgpu::Sampler, f32)>],
    fallback: (&wgpu::TextureView, &wgpu::Sampler),
    fb: Option<(&wgpu::TextureView, &wgpu::Sampler)>,
) -> wgpu::BindGroup {
    let pick = |k: usize| -> (&wgpu::TextureView, &wgpu::Sampler) {
        if let Some(fb) = fb.filter(|_| p.fb_slots[k]) {
            return fb;
        }
        let ti = swaps.get(&(p.material, k)).copied().or(m.tex_no[k]);
        match ti.and_then(|t| textures.get(t as usize)).and_then(|t| t.as_ref()) {
            Some((v, s, _)) => (v, s),
            None => fallback,
        }
    };
    let tex: Vec<_> = (0..8).map(pick).collect();
    let mut entries = vec![wgpu::BindGroupEntry { binding: 0, resource: uni_binding(&p.uniforms) }];
    for k in 0..8u32 {
        entries.push(wgpu::BindGroupEntry { binding: 1 + k, resource: wgpu::BindingResource::TextureView(tex[k as usize].0) });
    }
    for k in 0..8u32 {
        entries.push(wgpu::BindGroupEntry { binding: 9 + k, resource: wgpu::BindingResource::Sampler(tex[k as usize].1) });
    }
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("material"), layout, entries: &entries })
}

fn ray_triangle(o: [f32; 3], d: [f32; 3], a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> Option<f32> {
    let sub = |x: [f32; 3], y: [f32; 3]| [x[0] - y[0], x[1] - y[1], x[2] - y[2]];
    let cross = |x: [f32; 3], y: [f32; 3]| [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]];
    let dot = |x: [f32; 3], y: [f32; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let t = sub(o, a);
    let u = dot(t, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(t, e1);
    let v = dot(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let dist = dot(e2, q) * inv;
    (dist > 1e-4).then_some(dist)
}

fn interleave(part: &DrawPart) -> Vec<f32> {
    let n = part.positions.len();
    let mut out = Vec::with_capacity(n * FLOATS_PER_VERTEX);
    for i in 0..n {
        out.extend_from_slice(&part.positions[i]);
        out.extend_from_slice(&part.normals[i]);
        out.extend_from_slice(&part.color0[i]);
        out.extend_from_slice(&part.color1[i]);
        for k in 0..8 {
            let uv = part.uvs[k].as_ref().and_then(|u| u.get(i)).copied().unwrap_or([0.0, 0.0]);
            out.extend_from_slice(&uv);
        }
    }
    out
}

fn light_perspective(fovy: f32, aspect: f32, s_s: f32, s_t: f32, t_s: f32, t_t: f32) -> [f32; 16] {
    let c = 1.0 / (fovy * std::f32::consts::PI / 360.0).tan();
    [c / aspect * s_s, 0.0, -t_s, 0.0, 0.0, c * s_t, -t_t, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}

fn mul44(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut r = [0.0; 16];
    for i in 0..4 {
        for j in 0..4 {
            let mut v = 0.0;
            for k in 0..4 {
                v += a[i * 4 + k] * b[k * 4 + j];
            }
            r[i * 4 + j] = v;
        }
    }
    r
}

fn do_look_at(eye: [f32; 3], ctr: [f32; 3]) -> [f32; 16] {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let norm = |a: [f32; 3]| {
        let l = dot(a, a).sqrt();
        if l == 0.0 { a } else { [a[0] / l, a[1] / l, a[2] / l] }
    };
    let z = norm(sub(eye, ctr));
    let mut x = cross([0.0, 1.0, 0.0], z);
    if dot(x, x).sqrt() < 1e-6 {
        x = cross([-z[1], 0.0, 0.0], z);
    }
    let x = norm(x);
    let y = norm(cross(z, x));
    [x[0], x[1], x[2], -dot(x, eye), y[0], y[1], y[2], -dot(y, eye), z[0], z[1], z[2], -dot(z, eye), 0.0, 0.0, 0.0, 1.0]
}

fn mul_col(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut r = [0.0f32; 16];
    for c in 0..4 {
        for row in 0..4 {
            r[c * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[c * 4 + k]).sum();
        }
    }
    r
}
