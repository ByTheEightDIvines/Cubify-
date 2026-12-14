use eframe::egui_wgpu::{self, wgpu};
use wgpu::util::DeviceExt;

pub const FLOOR: [f32; 3] = [0.1, 0.95, 0.2];
pub const CEILING: [f32; 3] = [1.0, 0.15, 0.15];
pub const WALL: [f32; 3] = [0.2, 0.45, 1.0];
pub const SELECTED: [f32; 3] = [1.0, 0.85, 0.1];

pub struct ColState {
    pub show: bool,
    pub alpha: f32,
    pub verts: Vec<f32>,
    pub files: usize,
    pub version: u64,
}

impl Default for ColState {
    fn default() -> Self {
        Self { show: false, alpha: 0.45, verts: Vec::new(), files: 0, version: 0 }
    }
}

impl ColState {
    pub fn add(&mut self, c: &crate::weather::Collision) {
        let (v, t) = (&c.v, &c.t);
        for tri in t.chunks_exact(3) {
            let p: Vec<[f32; 3]> = tri.iter().map(|&i| {
                let o = i as usize * 3;
                [v[o] as f32, v[o + 1] as f32, v[o + 2] as f32]
            }).collect();
            let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let w = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
            let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let y = if l > 0.0 { n[1] / l } else { 0.0 };
            let rgb = if y > 0.7 { FLOOR } else if y < -0.7 { CEILING } else { WALL };
            for q in &p {
                self.verts.extend_from_slice(&[q[0], q[1], q[2], rgb[0], rgb[1], rgb[2]]);
            }
        }
        self.files += 1;
        self.version += 1;
    }
    /// An edited collision file: its current triangles, the selected ones in yellow.
    pub fn add_kcl(&mut self, k: &cubify_formats::kcl::Kcl, sel: &[bool]) {
        for i in 0..k.prisms.len() {
            let Some(p) = k.tri(i) else { continue };
            let y = k.normal(i).map(|n| n[1]).unwrap_or(0.0);
            let rgb = if sel.get(i).copied().unwrap_or(false) { SELECTED } else if y > 0.7 { FLOOR } else if y < -0.7 { CEILING } else { WALL };
            for q in &p {
                self.verts.extend_from_slice(&[q[0], q[1], q[2], rgb[0], rgb[1], rgb[2]]);
            }
        }
        self.files += 1;
        self.version += 1;
    }
    pub fn triangles(&self) -> usize {
        self.verts.len() / 18
    }
}

const SHADER: &str = r#"
struct U { vp: mat4x4<f32>, a: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
struct VIn { @location(0) pos: vec3<f32>, @location(1) col: vec3<f32> };
struct VOut { @builtin(position) p: vec4<f32>, @location(0) col: vec3<f32> };
@vertex fn vs(v: VIn) -> VOut {
    var o: VOut;
    o.p = u.vp * vec4<f32>(v.pos, 1.0);
    o.col = v.col;
    return o;
}
@fragment fn fs(i: VOut) -> @location(0) vec4<f32> { return vec4<f32>(i.col, u.a.x); }
"#;

pub struct ColView {
    pipe: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    group: wgpu::BindGroup,
    buf: Option<(wgpu::Buffer, u32, u64)>,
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
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("collision"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("collision"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout { array_stride: 24, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3] }],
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
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: -2, slope_scale: -2.0, clamp: 0.0 },
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("collision"), size: 80, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("collision"), layout: &layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }] });
        Self { pipe, ubuf, group, buf: None }
    }

    pub fn draw(&mut self, rs: &egui_wgpu::RenderState, encoder: &mut wgpu::CommandEncoder, color: &wgpu::TextureView, depth: &wgpu::TextureView, vp: &[f32; 16], st: &ColState) {
        if !st.show || st.verts.is_empty() {
            return;
        }
        if !matches!(&self.buf, Some((_, _, v)) if *v == st.version) {
            let b = rs.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("collision"), contents: bytes(&st.verts), usage: wgpu::BufferUsages::VERTEX });
            self.buf = Some((b, (st.verts.len() / 6) as u32, st.version));
        }
        let Some((b, n, _)) = &self.buf else { return };
        let mut u = vp.to_vec();
        u.extend_from_slice(&[st.alpha.clamp(0.0, 1.0), 0.0, 0.0, 0.0]);
        rs.queue.write_buffer(&self.ubuf, 0, bytes(&u));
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
        pass.set_pipeline(&self.pipe);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_vertex_buffer(0, b.slice(..));
        pass.draw(0..*n, 0..1);
    }
}
