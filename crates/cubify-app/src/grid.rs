//! The floor grid, drawn in the 3D scene after the models: lines tested against the depth (so models hide them, as in
//! Blender) and blended, fading with distance from the camera's target.
use eframe::egui_wgpu::{self, wgpu};
use wgpu::util::DeviceExt;

const SHADER: &str = r#"
struct U { vp: mat4x4<f32>, centre: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
struct VIn { @location(0) pos: vec3<f32>, @location(1) col: vec4<f32> };
struct VOut { @builtin(position) p: vec4<f32>, @location(0) col: vec4<f32>, @location(1) w: vec3<f32> };
@vertex fn vs(v: VIn) -> VOut {
    var o: VOut;
    o.p = u.vp * vec4<f32>(v.pos, 1.0);
    o.col = v.col;
    o.w = v.pos;
    return o;
}
@fragment fn fs(i: VOut) -> @location(0) vec4<f32> {
    let d = distance(i.w.xz, u.centre.xz) / u.centre.w;
    let fade = clamp(1.0 - d, 0.0, 1.0);
    return vec4<f32>(i.col.rgb, i.col.a * fade * fade);
}
"#;

pub struct Grid {
    pipe: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    group: wgpu::BindGroup,
}

fn bytes(v: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

impl Grid {
    pub fn new(rs: &egui_wgpu::RenderState, color: wgpu::TextureFormat, depth: wgpu::TextureFormat) -> Self {
        let device = &rs.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("grid"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("grid"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("grid"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("grid"),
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
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::LineList, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("grid"), size: 80, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("grid"), layout: &layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }] });
        Self { pipe, ubuf, group }
    }

    /// `centre` = the camera's target, `reach` = how far out the lines fade away.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, rs: &egui_wgpu::RenderState, encoder: &mut wgpu::CommandEncoder, color: &wgpu::TextureView, depth: &wgpu::TextureView, vp: &[f32; 16], centre: [f32; 3], reach: f32, lines: &[([f32; 3], [f32; 3], [f32; 4])]) {
        if lines.is_empty() {
            return;
        }
        let mut u = vp.to_vec();
        u.extend_from_slice(&[centre[0], centre[1], centre[2], reach.max(1.0)]);
        rs.queue.write_buffer(&self.ubuf, 0, bytes(&u));
        let mut v = Vec::with_capacity(lines.len() * 14);
        for (a, b, c) in lines {
            v.extend_from_slice(a);
            v.extend_from_slice(c);
            v.extend_from_slice(b);
            v.extend_from_slice(c);
        }
        let vb = rs.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("grid"), contents: bytes(&v), usage: wgpu::BufferUsages::VERTEX });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("grid"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: color, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }), stencil_ops: None }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.pipe);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_vertex_buffer(0, vb.slice(..));
        pass.draw(0..(lines.len() * 2) as u32, 0..1);
    }
}
