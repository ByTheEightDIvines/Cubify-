use std::collections::HashMap;

use crate::bmd::{self, Bmd, DrawMatrix, Mat4};
use crate::bytes::{err, u32_at, u8_at, FormatError};

#[derive(Debug, Clone, PartialEq)]
pub enum Skin {
    Rigid(u16),
    Weights(Vec<(u16, f32)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditVertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    pub c0: [f32; 4],
    pub c1: [f32; 4],
    pub uv: [[f32; 2]; 8],
    pub skin: Skin,
}

#[derive(Debug, Clone)]
pub struct EditShape {
    pub matrix_type: u8,
    pub has_normal: bool,
    pub has_c0: bool,
    pub has_c1: bool,
    pub has_uv: [bool; 8],
    pub verts: Vec<EditVertex>,
    pub tris: Vec<[u32; 3]>,
}

#[derive(Debug, Clone)]
pub struct EditModel {
    pub shapes: Vec<EditShape>,
}

pub fn invert(m: &Mat4) -> Option<Mat4> {
    let mut a = *m;
    let mut inv = bmd::IDENTITY;
    for c in 0..4 {
        let mut p = c;
        for r in c + 1..4 {
            if a[r * 4 + c].abs() > a[p * 4 + c].abs() {
                p = r;
            }
        }
        if a[p * 4 + c].abs() < 1e-12 {
            return None;
        }
        if p != c {
            for k in 0..4 {
                a.swap(c * 4 + k, p * 4 + k);
                inv.swap(c * 4 + k, p * 4 + k);
            }
        }
        let d = a[c * 4 + c];
        for k in 0..4 {
            a[c * 4 + k] /= d;
            inv[c * 4 + k] /= d;
        }
        for r in 0..4 {
            if r != c {
                let f = a[r * 4 + c];
                if f != 0.0 {
                    for k in 0..4 {
                        a[r * 4 + k] -= f * a[c * 4 + k];
                        inv[r * 4 + k] -= f * inv[c * 4 + k];
                    }
                }
            }
        }
    }
    Some(inv)
}

fn xf(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
    let p = [p[0] as f64, p[1] as f64, p[2] as f64];
    let mut o = [0f32; 3];
    for r in 0..3 {
        o[r] = (m[r * 4] * p[0] + m[r * 4 + 1] * p[1] + m[r * 4 + 2] * p[2] + m[r * 4 + 3]) as f32;
    }
    o
}

fn xn(m: &Mat4, n: [f32; 3]) -> [f32; 3] {
    let n = [n[0] as f64, n[1] as f64, n[2] as f64];
    let mut o = [0f64; 3];
    for r in 0..3 {
        o[r] = m[r * 4] * n[0] + m[r * 4 + 1] * n[1] + m[r * 4 + 2] * n[2];
    }
    let l = (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt();
    if l < 1e-12 {
        return [0.0, 1.0, 0.0];
    }
    [(o[0] / l) as f32, (o[1] / l) as f32, (o[2] / l) as f32]
}

fn inverse_binds(b: &Bmd) -> Vec<Mat4> {
    if b.envelopes.is_empty() {
        b.world.iter().map(|w| invert(w).unwrap_or(bmd::IDENTITY)).collect()
    } else {
        b.inverse_bind.clone()
    }
}

fn skin_matrix(b: &Bmd, ib: &[Mat4], s: &Skin) -> Mat4 {
    match s {
        Skin::Rigid(j) => b.world.get(*j as usize).copied().unwrap_or(bmd::IDENTITY),
        Skin::Weights(ws) => {
            let mut r = [0.0; 16];
            for &(j, w) in ws {
                let (Some(wm), Some(ib)) = (b.world.get(j as usize), ib.get(j as usize)) else { continue };
                let x = bmd::mul(wm, ib);
                for k in 0..16 {
                    r[k] += w as f64 * x[k];
                }
            }
            r
        }
    }
}

fn get(a: Option<&bmd::VertexArray>, i: Option<u16>, n: usize) -> Option<Vec<f32>> {
    let (a, i) = (a?, i?);
    let b = i as usize * a.components;
    (0..n).map(|k| if k < a.components { a.data.get(b + k).copied() } else { Some(0.0) }).collect()
}

impl EditModel {
    pub fn from_bmd(b: &Bmd) -> Result<EditModel, FormatError> {
        let ib = inverse_binds(b);
        let mut shapes = Vec::with_capacity(b.shapes.len());
        for (si, sh) in b.shapes.iter().enumerate() {
            if sh.attrs.iter().any(|&(a, _)| a == 25) {
                return err(format!("shape {si} uses NBT normals, which the writer doesn't support yet"));
            }
            let has = |a: u32| sh.attrs.iter().any(|&(x, _)| x == a);
            let mut es = EditShape {
                matrix_type: sh.matrix_type,
                has_normal: has(10),
                has_c0: has(11),
                has_c1: has(12),
                has_uv: std::array::from_fn(|k| has(13 + k as u32)),
                verts: Vec::with_capacity(sh.verts.len()),
                tris: sh.tris.clone(),
            };
            for v in &sh.verts {
                let skin = match b.draw_matrices.get(v.draw_matrix as usize) {
                    Some(DrawMatrix::Rigid(j)) => Skin::Rigid(*j),
                    Some(DrawMatrix::Envelope(e)) => Skin::Weights(b.envelopes.get(*e as usize).cloned().unwrap_or_default()),
                    None => Skin::Rigid(0),
                };
                let m = skin_matrix(b, &ib, &skin);
                let p = get(b.vertex_arrays.get(&9), v.get(9), 3).ok_or_else(|| FormatError(format!("shape {si}: a vertex has no position")))?;
                let n = get(b.vertex_arrays.get(&10), v.get(10), 3).unwrap_or(vec![0.0, 1.0, 0.0]);
                let col = |attr: u32| -> [f32; 4] {
                    get(b.vertex_arrays.get(&attr), v.get(attr), 4).map(|c| [c[0], c[1], c[2], c[3]]).unwrap_or([1.0; 4])
                };
                let mut uv = [[0f32; 2]; 8];
                for (k, t) in uv.iter_mut().enumerate() {
                    if let Some(c) = get(b.vertex_arrays.get(&(13 + k as u32)), v.get(13 + k as u32), 2) {
                        *t = [c[0], c[1]];
                    }
                }
                es.verts.push(EditVertex { pos: xf(&m, [p[0], p[1], p[2]]), nrm: xn(&m, [n[0], n[1], n[2]]), c0: col(11), c1: col(12), uv, skin });
            }
            shapes.push(es);
        }
        Ok(EditModel { shapes })
    }

    pub fn vertex_count(&self) -> usize {
        self.shapes.iter().map(|s| s.verts.len()).sum()
    }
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
}

#[derive(Debug, Clone, Copy)]
struct Fmt {
    cnt: u32,
    typ: u32,
    shift: u8,
}

fn read_formats(d: &[u8], vtx: usize) -> Result<HashMap<u32, Fmt>, FormatError> {
    let mut p = vtx + u32_at(d, vtx + 8)? as usize;
    let mut out = HashMap::new();
    for _ in 0..64 {
        let a = u32_at(d, p)?;
        if a == 0xFF {
            break;
        }
        out.insert(a, Fmt { cnt: u32_at(d, p + 4)?, typ: u32_at(d, p + 8)?, shift: u8_at(d, p + 12)? });
        p += 16;
    }
    Ok(out)
}

fn encode_values(vals: &[f32], f: Fmt) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(vals.len() * 4);
    let k = (1u32 << f.shift.min(31)) as f32;
    for &v in vals {
        if f.typ == 4 {
            out.extend_from_slice(&v.to_be_bytes());
            continue;
        }
        let q = (v * k).round();
        match f.typ {
            0 if (0.0..=255.0).contains(&q) => out.push(q as u8),
            1 if (-128.0..=127.0).contains(&q) => out.push(q as i8 as u8),
            2 if (0.0..=65535.0).contains(&q) => out.extend_from_slice(&(q as u16).to_be_bytes()),
            3 if (-32768.0..=32767.0).contains(&q) => out.extend_from_slice(&(q as i16).to_be_bytes()),
            _ => return None,
        }
    }
    Some(out)
}

fn encode_colour(c: [f32; 4], typ: u32) -> Vec<u8> {
    let q = |x: f32, m: f32| (x.clamp(0.0, 1.0) * m).round() as u32;
    match typ {
        0 => (((q(c[0], 31.0) << 11) | (q(c[1], 63.0) << 5) | q(c[2], 31.0)) as u16).to_be_bytes().to_vec(),
        1 => vec![q(c[0], 255.0) as u8, q(c[1], 255.0) as u8, q(c[2], 255.0) as u8],
        2 => vec![q(c[0], 255.0) as u8, q(c[1], 255.0) as u8, q(c[2], 255.0) as u8, 0xFF],
        3 => (((q(c[0], 15.0) << 12) | (q(c[1], 15.0) << 8) | (q(c[2], 15.0) << 4) | q(c[3], 15.0)) as u16).to_be_bytes().to_vec(),
        4 => {
            let v = (q(c[0], 63.0) << 18) | (q(c[1], 63.0) << 12) | (q(c[2], 63.0) << 6) | q(c[3], 63.0);
            vec![(v >> 16) as u8, (v >> 8) as u8, v as u8]
        }
        _ => vec![q(c[0], 255.0) as u8, q(c[1], 255.0) as u8, q(c[2], 255.0) as u8, q(c[3], 255.0) as u8],
    }
}

#[derive(Default)]
struct Pool {
    vals: Vec<Vec<f32>>,
    map: HashMap<Vec<u32>, u16>,
}

impl Pool {
    fn add(&mut self, v: Vec<f32>) -> Result<u16, FormatError> {
        let key: Vec<u32> = v.iter().map(|x| if *x == 0.0 { 0 } else { x.to_bits() }).collect();
        if let Some(&i) = self.map.get(&key) {
            return Ok(i);
        }
        if self.vals.len() >= 0xFFFF {
            return err("too many different values in one vertex array (more than 65,535)");
        }
        let i = self.vals.len() as u16;
        self.vals.push(v);
        self.map.insert(key, i);
        Ok(i)
    }
}

fn section(tag: &[u8; 4], f: impl FnOnce(&mut W) -> Result<(), FormatError>) -> Result<Vec<u8>, FormatError> {
    let mut w = W::default();
    w.bytes(tag);
    w.u32(0);
    f(&mut w)?;
    w.align(32);
    let n = w.len() as u32;
    w.put_u32(4, n);
    Ok(w.b)
}

fn norm_weights(ws: &[(u16, f32)]) -> Vec<(u16, f32)> {
    let mut m: Vec<(u16, f32)> = Vec::new();
    for &(j, w) in ws {
        if w <= 0.0 {
            continue;
        }
        match m.iter_mut().find(|x| x.0 == j) {
            Some(x) => x.1 += w,
            None => m.push((j, w)),
        }
    }
    m.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    m.truncate(4);
    let s: f32 = m.iter().map(|x| x.1).sum();
    if s > 0.0 {
        m.iter_mut().for_each(|x| x.1 /= s);
    }
    m
}

pub fn write(original: &[u8], b: &Bmd, e: &EditModel) -> Result<Vec<u8>, FormatError> {
    write_adding(original, b, e, &[])
}

/// Like `write`, but the edit's last `added.len()` shapes are new: each is drawn with the material number given in
/// `added` (the material must already be in MAT3) and gets its own node in the scene graph, under the first joint.
pub fn write_adding(original: &[u8], b: &Bmd, e: &EditModel, added: &[u16]) -> Result<Vec<u8>, FormatError> {
    if e.shapes.len() != b.shapes.len() + added.len() {
        return err(format!("the edit has {} shapes but the model has {} (INF1 names every shape)", e.shapes.len(), b.shapes.len() + added.len()));
    }
    if let Some(&m) = added.iter().find(|&&m| m as usize >= b.materials.len()) {
        return err(format!("material {m} isn't in the model (it has {})", b.materials.len()));
    }
    let nj = b.joints.len();
    for (si, s) in e.shapes.iter().enumerate() {
        if s.tris.iter().flatten().any(|&v| v as usize >= s.verts.len()) {
            return err(format!("shape {si}: a triangle uses a vertex that doesn't exist"));
        }
        for v in &s.verts {
            let bad = match &v.skin {
                Skin::Rigid(j) => *j as usize >= nj,
                Skin::Weights(ws) => ws.is_empty() || ws.iter().any(|w| w.0 as usize >= nj),
            };
            if bad {
                return err(format!("shape {si}: a vertex is bound to a joint that doesn't exist (or has no weights)"));
            }
        }
    }
    let sec = |t: &[u8; 4]| b.section(t).ok_or_else(|| FormatError(format!("the model has no {} section", String::from_utf8_lossy(t))));
    let vtx_o = sec(b"VTX1")?;
    let ib = inverse_binds(b);
    let fmts = read_formats(original, vtx_o)?;

    let mut rigid: Vec<u16> = Vec::new();
    let mut envs: Vec<Vec<(u16, f32)>> = Vec::new();
    for dm in &b.draw_matrices {
        match *dm {
            DrawMatrix::Rigid(j) if !rigid.contains(&j) => rigid.push(j),
            _ => {}
        }
    }
    for env in &b.envelopes {
        envs.push(env.clone());
    }
    let mut skin_index = |s: &Skin| -> u16 {
        match s {
            Skin::Rigid(j) => match rigid.iter().position(|x| x == j) {
                Some(i) => i as u16,
                None => {
                    rigid.push(*j);
                    (rigid.len() - 1) as u16
                }
            },
            Skin::Weights(ws) => {
                if let Some(i) = envs.iter().position(|x| x == ws) {
                    return 0x8000 | i as u16;
                }
                let w = norm_weights(ws);
                if w.len() == 1 {
                    let j = w[0].0;
                    return match rigid.iter().position(|x| *x == j) {
                        Some(i) => i as u16,
                        None => {
                            rigid.push(j);
                            (rigid.len() - 1) as u16
                        }
                    };
                }
                let found = envs.iter().position(|x| x.len() == w.len() && x.iter().zip(&w).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 1e-4));
                let ei = match found {
                    Some(i) => i,
                    None => {
                        envs.push(w);
                        envs.len() - 1
                    }
                };
                0x8000 | ei as u16
            }
        }
    };
    let keys: Vec<Vec<u16>> = e.shapes.iter().map(|s| s.verts.iter().map(|v| skin_index(&v.skin)).collect()).collect();
    let nr = rigid.len();
    let drw_of = |k: u16| -> u16 { if k & 0x8000 != 0 { (nr + (k & 0x7FFF) as usize) as u16 } else { k } };
    let drw_count = nr + 2 * envs.len();
    if drw_count > 0xFFFF {
        return err("too many draw matrices");
    }

    let mut pos = Pool::default();
    let mut nrm = Pool::default();
    let mut col: [Pool; 2] = Default::default();
    let mut uvp: [Pool; 8] = Default::default();
    let mut idx: Vec<Vec<[u16; 12]>> = Vec::with_capacity(e.shapes.len());
    let mut stored_bounds: Vec<([f32; 3], [f32; 3], f32)> = Vec::new();
    for (si, s) in e.shapes.iter().enumerate() {
        let mut v_idx = Vec::with_capacity(s.verts.len());
        let (mut lo, mut hi, mut rad) = ([f32::MAX; 3], [f32::MIN; 3], 0f32);
        for (vi, v) in s.verts.iter().enumerate() {
            let skin = match keys[si][vi] {
                k if k & 0x8000 != 0 => Skin::Weights(envs[(k & 0x7FFF) as usize].clone()),
                k => Skin::Rigid(rigid[k as usize]),
            };
            let m = skin_matrix(b, &ib, &skin);
            let inv = invert(&m).ok_or_else(|| FormatError(format!("shape {si}: a vertex's joint matrix can't be inverted")))?;
            let p = xf(&inv, v.pos);
            for k in 0..3 {
                lo[k] = lo[k].min(v.pos[k]);
                hi[k] = hi[k].max(v.pos[k]);
            }
            rad = rad.max((v.pos[0] * v.pos[0] + v.pos[1] * v.pos[1] + v.pos[2] * v.pos[2]).sqrt());
            let mut q = [0u16; 12];
            q[0] = pos.add(p.to_vec())?;
            if s.has_normal {
                q[1] = nrm.add(xn(&inv, v.nrm).to_vec())?;
            }
            if s.has_c0 {
                q[2] = col[0].add(v.c0.to_vec())?;
            }
            if s.has_c1 {
                q[3] = col[1].add(v.c1.to_vec())?;
            }
            for k in 0..8 {
                if s.has_uv[k] {
                    q[4 + k] = uvp[k].add(v.uv[k].to_vec())?;
                }
            }
            v_idx.push(q);
        }
        if s.verts.is_empty() {
            lo = [0.0; 3];
            hi = [0.0; 3];
        }
        stored_bounds.push((lo, hi, rad));
        idx.push(v_idx);
    }

    let mut used_fmts: Vec<(u32, Fmt)> = Vec::new();
    let vtx1 = section(b"VTX1", |w| {
        w.u32(0x40);
        let offs_at = w.len();
        for _ in 0..13 {
            w.u32(0);
        }
        let mut arrays: Vec<(usize, u32, Fmt, Vec<u8>)> = Vec::new();
        let mut num = |slot: usize, attr: u32, pool: &Pool, ncomp: usize, def: Fmt, cnt: u32| {
            if pool.vals.is_empty() {
                return;
            }
            let mut f = fmts.get(&attr).copied().unwrap_or(def);
            f.cnt = cnt;
            let flat: Vec<f32> = pool.vals.iter().flat_map(|v| v.iter().take(ncomp).copied()).collect();
            let data = match encode_values(&flat, f) {
                Some(d) => d,
                None => {
                    f = Fmt { cnt, typ: 4, shift: 0 };
                    encode_values(&flat, f).unwrap_or_default()
                }
            };
            arrays.push((slot, attr, f, data));
        };
        num(0, 9, &pos, 3, Fmt { cnt: 1, typ: 4, shift: 0 }, 1);
        num(1, 10, &nrm, 3, Fmt { cnt: 0, typ: 4, shift: 0 }, 0);
        for k in 0..8 {
            num(5 + k, 13 + k as u32, &uvp[k], 2, Fmt { cnt: 1, typ: 4, shift: 0 }, 1);
        }
        for (c, pool) in col.iter().enumerate() {
            if pool.vals.is_empty() {
                continue;
            }
            let attr = 11 + c as u32;
            let f = fmts.get(&attr).copied().unwrap_or(Fmt { cnt: 1, typ: 5, shift: 0 });
            let f = Fmt { cnt: 1, typ: f.typ.min(5), shift: 0 };
            let data: Vec<u8> = pool.vals.iter().flat_map(|v| encode_colour([v[0], v[1], v[2], v[3]], f.typ)).collect();
            arrays.push((3 + c, attr, f, data));
        }
        arrays.sort_by_key(|a| a.0);
        let mut fl = arrays.clone();
        fl.sort_by_key(|a| a.1);
        for (_, attr, f, _) in &fl {
            w.u32(*attr);
            w.u32(f.cnt);
            w.u32(f.typ);
            w.u8(f.shift);
            w.bytes(&[0xFF; 3]);
            used_fmts.push((*attr, *f));
        }
        w.u32(0xFF);
        w.u32(1);
        w.u32(0);
        w.u8(0);
        w.bytes(&[0xFF; 3]);
        for (slot, _, _, data) in &arrays {
            w.align(32);
            let at = w.len();
            w.bytes(data);
            w.put_u32(offs_at + 4 * slot, at as u32);
        }
        Ok(())
    })?;

    let evp1 = section(b"EVP1", |w| {
        w.u16(envs.len() as u16);
        w.u16(0xFFFF);
        let offs = w.len();
        for _ in 0..4 {
            w.u32(0);
        }
        if envs.is_empty() {
            return Ok(());
        }
        let c0 = w.len();
        for env in &envs {
            w.u8(env.len() as u8);
        }
        w.align(4);
        let i0 = w.len();
        for env in &envs {
            env.iter().for_each(|x| w.u16(x.0));
        }
        w.align(4);
        let w0 = w.len();
        for env in &envs {
            env.iter().for_each(|x| w.f32(x.1));
        }
        w.align(4);
        let m0 = w.len();
        for m in ib.iter().take(nj) {
            for k in 0..12 {
                w.f32(m[k] as f32);
            }
        }
        w.put_u32(offs, c0 as u32);
        w.put_u32(offs + 4, i0 as u32);
        w.put_u32(offs + 8, w0 as u32);
        w.put_u32(offs + 12, m0 as u32);
        Ok(())
    })?;

    let drw1 = section(b"DRW1", |w| {
        w.u16(drw_count as u16);
        w.u16(0xFFFF);
        w.u32(0x14);
        let at = w.len();
        w.u32(0);
        for _ in 0..nr {
            w.u8(0);
        }
        for _ in 0..2 * envs.len() {
            w.u8(1);
        }
        w.align(2);
        let i0 = w.len();
        w.put_u32(at, i0 as u32);
        rigid.iter().for_each(|&j| w.u16(j));
        for _ in 0..2 {
            for ei in 0..envs.len() {
                w.u16(ei as u16);
            }
        }
        Ok(())
    })?;

    let mut packets_total = 0u32;
    let shp1 = section(b"SHP1", |w| {
        let ns = e.shapes.len();
        w.u16(ns as u16);
        w.u16(0xFFFF);
        let offs = w.len();
        for _ in 0..8 {
            w.u32(0);
        }
        let mut descs: Vec<Vec<(u32, u32)>> = Vec::new();
        let mut mtx_table: Vec<u16> = Vec::new();
        let mut mtx_init: Vec<(u16, u16, u32)> = Vec::new();
        let mut dl = W::default();
        let mut draw_init: Vec<(u32, u32)> = Vec::new();
        let mut shape_init: Vec<(u8, u16, u16, u16, u16, ([f32; 3], [f32; 3], f32))> = Vec::new();
        for (si, s) in e.shapes.iter().enumerate() {
            let multi = keys[si].iter().any(|&k| k != keys[si].first().copied().unwrap_or(0));
            let skinned = multi || s.matrix_type == 3;
            let wide = |_n: usize| 3u32;
            let mut desc: Vec<(u32, u32)> = Vec::new();
            if skinned {
                desc.push((0, 1));
            }
            desc.push((9, wide(pos.vals.len())));
            if s.has_normal {
                desc.push((10, wide(nrm.vals.len())));
            }
            if s.has_c0 {
                desc.push((11, wide(col[0].vals.len())));
            }
            if s.has_c1 {
                desc.push((12, wide(col[1].vals.len())));
            }
            for k in 0..8 {
                if s.has_uv[k] {
                    desc.push((13 + k as u32, wide(uvp[k].vals.len())));
                }
            }
            let desc_at = match descs.iter().position(|d| *d == desc) {
                Some(i) => descs[..i].iter().map(|d| (d.len() + 1) * 8).sum::<usize>(),
                None => {
                    let at = descs.iter().map(|d| (d.len() + 1) * 8).sum::<usize>();
                    descs.push(desc.clone());
                    at
                }
            };
            let first_mtx_init = mtx_init.len();
            let first_draw = draw_init.len();
            let mut i = 0;
            let mut npk = 0u16;
            let empty = s.tris.is_empty();
            while i < s.tris.len() || (empty && npk == 0) {
                let mut slots: Vec<u16> = Vec::new();
                let start = i;
                while i < s.tris.len() {
                    let t = s.tris[i];
                    let need: Vec<u16> = t.iter().map(|&v| drw_of(keys[si][v as usize])).filter(|d| !slots.contains(d)).fold(Vec::new(), |mut a, d| {
                        if !a.contains(&d) {
                            a.push(d);
                        }
                        a
                    });
                    if slots.len() + need.len() > 10 {
                        break;
                    }
                    slots.extend(need);
                    i += 1;
                }
                if slots.is_empty() {
                    slots.push(keys[si].first().map(|&k| drw_of(k)).unwrap_or(0));
                }
                mtx_init.push((slots[0], slots.len() as u16, mtx_table.len() as u32));
                mtx_table.extend_from_slice(&slots);
                let at = dl.len();
                for chunk in s.tris[start..i].chunks(21845) {
                    dl.u8(0x90);
                    dl.u16((chunk.len() * 3) as u16);
                    for t in chunk {
                        for &v in t {
                            let q = idx[si][v as usize];
                            for &(attr, ty) in &desc {
                                let val = match attr {
                                    0 => 3 * slots.iter().position(|&d| d == drw_of(keys[si][v as usize])).unwrap_or(0) as u16,
                                    9 => q[0],
                                    10 => q[1],
                                    11 => q[2],
                                    12 => q[3],
                                    a => q[4 + (a - 13) as usize],
                                };
                                if ty == 1 {
                                    dl.u8(val as u8);
                                } else {
                                    dl.u16(val);
                                }
                            }
                        }
                    }
                }
                dl.align(32);
                draw_init.push(((dl.len() - at) as u32, at as u32));
                npk += 1;
                if empty {
                    break;
                }
            }
            packets_total += npk as u32;
            let mt = if skinned { 3 } else { s.matrix_type };
            shape_init.push((mt, npk, desc_at as u16, first_mtx_init as u16, first_draw as u16, stored_bounds[si]));
        }
        w.align(32);
        let si0 = w.len();
        for (mt, npk, desc_at, fm, fd, (lo, hi, rad)) in &shape_init {
            w.u8(*mt);
            w.u8(0xFF);
            w.u16(*npk);
            w.u16(*desc_at);
            w.u16(*fm);
            w.u16(*fd);
            w.u16(0xFFFF);
            w.f32(*rad);
            lo.iter().for_each(|&x| w.f32(x));
            hi.iter().for_each(|&x| w.f32(x));
        }
        w.align(4);
        let ix0 = w.len();
        for k in 0..ns {
            w.u16(k as u16);
        }
        w.align(32);
        let desc0 = w.len();
        for d in &descs {
            for &(a, t) in d {
                w.u32(a);
                w.u32(t);
            }
            w.u32(0xFF);
            w.u32(0);
        }
        w.align(32);
        let mt0 = w.len();
        mtx_table.iter().for_each(|&m| w.u16(m));
        w.align(32);
        let dl0 = w.len();
        w.bytes(&dl.b);
        w.align(32);
        let mi0 = w.len();
        for &(u, c, f) in &mtx_init {
            w.u16(u);
            w.u16(c);
            w.u32(f);
        }
        w.align(32);
        let di0 = w.len();
        for &(size, off) in &draw_init {
            w.u32(size);
            w.u32(off);
        }
        let o = [si0, ix0, 0, desc0, mt0, dl0, mi0, di0];
        for (k, &v) in o.iter().enumerate() {
            w.put_u32(offs + 4 * k, v as u32);
        }
        Ok(())
    })?;

    let inf_o = sec(b"INF1")?;
    let inf_size = u32_at(original, inf_o + 4)? as usize;
    let mut inf1 = original.get(inf_o..inf_o + inf_size).ok_or_else(|| FormatError("INF1 runs past the end".into()))?.to_vec();
    if !added.is_empty() {
        inf1 = inf1_with_shapes(&inf1, b.shapes.len(), added)?;
    }
    inf1[0x0C..0x10].copy_from_slice(&packets_total.to_be_bytes());
    inf1[0x10..0x14].copy_from_slice(&(pos.vals.len() as u32).to_be_bytes());

    let mut out = W::default();
    out.bytes(original.get(..0x20).ok_or_else(|| FormatError("the file is too short".into()))?);
    for (tag, o) in &b.sections {
        let body: Vec<u8> = match tag {
            b"INF1" => inf1.clone(),
            b"VTX1" => vtx1.clone(),
            b"EVP1" => evp1.clone(),
            b"DRW1" => drw1.clone(),
            b"SHP1" => shp1.clone(),
            _ => {
                let size = u32_at(original, o + 4)? as usize;
                original.get(*o..o + size).ok_or_else(|| FormatError(format!("{} runs past the end", String::from_utf8_lossy(tag))))?.to_vec()
            }
        };
        out.bytes(&body);
    }
    let total = out.len() as u32;
    out.put_u32(8, total);
    out.put_u32(12, b.sections.len() as u32);
    Ok(out.b)
}

/// The scene graph with new material + shape nodes put in as the first children of the first joint.
fn inf1_with_shapes(inf1: &[u8], first_shape: usize, added: &[u16]) -> Result<Vec<u8>, FormatError> {
    let h = u32_at(inf1, 0x14)? as usize;
    let mut nodes: Vec<(u16, u16)> = Vec::new();
    let mut p = h;
    loop {
        let t = crate::bytes::u16_at(inf1, p)?;
        let i = crate::bytes::u16_at(inf1, p + 2)?;
        nodes.push((t, i));
        p += 4;
        if t == 0 {
            break;
        }
        if nodes.len() > 1_000_000 {
            return err("INF1 has no end");
        }
    }
    let joint = nodes.iter().position(|n| n.0 == 0x10).ok_or_else(|| FormatError("INF1 has no joint".into()))?;
    if nodes.get(joint + 1).map(|n| n.0) != Some(0x01) {
        return err("INF1: the first joint has no children to sit beside");
    }
    let mut extra = Vec::new();
    for (k, &m) in added.iter().enumerate() {
        extra.extend_from_slice(&[(0x11, m), (0x01, 0), (0x12, (first_shape + k) as u16), (0x02, 0)]);
    }
    nodes.splice(joint + 2..joint + 2, extra);
    let mut out = inf1[..h].to_vec();
    for (t, i) in nodes {
        out.extend_from_slice(&t.to_be_bytes());
        out.extend_from_slice(&i.to_be_bytes());
    }
    while out.len() % 32 != 0 {
        out.push(0);
    }
    let n = out.len() as u32;
    out[4..8].copy_from_slice(&n.to_be_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invert_round_trip() {
        let m = bmd::srt([1.5, 2.0, 0.5], [0.3, -1.2, 2.0], [10.0, -5.0, 3.0]);
        let i = invert(&m).unwrap();
        let p = bmd::mul(&m, &i);
        for r in 0..4 {
            for c in 0..4 {
                assert!((p[r * 4 + c] - if r == c { 1.0 } else { 0.0 }).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn weights_normalised() {
        let w = norm_weights(&[(1, 2.0), (2, 1.0), (1, 1.0), (3, 0.0)]);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].0, 1);
        assert!((w[0].1 - 0.75).abs() < 1e-6);
    }

    #[test]
    fn quantise_fits_or_falls_back() {
        assert!(encode_values(&[1.0, -2.0], Fmt { cnt: 1, typ: 3, shift: 8 }).is_some());
        assert!(encode_values(&[1000.0], Fmt { cnt: 1, typ: 3, shift: 8 }).is_none());
    }

    #[test]
    fn real_models_round_trip() {
        let Ok(list) = std::env::var("CUBIFY_TEST_BMDS") else { return };
        for path in list.split(',') {
            let raw = std::fs::read(path).unwrap();
            let d = crate::yaz0::decompress_if_needed(&raw).unwrap();
            let b = bmd::read(&d, path).unwrap();
            let e = EditModel::from_bmd(&b).unwrap();
            let out = write(&d, &b, &e).unwrap();
            let b2 = bmd::read(&out, path).unwrap();
            let e2 = EditModel::from_bmd(&b2).unwrap();
            check_same(&e, &e2, path);
            assert_eq!(b.envelopes.len(), b2.envelopes.len(), "{path}: envelopes changed");
            assert_eq!(b.envelopes, b2.envelopes, "{path}: envelope weights changed");
            for tag in [b"JNT1", b"MAT3", b"TEX1"] {
                let (o1, o2) = (b.section(tag).unwrap(), b2.section(tag).unwrap());
                let n = u32_at(&d, o1 + 4).unwrap() as usize;
                assert_eq!(&d[o1..o1 + n], &out[o2..o2 + n], "{path}: {} changed", String::from_utf8_lossy(tag));
            }
        }
    }

    #[test]
    fn real_model_edit() {
        let Ok(list) = std::env::var("CUBIFY_TEST_BMDS") else { return };
        let path = list.split(',').next().unwrap();
        let d = crate::yaz0::decompress_if_needed(&std::fs::read(path).unwrap()).unwrap();
        let b = bmd::read(&d, path).unwrap();
        let mut e = EditModel::from_bmd(&b).unwrap();
        let nj = b.joints.len() as u16;
        let s = &mut e.shapes[0];
        s.verts.iter_mut().for_each(|v| v.pos[1] += 5.0);
        if nj > 1 {
            s.verts[0].skin = Skin::Weights(vec![(0, 0.3), (nj - 1, 0.7)]);
        }
        let n = s.verts.len() as u32;
        let mut extra = s.verts[0].clone();
        extra.pos[0] += 3.0;
        s.verts.push(extra);
        s.tris.push([0, 1.min(n - 1), n]);
        let out = write(&d, &b, &e).unwrap();
        let b2 = bmd::read(&out, path).unwrap();
        let e2 = EditModel::from_bmd(&b2).unwrap();
        check_same(&e, &e2, path);
        if nj > 1 {
            let t = e2.shapes[0].tris.iter().flatten().map(|&v| &e2.shapes[0].verts[v as usize]).find(|v| matches!(&v.skin, Skin::Weights(w) if w.len() == 2 && w[0].0 == nj - 1));
            assert!(t.is_some(), "{path}: the new blend didn't survive");
        }
    }

    pub fn check_same(a: &EditModel, b: &EditModel, path: &str) {
        assert_eq!(a.shapes.len(), b.shapes.len());
        for (si, (x, y)) in a.shapes.iter().zip(&b.shapes).enumerate() {
            assert_eq!(x.tris.len(), y.tris.len(), "{path} shape {si}: triangles");
            for (t, u) in x.tris.iter().zip(&y.tris) {
                for k in 0..3 {
                    let (p, q) = (&x.verts[t[k] as usize], &y.verts[u[k] as usize]);
                    for c in 0..3 {
                        assert!((p.pos[c] - q.pos[c]).abs() < 0.02, "{path} shape {si}: position moved {:?} -> {:?}", p.pos, q.pos);
                    }
                    assert_eq!(p.uv[0].map(|v| (v * 512.0).round()), q.uv[0].map(|v| (v * 512.0).round()), "{path} shape {si}: uv");
                }
            }
        }
    }
}
