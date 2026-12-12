use std::collections::HashMap;

use cubify_formats::gxtex;
use eframe::egui_wgpu::{self, wgpu};

use crate::sky::{project_fb, SkyState};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FxBlend {
    Alpha,
    Add,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FxDepth {
    Always,
    LessEqual,
    GreaterEqual,
}

#[derive(Clone, Debug)]
pub struct FxBatch {
    pub mode: u32,
    pub blend: FxBlend,
    pub depth: FxDepth,
    pub tex: [Option<(String, bool)>; 3],
    pub c0: [f32; 4],
    pub c1: [f32; 4],
    pub verts: Vec<f32>,
}

const SHADER: &str = r#"
struct U { vp: mat4x4<f32>, c0: vec4<f32>, c1: vec4<f32>, mode: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var t0: texture_2d<f32>;
@group(0) @binding(2) var t1: texture_2d<f32>;
@group(0) @binding(3) var t2: texture_2d<f32>;
@group(0) @binding(4) var s0: sampler;
@group(0) @binding(5) var s1: sampler;
@group(0) @binding(6) var s2: sampler;
struct VIn { @location(0) pos: vec3<f32>, @location(1) c: vec4<f32>, @location(2) uv: vec2<f32> };
struct VOut { @builtin(position) p: vec4<f32>, @location(0) c: vec4<f32>, @location(1) uv: vec2<f32> };
@vertex fn vs(v: VIn) -> VOut { var o: VOut; o.c = v.c; o.uv = v.uv; o.p = u.vp * vec4<f32>(v.pos, 1.0); return o; }
@fragment fn fs(i: VOut) -> @location(0) vec4<f32> {
    let m = i32(u.mode.x);
    var o: vec4<f32>;
    let a = textureSample(t0, s0, i.uv);
    let b = textureSample(t1, s1, i.uv);
    let c = textureSample(t2, s2, i.uv);
    if (m == 0) { o = i.c; }
    else if (m == 1) { o = vec4<f32>(clamp(a.rgb + u.c0.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), u.c0.a * b.a * c.a); }
    else if (m == 2) { o = vec4<f32>(mix(u.c1.rgb, u.c0.rgb, a.rgb), u.c0.a * a.a); }
    else if (m == 3) { o = vec4<f32>(i.c.rgb * a.rgb, i.c.a * a.a); }
    else { o = vec4<f32>(mix(u.c1.rgb, i.c.rgb, a.rgb), i.c.a * a.a); }
    if (o.a <= 0.0) { discard; }
    return o;
}
"#;

pub struct Fx {
    layout: wgpu::BindGroupLayout,
    pipelines: HashMap<(FxBlend, FxDepth), wgpu::RenderPipeline>,
    module: wgpu::ShaderModule,
    pipe_layout: wgpu::PipelineLayout,
    textures: HashMap<(String, bool), Option<(wgpu::TextureView, wgpu::Sampler)>>,
    white: (wgpu::TextureView, wgpu::Sampler),
}

impl Fx {
    pub fn new(rs: &egui_wgpu::RenderState) -> Self {
        let device = &rs.device;
        let mut entries = vec![wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }];
        for k in 0..3 {
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: 1 + k,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            });
        }
        for k in 0..3 {
            entries.push(wgpu::BindGroupLayoutEntry { binding: 4 + k, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None });
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("fx"), entries: &entries });
        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("fx"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("fx"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let white_tex = gxtex::Texture {
            name: "white".into(),
            header: Default::default(),
            levels: vec![gxtex::Level { width: 1, height: 1, rgba: vec![255; 4] }],
        };
        let w = crate::viewport::upload_texture(rs, &white_tex);
        Self { layout, pipelines: HashMap::new(), module, pipe_layout, textures: HashMap::new(), white: (w.0, w.1) }
    }

    fn pipeline(&mut self, device: &wgpu::Device, b: FxBlend, dz: FxDepth) {
        if self.pipelines.contains_key(&(b, dz)) {
            return;
        }
        let (src, dst) = match b {
            FxBlend::Alpha => (wgpu::BlendFactor::SrcAlpha, wgpu::BlendFactor::OneMinusSrcAlpha),
            FxBlend::Add => (wgpu::BlendFactor::SrcAlpha, wgpu::BlendFactor::One),
        };
        let comp = wgpu::BlendComponent { src_factor: src, dst_factor: dst, operation: wgpu::BlendOperation::Add };
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32x2];
        let p = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fx"),
            layout: Some(&self.pipe_layout),
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout { array_stride: 36, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: Some(wgpu::BlendState { color: comp, alpha: comp }), write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: match dz {
                    FxDepth::Always => wgpu::CompareFunction::Always,
                    FxDepth::LessEqual => wgpu::CompareFunction::LessEqual,
                    FxDepth::GreaterEqual => wgpu::CompareFunction::GreaterEqual,
                },
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        self.pipelines.insert((b, dz), p);
    }

    pub fn prepare(&mut self, rs: &egui_wgpu::RenderState, batches: &[FxBatch], btis: &HashMap<String, gxtex::Texture>) {
        for b in batches {
            self.pipeline(&rs.device, b.blend, b.depth);
            for (name, own) in b.tex.iter().flatten() {
                let k = (name.clone(), *own);
                if !self.textures.contains_key(&k) {
                    let up = btis.get(name).filter(|t| !t.levels.is_empty()).map(|t| {
                        let mut t = t.clone();
                        if !own {
                            t.header.wrap_s = 0;
                            t.header.wrap_t = 0;
                        }
                        let (v, s, _) = crate::viewport::upload_texture(rs, &t);
                        (v, s)
                    });
                    self.textures.insert(k, up);
                }
            }
        }
    }

    pub fn has(&self, b: &FxBatch) -> bool {
        b.tex.iter().flatten().all(|(n, o)| self.textures.get(&(n.clone(), *o)).is_some_and(|t| t.is_some()))
    }

    pub fn draw<'a>(&'a self, rs: &egui_wgpu::RenderState, pass: &mut wgpu::RenderPass<'a>, vp: &[f32; 16], batches: &[FxBatch]) {
        use wgpu::util::DeviceExt;
        for b in batches.iter().filter(|b| !b.verts.is_empty() && self.has(b)) {
            let mut u: Vec<f32> = vp.to_vec();
            u.extend_from_slice(&b.c0);
            u.extend_from_slice(&b.c1);
            u.extend_from_slice(&[b.mode as f32, 0.0, 0.0, 0.0]);
            let ub = rs.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("fx"), contents: &bytes(&u), usage: wgpu::BufferUsages::UNIFORM });
            let vb = rs.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("fx"), contents: &bytes(&b.verts), usage: wgpu::BufferUsages::VERTEX });
            let tex = |k: usize| match &b.tex[k] {
                Some((n, o)) => self.textures[&(n.clone(), *o)].as_ref().expect("checked"),
                None => &self.white,
            };
            let entries = [
                wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&tex(0).0) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&tex(1).0) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&tex(2).0) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&tex(0).1) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&tex(1).1) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&tex(2).1) },
            ];
            let bind = rs.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("fx"), layout: &self.layout, entries: &entries });
            pass.set_pipeline(&self.pipelines[&(b.blend, b.depth)]);
            pass.set_bind_group(0, &bind, &[]);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.draw(0..(b.verts.len() / 9) as u32, 0..1);
        }
    }
}

fn bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_ne_bytes()).collect()
}

pub fn cam_rot(view: &[f32; 16], v: [f32; 3]) -> [f32; 3] {
    let m = view;
    [m[0] * v[0] + m[1] * v[1] + m[2] * v[2], m[4] * v[0] + m[5] * v[1] + m[6] * v[2], m[8] * v[0] + m[9] * v[1] + m[10] * v[2]]
}

fn rot_z(v: [f32; 3], a: f32) -> [f32; 3] {
    [v[0] * a.cos() - v[1] * a.sin(), v[0] * a.sin() + v[1] * a.cos(), v[2]]
}

pub struct SkyFxIn<'a> {
    pub eye: [f32; 3],
    pub at: [f32; 3],
    pub view: [f32; 16],
    pub vp: [f32; 16],
    pub size: [f32; 2],
    pub fov_deg: f32,
    pub hour: f32,
    pub date: u32,
    pub stage_name: &'a str,
    pub moon: [f32; 3],
}

pub fn sky_fx(k: &SkyState, i: &SkyFxIn) -> Vec<FxBatch> {
    let mut out = Vec::new();
    let t = (i.hour.rem_euclid(24.0)) * 15.0;
    let eye = i.eye;
    let mut wd = (i.date % 8) as usize;
    if t < 180.0 {
        wd = if wd != 0 { wd - 1 } else { 7 };
    }
    let fwd = {
        let d = [i.at[0] - eye[0], i.at[1] - eye[1], i.at[2] - eye[2]];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-9);
        [d[0] / l, d[1] / l, d[2] / l]
    };
    let moon_off = i.moon;
    let moon_c = [eye[0] + moon_off[0], eye[1] + moon_off[1], eye[2] + moon_off[2]];
    let sn = i.stage_name.to_ascii_uppercase();
    if k.star_n > 0 {
        let fovf = (i.fov_deg / 45.0).min(1.0);
        let zoom = 1.0 - fovf;
        let f = 0.28 * (1.0 - zoom);
        let tri: Vec<[f32; 3]> = [[0.0, f, 0.0], [f, -0.5 * f, 0.0], [-f, -0.5 * f, 0.0]].iter().map(|v| cam_rot(&i.view, *v)).collect();
        const HOKUTO: [[f32; 3]; 13] = [
            [15283.0, 31005.0, -17919.0], [13525.0, 28369.0, -22265.0], [8300.0, 31884.0, -20507.0], [3906.0, 31005.0, -23144.0], [-439.0, 30127.0, -17919.0],
            [-7421.0, 31005.0, 18798.0], [-10937.0, 28000.0, 15000.0], [-10000.0, 24902.0, 18400.0], [-9400.0, 22500.0, 15900.0], [-9179.0, 21300.0, 14300.0],
            [-10300.0, 22000.0, 21000.0], [-16000.0, 25500.0, 20000.0], [0.0, 30000.0, 19000.0],
        ];
        const COL: [[f32; 3]; 4] = [[255.0, 190.0, 200.0], [200.0, 255.0, 190.0], [200.0, 190.0, 255.0], [255.0, 255.0, 255.0]];
        let (mpx, mpy, mfront) = project_fb(&i.vp, moon_c, i.size[0], i.size[1]);
        let howl = sn == "F_SP200";
        let mut thr = if howl { 180.0 } else { 80.0 } + 700.0 * zoom * zoom;
        if wd == 4 && !howl {
            thr = 0.0;
        }
        let mut v = Vec::new();
        let (mut s48, mut s44, mut f28): (u32, u32, f32) = (0, 0, 0.0);
        let sp2c = 300.0f32;
        for n in 0..k.star_n {
            let (sp, size, col, alpha);
            if n < 13 {
                sp = HOKUTO[n];
                let mut s = if n <= 4 { 540.0 } else { 400.0 } + 1.0;
                s -= zoom * 0.5 * s;
                size = s;
                col = [160.0, 140.0, 150.0];
                alpha = 195.0;
            } else {
                size = 0.8 + 1.0 * (0.03125 * (n & 31) as f32);
                let kk = 1.0 - 0.004950495 * f28;
                let ang = ((s48 as i64 - 0x8000) as i32) as f32 * std::f32::consts::PI / 32768.0;
                sp = [kk * (sp2c * -ang.sin()), 45.0 + f28, kk * (sp2c * ang.cos())];
                s48 = (s48 + s44) & 0xFFFF;
                s44 = (s44 + 2250) & 0xFFFF;
                let mut q = f28 / 200.0;
                q = q * q * q;
                f28 += 1.0 + 3.0 * q;
                if f28 > 200.0 {
                    f28 = 20.0 * (n as f32 / 1200.0);
                }
                col = COL[n & 3];
                alpha = 70.0 + (n & 63) as f32 * 2.0;
            }
            let c = [eye[0] + sp[0], eye[1] + sp[1], eye[2] + sp[2]];
            let (px, py, pfront) = project_fb(&i.vp, c, i.size[0], i.size[1]);
            if pfront && mfront && ((px - mpx).powi(2) + (py - mpy).powi(2)).sqrt() <= thr {
                continue;
            }
            for t in &tri {
                v.extend_from_slice(&[c[0] + size * t[0], c[1] + size * t[1], c[2] + size * t[2], col[0] / 255.0, col[1] / 255.0, col[2] / 255.0, alpha / 255.0, 0.0, 0.0]);
            }
        }
        out.push(FxBatch { mode: 0, blend: FxBlend::Alpha, depth: FxDepth::Always, tex: [None, None, None], c0: [0.0; 4], c1: [0.0; 4], verts: v });
    }
    if k.moon_alpha > 0.0 && wd != 4 {
        let (ti, flip): (usize, f32) = match wd {
            0 => (0, 1.0),
            1 => (1, 1.0),
            2 => (2, 1.0),
            3 => (3, 1.0),
            5 => (3, -1.0),
            6 => (2, -1.0),
            _ => (1, -1.0),
        };
        let cam_theta = fwd[0].atan2(fwd[2]);
        let moon_theta = moon_off[0].atan2(moon_off[2]);
        let mut rot = (45.0 + 360.0 * ((moon_theta - cam_theta) / -(std::f32::consts::PI * 2.0))).to_radians();
        let mut size = if sn == "F_SP127" { 11000.0 } else if sn == "F_SP200" { 10000.0 } else { 8000.0 };
        const DAYSCALE: [f32; 8] = [1.0, 0.83, 0.6, 0.78, 1.0, 0.78, 0.6, 0.83];
        let quad = |sz: f32, r: f32, corner2: [f32; 2]| -> Vec<f32> {
            let pts = [[-sz * flip, sz], [sz * flip, sz], corner2, [-sz * flip, -sz]];
            let p: Vec<[f32; 3]> = pts.iter().map(|xy| cam_rot(&i.view, rot_z([xy[0], xy[1], 0.0], r))).map(|o| [moon_c[0] + o[0], moon_c[1] + o[1], moon_c[2] + o[2]]).collect();
            const UV: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            let mut v = Vec::new();
            for kk in [0, 1, 2, 0, 2, 3] {
                v.extend_from_slice(&[p[kk][0], p[kk][1], p[kk][2], 1.0, 1.0, 1.0, 1.0, UV[kk][0], UV[kk][1]]);
            }
            v
        };
        out.push(FxBatch {
            mode: 1,
            blend: FxBlend::Alpha,
            depth: FxDepth::Always,
            tex: [Some(("f_moon".into(), false)), Some(("f_moon_a".into(), false)), Some((format!("f_moon_a_a0{ti}"), false))],
            c0: [0.0, 0.0, 0.0, k.moon_alpha],
            c1: [0.0; 4],
            verts: quad(size, rot, [size * flip, -size]),
        });
        rot += (50.0 * flip).to_radians();
        size *= 2.3;
        out.push(FxBatch {
            mode: 2,
            blend: FxBlend::Add,
            depth: FxDepth::Always,
            tex: [Some(("ball32_i4".into(), false)), None, None],
            c0: [1.0, 1.0, 207.0 / 255.0, 40.0 / 255.0 * k.moon_alpha],
            c1: [197.0 / 255.0, 105.0 / 255.0, 35.0 / 255.0, 1.0],
            verts: quad(size, rot, [size * flip * DAYSCALE[wd], -size * DAYSCALE[wd]]),
        });
    }
    out
}

pub fn lens_flare(k: &SkyState, rot1: u16, rot2: u16, eye: [f32; 3], at: [f32; 3], view: &[f32; 16]) -> Vec<FxBatch> {
    let mut out = Vec::new();
    if k.vis < 0.1 {
        return out;
    }
    let n = |a: [f32; 3]| {
        let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        if l == 0.0 {
            a
        } else {
            [a[0] / l, a[1] / l, a[2] / l]
        }
    };
    let fwd = n([at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]]);
    let sun = k.sun_pos;
    let vis = k.vis;
    let sp_ac = 1.0 - k.dist_falloff;
    let sp_a8 = vis * vis;
    let add = |p: [f32; 3], o: [f32; 3]| [p[0] + o[0], p[1] + o[1], p[2] + o[2]];
    let cr = |v: [f32; 3]| cam_rot(view, v);
    let s = |a: f32| (a * std::f32::consts::PI / 32768.0).sin();
    let c = |a: f32| (a * std::f32::consts::PI / 32768.0).cos();
    let (mc, mc2) = (k.colors.sun_col, k.colors.sun_col2);
    let eye_v = [eye[0] + fwd[0] * 4000.0, eye[1] + fwd[1] * 4000.0 - 200.0, eye[2] + fwd[2] * 4000.0];
    let sd = n([sun[0] - eye_v[0], sun[1] - eye_v[1], sun[2] - eye_v[2]]);
    let dd = ((sd[0] - fwd[0]).powi(2) + (sd[1] - fwd[1]).powi(2) + (sd[2] - fwd[2]).powi(2)).sqrt();
    let mut pos = vec![sun, sun];
    for i in 2..8 {
        let size = if i == 2 { 250.0 + 600.0 * dd } else { 250.0 + 110.0 * dd };
        let kk = if i == 2 { size * i as f32 } else { 4100.0 + size * i as f32 };
        pos.push([sun[0] - sd[0] * kk, sun[1] - sd[1] * kk, sun[2] - sd[2] * kk]);
    }
    let s16 = |v: i32| (v as i16) as i32;
    if k.glare > 0.0 {
        let mut sp_c = s16(s16(rot1 as i32) - 0x7F6);
        let mut sp_a = s16(s16(rot2 as i32) + 0x416B);
        let al = (k.glare * 15.0 * sp_a8.powi(3)).floor() / 255.0;
        let mut v = Vec::new();
        for i in 0..16 {
            let r = if i & 1 != 0 { sp_c } else { sp_a } as f32;
            let s6c = 0.4 + 0.6 * vis * sp_ac * sp_ac;
            let s68 = s(34.0 * r).abs();
            let s74 = 1000.0 * (0.5 + s68);
            let b0 = [300.0 * s6c * s(r + s74), 300.0 * s6c * c(r + s74), 0.0];
            let b1 = [300.0 * s6c * s(r - s74), 300.0 * s6c * c(r - s74), 0.0];
            let mut s70 = (0.6 + 0.4 * s68) * (160.0 * s6c * (2.9 + sp_ac)) * 1.5 * vis;
            if i & 3 != 0 {
                s70 *= 0.86;
                if i & 2 != 0 {
                    s70 *= 2.46;
                }
            }
            let kk = vis * (sp_a8 + [0.1, 1.1, 0.2, 0.4][i & 3]);
            let tip = [s70 * s(r) * kk, s70 * c(r) * kk, 0.0];
            sp_c = s16(sp_c + 0x1000);
            sp_a = s16(sp_a + 0x1C71);
            for p in [b0, tip, b1] {
                let q = add(sun, cr(p));
                v.extend_from_slice(&[q[0], q[1], q[2], mc[0], mc[1], mc[2], al, 0.0, 0.0]);
            }
        }
        out.push(FxBatch { mode: 0, blend: FxBlend::Alpha, depth: FxDepth::Always, tex: [None, None, None], c0: [0.0; 4], c1: [0.0; 4], verts: v });
    }
    const SC: [f32; 8] = [8000.0, 10500.0, 3.2, 1.8, 1.8, 6.2, 1.2, 4.0];
    const COLS: [u32; 8] = [0xB4C8FF, 0xC8C8FF, 0xFF8C78, 0xFFB478, 0xB4B478, 0xB4C864, 0xDCFFB4, 0xC8DCFF];
    let col = |cv: u32| [(cv >> 16) as f32 / 255.0, ((cv >> 8) & 255) as f32 / 255.0, (cv & 255) as f32 / 255.0];
    const AL: [f32; 2] = [255.0, 80.0];
    for i in 0..8 {
        let (mut c0, mut c1) = (mc, mc2);
        let (a, size);
        if i < 2 {
            a = k.glare * if i == 0 { 0.8 } else { 0.2 } * sp_a8 * AL[i];
            let mut sz = (0.04 + 0.075 * vis) * SC[i] + 0.2 * vis * if i == 0 { SC[i] - 5000.0 } else { SC[i] } * sp_ac * sp_ac;
            sz *= 0.85;
            size = sz;
        } else if i == 2 {
            c0 = [(0.5 * mc[0]).min(1.0) * 0.88 + 0.12, (0.5 * mc[1]).min(1.0) * 0.88 + 0.12, (0.5 * mc[2]).min(1.0) * 0.88 + 0.12];
            c1 = [(0.5 * mc2[0]).min(1.0), (0.5 * mc2[1]).min(1.0), (0.5 * mc2[2]).min(1.0)];
            let q = 1.0 - sp_a8 * sp_ac;
            a = 140.0 * (1.0 - q * q * q);
            size = 4000.0;
        } else {
            c0 = col(COLS[i]);
            c1 = c0;
            a = sp_ac * 0.5 * 250.0 * sp_a8 * k.dist_falloff;
            size = 60.0 * vis * SC[i] * (1.0 - k.dist_falloff.powi(3));
        }
        let a = a.floor().min(255.0) / 255.0;
        if a <= 0.0 || size <= 0.0 {
            continue;
        }
        let tex = match i {
            1 => ("txa_ring_a_32hafe", true),
            2 => ("vr_lenzf_tex", false),
            _ => ("ball32_i4", false),
        };
        let uv = if i == 1 { 2.0 } else { 1.0 };
        let p: Vec<[f32; 3]> = [[-size, size], [size, size], [size, -size], [-size, -size]].iter().map(|xy| add(pos[i], cr([xy[0], xy[1], 0.0]))).collect();
        let u = [[0.0, 0.0], [uv, 0.0], [uv, uv], [0.0, uv]];
        let mut v = Vec::new();
        for kk in [0, 1, 2, 0, 2, 3] {
            v.extend_from_slice(&[p[kk][0], p[kk][1], p[kk][2], 1.0, 1.0, 1.0, 1.0, u[kk][0], u[kk][1]]);
        }
        out.push(FxBatch {
            mode: 2,
            blend: if i >= 2 { FxBlend::Add } else { FxBlend::Alpha },
            depth: FxDepth::Always,
            tex: [Some((tex.0.into(), tex.1)), None, None],
            c0: [c0[0], c0[1], c0[2], a],
            c1: [c1[0], c1[1], c1[2], 1.0],
            verts: v,
        });
    }
    out
}
