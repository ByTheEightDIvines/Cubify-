use std::collections::HashMap;

use crate::bytes::{cstr_at, err, f32_at, i16_at, i8_at, tag_at, u16_at, u32_at, u8_at, FormatError};
use crate::gxtex::{self, TexHeader};

pub type Mat4 = [f64; 16];

pub const IDENTITY: Mat4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

pub fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut r = [0.0; 16];
    for i in 0..4 {
        for j in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[i * 4 + k] * b[k * 4 + j];
            }
            r[i * 4 + j] = s;
        }
    }
    r
}

pub fn srt(s: [f32; 3], r: [f32; 3], t: [f32; 3]) -> Mat4 {
    let (snx, csx) = (r[0] as f64).sin_cos();
    let (sny, csy) = (r[1] as f64).sin_cos();
    let (snz, csz) = (r[2] as f64).sin_cos();
    let rm = [
        csy * csz,
        csz * snx * sny - csx * snz,
        csx * csz * sny + snx * snz,
        csy * snz,
        csx * csz + snx * sny * snz,
        csx * sny * snz - csz * snx,
        -sny,
        csy * snx,
        csx * csy,
    ];
    let mut m = [0.0; 16];
    for i in 0..3 {
        for j in 0..3 {
            m[i * 4 + j] = rm[i * 3 + j] * s[j] as f64;
        }
        m[i * 4 + 3] = t[i] as f64;
    }
    m[15] = 1.0;
    m
}

#[derive(Debug, Clone)]
pub struct Joint {
    pub name: String,
    pub scale: [f32; 3],
    pub rotation: [f32; 3],
    pub translation: [f32; 3],
    pub parent: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawMatrix {
    Rigid(u16),
    Envelope(u16),
}

#[derive(Debug, Clone)]
pub struct VertexArray {
    pub components: usize,
    pub data: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct ShapeVertex {
    pub attrs: Vec<(u32, u16)>,
    pub draw_matrix: u16,
}

impl ShapeVertex {
    pub fn get(&self, attr: u32) -> Option<u16> {
        self.attrs.iter().find(|(a, _)| *a == attr).map(|(_, i)| *i)
    }
}

#[derive(Debug, Clone)]
pub struct Shape {
    pub matrix_type: u8,
    pub attrs: Vec<(u32, u32)>,
    pub verts: Vec<ShapeVertex>,
    pub tris: Vec<[u32; 3]>,
}

#[derive(Debug, Clone, Copy)]
pub struct ChannelControl {
    pub enable: u8,
    pub mat_src: u8,
    pub lit_mask: u8,
    pub diffuse: u8,
    pub attn: u8,
    pub amb_src: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct TexGen {
    pub kind: u8,
    pub src: u8,
    pub mtx: u8,
}

#[derive(Debug, Clone)]
pub struct TexMatrix {
    pub projection: u8,
    pub info: u8,
    pub center: [f32; 3],
    pub scale: [f32; 2],
    pub rotation: i16,
    pub translation: [f32; 2],
    pub effect: [f32; 16],
}

#[derive(Debug, Clone, Copy)]
pub struct TevOrder {
    pub texcoord: u8,
    pub texmap: u8,
    pub channel: u8,
}

#[derive(Debug, Clone, Copy)]
pub struct TevStage {
    pub color_in: [u8; 4],
    pub color_op: [u8; 5],
    pub alpha_in: [u8; 4],
    pub alpha_op: [u8; 5],
}

#[derive(Debug, Clone)]
pub struct Fog {
    pub kind: u8,
    pub adj_enable: u8,
    pub center: u16,
    pub start: f32,
    pub end: f32,
    pub near: f32,
    pub far: f32,
    pub color: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct IndirectMatrix {
    pub m: [f32; 6],
    pub exp: i8,
}

#[derive(Debug, Clone, Copy)]
pub struct IndirectStage {
    pub stage: u8,
    pub format: u8,
    pub bias: u8,
    pub mtx: u8,
    pub wrap_s: u8,
    pub wrap_t: u8,
    pub add_prev: u8,
    pub utc_lod: u8,
    pub alpha: u8,
}

#[derive(Debug, Clone)]
pub struct Indirect {
    pub enabled: u8,
    pub stage_count: u8,
    pub order: Vec<(u8, u8)>,
    pub matrices: Vec<IndirectMatrix>,
    pub scales: Vec<(u8, u8)>,
    pub stages: Vec<IndirectStage>,
}

#[derive(Debug, Clone)]
pub struct Material {
    pub name: String,
    pub index: usize,
    pub flag: u8,
    pub cull: u32,
    pub channel_count: u8,
    pub texgen_count: u8,
    pub stage_count: u8,
    pub zcomp_loc: u8,
    pub zmode: [u8; 3],
    pub mat_color: [Option<[f32; 4]>; 2],
    pub amb_color: [Option<[f32; 4]>; 2],
    pub channels: [Option<ChannelControl>; 4],
    pub texgens: Vec<TexGen>,
    pub tex_matrices: Vec<Option<TexMatrix>>,
    pub tex_no: [Option<u16>; 8],
    pub konst: [[f32; 4]; 4],
    pub kcolor_sel: [u8; 16],
    pub kalpha_sel: [u8; 16],
    pub tev_color: [[f32; 4]; 4],
    pub order: Vec<TevOrder>,
    pub stages: Vec<TevStage>,
    pub swap_mode: Vec<[u8; 2]>,
    pub swap_table: [[u8; 4]; 4],
    pub fog: Option<Fog>,
    pub alpha_compare: (u8, f32, u8, u8, f32),
    pub blend: [u8; 4],
    pub indirect: Option<Indirect>,
}

#[derive(Debug, Clone)]
pub struct Bmd {
    pub name: String,
    pub sections: Vec<([u8; 4], usize)>,
    pub joints: Vec<Joint>,
    pub shape_material: HashMap<usize, usize>,
    pub material_entry: HashMap<usize, usize>,
    pub world: Vec<Mat4>,
    pub envelopes: Vec<Vec<(u16, f32)>>,
    pub inverse_bind: Vec<Mat4>,
    pub draw_matrices: Vec<DrawMatrix>,
    pub draw_matrix_rest: Vec<Mat4>,
    pub vertex_arrays: HashMap<u32, VertexArray>,
    pub shapes: Vec<Shape>,
    pub materials: Vec<Material>,
    pub texture_names: Vec<String>,
    pub textures: Vec<TexHeader>,
    pub inf1_counts: (u32, u32),
    pub indirect_table_on: bool,
}

pub fn name_table(d: &[u8], o: usize) -> Result<Vec<String>, FormatError> {
    let n = u16_at(d, o)? as usize;
    (0..n).map(|i| cstr_at(d, o + u16_at(d, o + 4 + i * 4 + 2)? as usize)).collect()
}

fn rgba(d: &[u8], table: usize, ix: u16) -> Result<Option<[f32; 4]>, FormatError> {
    if ix == 0xFFFF {
        return Ok(None);
    }
    let o = table + 4 * ix as usize;
    Ok(Some([
        u8_at(d, o)? as f32 / 255.0,
        u8_at(d, o + 1)? as f32 / 255.0,
        u8_at(d, o + 2)? as f32 / 255.0,
        u8_at(d, o + 3)? as f32 / 255.0,
    ]))
}

impl Bmd {
    pub fn section(&self, tag: &[u8; 4]) -> Option<usize> {
        self.sections.iter().find(|(t, _)| t == tag).map(|(_, o)| *o)
    }

    pub fn decode_textures(&self, d: &[u8]) -> Vec<Result<gxtex::Texture, FormatError>> {
        self.textures
            .iter()
            .enumerate()
            .map(|(i, h)| {
                Ok(gxtex::Texture {
                    name: self.texture_names.get(i).cloned().unwrap_or_default(),
                    header: h.clone(),
                    levels: gxtex::levels(d, h)?,
                })
            })
            .collect()
    }
}

pub fn read(d: &[u8], name: &str) -> Result<Bmd, FormatError> {
    let magic = tag_at(d, 0)?;
    if &magic != b"J3D2" {
        return err("not a J3D model (no J3D2 header)");
    }
    let n = u32_at(d, 12)? as usize;
    let mut sections = Vec::new();
    let mut o = 0x20;
    for _ in 0..n {
        if o + 8 > d.len() {
            break;
        }
        let tag = tag_at(d, o)?;
        let size = u32_at(d, o + 4)? as usize;
        sections.push((tag, o));
        if size == 0 {
            return err("a section has size 0");
        }
        o += size;
    }
    let sec = |t: &[u8; 4]| -> Result<usize, FormatError> {
        sections
            .iter()
            .find(|(x, _)| x == t)
            .map(|(_, o)| *o)
            .ok_or_else(|| FormatError(format!("no {} section", String::from_utf8_lossy(t))))
    };

    let o = sec(b"JNT1")?;
    let jn = u16_at(d, o + 8)? as usize;
    let eo = o + u32_at(d, o + 12)? as usize;
    let ro = o + u32_at(d, o + 16)? as usize;
    let names = name_table(d, o + u32_at(d, o + 20)? as usize)?;
    let mut joints = Vec::with_capacity(jn);
    for i in 0..jn {
        let e = eo + u16_at(d, ro + 2 * i)? as usize * 0x40;
        let f3 = |b: usize| -> Result<[f32; 3], FormatError> { Ok([f32_at(d, b)?, f32_at(d, b + 4)?, f32_at(d, b + 8)?]) };
        let mut rot = [0f32; 3];
        for (k, r) in rot.iter_mut().enumerate() {
            *r = i16_at(d, e + 16 + 2 * k)? as f32 * std::f32::consts::PI / 32768.0;
        }
        joints.push(Joint { name: names.get(i).cloned().unwrap_or_default(), scale: f3(e + 4)?, rotation: rot, translation: f3(e + 24)?, parent: None });
    }

    let o = sec(b"INF1")?;
    let inf1_counts = (u32_at(d, o + 0x0C)?, u32_at(d, o + 0x10)?);
    let mut p = o + u32_at(d, o + 0x14)? as usize;
    let mut shape_material = HashMap::new();
    let mut jstack: Vec<Option<usize>> = Vec::new();
    let mut last_j: Option<usize> = None;
    let mut cur_mat: Option<usize> = None;
    let mut joint_mats: Vec<(Option<usize>, Vec<usize>)> = Vec::new();
    for _ in 0..1_000_000 {
        let t = u16_at(d, p)?;
        let idx = u16_at(d, p + 2)? as usize;
        p += 4;
        match t {
            0 => break,
            1 => jstack.push(last_j),
            2 => last_j = jstack.pop().flatten(),
            0x10 => {
                if let Some(j) = joints.get_mut(idx) {
                    j.parent = jstack.last().copied().flatten();
                }
                last_j = Some(idx);
            }
            0x11 => {
                cur_mat = Some(idx);
                let j = jstack.last().copied().flatten();
                match joint_mats.iter_mut().find(|(jj, _)| *jj == j) {
                    Some((_, v)) => v.push(idx),
                    None => joint_mats.push((j, vec![idx])),
                }
            }
            0x12 => {
                if let Some(m) = cur_mat {
                    shape_material.insert(idx, m);
                }
            }
            _ => {}
        }
    }
    let mut material_entry = HashMap::new();
    let mut e = 0;
    for (_, mats) in &joint_mats {
        for &mi in mats.iter().rev() {
            material_entry.entry(mi).or_insert_with(|| {
                e += 1;
                e - 1
            });
        }
    }

    let mut world: Vec<Mat4> = Vec::with_capacity(joints.len());
    for i in 0..joints.len() {
        let j = &joints[i];
        let local = srt(j.scale, j.rotation, j.translation);
        let m = match j.parent {
            Some(pi) if pi < i => mul(&world[pi], &local),
            _ => local,
        };
        world.push(m);
    }

    let mut envelopes = Vec::new();
    let mut inverse_bind = vec![IDENTITY; joints.len()];
    if let Ok(o) = sec(b"EVP1") {
        let en = u16_at(d, o + 8)? as usize;
        let co = o + u32_at(d, o + 12)? as usize;
        let io = o + u32_at(d, o + 16)? as usize;
        let wo = o + u32_at(d, o + 20)? as usize;
        let mo = u32_at(d, o + 24)? as usize;
        let mut ii = 0;
        for i in 0..en {
            let c = u8_at(d, co + i)? as usize;
            let mut env = Vec::with_capacity(c);
            for _ in 0..c {
                env.push((u16_at(d, io + 2 * ii)?, f32_at(d, wo + 4 * ii)?));
                ii += 1;
            }
            envelopes.push(env);
        }
        if mo != 0 {
            for (j, m) in inverse_bind.iter_mut().enumerate() {
                for k in 0..12 {
                    m[k] = f32_at(d, o + mo + 48 * j + 4 * k)? as f64;
                }
                m[12] = 0.0;
                m[13] = 0.0;
                m[14] = 0.0;
                m[15] = 1.0;
            }
        }
    }
    let q = sec(b"DRW1")?;
    let dn = u16_at(d, q + 8)? as usize;
    let wo = q + u32_at(d, q + 12)? as usize;
    let dof = q + u32_at(d, q + 16)? as usize;
    let mut draw_matrices = Vec::with_capacity(dn);
    for i in 0..dn {
        let w = u8_at(d, wo + i)?;
        let idx = u16_at(d, dof + 2 * i)?;
        draw_matrices.push(if w != 0 { DrawMatrix::Envelope(idx) } else { DrawMatrix::Rigid(idx) });
    }
    let draw_matrix_rest = draw_matrices
        .iter()
        .map(|dm| match *dm {
            DrawMatrix::Rigid(j) => world.get(j as usize).copied().unwrap_or(IDENTITY),
            DrawMatrix::Envelope(ei) => {
                let mut r = [0.0; 16];
                for &(j, wt) in envelopes.get(ei as usize).map(|v| v.as_slice()).unwrap_or(&[]) {
                    let (Some(wm), Some(ib)) = (world.get(j as usize), inverse_bind.get(j as usize)) else { continue };
                    let x = mul(wm, ib);
                    for k in 0..16 {
                        r[k] += wt as f64 * x[k];
                    }
                }
                r
            }
        })
        .collect();

    let vertex_arrays = read_vtx(d, sec(b"VTX1")?)?;
    let shapes = read_shp(d, sec(b"SHP1")?)?;
    let (materials, indirect_table_on) = read_mat(d, sec(b"MAT3")?)?;
    let (texture_names, textures) = match sec(b"TEX1") {
        Ok(o) => read_tex(d, o)?,
        Err(_) => (Vec::new(), Vec::new()),
    };

    Ok(Bmd {
        name: name.to_string(),
        sections,
        joints,
        shape_material,
        material_entry,
        world,
        envelopes,
        inverse_bind,
        draw_matrices,
        draw_matrix_rest,
        vertex_arrays,
        shapes,
        materials,
        texture_names,
        textures,
        inf1_counts,
        indirect_table_on,
    })
}

fn rgb565f(v: u16) -> [f32; 4] {
    [((v >> 11) & 31) as f32 / 31.0, ((v >> 5) & 63) as f32 / 63.0, (v & 31) as f32 / 31.0, 1.0]
}

fn read_vtx(d: &[u8], o: usize) -> Result<HashMap<u32, VertexArray>, FormatError> {
    let size = u32_at(d, o + 4)? as usize;
    let mut p = o + u32_at(d, o + 8)? as usize;
    let mut fmt: HashMap<u32, (u32, u32, u8)> = HashMap::new();
    for _ in 0..64 {
        let a = u32_at(d, p)?;
        if a == 0xFF {
            break;
        }
        fmt.insert(a, (u32_at(d, p + 4)?, u32_at(d, p + 8)?, u8_at(d, p + 12)?));
        p += 16;
    }
    const ATTR_OF: [u32; 13] = [9, 10, 25, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20];
    let mut offs = [0usize; 13];
    for (i, off) in offs.iter_mut().enumerate() {
        *off = u32_at(d, o + 12 + 4 * i)? as usize;
    }
    let mut valid: Vec<usize> = offs.iter().copied().filter(|&x| x != 0).collect();
    valid.sort_unstable();
    let mut out = HashMap::new();
    for (i, &off) in offs.iter().enumerate() {
        if off == 0 {
            continue;
        }
        let a = ATTR_OF[i];
        let Some(&(cnt, typ, shift)) = fmt.get(&a) else { continue };
        let end = valid.iter().copied().find(|&x| x > off).unwrap_or(size);
        let base = o + off;
        let len = end.saturating_sub(off);
        if a == 11 || a == 12 {
            let bpp = [2usize, 3, 4, 2, 3, 4].get(typ as usize).copied().unwrap_or(4);
            let n = len / bpp;
            let mut data = Vec::with_capacity(n * 4);
            for k in 0..n {
                let q = base + k * bpp;
                let c = match typ {
                    0 => rgb565f(u16_at(d, q)?),
                    1 | 2 => [u8_at(d, q)? as f32 / 255.0, u8_at(d, q + 1)? as f32 / 255.0, u8_at(d, q + 2)? as f32 / 255.0, 1.0],
                    3 => {
                        let v = u16_at(d, q)?;
                        [((v >> 12) & 15) as f32 / 15.0, ((v >> 8) & 15) as f32 / 15.0, ((v >> 4) & 15) as f32 / 15.0, (v & 15) as f32 / 15.0]
                    }
                    4 => {
                        let v = (u8_at(d, q)? as u32) << 16 | (u8_at(d, q + 1)? as u32) << 8 | u8_at(d, q + 2)? as u32;
                        [((v >> 18) & 63) as f32 / 63.0, ((v >> 12) & 63) as f32 / 63.0, ((v >> 6) & 63) as f32 / 63.0, (v & 63) as f32 / 63.0]
                    }
                    _ => [
                        u8_at(d, q)? as f32 / 255.0,
                        u8_at(d, q + 1)? as f32 / 255.0,
                        u8_at(d, q + 2)? as f32 / 255.0,
                        u8_at(d, q + 3)? as f32 / 255.0,
                    ],
                };
                data.extend_from_slice(&c);
            }
            out.insert(a, VertexArray { components: 4, data });
            continue;
        }
        let nc = match a {
            9 => {
                if cnt != 0 {
                    3
                } else {
                    2
                }
            }
            10 => 3,
            _ => {
                if cnt != 0 {
                    2
                } else {
                    1
                }
            }
        };
        let bs = [1usize, 1, 2, 2, 4].get(typ as usize).copied().unwrap_or(4);
        let n = len / (bs * nc);
        let sc = if typ == 4 { 1.0 } else { 1.0 / (1u32 << shift.min(31)) as f32 };
        let mut data = Vec::with_capacity(n * nc);
        for k in 0..n * nc {
            let q = base + k * bs;
            let v = match typ {
                0 => u8_at(d, q)? as f32,
                1 => i8_at(d, q)? as f32,
                2 => u16_at(d, q)? as f32,
                3 => i16_at(d, q)? as f32,
                _ => f32_at(d, q)?,
            };
            data.push(v * sc);
        }
        out.insert(a, VertexArray { components: nc, data });
    }
    Ok(out)
}

fn read_shp(d: &[u8], o: usize) -> Result<Vec<Shape>, FormatError> {
    let n = u16_at(d, o + 8)? as usize;
    let so = o + u32_at(d, o + 12)? as usize;
    let ro = u32_at(d, o + 16)? as usize;
    let ao = o + u32_at(d, o + 24)? as usize;
    let mto = o + u32_at(d, o + 28)? as usize;
    let pdo = o + u32_at(d, o + 32)? as usize;
    let mdo = o + u32_at(d, o + 36)? as usize;
    let plo = o + u32_at(d, o + 40)? as usize;
    let mut shapes = Vec::with_capacity(n);
    for si in 0..n {
        let e = so + if ro != 0 { u16_at(d, o + ro + 2 * si)? as usize } else { si } * 0x28;
        let matrix_type = u8_at(d, e)?;
        let pc = u16_at(d, e + 2)? as usize;
        let aoff = u16_at(d, e + 4)? as usize;
        let fmd = u16_at(d, e + 6)? as usize;
        let fpk = u16_at(d, e + 8)? as usize;
        let mut attrs = Vec::new();
        let mut p = ao + aoff;
        for _ in 0..32 {
            let a = u32_at(d, p)?;
            let t = u32_at(d, p + 4)?;
            p += 8;
            if a == 0xFF {
                break;
            }
            attrs.push((a, t));
        }
        let mut verts: Vec<ShapeVertex> = Vec::new();
        let mut tris: Vec<[u32; 3]> = Vec::new();
        let mut mtab = [0xFFFFu16; 10];
        for pk in 0..pc {
            let md = mdo + (fmd + pk) * 8;
            let mcount = u16_at(d, md + 2)? as usize;
            let mfirst = u32_at(d, md + 4)? as usize;
            for k in 0..mcount.min(10) {
                let v = u16_at(d, mto + 2 * (mfirst + k))?;
                if v != 0xFFFF {
                    mtab[k] = v;
                }
            }
            let pl = plo + (fpk + pk) * 8;
            let psz = u32_at(d, pl)? as usize;
            let poff = u32_at(d, pl + 4)? as usize;
            let mut p = pdo + poff;
            let endp = p + psz;
            while p < endp {
                let pt = u8_at(d, p)?;
                if pt == 0 {
                    break;
                }
                let cnt = u16_at(d, p + 1)? as usize;
                p += 3;
                let first = verts.len() as u32;
                for _ in 0..cnt {
                    let mut va = Vec::with_capacity(attrs.len());
                    for &(a, t) in &attrs {
                        let val = match t {
                            1 | 2 => {
                                let v = u8_at(d, p)? as u16;
                                p += 1;
                                v
                            }
                            3 => {
                                let v = u16_at(d, p)?;
                                p += 2;
                                v
                            }
                            _ => continue,
                        };
                        va.push((a, val));
                    }
                    let pnmtx = va.iter().find(|(a, _)| *a == 0).map(|(_, v)| *v).unwrap_or(0);
                    let draw_matrix = mtab[((pnmtx / 3) as usize).min(9)];
                    verts.push(ShapeVertex { attrs: va, draw_matrix });
                }
                let vs = |k: usize| first + k as u32;
                match pt {
                    0x98 => {
                        for k in 0..cnt.saturating_sub(2) {
                            tris.push(if k % 2 == 0 { [vs(k), vs(k + 1), vs(k + 2)] } else { [vs(k + 1), vs(k), vs(k + 2)] });
                        }
                    }
                    0xA0 => {
                        for k in 1..cnt.saturating_sub(1) {
                            tris.push([vs(0), vs(k), vs(k + 1)]);
                        }
                    }
                    0x90 => {
                        let mut k = 0;
                        while k + 2 < cnt {
                            tris.push([vs(k), vs(k + 1), vs(k + 2)]);
                            k += 3;
                        }
                    }
                    0x80 => {
                        let mut k = 0;
                        while k + 3 < cnt {
                            tris.push([vs(k), vs(k + 1), vs(k + 2)]);
                            tris.push([vs(k), vs(k + 2), vs(k + 3)]);
                            k += 4;
                        }
                    }
                    _ => {}
                }
            }
        }
        shapes.push(Shape { matrix_type, attrs, verts, tris });
    }
    Ok(shapes)
}

fn read_mat(d: &[u8], o: usize) -> Result<(Vec<Material>, bool), FormatError> {
    let n = u16_at(d, o + 8)? as usize;
    let t = |k: usize| -> Result<usize, FormatError> { Ok(o + u32_at(d, o + k)? as usize) };
    let has = |k: usize| -> Result<bool, FormatError> { Ok(u32_at(d, o + k)? != 0) };
    let io = t(0x0C)?;
    let ro = t(0x10)?;
    let names = name_table(d, t(0x14)?)?;
    let ind_on = u32_at(d, o + 0x18)?.wrapping_sub(u32_at(d, o + 0x14)?) as i32 > 4;
    let mut mats = Vec::with_capacity(n);
    for i in 0..n {
        let e = io + u16_at(d, ro + 2 * i)? as usize * 0x14C;
        let b = |k: usize| u8_at(d, e + k);
        let h = |k: usize| u16_at(d, e + k);
        let cull = u32_at(d, t(0x1C)? + 4 * b(1)? as usize)?;
        let channel_count = u8_at(d, t(0x24)? + b(2)? as usize)?;
        let texgen_count = u8_at(d, t(0x34)? + b(3)? as usize)?;
        let stage_count = u8_at(d, t(0x58)? + b(4)? as usize)?;
        let zcomp_loc = u8_at(d, t(0x78)? + b(5)? as usize)?;
        let zm = t(0x74)? + 4 * b(6)? as usize;
        let zmode = [u8_at(d, zm)?, u8_at(d, zm + 1)?, u8_at(d, zm + 2)?];
        let mat_color = [rgba(d, t(0x20)?, h(0x08)?)?, rgba(d, t(0x20)?, h(0x0A)?)?];
        let amb_color = [rgba(d, t(0x2C)?, h(0x14)?)?, rgba(d, t(0x2C)?, h(0x16)?)?];
        let mut channels = [None; 4];
        for (k, ch) in channels.iter_mut().enumerate() {
            let ix = h(0x0C + 2 * k)?;
            if ix != 0xFFFF {
                let c = t(0x28)? + 8 * ix as usize;
                *ch = Some(ChannelControl {
                    enable: u8_at(d, c)?,
                    mat_src: u8_at(d, c + 1)?,
                    lit_mask: u8_at(d, c + 2)?,
                    diffuse: u8_at(d, c + 3)?,
                    attn: u8_at(d, c + 4)?,
                    amb_src: u8_at(d, c + 5)?,
                });
            }
        }
        let mut texgens = Vec::new();
        for k in 0..texgen_count.min(8) as usize {
            let g = t(0x38)? + 4 * h(0x28 + 2 * k)? as usize;
            texgens.push(TexGen { kind: u8_at(d, g)?, src: u8_at(d, g + 1)?, mtx: u8_at(d, g + 2)? });
        }
        let mut tex_matrices = Vec::with_capacity(10);
        for k in 0..10 {
            let ix = h(0x48 + 2 * k)?;
            if ix == 0xFFFF {
                tex_matrices.push(None);
                continue;
            }
            let q = t(0x40)? + 0x64 * ix as usize;
            let mut effect = [0f32; 16];
            for (j, x) in effect.iter_mut().enumerate() {
                *x = f32_at(d, q + 0x24 + 4 * j)?;
            }
            tex_matrices.push(Some(TexMatrix {
                projection: u8_at(d, q)?,
                info: u8_at(d, q + 1)?,
                center: [f32_at(d, q + 4)?, f32_at(d, q + 8)?, f32_at(d, q + 12)?],
                scale: [f32_at(d, q + 0x10)?, f32_at(d, q + 0x14)?],
                rotation: i16_at(d, q + 0x18)?,
                translation: [f32_at(d, q + 0x1C)?, f32_at(d, q + 0x20)?],
                effect,
            }));
        }
        let mut tex_no = [None; 8];
        for (k, tn) in tex_no.iter_mut().enumerate() {
            let ix = h(0x84 + 2 * k)?;
            if ix != 0xFFFF {
                *tn = Some(u16_at(d, t(0x48)? + 2 * ix as usize)?);
            }
        }
        let mut konst = [[1f32; 4]; 4];
        for (k, kc) in konst.iter_mut().enumerate() {
            if let Some(c) = rgba(d, t(0x54)?, h(0x94 + 2 * k)?)? {
                *kc = c;
            }
        }
        let mut kcolor_sel = [0u8; 16];
        let mut kalpha_sel = [0u8; 16];
        for k in 0..16 {
            kcolor_sel[k] = b(0x9C + k)?;
            kalpha_sel[k] = b(0xAC + k)?;
        }
        let mut tev_color = [[0f32; 4]; 4];
        for (k, tc) in tev_color.iter_mut().enumerate() {
            let ix = h(0xDC + 2 * k)?;
            if ix != 0xFFFF {
                let c = t(0x50)? + 8 * ix as usize;
                for (j, x) in tc.iter_mut().enumerate() {
                    *x = i16_at(d, c + 2 * j)? as f32 / 255.0;
                }
            }
        }
        let mut order = Vec::new();
        let mut stages = Vec::new();
        let mut swap_mode = Vec::new();
        for k in 0..stage_count.min(16) as usize {
            let oo = t(0x4C)? + 4 * h(0xBC + 2 * k)? as usize;
            order.push(TevOrder { texcoord: u8_at(d, oo)?, texmap: u8_at(d, oo + 1)?, channel: u8_at(d, oo + 2)? });
            let so = t(0x5C)? + 20 * h(0xE4 + 2 * k)? as usize;
            let mut s = [0u8; 20];
            for (j, x) in s.iter_mut().enumerate() {
                *x = u8_at(d, so + j)?;
            }
            stages.push(TevStage {
                color_in: [s[1], s[2], s[3], s[4]],
                color_op: [s[5], s[6], s[7], s[8], s[9]],
                alpha_in: [s[10], s[11], s[12], s[13]],
                alpha_op: [s[14], s[15], s[16], s[17], s[18]],
            });
            let sw = h(0x104 + 2 * k)?;
            swap_mode.push(if sw == 0xFFFF || !has(0x60)? {
                [0, 0]
            } else {
                let q = t(0x60)? + 4 * sw as usize;
                [u8_at(d, q)?, u8_at(d, q + 1)?]
            });
        }
        let mut swap_table = [[0u8, 1, 2, 3]; 4];
        for (k, st) in swap_table.iter_mut().enumerate() {
            let ix = h(0x124 + 2 * k)?;
            if ix != 0xFFFF && has(0x64)? {
                let q = t(0x64)? + 4 * ix as usize;
                *st = [u8_at(d, q)?, u8_at(d, q + 1)?, u8_at(d, q + 2)?, u8_at(d, q + 3)?];
            }
        }
        let fog_ix = h(0x144)?;
        let fog = if fog_ix != 0xFFFF && has(0x68)? {
            let q = t(0x68)? + 0x2C * fog_ix as usize;
            Some(Fog {
                kind: u8_at(d, q)?,
                adj_enable: u8_at(d, q + 1)?,
                center: u16_at(d, q + 2)?,
                start: f32_at(d, q + 4)?,
                end: f32_at(d, q + 8)?,
                near: f32_at(d, q + 12)?,
                far: f32_at(d, q + 16)?,
                color: [u8_at(d, q + 20)? as f32 / 255.0, u8_at(d, q + 21)? as f32 / 255.0, u8_at(d, q + 22)? as f32 / 255.0],
            })
        } else {
            None
        };
        let ac = t(0x6C)? + 8 * h(0x146)? as usize;
        let alpha_compare = (u8_at(d, ac)?, u8_at(d, ac + 1)? as f32 / 255.0, u8_at(d, ac + 2)?, u8_at(d, ac + 3)?, u8_at(d, ac + 4)? as f32 / 255.0);
        let bl = t(0x70)? + 4 * h(0x148)? as usize;
        let blend = [u8_at(d, bl)?, u8_at(d, bl + 1)?, u8_at(d, bl + 2)?, u8_at(d, bl + 3)?];
        let indirect = if ind_on {
            let q = t(0x18)? + 0x138 * i;
            let ind_at = u32_at(d, o + 0x18)?;
            let mut end = o + u32_at(d, o + 4)? as usize;
            for k in 0..30 {
                let x = u32_at(d, o + 0x0C + 4 * k)?;
                if x > ind_at {
                    end = end.min(o + x as usize);
                }
            }
            if q + 0x138 <= end {
                Some(read_ind(d, q)?)
            } else {
                None
            }
        } else {
            None
        };
        mats.push(Material {
            name: names.get(i).cloned().unwrap_or_else(|| format!("mat{i}")),
            index: i,
            flag: b(0)?,
            cull,
            channel_count,
            texgen_count,
            stage_count,
            zcomp_loc,
            zmode,
            mat_color,
            amb_color,
            channels,
            texgens,
            tex_matrices,
            tex_no,
            konst,
            kcolor_sel,
            kalpha_sel,
            tev_color,
            order,
            stages,
            swap_mode,
            swap_table,
            fog,
            alpha_compare,
            blend,
            indirect,
        });
    }
    Ok((mats, ind_on))
}

fn read_ind(d: &[u8], q: usize) -> Result<Indirect, FormatError> {
    let enabled = u8_at(d, q)?;
    let stage_count = u8_at(d, q + 1)?;
    let mut ind = Indirect { enabled, stage_count, order: vec![], matrices: vec![], scales: vec![], stages: vec![] };
    if enabled == 0 {
        return Ok(ind);
    }
    for k in 0..4 {
        ind.order.push((u8_at(d, q + 4 + 4 * k)?, u8_at(d, q + 5 + 4 * k)?));
    }
    for k in 0..3 {
        let b = q + 0x14 + 0x1C * k;
        let mut m = [0f32; 6];
        for (j, x) in m.iter_mut().enumerate() {
            *x = f32_at(d, b + 4 * j)?;
        }
        ind.matrices.push(IndirectMatrix { m, exp: i8_at(d, b + 0x18)? });
    }
    for k in 0..4 {
        ind.scales.push((u8_at(d, q + 0x68 + 4 * k)?, u8_at(d, q + 0x69 + 4 * k)?));
    }
    for k in 0..16 {
        let b = q + 0x78 + 12 * k;
        ind.stages.push(IndirectStage {
            stage: u8_at(d, b)?,
            format: u8_at(d, b + 1)?,
            bias: u8_at(d, b + 2)?,
            mtx: u8_at(d, b + 3)?,
            wrap_s: u8_at(d, b + 4)?,
            wrap_t: u8_at(d, b + 5)?,
            add_prev: u8_at(d, b + 6)?,
            utc_lod: u8_at(d, b + 7)?,
            alpha: u8_at(d, b + 8)?,
        });
    }
    Ok(ind)
}

fn read_tex(d: &[u8], o: usize) -> Result<(Vec<String>, Vec<TexHeader>), FormatError> {
    let n = u16_at(d, o + 8)? as usize;
    let ho = o + u32_at(d, o + 12)? as usize;
    let names = name_table(d, o + u32_at(d, o + 16)? as usize)?;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let h = ho + 32 * i;
        out.push(gxtex::read_header(d, h, h)?);
    }
    Ok((names, out))
}

#[derive(Debug, Clone)]
pub struct DrawPart {
    pub shape: usize,
    pub material: Option<usize>,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub color0: Vec<[f32; 4]>,
    pub color1: Vec<[f32; 4]>,
    pub uvs: Vec<Option<Vec<[f32; 2]>>>,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Bmd {
    pub fn build_geometry(&self) -> Vec<DrawPart> {
        let pa = self.vertex_arrays.get(&9);
        let na = self.vertex_arrays.get(&10);
        let c0a = self.vertex_arrays.get(&11);
        let c1a = self.vertex_arrays.get(&12);
        let fallback = self.draw_matrix_rest.first().copied().unwrap_or(IDENTITY);
        let mut out = Vec::with_capacity(self.shapes.len());
        for (si, sh) in self.shapes.iter().enumerate() {
            let nv = sh.tris.len() * 3;
            let mut part = DrawPart {
                shape: si,
                material: self.shape_material.get(&si).copied(),
                positions: Vec::with_capacity(nv),
                normals: Vec::with_capacity(nv),
                color0: Vec::with_capacity(nv),
                color1: Vec::with_capacity(nv),
                uvs: (0..8).map(|k| self.vertex_arrays.get(&(13 + k)).map(|_| Vec::with_capacity(nv))).collect(),
                min: [f32::MAX; 3],
                max: [f32::MIN; 3],
            };
            for tri in &sh.tris {
                for &vi in tri {
                    let v = &sh.verts[vi as usize];
                    let x = self.draw_matrix_rest.get(v.draw_matrix as usize).copied().unwrap_or(fallback);
                    let p = match (pa, v.get(9)) {
                        (Some(a), Some(i)) => {
                            let b = i as usize * a.components;
                            [
                                a.data.get(b).copied().unwrap_or(0.0) as f64,
                                a.data.get(b + 1).copied().unwrap_or(0.0) as f64,
                                if a.components > 2 { a.data.get(b + 2).copied().unwrap_or(0.0) as f64 } else { 0.0 },
                            ]
                        }
                        _ => [0.0; 3],
                    };
                    let mut q = [0f32; 3];
                    for r in 0..3 {
                        q[r] = (x[r * 4] * p[0] + x[r * 4 + 1] * p[1] + x[r * 4 + 2] * p[2] + x[r * 4 + 3]) as f32;
                        part.min[r] = part.min[r].min(q[r]);
                        part.max[r] = part.max[r].max(q[r]);
                    }
                    part.positions.push(q);
                    let n = match (na, v.get(10)) {
                        (Some(a), Some(i)) => {
                            let b = i as usize * 3;
                            let nn = [a.data.get(b).copied().unwrap_or(0.0) as f64, a.data.get(b + 1).copied().unwrap_or(0.0) as f64, a.data.get(b + 2).copied().unwrap_or(0.0) as f64];
                            let mut r3 = [0f32; 3];
                            for r in 0..3 {
                                r3[r] = (x[r * 4] * nn[0] + x[r * 4 + 1] * nn[1] + x[r * 4 + 2] * nn[2]) as f32;
                            }
                            r3
                        }
                        _ => [0.0, 1.0, 0.0],
                    };
                    part.normals.push(n);
                    let col = |a: Option<&VertexArray>, attr: u32| -> [f32; 4] {
                        match (a, v.get(attr)) {
                            (Some(a), Some(i)) => {
                                let b = i as usize * 4;
                                if b + 4 <= a.data.len() {
                                    [a.data[b], a.data[b + 1], a.data[b + 2], a.data[b + 3]]
                                } else {
                                    [1.0; 4]
                                }
                            }
                            _ => [1.0; 4],
                        }
                    };
                    part.color0.push(col(c0a, 11));
                    part.color1.push(col(c1a, 12));
                    for k in 0..8u32 {
                        if let Some(list) = part.uvs[k as usize].as_mut() {
                            let a = &self.vertex_arrays[&(13 + k)];
                            let uv = match v.get(13 + k) {
                                Some(i) => {
                                    let b = i as usize * a.components;
                                    [a.data.get(b).copied().unwrap_or(0.0), if a.components > 1 { a.data.get(b + 1).copied().unwrap_or(0.0) } else { 0.0 }]
                                }
                                None => [0.0, 0.0],
                            };
                            list.push(uv);
                        }
                    }
                }
            }
            out.push(part);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_identity() {
        assert_eq!(srt([1.0; 3], [0.0; 3], [0.0; 3]), IDENTITY);
    }

    #[test]
    fn srt_translation_and_rotation() {
        let m = srt([1.0; 3], [0.0, 0.0, std::f32::consts::FRAC_PI_2], [1.0, 2.0, 3.0]);
        assert!((m[0]).abs() < 1e-6 && (m[4] - 1.0).abs() < 1e-6);
        assert_eq!([m[3], m[7], m[11]], [1.0, 2.0, 3.0]);
    }

    #[test]
    fn not_a_model() {
        assert!(read(b"RARC0000000000000000000000000000", "x").is_err());
    }

    #[test]
    fn real_model_if_given() {
        let Ok(path) = std::env::var("CUBIFY_TEST_BMD") else { return };
        let d = std::fs::read(&path).unwrap();
        let d = crate::yaz0::decompress_if_needed(&d).unwrap();
        let m = read(&d, &path).unwrap();
        let geo = m.build_geometry();
        let tris: usize = m.shapes.iter().map(|s| s.tris.len()).sum();
        println!(
            "{path}: {} joints, {} envelopes, {} drw, {} shapes, {} tris, {} materials, {} textures, INF1 {:?}",
            m.joints.len(),
            m.envelopes.len(),
            m.draw_matrices.len(),
            m.shapes.len(),
            tris,
            m.materials.len(),
            m.textures.len(),
            m.inf1_counts
        );
        assert_eq!(geo.len(), m.shapes.len());
        for t in m.decode_textures(&d) {
            let t = t.unwrap();
            assert!(!t.levels.is_empty(), "{} decoded no levels", t.name);
        }
    }
}

impl Bmd {
    pub fn repose(&mut self, pose: &[Option<([f32; 3], [f32; 3], [f32; 3])>]) {
        for i in 0..self.joints.len() {
            let j = &self.joints[i];
            let (s, r, t) = pose.get(i).copied().flatten().unwrap_or((j.scale, j.rotation, j.translation));
            let l = srt(s, r, t);
            self.world[i] = match j.parent {
                Some(p) if p < i => mul(&self.world[p], &l),
                _ => l,
            };
        }
        let world = &self.world;
        self.draw_matrix_rest = self
            .draw_matrices
            .iter()
            .map(|dm| match *dm {
                DrawMatrix::Rigid(j) => world.get(j as usize).copied().unwrap_or(IDENTITY),
                DrawMatrix::Envelope(ei) => {
                    let mut r = [0.0; 16];
                    for &(j, wt) in self.envelopes.get(ei as usize).map(|v| v.as_slice()).unwrap_or(&[]) {
                        let (Some(wm), Some(ib)) = (world.get(j as usize), self.inverse_bind.get(j as usize)) else { continue };
                        let x = mul(wm, ib);
                        for k in 0..16 {
                            r[k] += wt as f64 * x[k];
                        }
                    }
                    r
                }
            })
            .collect();
    }
}
