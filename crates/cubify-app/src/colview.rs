use std::collections::BTreeMap;

use cubify_formats::kcl::{self, Code, Kind};
use eframe::egui_wgpu::{self, wgpu};
use wgpu::util::DeviceExt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum By {
    #[default]
    Kind,
    Ground,
    Att0,
    Wall,
    Sound,
    Room,
}

impl By {
    pub const ALL: [By; 6] = [By::Kind, By::Ground, By::Att0, By::Wall, By::Sound, By::Room];
    pub fn label(self) -> &'static str {
        match self {
            By::Kind => "Floor / wall / roof",
            By::Ground => "Ground code",
            By::Att0 => "Attribute 0 (surface)",
            By::Wall => "Wall code",
            By::Sound => "Sound code",
            By::Room => "Room number",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            By::Kind => "kind",
            By::Ground => "ground",
            By::Att0 => "att0",
            By::Wall => "wall",
            By::Sound => "sound",
            By::Room => "room",
        }
    }
    pub fn of(self, c: &Code) -> u32 {
        match self {
            By::Kind => 0,
            By::Ground => c.ground(),
            By::Att0 => c.att0(),
            By::Wall => c.wall(),
            By::Sound => c.sound(),
            By::Room => c.room(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ColFile {
    pub name: String,
    pub kcl: kcl::Kcl,
    pub codes: Vec<Code>,
    pub has_plc: bool,
    pub visible: bool,
}

impl ColFile {
    pub fn code(&self, i: usize) -> Code {
        self.codes.get(self.kcl.attr[i] as usize).copied().unwrap_or_default()
    }
    pub fn over_limit(&self) -> bool {
        self.kcl.prisms > kcl::PRISM_LIMIT
    }
    pub fn counts(&self, by: By) -> BTreeMap<u32, usize> {
        let mut m = BTreeMap::new();
        for i in 0..self.kcl.tris.len() {
            *m.entry(by.of(&self.code(i))).or_insert(0) += 1;
        }
        m
    }
    pub fn kinds(&self) -> [usize; 5] {
        let mut k = [0usize; 5];
        for i in 0..self.kcl.tris.len() {
            k[slot(self, i)] += 1;
        }
        k
    }
}

fn slot(f: &ColFile, i: usize) -> usize {
    let c = f.code(i);
    if c.water() {
        3
    } else if c.link_through() {
        4
    } else {
        match kcl::kind(f.kcl.normals[i]) {
            Kind::Floor => 0,
            Kind::Wall => 1,
            Kind::Roof => 2,
        }
    }
}

pub const KIND_NAMES: [&str; 5] = ["Floor", "Wall", "Roof", "Water", "Link walks through"];
pub const KIND_COLS: [[f32; 3]; 5] = [[0.30, 0.85, 0.35], [0.30, 0.55, 1.00], [0.80, 0.40, 0.90], [0.15, 0.90, 0.95], [0.60, 0.60, 0.60]];

pub fn code_col(v: u32) -> [f32; 3] {
    if v == 0 {
        return [0.78, 0.78, 0.74];
    }
    let h = (v as f32 * 0.618_034).fract();
    let (r, g, b) = hsv(h, 0.75, 0.95);
    [r, g, b]
}

fn hsv(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    match i as i32 % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

#[derive(Default)]
pub struct ColState {
    pub files: Vec<ColFile>,
    pub show: bool,
    pub by: By,
    pub xray: bool,
    pub only: Option<u32>,
    pub version: u64,
}

impl ColState {
    pub fn add(&mut self, name: String, kcl_bytes: &[u8], plc: Option<&[u8]>) -> Result<(), String> {
        let k = kcl::read_kcl(kcl_bytes).map_err(|e| format!("{name}: {e}"))?;
        let (codes, has_plc) = match plc {
            Some(p) => (kcl::read_plc(p).map_err(|e| format!("{name}: {e}"))?, true),
            None => (Vec::new(), false),
        };
        self.files.retain(|f| f.name != name);
        self.files.push(ColFile { name, kcl: k, codes, has_plc, visible: true });
        self.version += 1;
        Ok(())
    }
    pub fn clear(&mut self) {
        self.files.clear();
        self.version += 1;
    }
    pub fn touch(&mut self) {
        self.version += 1;
    }

    fn vertices(&self) -> Vec<f32> {
        let mut v = Vec::new();
        for f in self.files.iter().filter(|f| f.visible) {
            for (i, t) in f.kcl.tris.iter().enumerate() {
                let code = f.code(i);
                let val = self.by.of(&code);
                if let Some(o) = self.only {
                    if self.by != By::Kind && val != o {
                        continue;
                    }
                    if self.by == By::Kind && slot(f, i) as u32 != o {
                        continue;
                    }
                }
                let base = if self.by == By::Kind { KIND_COLS[slot(f, i)] } else { code_col(val) };
                let n = f.kcl.normals[i];
                let shade = 0.62 + 0.38 * (0.35 * n[0] + 0.85 * n[1].abs() + 0.4 * n[2]).abs().min(1.0);
                let a = if self.xray { 0.38 } else { 0.62 };
                for p in t {
                    v.extend_from_slice(&[p[0], p[1], p[2], base[0] * shade, base[1] * shade, base[2] * shade, a]);
                }
            }
        }
        v
    }
}

const SHADER: &str = r#"
struct U { vp: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: U;
struct VIn { @location(0) pos: vec3<f32>, @location(1) col: vec4<f32> };
struct VOut { @builtin(position) p: vec4<f32>, @location(0) col: vec4<f32> };
@vertex fn vs(v: VIn) -> VOut {
    var o: VOut;
    o.p = u.vp * vec4<f32>(v.pos, 1.0);
    o.col = v.col;
    return o;
}
@fragment fn fs(i: VOut) -> @location(0) vec4<f32> { return i.col; }
"#;

pub struct ColView {
    pipe: wgpu::RenderPipeline,
    pipe_xray: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    group: wgpu::BindGroup,
    buf: Option<(wgpu::Buffer, u32, u64, By, bool, Option<u32>)>,
}

fn bytes(v: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

impl ColView {
    pub fn new(rs: &egui_wgpu::RenderState, color: wgpu::TextureFormat, depth: wgpu::TextureFormat) -> Self {
        let device = &rs.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("collision"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("collision"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("collision"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let make = |xray: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("collision"),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout { array_stride: 28, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4] }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: color, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth,
                    depth_write_enabled: false,
                    depth_compare: if xray { wgpu::CompareFunction::Always } else { wgpu::CompareFunction::LessEqual },
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState { constant: -8, slope_scale: -1.0, clamp: 0.0 },
                }),
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        let pipe = make(false);
        let pipe_xray = make(true);
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("collision"), size: 64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("collision"), layout: &layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }] });
        Self { pipe, pipe_xray, ubuf, group, buf: None }
    }

    pub fn draw(&mut self, rs: &egui_wgpu::RenderState, encoder: &mut wgpu::CommandEncoder, color: &wgpu::TextureView, depth: &wgpu::TextureView, vp: &[f32; 16], st: &ColState) {
        if !st.show || st.files.is_empty() {
            return;
        }
        let stale = !matches!(&self.buf, Some((_, _, v, by, x, o)) if *v == st.version && *by == st.by && *x == st.xray && *o == st.only);
        if stale {
            let v = st.vertices();
            if v.is_empty() {
                self.buf = None;
                return;
            }
            let b = rs.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("collision"), contents: bytes(&v), usage: wgpu::BufferUsages::VERTEX });
            self.buf = Some((b, (v.len() / 7) as u32, st.version, st.by, st.xray, st.only));
        }
        let Some((b, n, ..)) = &self.buf else { return };
        rs.queue.write_buffer(&self.ubuf, 0, bytes(vp));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("collision"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(if st.xray { &self.pipe_xray } else { &self.pipe });
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_vertex_buffer(0, b.slice(..));
        pass.draw(0..*n, 0..1);
    }
}
