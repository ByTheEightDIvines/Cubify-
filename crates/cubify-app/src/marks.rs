use eframe::egui_wgpu::{self, wgpu};
use wgpu::util::DeviceExt;

#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub mtx: [f32; 16],
    pub col: [f32; 4],
}

const SHADER: &str = r#"
struct U { vp: mat4x4<f32>, eye: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) m0: vec4<f32>, @location(2) m1: vec4<f32>, @location(3) m2: vec4<f32>, @location(4) m3: vec4<f32>,
    @location(5) col: vec4<f32>,
};
struct VOut { @builtin(position) p: vec4<f32>, @location(0) col: vec4<f32> };
@vertex fn vs(v: VIn) -> VOut {
    let model = mat4x4<f32>(v.m0, v.m1, v.m2, v.m3);
    let c = v.m3.xyz;
    let s = max(22.0, distance(c, u.eye.xyz) * 0.008);
    var o: VOut;
    o.p = u.vp * (model * vec4<f32>(v.pos * s, 1.0));
    o.col = v.col;
    return o;
}
@fragment fn fs(i: VOut) -> @location(0) vec4<f32> { return i.col; }
"#;

fn cube() -> Vec<f32> {
    let c: [[f32; 3]; 8] = [[-1., -1., -1.], [1., -1., -1.], [1., 1., -1.], [-1., 1., -1.], [-1., -1., 1.], [1., -1., 1.], [1., 1., 1.], [-1., 1., 1.]];
    let f: [[usize; 4]; 6] = [[0, 1, 2, 3], [4, 5, 6, 7], [0, 1, 5, 4], [2, 3, 7, 6], [1, 2, 6, 5], [0, 3, 7, 4]];
    let mut v = Vec::new();
    for q in f {
        for k in [0, 1, 2, 0, 2, 3] {
            v.extend_from_slice(&c[q[k]]);
        }
    }
    v.extend_from_slice(&[0.0, 1.2, 1.0, 0.0, 1.2, 3.2, 0.6, 1.2, 1.0, 0.0, 1.2, 1.0, 0.0, 1.2, 3.2, -0.6, 1.2, 1.0]);
    v
}

pub struct Marks {
    pipe: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    group: wgpu::BindGroup,
    cube: wgpu::Buffer,
    n: u32,
}

fn bytes(v: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

impl Marks {
    pub fn new(rs: &egui_wgpu::RenderState, color: wgpu::TextureFormat, depth: wgpu::TextureFormat) -> Self {
        let device = &rs.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("marks"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("marks"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("marks"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let inst_attrs = wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4];
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("marks"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[
                    wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x3] },
                    wgpu::VertexBufferLayout { array_stride: 80, step_mode: wgpu::VertexStepMode::Instance, attributes: &inst_attrs },
                ],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: color, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("marks"), size: 80, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("marks"), layout: &layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }] });
        let v = cube();
        let cube = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("cube"), contents: bytes(&v), usage: wgpu::BufferUsages::VERTEX });
        Self { pipe, ubuf, group, cube, n: (v.len() / 3) as u32 }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, rs: &egui_wgpu::RenderState, encoder: &mut wgpu::CommandEncoder, color: &wgpu::TextureView, depth: &wgpu::TextureView, vp: &[f32; 16], eye: [f32; 3], marks: &[Mark]) {
        if marks.is_empty() {
            return;
        }
        let mut u = vp.to_vec();
        u.extend_from_slice(&[eye[0], eye[1], eye[2], 1.0]);
        rs.queue.write_buffer(&self.ubuf, 0, bytes(&u));
        let mut inst = Vec::with_capacity(marks.len() * 20);
        for m in marks {
            inst.extend_from_slice(&m.mtx);
            inst.extend_from_slice(&m.col);
        }
        let ib = rs.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("marks"), contents: bytes(&inst), usage: wgpu::BufferUsages::VERTEX });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("marks"),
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
        pass.set_vertex_buffer(0, self.cube.slice(..));
        pass.set_vertex_buffer(1, ib.slice(..));
        pass.draw(0..self.n, 0..marks.len() as u32);
    }
}
