use std::collections::HashMap;

use crate::bytes::{err, FormatError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlphaMode {
    #[default]
    Opaque,
    Cutout,
    Blend,
}

#[derive(Debug, Clone)]
pub struct BuildTexture {
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub rgba: Vec<u8>,
    pub wrap: u8,
}

#[derive(Debug, Clone)]
pub struct BuildMaterial {
    pub name: String,
    pub texture: Option<usize>,
    pub cull: u8,
    pub alpha: AlphaMode,
}

#[derive(Debug, Clone, Default)]
pub struct BuildMesh {
    pub material: usize,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colors: Vec<[u8; 4]>,
    pub uvs: Vec<[f32; 2]>,
    pub tris: Vec<[u32; 3]>,
}

#[derive(Debug, Clone, Default)]
pub struct BuildModel {
    pub meshes: Vec<BuildMesh>,
    pub materials: Vec<BuildMaterial>,
    pub textures: Vec<BuildTexture>,
}

/// What a hand-made scene can ask of a material beyond the plain one (see `write_with`).
#[derive(Debug, Clone, Default)]
pub struct Finish {
    /// The texture goes through its own matrix, so a .btk can scroll it.
    pub scroll: bool,
    /// Added on top whatever the light (TEV register 0, which a .brk can animate): windows, lamps.
    pub glow: [i16; 3],
    /// Brightness step of the last sum: 0 = x1, 1 = x2 (None = the plain material's own).
    pub scale: Option<u8>,
    /// Blended by adding, for light and spray (with AlphaMode::Blend).
    pub add: bool,
    /// Smaller copies of the texture for far away.
    pub mips: bool,
}

#[derive(Default)]
struct W {
    b: Vec<u8>,
}

impl W {
    fn u8(&mut self, v: u8) {
        self.b.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.b.extend_from_slice(&v.to_be_bytes());
    }
    fn i16(&mut self, v: i16) {
        self.b.extend_from_slice(&v.to_be_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.b.extend_from_slice(&v.to_be_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.b.extend_from_slice(&v.to_be_bytes());
    }
    fn bytes(&mut self, v: &[u8]) {
        self.b.extend_from_slice(v);
    }
    fn len(&self) -> usize {
        self.b.len()
    }
    fn align(&mut self, n: usize) {
        while self.b.len() % n != 0 {
            self.b.push(0);
        }
    }
    fn put_u32(&mut self, at: usize, v: u32) {
        self.b[at..at + 4].copy_from_slice(&v.to_be_bytes());
    }
    fn put_u16(&mut self, at: usize, v: u16) {
        self.b[at..at + 2].copy_from_slice(&v.to_be_bytes());
    }
}

pub fn name_hash(s: &str) -> u16 {
    let mut k: u32 = 0;
    for c in s.bytes() {
        k = k.wrapping_mul(3).wrapping_add(c as u32);
    }
    k as u16
}

pub(crate) fn name_table(names: &[String]) -> Vec<u8> {
    let mut w = W::default();
    w.u16(names.len() as u16);
    w.u16(0xFFFF);
    let mut off = 4 + 4 * names.len();
    for n in names {
        w.u16(name_hash(n));
        w.u16(off as u16);
        off += n.len() + 1;
    }
    for n in names {
        w.bytes(n.as_bytes());
        w.u8(0);
    }
    w.b
}

fn section(tag: &[u8; 4], f: impl FnOnce(&mut W)) -> Vec<u8> {
    let mut w = W::default();
    w.bytes(tag);
    w.u32(0);
    f(&mut w);
    w.align(32);
    let n = w.len() as u32;
    w.put_u32(4, n);
    w.b
}

const AMB: [u8; 4] = [0x1E, 0x1E, 0x1E, 0xFF];
const MAT_COLOR: [u8; 4] = [0xCC, 0xCC, 0xCC, 0xFF];
const CHANS: [[u8; 8]; 4] = [
    [1, 1, 0xFF, 2, 1, 0, 0xFF, 0xFF],
    [0, 1, 0, 2, 1, 0, 0xFF, 0xFF],
    [1, 0, 0, 1, 0, 0, 0xFF, 0xFF],
    [0, 0, 0, 0, 2, 0, 0xFF, 0xFF],
];
const STAGE: [u8; 20] = [0xFF, 0x0E, 0x08, 0x0A, 0x02, 0x00, 0x00, 0x02, 0x01, 0x00, 0x07, 0x05, 0x04, 0x07, 0x00, 0x00, 0x00, 0x01, 0x00, 0xFF];
const FOG: [u8; 0x2C] = [
    0x02, 0x00, 0x01, 0x40, 0x00, 0x00, 0x00, 0x00, 0x48, 0x43, 0x50, 0x00, 0x3F, 0x80, 0x00, 0x00, 0x48, 0x43, 0x50, 0x00, 0xFF, 0xFF, 0xFF, 0xFF,
    0x01, 0x00, 0x01, 0x01, 0x01, 0x03, 0x01, 0x06, 0x01, 0x09, 0x01, 0x0D, 0x01, 0x12, 0x01, 0x17, 0x01, 0x1D, 0x01, 0x24,
];
const NBT: [u8; 16] = [0x00, 0xFF, 0xFF, 0xFF, 0x3F, 0x80, 0, 0, 0x3F, 0x80, 0, 0, 0x3F, 0x80, 0, 0];

fn intern<T: PartialEq + Clone>(t: &mut Vec<T>, v: T) -> u16 {
    match t.iter().position(|x| *x == v) {
        Some(i) => i as u16,
        None => {
            t.push(v);
            (t.len() - 1) as u16
        }
    }
}

fn bounds(p: &[[f32; 3]]) -> ([f32; 3], [f32; 3], f32) {
    if p.is_empty() {
        return ([0.0; 3], [0.0; 3], 0.0);
    }
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in p {
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    let r = p.iter().map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()).fold(0.0, f32::max);
    (lo, hi, r)
}

fn white_texture() -> BuildTexture {
    BuildTexture { name: "cubify_white".into(), width: 8, height: 8, rgba: vec![255; 8 * 8 * 4], wrap: 1 }
}

pub fn write(model: &BuildModel) -> Result<Vec<u8>, FormatError> {
    write_with(model, &[])
}

/// `write`, with a finish for each material (missing ones are plain).
pub fn write_with(model: &BuildModel, finish: &[Finish]) -> Result<Vec<u8>, FormatError> {
    let plain = Finish::default();
    let fin = |mi: usize| finish.get(mi).unwrap_or(&plain);
    if model.meshes.is_empty() {
        return err("nothing to write: the model has no meshes");
    }
    if model.materials.is_empty() {
        return err("the model has no materials");
    }
    for (i, m) in model.meshes.iter().enumerate() {
        let n = m.positions.len();
        if m.normals.len() != n || m.colors.len() != n || m.uvs.len() != n {
            return err(format!("mesh {i}: positions, normals, colours and uvs must have the same count"));
        }
        if m.material >= model.materials.len() {
            return err(format!("mesh {i}: material {} does not exist", m.material));
        }
        if m.tris.iter().flatten().any(|&v| v as usize >= n) {
            return err(format!("mesh {i}: a triangle uses a vertex that does not exist"));
        }
    }
    let mut textures = model.textures.clone();
    for t in &textures {
        if !t.width.is_power_of_two() || !t.height.is_power_of_two() || t.width > 1024 || t.height > 1024 {
            return err(format!("texture {}: width and height must be powers of two up to 1024", t.name));
        }
        if t.rgba.len() != t.width as usize * t.height as usize * 4 {
            return err(format!("texture {}: pixel data does not match its size", t.name));
        }
    }
    let mut white: Option<usize> = None;
    let mat_tex: Vec<usize> = model
        .materials
        .iter()
        .map(|m| match m.texture {
            Some(t) if t < textures.len() => t,
            _ => *white.get_or_insert_with(|| {
                textures.push(white_texture());
                textures.len() - 1
            }),
        })
        .collect();

    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut nrm: Vec<[f32; 3]> = Vec::new();
    let mut col: Vec<[u8; 4]> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let (mut pmap, mut nmap, mut cmap, mut umap) = (HashMap::new(), HashMap::new(), HashMap::new(), HashMap::new());
    fn key3(v: [f32; 3]) -> [u32; 3] {
        v.map(|x| if x == 0.0 { 0 } else { x.to_bits() })
    }
    let mut idx: Vec<Vec<[u16; 4]>> = Vec::new();
    for m in &model.meshes {
        let mut v = Vec::with_capacity(m.positions.len());
        for k in 0..m.positions.len() {
            let n = m.normals[k];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let n = if l > 1e-8 { [n[0] / l, n[1] / l, n[2] / l] } else { [0.0, 1.0, 0.0] };
            let pi = *pmap.entry(key3(m.positions[k])).or_insert_with(|| {
                pos.push(m.positions[k]);
                pos.len() - 1
            });
            let ni = *nmap.entry(key3(n)).or_insert_with(|| {
                nrm.push(n);
                nrm.len() - 1
            });
            let ci = *cmap.entry(m.colors[k]).or_insert_with(|| {
                col.push(m.colors[k]);
                col.len() - 1
            });
            let ui = *umap.entry([m.uvs[k][0].to_bits(), m.uvs[k][1].to_bits()]).or_insert_with(|| {
                uv.push(m.uvs[k]);
                uv.len() - 1
            });
            if pi > 0xFFFF || ni > 0xFFFF || ci > 0xFFFF || ui > 0xFFFF {
                return err("too many vertices: more than 65,536 different positions, normals, colours or uvs");
            }
            v.push([pi as u16, ni as u16, ci as u16, ui as u16]);
        }
        idx.push(v);
    }
    let (lo, hi, radius) = bounds(&pos);

    let inf1 = section(b"INF1", |w| {
        w.u16(0);
        w.u16(0xFFFF);
        w.u32(model.meshes.len() as u32);
        w.u32(pos.len() as u32);
        w.u32(0x18);
        let node = |w: &mut W, t: u16, v: u16| {
            w.u16(t);
            w.u16(v);
        };
        node(w, 0x10, 0);
        node(w, 1, 0);
        for (si, m) in model.meshes.iter().enumerate() {
            let _ = m;
            node(w, 0x11, si as u16);
            node(w, 1, 0);
            node(w, 0x12, si as u16);
            node(w, 2, 0);
        }
        node(w, 2, 0);
        node(w, 0, 0);
    });

    let vtx1 = section(b"VTX1", |w| {
        w.u32(0x40);
        let offs_at = w.len();
        for _ in 0..13 {
            w.u32(0);
        }
        for &(a, c, t) in &[(9u32, 1u32, 4u32), (10, 0, 4), (11, 1, 5), (13, 1, 4)] {
            w.u32(a);
            w.u32(c);
            w.u32(t);
            w.u8(0);
            w.bytes(&[0xFF; 3]);
        }
        w.u32(0xFF);
        w.u32(1);
        w.u32(0);
        w.u8(0);
        w.bytes(&[0xFF; 3]);
        w.align(32);
        let p0 = w.len();
        for v in &pos {
            v.iter().for_each(|&x| w.f32(x));
        }
        w.align(32);
        let n0 = w.len();
        for v in &nrm {
            v.iter().for_each(|&x| w.f32(x));
        }
        w.align(32);
        let c0 = w.len();
        for c in &col {
            w.bytes(c);
        }
        w.align(32);
        let t0 = w.len();
        for v in &uv {
            w.f32(v[0]);
            w.f32(v[1]);
        }
        w.put_u32(offs_at, p0 as u32);
        w.put_u32(offs_at + 4, n0 as u32);
        w.put_u32(offs_at + 12, c0 as u32);
        w.put_u32(offs_at + 20, t0 as u32);
    });

    let evp1 = section(b"EVP1", |w| {
        w.u16(0);
        w.u16(0xFFFF);
        for _ in 0..4 {
            w.u32(0);
        }
    });
    let drw1 = section(b"DRW1", |w| {
        w.u16(1);
        w.u16(0xFFFF);
        w.u32(0x14);
        w.u32(0x16);
        w.u8(0);
        w.u8(0);
        w.u16(0);
    });

    let jnt1 = section(b"JNT1", |w| {
        w.u16(1);
        w.u16(0xFFFF);
        w.u32(0x18);
        w.u32(0x58);
        w.u32(0x5C);
        w.u16(0);
        w.u8(0);
        w.u8(0xFF);
        for _ in 0..3 {
            w.f32(1.0);
        }
        for _ in 0..3 {
            w.i16(0);
        }
        w.u16(0xFFFF);
        for _ in 0..3 {
            w.f32(0.0);
        }
        w.f32(radius);
        lo.iter().for_each(|&x| w.f32(x));
        hi.iter().for_each(|&x| w.f32(x));
        w.u16(0);
        w.u16(0xFFFF);
        w.bytes(&name_table(&["world_root".to_string()]));
    });

    let ns = model.meshes.len();
    let mut dl = W::default();
    let mut draws: Vec<(u32, u32)> = Vec::new();
    for (si, m) in model.meshes.iter().enumerate() {
        let start = dl.len();
        for chunk in m.tris.chunks(21845) {
            dl.u8(0x90);
            dl.u16((chunk.len() * 3) as u16);
            for t in chunk {
                for &v in &[t[0], t[2], t[1]] {
                    let q = idx[si][v as usize];
                    q.iter().for_each(|&x| dl.u16(x));
                }
            }
        }
        dl.align(32);
        draws.push(((dl.len() - start) as u32, start as u32));
    }
    let shp1 = section(b"SHP1", |w| {
        w.u16(ns as u16);
        w.u16(0xFFFF);
        let offs_at = w.len();
        for _ in 0..8 {
            w.u32(0);
        }
        w.align(4);
        let init = w.len();
        for (si, m) in model.meshes.iter().enumerate() {
            let (slo, shi, sr) = bounds(&m.positions);
            w.u8(0);
            w.u8(0xFF);
            w.u16(1);
            w.u16(0);
            w.u16(0);
            w.u16(si as u16);
            w.u16(0xFFFF);
            w.f32(sr);
            slo.iter().for_each(|&x| w.f32(x));
            shi.iter().for_each(|&x| w.f32(x));
        }
        w.align(4);
        let index = w.len();
        for si in 0..ns {
            w.u16(si as u16);
        }
        w.align(4);
        let desc = w.len();
        for a in [9u32, 10, 11, 13] {
            w.u32(a);
            w.u32(3);
        }
        w.u32(0xFF);
        w.u32(0);
        let mtx_table = w.len();
        w.u16(0);
        w.align(32);
        let dlo = w.len();
        w.bytes(&dl.b);
        let mtx_init = w.len();
        w.u16(0);
        w.u16(1);
        w.u32(0);
        let draw_init = w.len();
        for &(size, off) in &draws {
            w.u32(size);
            w.u32(off);
        }
        for (k, v) in [init, index, 0, desc, mtx_table, dlo, mtx_init, draw_init].into_iter().enumerate() {
            w.put_u32(offs_at + 4 * k, v as u32);
        }
    });

    let mut cull_t: Vec<u32> = Vec::new();
    let mut ac_t: Vec<[u8; 8]> = Vec::new();
    let mut blend_t: Vec<[u8; 4]> = Vec::new();
    let mut zmode_t: Vec<[u8; 4]> = Vec::new();
    let mut zcomp_t: Vec<u8> = Vec::new();
    let mut texno_t: Vec<u16> = Vec::new();
    let mut stage_t: Vec<[u8; 20]> = vec![STAGE];
    let mut reg_t: Vec<[i16; 4]> = vec![[0, 0, 0, 255], [255, 255, 255, 255], [0, 0, 0, 0]];
    let mut entries: Vec<[u8; 0x14C]> = Vec::new();
    for (mi, m) in model.materials.iter().enumerate() {
        let mut e = [0xFFu8; 0x14C];
        let (flag, ac, blend, zmode, zcomp) = match m.alpha {
            AlphaMode::Opaque => (1u8, [7, 0, 1, 7, 0, 0xFF, 0xFF, 0xFF], [0, 1, 0, 3], [1, 3, 1, 0xFF], 1u8),
            AlphaMode::Cutout => (1u8, [6, 128, 0, 3, 255, 0xFF, 0xFF, 0xFF], [0, 1, 0, 3], [1, 3, 1, 0xFF], 0u8),
            AlphaMode::Blend => (4u8, [7, 0, 1, 7, 0, 0xFF, 0xFF, 0xFF], [1, 4, if fin(mi).add { 1 } else { 5 }, 3], [1, 3, 0, 0xFF], 1u8),
        };
        let mut stage = STAGE;
        if let Some(k) = fin(mi).scale {
            stage[7] = k;
        }
        let stage = intern(&mut stage_t, stage);
        let g = fin(mi).glow;
        let glow = if g == [0; 3] { 0 } else { intern(&mut reg_t, [g[0], g[1], g[2], 255]) };
        e[0] = flag;
        e[1] = intern(&mut cull_t, m.cull.min(3) as u32) as u8;
        e[2] = 0;
        e[3] = 0;
        e[4] = 0;
        e[5] = intern(&mut zcomp_t, zcomp) as u8;
        e[6] = intern(&mut zmode_t, zmode) as u8;
        e[7] = 0;
        let h = |e: &mut [u8; 0x14C], at: usize, v: u16| e[at..at + 2].copy_from_slice(&v.to_be_bytes());
        h(&mut e, 0x08, 0);
        h(&mut e, 0x0A, 0);
        for k in 0..4 {
            h(&mut e, 0x0C + 2 * k, k as u16);
        }
        h(&mut e, 0x14, 0);
        h(&mut e, 0x16, 1);
        h(&mut e, 0x28, u16::from(fin(mi).scroll));
        if fin(mi).scroll {
            h(&mut e, 0x48, 0);
        }
        h(&mut e, 0x84, intern(&mut texno_t, mat_tex[mi] as u16));
        for (k, v) in [0u16, 1, 1, 1].into_iter().enumerate() {
            h(&mut e, 0x94 + 2 * k, v);
        }
        for k in 0..16 {
            e[0x9C + k] = 0x0C;
            e[0xAC + k] = if k == 0 { 0x1F } else { 0x1C };
        }
        h(&mut e, 0xBC, 0);
        for (k, v) in [glow, 1, 1, 2].into_iter().enumerate() {
            h(&mut e, 0xDC + 2 * k, v);
        }
        h(&mut e, 0xE4, stage);
        h(&mut e, 0x104, 0);
        for k in 0..4 {
            h(&mut e, 0x124 + 2 * k, 0);
        }
        h(&mut e, 0x144, 0);
        h(&mut e, 0x146, intern(&mut ac_t, ac));
        h(&mut e, 0x148, intern(&mut blend_t, blend));
        h(&mut e, 0x14A, 0);
        entries.push(e);
    }
    let uses = model.meshes.len();
    let names: Vec<String> = model.meshes.iter().map(|m| model.materials[m.material].name.clone()).collect();
    let mat3 = section(b"MAT3", |w| {
        w.u16(uses as u16);
        w.u16(0xFFFF);
        let offs_at = w.len();
        for _ in 0..30 {
            w.u32(0);
        }
        let mut offs = [0u32; 30];
        let mut table = |w: &mut W, k: usize, f: &dyn Fn(&mut W)| {
            w.align(4);
            offs[k] = w.len() as u32;
            f(w);
        };
        table(w, 0, &|w| entries.iter().for_each(|e| w.bytes(e)));
        table(w, 1, &|w| model.meshes.iter().for_each(|m| w.u16(m.material as u16)));
        table(w, 2, &|w| w.bytes(&name_table(&names)));
        table(w, 4, &|w| cull_t.iter().for_each(|&c| w.u32(c)));
        table(w, 5, &|w| w.bytes(&MAT_COLOR));
        table(w, 6, &|w| w.u8(1));
        table(w, 7, &|w| CHANS.iter().for_each(|c| w.bytes(c)));
        table(w, 8, &|w| {
            w.bytes(&AMB);
            w.bytes(&[0, 0, 0, 0]);
        });
        table(w, 10, &|w| w.u8(1));
        let scrolls = finish.iter().any(|f| f.scroll);
        table(w, 11, &|w| {
            w.bytes(&[1, 4, 0x3C, 0xFF]);
            if scrolls {
                w.bytes(&[1, 4, 0x1E, 0xFF]);
            }
        });
        if scrolls {
            // one plain texture matrix: no turn, no stretch, about the middle of the picture
            table(w, 13, &|w| {
                w.bytes(&[1, 0, 0xFF, 0xFF]);
                [0.5f32, 0.5, 0.5, 1.0, 1.0].iter().for_each(|&x| w.f32(x));
                w.i16(0);
                w.u16(0xFFFF);
                [0.0f32, 0.0].iter().for_each(|&x| w.f32(x));
                (0..16).for_each(|k| w.f32(if k % 5 == 0 { 1.0 } else { 0.0 }));
            });
        }
        table(w, 15, &|w| texno_t.iter().for_each(|&t| w.u16(t)));
        table(w, 16, &|w| w.bytes(&[0, 0, 4, 0xFF]));
        table(w, 17, &|w| {
            for c in &reg_t {
                c.iter().for_each(|&x| w.i16(x));
            }
        });
        table(w, 18, &|w| {
            w.bytes(&[0, 0, 0, 0xFF]);
            w.bytes(&[0xFF; 4]);
        });
        table(w, 19, &|w| w.u8(1));
        table(w, 20, &|w| stage_t.iter().for_each(|s| w.bytes(s)));
        table(w, 21, &|w| w.bytes(&[0, 0, 0xFF, 0xFF]));
        table(w, 22, &|w| w.bytes(&[0, 1, 2, 3]));
        table(w, 23, &|w| w.bytes(&FOG));
        table(w, 24, &|w| ac_t.iter().for_each(|a| w.bytes(a)));
        table(w, 25, &|w| blend_t.iter().for_each(|b| w.bytes(b)));
        table(w, 26, &|w| zmode_t.iter().for_each(|z| w.bytes(z)));
        table(w, 27, &|w| zcomp_t.iter().for_each(|&z| w.u8(z)));
        table(w, 28, &|w| w.u8(1));
        table(w, 29, &|w| w.bytes(&NBT));
        offs[3] = offs[2];
        for (k, v) in offs.iter().enumerate() {
            w.put_u32(offs_at + 4 * k, *v);
        }
    });

    let tex1 = section(b"TEX1", |w| {
        w.u16(textures.len() as u16);
        w.u16(0xFFFF);
        w.u32(0x20);
        let name_at = w.len();
        w.u32(0);
        w.align(32);
        let hdr0 = w.len();
        for _ in &textures {
            w.bytes(&[0; 32]);
        }
        for (i, t) in textures.iter().enumerate() {
            w.align(32);
            let data = w.len();
            let opaque = t.rgba.chunks(4).all(|p| p[3] == 255);
            let binary = t.rgba.chunks(4).all(|p| p[3] == 0 || p[3] == 255);
            let (fmt, bytes) = if binary { (14u8, encode_cmpr(t)) } else { (6u8, encode_rgba8(t)) };
            w.bytes(&bytes);
            // smaller copies, each half the last, down to one tile
            let mut levels = 1u8;
            if (0..model.materials.len()).any(|m| mat_tex[m] == i && fin(m).mips) {
                let mut small = t.clone();
                while small.width > 8 && small.height > 8 {
                    small = halve(&small);
                    w.bytes(&if fmt == 14 { encode_cmpr(&small) } else { encode_rgba8(&small) });
                    levels += 1;
                }
            }
            let h = hdr0 + 32 * i;
            let mut hd = W::default();
            hd.u8(fmt);
            hd.u8(if opaque { 0 } else { 1 });
            hd.u16(t.width);
            hd.u16(t.height);
            hd.u8(t.wrap);
            hd.u8(t.wrap);
            hd.bytes(&[0, 0, 0, 0, 0, 0, 0, 0]);
            hd.u8(u8::from(levels > 1));
            hd.u8(0);
            hd.u8(0);
            hd.u8(0);
            hd.u8(if levels > 1 { 5 } else { 1 });
            hd.u8(1);
            hd.u8(0);
            hd.u8((levels - 1) * 8);
            hd.u8(levels);
            hd.u8(0);
            hd.u16(0);
            hd.u32((data - h) as u32);
            w.b[h..h + 32].copy_from_slice(&hd.b);
        }
        w.align(4);
        let nt = w.len();
        w.bytes(&name_table(&textures.iter().map(|t| t.name.clone()).collect::<Vec<_>>()));
        w.put_u32(name_at, nt as u32);
    });

    let blocks = [inf1, vtx1, evp1, drw1, jnt1, shp1, mat3, tex1];
    let mut f = W::default();
    f.bytes(b"J3D2bmd3");
    f.u32(0);
    f.u32(blocks.len() as u32);
    f.bytes(b"SVR3");
    f.bytes(&[0xFF; 12]);
    for b in &blocks {
        f.bytes(b);
    }
    let n = f.len() as u32;
    f.put_u32(8, n);
    let _ = W::put_u16;
    Ok(f.b)
}

/// Half the size, each point the middle of four (see-through points don't bleed their colour in).
fn halve(t: &BuildTexture) -> BuildTexture {
    let (w, h) = ((t.width / 2).max(1), (t.height / 2).max(1));
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h as u32 {
        for x in 0..w as u32 {
            let p = [px(t, 2 * x, 2 * y), px(t, 2 * x + 1, 2 * y), px(t, 2 * x, 2 * y + 1), px(t, 2 * x + 1, 2 * y + 1)];
            let a: u32 = p.iter().map(|c| c[3] as u32).sum();
            for k in 0..3 {
                let s: u32 = p.iter().map(|c| c[k] as u32 * if a == 0 { 1 } else { c[3] as u32 }).sum();
                rgba.push((s / if a == 0 { 4 } else { a }) as u8);
            }
            // a cut-out edge stays all or nothing, or far leaves would thin out to nothing
            rgba.push(if p.iter().all(|c| c[3] == 0 || c[3] == 255) { if a >= 510 { 255 } else { 0 } } else { (a / 4) as u8 });
        }
    }
    BuildTexture { name: t.name.clone(), width: w, height: h, rgba, wrap: t.wrap }
}

fn px(t: &BuildTexture, x: u32, y: u32) -> [u8; 4] {
    let (x, y) = (x.min(t.width as u32 - 1), y.min(t.height as u32 - 1));
    let i = ((y * t.width as u32 + x) * 4) as usize;
    [t.rgba[i], t.rgba[i + 1], t.rgba[i + 2], t.rgba[i + 3]]
}

pub fn encode_rgba8(t: &BuildTexture) -> Vec<u8> {
    let (w, h) = (t.width as u32, t.height as u32);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for by in (0..h).step_by(4) {
        for bx in (0..w).step_by(4) {
            let mut gb = Vec::with_capacity(32);
            for y in 0..4 {
                for x in 0..4 {
                    let p = px(t, bx + x, by + y);
                    out.push(p[3]);
                    out.push(p[0]);
                    gb.push(p[1]);
                    gb.push(p[2]);
                }
            }
            out.extend_from_slice(&gb);
        }
    }
    out
}

fn to565(c: [f32; 3]) -> u16 {
    let r = (c[0].clamp(0.0, 255.0) * 31.0 / 255.0).round() as u16;
    let g = (c[1].clamp(0.0, 255.0) * 63.0 / 255.0).round() as u16;
    let b = (c[2].clamp(0.0, 255.0) * 31.0 / 255.0).round() as u16;
    r << 11 | g << 5 | b
}

fn from565(v: u16) -> [f32; 3] {
    let r = ((v >> 11) & 31) as f32;
    let g = ((v >> 5) & 63) as f32;
    let b = (v & 31) as f32;
    [(r * 8.0 + r / 4.0).floor(), (g * 4.0 + g / 16.0).floor(), (b * 8.0 + b / 4.0).floor()]
}

pub fn encode_cmpr(t: &BuildTexture) -> Vec<u8> {
    let (w, h) = (t.width as u32, t.height as u32);
    let mut out = Vec::new();
    for ty in (0..h.max(8)).step_by(8) {
        for tx in (0..w.max(8)).step_by(8) {
            for sub in 0..4u32 {
                let (bx, by) = (tx + (sub & 1) * 4, ty + (sub >> 1) * 4);
                let mut c = [[0f32; 3]; 16];
                let mut clear = [false; 16];
                for k in 0..16u32 {
                    let p = px(t, bx + (k & 3), by + (k >> 2));
                    c[k as usize] = [p[0] as f32, p[1] as f32, p[2] as f32];
                    clear[k as usize] = p[3] < 128;
                }
                if clear.iter().any(|&x| x) {
                    out.extend_from_slice(&cmpr_clear_block(&c, &clear));
                    continue;
                }
                let (mut a, mut b, mut best) = (0, 0, -1.0f32);
                for i in 0..16 {
                    for j in i + 1..16 {
                        let d: f32 = (0..3).map(|k| (c[i][k] - c[j][k]).powi(2)).sum();
                        if d > best {
                            best = d;
                            a = i;
                            b = j;
                        }
                    }
                }
                let (mut c0, mut c1) = (to565(c[a]), to565(c[b]));
                if c0 < c1 {
                    std::mem::swap(&mut c0, &mut c1);
                }
                let mut word: u32 = 0;
                if c0 == c1 {
                } else {
                    let (p0, p1) = (from565(c0), from565(c1));
                    let pal = [
                        p0,
                        p1,
                        [(2.0 * p0[0] + p1[0]) / 3.0, (2.0 * p0[1] + p1[1]) / 3.0, (2.0 * p0[2] + p1[2]) / 3.0],
                        [(p0[0] + 2.0 * p1[0]) / 3.0, (p0[1] + 2.0 * p1[1]) / 3.0, (p0[2] + 2.0 * p1[2]) / 3.0],
                    ];
                    for (k, cc) in c.iter().enumerate() {
                        let mut bi = 0;
                        let mut bd = f32::MAX;
                        for (pi, p) in pal.iter().enumerate() {
                            let d: f32 = (0..3).map(|q| (cc[q] - p[q]).powi(2)).sum();
                            if d < bd {
                                bd = d;
                                bi = pi;
                            }
                        }
                        word |= (bi as u32) << (30 - 2 * k as u32);
                    }
                }
                out.extend_from_slice(&c0.to_be_bytes());
                out.extend_from_slice(&c1.to_be_bytes());
                out.extend_from_slice(&word.to_be_bytes());
            }
        }
    }
    out
}

fn cmpr_clear_block(c: &[[f32; 3]; 16], clear: &[bool; 16]) -> [u8; 8] {
    let solid: Vec<usize> = (0..16).filter(|&k| !clear[k]).collect();
    let (mut a, mut b, mut best) = (solid.first().copied().unwrap_or(0), solid.first().copied().unwrap_or(0), -1.0f32);
    for (x, &i) in solid.iter().enumerate() {
        for &j in &solid[x + 1..] {
            let d: f32 = (0..3).map(|k| (c[i][k] - c[j][k]).powi(2)).sum();
            if d > best {
                best = d;
                a = i;
                b = j;
            }
        }
    }
    let (mut c0, mut c1) = if solid.is_empty() { (0, 0) } else { (to565(c[a]), to565(c[b])) };
    if c0 > c1 {
        std::mem::swap(&mut c0, &mut c1);
    }
    let (p0, p1) = (from565(c0), from565(c1));
    let pal = [p0, p1, [(p0[0] + p1[0]) / 2.0, (p0[1] + p1[1]) / 2.0, (p0[2] + p1[2]) / 2.0]];
    let mut word: u32 = 0;
    for k in 0..16 {
        let bi = if clear[k] {
            3
        } else {
            let mut bi = 0;
            let mut bd = f32::MAX;
            for (pi, p) in pal.iter().enumerate() {
                let d: f32 = (0..3).map(|q| (c[k][q] - p[q]).powi(2)).sum();
                if d < bd {
                    bd = d;
                    bi = pi;
                }
            }
            bi as u32
        };
        word |= bi << (30 - 2 * k as u32);
    }
    let mut o = [0u8; 8];
    o[..2].copy_from_slice(&c0.to_be_bytes());
    o[2..4].copy_from_slice(&c1.to_be_bytes());
    o[4..].copy_from_slice(&word.to_be_bytes());
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{bmd, gxtex};

    #[test]
    fn cmpr_keeps_cutout_alpha() {
        let mut t = BuildTexture { name: "a".into(), width: 16, height: 8, rgba: vec![0; 16 * 8 * 4], wrap: 0 };
        for (i, p) in t.rgba.chunks_mut(4).enumerate() {
            let (x, y) = (i % 16, i / 16);
            p.copy_from_slice(&if (x + y) % 3 == 0 { [0, 0, 0, 0] } else if x < 8 { [200, 40, 40, 255] } else { [30, 30, 220, 255] });
        }
        let enc = encode_cmpr(&t);
        assert_eq!(enc.len(), 16 * 8 / 2);
        let dec = gxtex::decode(&enc, 0, 14, 16, 8, 0, 0).unwrap();
        for (a, b) in dec.chunks(4).zip(t.rgba.chunks(4)) {
            assert_eq!(a[3], b[3]);
            if b[3] == 255 {
                assert!(a[..3].iter().zip(&b[..3]).all(|(x, y)| x.abs_diff(*y) <= 8), "{a:?} {b:?}");
            }
        }
    }

    fn cube(material: usize, c: [u8; 4]) -> BuildMesh {
        let mut m = BuildMesh { material, ..Default::default() };
        let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
            ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]),
            ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            ([0.0, -1.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
            ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ];
        for (n, u, v) in faces {
            let b = m.positions.len() as u32;
            for (s, t) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                m.positions.push([(n[0] + u[0] * s + v[0] * t) * 50.0, (n[1] + u[1] * s + v[1] * t) * 50.0, (n[2] + u[2] * s + v[2] * t) * 50.0]);
                m.normals.push(n);
                m.colors.push(c);
                m.uvs.push([(s + 1.0) / 2.0, (t + 1.0) / 2.0]);
            }
            m.tris.push([b, b + 1, b + 2]);
            m.tris.push([b, b + 2, b + 3]);
        }
        m
    }

    fn sample() -> BuildModel {
        let mut tex = vec![0u8; 16 * 16 * 4];
        for (i, p) in tex.chunks_mut(4).enumerate() {
            let (x, y) = (i % 16, i / 16);
            p.copy_from_slice(&if (x / 4 + y / 4) % 2 == 0 { [200, 40, 40, 255] } else { [30, 30, 220, 255] });
        }
        BuildModel {
            meshes: vec![cube(0, [255, 255, 255, 255]), cube(1, [120, 80, 40, 255])],
            materials: vec![
                BuildMaterial { name: "wood".into(), texture: Some(0), cull: 0, alpha: AlphaMode::Opaque },
                BuildMaterial { name: "paint".into(), texture: None, cull: 2, alpha: AlphaMode::Cutout },
            ],
            textures: vec![BuildTexture { name: "checker".into(), width: 16, height: 16, rgba: tex, wrap: 1 }],
        }
    }

    #[test]
    fn hash_matches_jut() {
        assert_eq!(name_hash(""), 0);
        assert_eq!(name_hash("ab"), (97 * 3 + 98) as u16);
    }

    #[test]
    fn writes_a_model_the_reader_reads_back() {
        let m = sample();
        let d = write(&m).unwrap();
        assert_eq!(&d[..8], b"J3D2bmd3");
        assert_eq!(u32::from_be_bytes(d[8..12].try_into().unwrap()) as usize, d.len());
        let b = bmd::read(&d, "t.bmd").unwrap();
        assert_eq!(b.joints.len(), 1);
        assert_eq!(b.shapes.len(), 2);
        assert_eq!(b.materials.len(), 2);
        assert_eq!(b.materials[0].name, "wood");
        assert_eq!(b.materials[1].cull, 2);
        assert_eq!(b.materials[1].alpha_compare.0, 6);
        assert_eq!(b.texture_names, vec!["checker".to_string(), "cubify_white".to_string()]);
        assert_eq!(b.materials[0].tex_no[0], Some(0));
        assert_eq!(b.materials[1].tex_no[0], Some(1));
        assert!(!b.indirect_table_on);
        assert_eq!(b.inf1_counts, (2, 8));
        let parts = b.build_geometry();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].positions.len(), 36);
        let src = &m.meshes[1];
        for (k, t) in src.tris.iter().enumerate() {
            for (j, &c) in [t[0], t[2], t[1]].iter().enumerate() {
                assert_eq!(parts[1].positions[k * 3 + j], src.positions[c as usize]);
            }
        }
        assert_eq!(b.shape_material.get(&1), Some(&1));
        let tex = b.decode_textures(&d);
        let t0 = tex[0].as_ref().unwrap();
        let p = &t0.levels[0].rgba;
        assert!(p[..3].iter().zip([200u8, 40, 40]).all(|(&a, b)| a.abs_diff(b) <= 8), "{:?}", &p[..3]);
        let px = |x: usize, y: usize| &p[(y * 16 + x) * 4..(y * 16 + x) * 4 + 3];
        assert!(px(5, 0)[2] > 200 && px(5, 0)[0] < 50);
        let t1 = tex[1].as_ref().unwrap();
        assert!(t1.levels[0].rgba.iter().all(|&x| x == 255));
        let _ = gxtex::data_size(14, 16, 16);
    }

    #[test]
    fn rgba8_keeps_alpha() {
        let mut t = BuildTexture { name: "a".into(), width: 8, height: 4, rgba: vec![0; 8 * 4 * 4], wrap: 0 };
        for (i, p) in t.rgba.chunks_mut(4).enumerate() {
            p.copy_from_slice(&[i as u8, 2 * i as u8, 3 * i as u8, if i % 2 == 0 { 0 } else { 255 }]);
        }
        let enc = encode_rgba8(&t);
        let dec = gxtex::decode(&enc, 0, 6, 8, 4, 0, 0).unwrap();
        assert_eq!(dec, t.rgba);
    }

    #[test]
    fn rejects_bad_input() {
        let mut m = sample();
        m.meshes[0].tris.push([0, 1, 999]);
        assert!(write(&m).is_err());
        let mut m = sample();
        m.textures[0].width = 12;
        assert!(write(&m).is_err());
        assert!(write(&BuildModel::default()).is_err());
    }
}
