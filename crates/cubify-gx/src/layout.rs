pub const FLOATS_PER_VERTEX: usize = 30;
pub const SCENE_FLOATS: usize = 16 + 16 + 4 + 4;
pub const MATERIAL_FLOATS: usize = 16 + 4 * 4 + 8 * 4 * 5 + 4 * 4 + 4 * 4 + 8 * 16 + 2 * 4 + 4 + 4 + 4;

pub const WGSL_HEADER: &str = r#"
struct Scene {
    view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    eye: vec4<f32>,
    options: vec4<f32>,
};

struct Material {
    model: mat4x4<f32>,
    mat0: vec4<f32>,
    mat1: vec4<f32>,
    amb0: vec4<f32>,
    amb1: vec4<f32>,
    lpos: array<vec4<f32>, 8>,
    lcol: array<vec4<f32>, 8>,
    latt: array<vec4<f32>, 8>,
    lspot: array<vec4<f32>, 8>,
    ldir: array<vec4<f32>, 8>,
    tev_color: array<vec4<f32>, 4>,
    konst: array<vec4<f32>, 4>,
    texgen: array<mat4x4<f32>, 8>,
    lod_bias: array<vec4<f32>, 2>,
    fog: vec4<f32>,
    fog_color: vec4<f32>,
    highlight: vec4<f32>,
};

@group(0) @binding(0) var<uniform> scene: Scene;
@group(1) @binding(0) var<uniform> mat: Material;
@group(1) @binding(1) var t0: texture_2d<f32>;
@group(1) @binding(2) var t1: texture_2d<f32>;
@group(1) @binding(3) var t2: texture_2d<f32>;
@group(1) @binding(4) var t3: texture_2d<f32>;
@group(1) @binding(5) var t4: texture_2d<f32>;
@group(1) @binding(6) var t5: texture_2d<f32>;
@group(1) @binding(7) var t6: texture_2d<f32>;
@group(1) @binding(8) var t7: texture_2d<f32>;
@group(1) @binding(9) var s0: sampler;
@group(1) @binding(10) var s1: sampler;
@group(1) @binding(11) var s2: sampler;
@group(1) @binding(12) var s3: sampler;
@group(1) @binding(13) var s4: sampler;
@group(1) @binding(14) var s5: sampler;
@group(1) @binding(15) var s6: sampler;
@group(1) @binding(16) var s7: sampler;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) c0: vec4<f32>,
    @location(3) c1: vec4<f32>,
    @location(4) uv0: vec2<f32>,
    @location(5) uv1: vec2<f32>,
    @location(6) uv2: vec2<f32>,
    @location(7) uv3: vec2<f32>,
    @location(8) uv4: vec2<f32>,
    @location(9) uv5: vec2<f32>,
    @location(10) uv6: vec2<f32>,
    @location(11) uv7: vec2<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) c0: vec4<f32>,
    @location(1) c1: vec4<f32>,
    @location(2) wpos: vec3<f32>,
    @location(3) vz: f32,
    @location(4) tc0: vec2<f32>,
    @location(5) tc1: vec2<f32>,
    @location(6) tc2: vec2<f32>,
    @location(7) tc3: vec2<f32>,
    @location(8) tc4: vec2<f32>,
    @location(9) tc5: vec2<f32>,
    @location(10) tc6: vec2<f32>,
    @location(11) tc7: vec2<f32>,
};

fn gx_light(i: u32, wp: vec3<f32>, n: vec3<f32>, dif: u32, attn: u32) -> vec4<f32> {
    var l = mat.lpos[i].xyz - wp;
    let d = length(l);
    l = l / max(d, 1e-4);
    let nl = dot(n, l);
    var df = 1.0;
    if (dif == 1u) { df = nl; } else if (dif == 2u) { df = max(nl, 0.0); }
    var at = 1.0;
    if (attn == 1u) {
        let c = max(dot(-l, mat.ldir[i].xyz), 0.0);
        let sp = mat.lspot[i].xyz;
        let da = mat.latt[i].xyz;
        at = max(sp.x + sp.y * c + sp.z * c * c, 0.0) / max(da.x + da.y * d + da.z * d * d, 1e-4);
    }
    return mat.lcol[i] * df * at;
}
"#;
