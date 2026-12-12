use std::collections::{HashMap, HashSet};

use crate::bmd::{self, Bmd};
use crate::bmdedit::{self, EditModel};
use crate::bytes::{err, FormatError};

#[derive(Debug, Default, Clone)]
pub struct Report {
    pub fixed: Vec<String>,
    pub left: Vec<String>,
    pub notes: Vec<String>,
}

impl Report {
    pub fn is_clean(&self) -> bool {
        self.left.is_empty()
    }
    pub fn summary(&self) -> String {
        let mut s = if self.fixed.is_empty() { "TP checklist: passed".to_string() } else { format!("TP checklist: fixed {}", self.fixed.join("; ")) };
        if !self.left.is_empty() {
            s.push_str(&format!(" | STILL WRONG: {}", self.left.join("; ")));
        }
        s
    }
}

struct File {
    head: Vec<u8>,
    secs: Vec<([u8; 4], Vec<u8>)>,
}

fn rd16(b: &[u8], o: usize) -> Result<u16, FormatError> {
    b.get(o..o + 2).map(|x| u16::from_be_bytes([x[0], x[1]])).ok_or_else(|| FormatError(format!("read past the end at 0x{o:X}")))
}
fn rd32(b: &[u8], o: usize) -> Result<u32, FormatError> {
    b.get(o..o + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]])).ok_or_else(|| FormatError(format!("read past the end at 0x{o:X}")))
}
fn wr16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_be_bytes());
}
fn wr32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_be_bytes());
}
fn pad(b: &mut Vec<u8>, n: usize) {
    while b.len() % n != 0 {
        b.push(0);
    }
}

fn split(d: &[u8]) -> Result<File, FormatError> {
    if d.len() < 0x20 || &d[0..4] != b"J3D2" {
        return err("not a J3D model (.bmd / .bdl)");
    }
    let n = rd32(d, 12)? as usize;
    let mut o = 0x20;
    let mut secs = Vec::with_capacity(n);
    for _ in 0..n {
        let size = rd32(d, o + 4)? as usize;
        if size < 8 || o + size > d.len() {
            return err(format!("section at 0x{o:X} runs past the end"));
        }
        secs.push(([d[o], d[o + 1], d[o + 2], d[o + 3]], d[o..o + size].to_vec()));
        o += size;
    }
    Ok(File { head: d[..0x20].to_vec(), secs })
}

fn join(f: &File) -> Vec<u8> {
    let mut out = f.head.clone();
    for (_, s) in &f.secs {
        out.extend_from_slice(s);
    }
    let len = out.len() as u32;
    wr32(&mut out, 8, len);
    out
}

impl File {
    fn sec(&self, tag: &[u8; 4]) -> Option<&Vec<u8>> {
        self.secs.iter().find(|(t, _)| t == tag).map(|(_, s)| s)
    }
    fn sec_mut(&mut self, tag: &[u8; 4]) -> Option<&mut Vec<u8>> {
        self.secs.iter_mut().find(|(t, _)| t == tag).map(|(_, s)| s)
    }
}

fn finish(s: &mut Vec<u8>) {
    pad(s, 32);
    let n = s.len() as u32;
    wr32(s, 4, n);
}

struct Drw {
    flags: Vec<u8>,
    idx: Vec<u16>,
    nevp: usize,
}

fn read_drw(f: &File) -> Result<Option<Drw>, FormatError> {
    let (Some(w), Some(e)) = (f.sec(b"DRW1"), f.sec(b"EVP1")) else { return Ok(None) };
    let n = rd16(w, 8)? as usize;
    let (fo, io) = (rd32(w, 12)? as usize, rd32(w, 16)? as usize);
    let flags = w.get(fo..fo + n).ok_or_else(|| FormatError("DRW1 cut short".into()))?.to_vec();
    let idx = (0..n).map(|k| rd16(w, io + 2 * k)).collect::<Result<Vec<_>, _>>()?;
    Ok(Some(Drw { flags, idx, nevp: rd16(e, 8)? as usize }))
}

fn packet_slots(f: &File) -> Result<Vec<(usize, u16)>, FormatError> {
    let Some(s) = f.sec(b"SHP1") else { return Ok(Vec::new()) };
    let ns = rd16(s, 8)? as usize;
    let shp = rd32(s, 12)? as usize;
    let mtxidx = rd32(s, 12 + 4 * 4)? as usize;
    let mtxdata = rd32(s, 12 + 6 * 4)? as usize;
    let mut out = Vec::new();
    let (mut seen_tab, mut seen_def) = (HashSet::new(), HashSet::new());
    for i in 0..ns {
        let en = shp + i * 0x28;
        let npk = rd16(s, en + 2)? as usize;
        let fmi = rd16(s, en + 6)? as usize;
        for k in 0..npk {
            let m = mtxdata + (fmi + k) * 8;
            let (u, mc, ms) = (rd16(s, m)?, rd16(s, m + 2)? as usize, rd32(s, m + 4)? as usize);
            if u != 0xFFFF && seen_def.insert(m) {
                out.push((m, u));
            }
            if !seen_tab.insert((ms, mc)) {
                continue;
            }
            for j in 0..mc {
                let p = mtxidx + (ms + j) * 2;
                let x = rd16(s, p)?;
                if x != 0xFFFF {
                    out.push((p, x));
                }
            }
        }
    }
    Ok(out)
}

fn rigid_joints(d: &Drw) -> Vec<u16> {
    let mut r = Vec::new();
    for k in 0..d.flags.len() {
        if d.flags[k] == 0 && !r.contains(&d.idx[k]) {
            r.push(d.idx[k]);
        }
    }
    r
}

fn drw_problem(f: &File) -> Result<Option<String>, FormatError> {
    let Some(d) = read_drw(f)? else { return Ok(None) };
    let r = rigid_joints(&d);
    let n = d.flags.len();
    let mut canon_f = vec![0u8; r.len()];
    canon_f.extend(std::iter::repeat_n(1u8, 2 * d.nevp));
    let mut canon_i = r.clone();
    canon_i.extend(0..d.nevp as u16);
    canon_i.extend(0..d.nevp as u16);
    let canonical = d.flags == canon_f && d.idx == canon_i;
    let entry_num = n.saturating_sub(d.nevp);
    let bad_slots = packet_slots(f)?.iter().filter(|(_, x)| *x as usize >= entry_num).count();
    Ok(match (canonical, bad_slots) {
        (true, 0) => None,
        (false, 0) => Some(format!("DRW1 not in the game's layout ({n} entries, {} rigid joints, {} envelopes)", r.len(), d.nevp)),
        (_, b) => Some(format!("DRW1: {b} packet slots at or above mEntryNum ({entry_num})")),
    })
}

fn drw_fix(f: &mut File) -> Result<(), FormatError> {
    let Some(d) = read_drw(f)? else { return Ok(()) };
    let r = rigid_joints(&d);
    let lut: Vec<u16> = (0..d.flags.len())
        .map(|k| if d.flags[k] == 0 { r.iter().position(|&j| j == d.idx[k]).unwrap_or(0) as u16 } else { (r.len() + d.idx[k] as usize) as u16 })
        .collect();
    let slots = packet_slots(f)?;
    let s = f.sec_mut(b"SHP1").ok_or_else(|| FormatError("no SHP1".into()))?;
    for (p, x) in slots {
        if let Some(&nv) = lut.get(x as usize) {
            wr16(s, p, nv);
        }
    }
    let total = r.len() + 2 * d.nevp;
    if total > 0xFFFF {
        return err("too many draw matrices for the DRW1 count");
    }
    let mut body = b"DRW1".to_vec();
    body.extend_from_slice(&[0; 4]);
    body.extend_from_slice(&(total as u16).to_be_bytes());
    body.extend_from_slice(&[0xFF, 0xFF]);
    body.extend_from_slice(&[0; 8]);
    let f_off = body.len();
    body.extend(std::iter::repeat_n(0u8, r.len()));
    body.extend(std::iter::repeat_n(1u8, 2 * d.nevp));
    pad(&mut body, 2);
    let i_off = body.len();
    for v in r.iter().copied().chain(0..d.nevp as u16).chain(0..d.nevp as u16) {
        body.extend_from_slice(&v.to_be_bytes());
    }
    wr32(&mut body, 12, f_off as u32);
    wr32(&mut body, 16, i_off as u32);
    finish(&mut body);
    *f.sec_mut(b"DRW1").expect("DRW1") = body;
    Ok(())
}

fn inf1_nodes(f: &File) -> Result<Vec<(u16, u16, usize)>, FormatError> {
    let Some(inf) = f.sec(b"INF1") else { return Ok(Vec::new()) };
    let mut o = rd32(inf, 0x14)? as usize;
    let mut out = Vec::new();
    loop {
        let (t, i) = (rd16(inf, o)?, rd16(inf, o + 2)?);
        out.push((t, i, o));
        o += 4;
        if t == 0 || out.len() > 1_000_000 {
            break;
        }
    }
    Ok(out)
}

fn inf1_repeats(f: &File) -> Result<Vec<(usize, u16, u16)>, FormatError> {
    let nodes = inf1_nodes(f)?;
    let mut seen = HashSet::new();
    let mut reps = Vec::new();
    let mut pos = 0usize;
    fn walk(nodes: &[(u16, u16, usize)], pos: &mut usize, joint: Option<u16>, seen: &mut HashSet<(u16, u16)>, reps: &mut Vec<(usize, u16, u16)>, depth: usize) {
        let mut cur = joint;
        while *pos < nodes.len() && depth < 4096 {
            let (t, i, off) = nodes[*pos];
            match t {
                1 => {
                    *pos += 1;
                    walk(nodes, pos, cur, seen, reps, depth + 1);
                    continue;
                }
                2 => {
                    *pos += 1;
                    return;
                }
                0 => return,
                _ => {}
            }
            *pos += 1;
            if t == 0x10 {
                cur = Some(i);
            } else if t == 0x11 {
                if let Some(j) = joint {
                    if !seen.insert((j, i)) {
                        reps.push((off, j, i));
                    }
                }
            }
        }
    }
    walk(&nodes, &mut pos, None, &mut seen, &mut reps, 0);
    Ok(reps)
}

fn mat3_offs(m: &[u8]) -> Result<[u32; 30], FormatError> {
    let mut o = [0u32; 30];
    for (k, x) in o.iter_mut().enumerate() {
        *x = rd32(m, 0x0C + 4 * k)?;
    }
    Ok(o)
}

fn table_len(m: &[u8], offs: &[u32; 30], k: usize) -> usize {
    let start = offs[k] as usize;
    let next = offs.iter().map(|&x| x as usize).filter(|&x| x > start).min().unwrap_or(m.len());
    next.min(m.len()).saturating_sub(start)
}

fn read_names(m: &[u8], o: usize) -> Result<Vec<Vec<u8>>, FormatError> {
    let cnt = rd16(m, o)? as usize;
    (0..cnt)
        .map(|i| {
            let so = o + rd16(m, o + 4 + 4 * i + 2)? as usize;
            let end = m.get(so..).and_then(|r| r.iter().position(|&c| c == 0)).ok_or_else(|| FormatError("name cut short".into()))?;
            Ok(m[so..so + end].to_vec())
        })
        .collect()
}

fn name_table(names: &[Vec<u8>]) -> Vec<u8> {
    let mut w = Vec::new();
    w.extend_from_slice(&(names.len() as u16).to_be_bytes());
    w.extend_from_slice(&[0xFF, 0xFF]);
    let mut off = 4 + 4 * names.len();
    for n in names {
        let h = n.iter().fold(0u16, |h, &c| h.wrapping_mul(3).wrapping_add(c as u16));
        w.extend_from_slice(&h.to_be_bytes());
        w.extend_from_slice(&(off as u16).to_be_bytes());
        off += n.len() + 1;
    }
    for n in names {
        w.extend_from_slice(n);
        w.push(0);
    }
    w
}

fn indirect_on(offs: &[u32; 30]) -> bool {
    (offs[3].wrapping_sub(offs[2]) as i32) > 4
}

fn inf1_fix(f: &mut File) -> Result<usize, FormatError> {
    let reps = inf1_repeats(f)?;
    if reps.is_empty() {
        return Ok(0);
    }
    let m = f.sec(b"MAT3").ok_or_else(|| FormatError("no MAT3".into()))?.clone();
    let n = rd16(&m, 8)? as usize;
    let mut offs = mat3_offs(&m)?;
    let mut remap: Vec<u16> = (0..n).map(|i| rd16(&m, offs[1] as usize + 2 * i)).collect::<Result<_, _>>()?;
    let mut names = read_names(&m, offs[2] as usize)?;
    names.resize(n.max(names.len()), Vec::new());
    let ind = indirect_on(&offs).then(|| {
        let len = table_len(&m, &offs, 3);
        m[offs[3] as usize..offs[3] as usize + len].to_vec()
    });
    let mut ind_src: Vec<usize> = (0..n).collect();
    let mut inf = f.sec(b"INF1").expect("INF1").clone();
    for &(off, _, mat) in &reps {
        let new = remap.len();
        remap.push(remap[mat as usize]);
        names.push(names[mat as usize].clone());
        ind_src.push(mat as usize);
        wr16(&mut inf, off + 2, new as u16);
    }
    let mut body = m.clone();
    pad(&mut body, 4);
    offs[1] = body.len() as u32;
    for r in &remap {
        body.extend_from_slice(&r.to_be_bytes());
    }
    pad(&mut body, 4);
    offs[2] = body.len() as u32;
    body.extend_from_slice(&name_table(&names));
    pad(&mut body, 4);
    match ind {
        Some(t) => {
            offs[3] = body.len() as u32;
            for &src in &ind_src {
                let e = t.get(src * 0x138..src * 0x138 + 0x138).map(|x| x.to_vec()).unwrap_or_else(|| vec![0; 0x138]);
                body.extend_from_slice(&e);
            }
        }
        None => offs[3] = offs[2],
    }
    wr16(&mut body, 8, remap.len() as u16);
    for (k, &x) in offs.iter().enumerate() {
        wr32(&mut body, 0x0C + 4 * k, x);
    }
    finish(&mut body);
    *f.sec_mut(b"MAT3").expect("MAT3") = body;
    *f.sec_mut(b"INF1").expect("INF1") = inf;
    Ok(reps.len())
}

enum IndState {
    Fine,
    Drop(String),
    Extend(String, usize),
}

fn indirect_state(f: &File) -> Result<IndState, FormatError> {
    let Some(m) = f.sec(b"MAT3") else { return Ok(IndState::Fine) };
    let n = rd16(m, 8)? as usize;
    let offs = mat3_offs(m)?;
    if !indirect_on(&offs) {
        return Ok(IndState::Fine);
    }
    let len = table_len(m, &offs, 3);
    let have = len / 0x138;
    let entries: Vec<&[u8]> = (0..have.min(n)).map(|i| &m[offs[3] as usize + i * 0x138..offs[3] as usize + (i + 1) * 0x138]).collect();
    let garbage = entries.iter().any(|e| e[0] > 1 || e[1] > 4);
    let any_on = entries.iter().any(|e| e[0] == 1);
    Ok(if garbage {
        IndState::Drop(format!("MAT3 indirect table holds garbage (table 3 moved; {n} materials)"))
    } else if have < n && !any_on {
        IndState::Drop(format!("MAT3 indirect table has {have} entries for {n} materials, none used"))
    } else if have < n {
        IndState::Extend(format!("MAT3 indirect table has {have} entries for {n} materials"), n)
    } else {
        IndState::Fine
    })
}

fn indirect_fix(f: &mut File) -> Result<Option<String>, FormatError> {
    let st = indirect_state(f)?;
    let m = match f.sec_mut(b"MAT3") {
        Some(m) => m,
        None => return Ok(None),
    };
    let mut offs = mat3_offs(m)?;
    match st {
        IndState::Fine => Ok(None),
        IndState::Drop(why) => {
            offs[3] = offs[2];
            wr32(m, 0x0C + 12, offs[3]);
            Ok(Some(why))
        }
        IndState::Extend(why, n) => {
            let len = table_len(m, &offs, 3);
            let old = m[offs[3] as usize..offs[3] as usize + len - len % 0x138].to_vec();
            pad(m, 4);
            let at = m.len();
            m.extend_from_slice(&old);
            m.resize(at + n * 0x138, 0);
            wr32(m, 0x0C + 12, at as u32);
            finish(m);
            Ok(Some(why))
        }
    }
}

const INIT: usize = 0x14C;

fn used_inits(m: &[u8]) -> Result<Vec<usize>, FormatError> {
    let n = rd16(m, 8)? as usize;
    let offs = mat3_offs(m)?;
    let mut v: Vec<usize> = (0..n).map(|i| rd16(m, offs[1] as usize + 2 * i).map(|x| x as usize)).collect::<Result<_, _>>()?;
    v.sort_unstable();
    v.dedup();
    Ok(v)
}

fn unbound(m: &[u8], tex_count: usize) -> Result<Vec<(usize, usize)>, FormatError> {
    let offs = mat3_offs(m)?;
    let mut out = Vec::new();
    for ii in used_inits(m)? {
        let e = offs[0] as usize + ii * INIT;
        let stages = *m.get(offs[19] as usize + *m.get(e + 4).unwrap_or(&0) as usize).unwrap_or(&0) as usize;
        for k in 0..stages.min(16) {
            let oi = rd16(m, e + 0xBC + 2 * k)? as usize;
            let texmap = *m.get(offs[16] as usize + 4 * oi + 1).unwrap_or(&0xFF);
            if texmap == 0xFF || texmap >= 8 {
                continue;
            }
            let ti = rd16(m, e + 0x84 + 2 * texmap as usize)?;
            let bound = ti != 0xFFFF && (rd16(m, offs[15] as usize + 2 * ti as usize)? as usize) < tex_count;
            if !bound {
                out.push((ii, k));
            }
        }
    }
    Ok(out)
}

fn grow_table(m: &mut Vec<u8>, k: usize, es: usize, extra: &[Vec<u8>]) -> Result<usize, FormatError> {
    let offs = mat3_offs(m)?;
    let len = table_len(m, &offs, k);
    let have = len / es;
    let old = m[offs[k] as usize..offs[k] as usize + have * es].to_vec();
    pad(m, 4);
    let at = m.len();
    m.extend_from_slice(&old);
    for e in extra {
        m.extend_from_slice(e);
    }
    wr32(m, 0x0C + 4 * k, at as u32);
    Ok(have)
}

fn unbound_fix(m: &mut Vec<u8>, list: &[(usize, usize)]) -> Result<(), FormatError> {
    let offs = mat3_offs(m)?;
    let mut new_orders: Vec<Vec<u8>> = Vec::new();
    let mut made: HashMap<usize, usize> = HashMap::new();
    let mut sets = Vec::new();
    for &(ii, k) in list {
        let e = offs[0] as usize + ii * INIT;
        let oi = rd16(m, e + 0xBC + 2 * k)? as usize;
        let slot = *made.entry(oi).or_insert_with(|| {
            let o = offs[16] as usize + 4 * oi;
            let mut ent = m.get(o..o + 4).map(|x| x.to_vec()).unwrap_or_else(|| vec![0xFF, 0xFF, 0xFF, 0xFF]);
            ent[1] = 0xFF;
            new_orders.push(ent);
            new_orders.len() - 1
        });
        sets.push((e + 0xBC + 2 * k, slot));
    }
    let first = grow_table(m, 16, 4, &new_orders)?;
    for (at, slot) in sets {
        wr16(m, at, (first + slot) as u16);
    }
    finish(m);
    Ok(())
}

fn texture_cutout(b: &Bmd, d: &[u8]) -> Vec<f32> {
    b.decode_textures(d)
        .into_iter()
        .map(|t| {
            let Ok(t) = t else { return 0.0 };
            let real_alpha = match t.header.format {
                2 | 3 | 5 | 6 | 14 => true,
                8 | 9 | 10 => t.header.palette_format != 1,
                _ => false,
            };
            match t.levels.into_iter().next() {
                Some(l) if real_alpha && !l.rgba.is_empty() => l.rgba.chunks(4).filter(|p| p[3] < 128).count() as f32 / (l.rgba.len() / 4) as f32,
                _ => 0.0,
            }
        })
        .collect()
}

fn missing_alpha_test(m: &[u8], cut: &[f32]) -> Result<Vec<usize>, FormatError> {
    let offs = mat3_offs(m)?;
    let mut out = Vec::new();
    for ii in used_inits(m)? {
        let e = offs[0] as usize + ii * INIT;
        let ac = offs[24] as usize + 8 * rd16(m, e + 0x146)? as usize;
        let (c0, op, c1) = (*m.get(ac).unwrap_or(&7), *m.get(ac + 2).unwrap_or(&0), *m.get(ac + 3).unwrap_or(&7));
        let always = match op {
            0 => c0 == 7 && c1 == 7,
            1 => c0 == 7 || c1 == 7,
            _ => false,
        };
        let bl = offs[25] as usize + 4 * rd16(m, e + 0x148)? as usize;
        let blends = *m.get(bl).unwrap_or(&0) == 1;
        if !always || blends {
            continue;
        }
        let stages = *m.get(offs[19] as usize + *m.get(e + 4).unwrap_or(&0) as usize).unwrap_or(&0) as usize;
        let mut cutout = false;
        for k in 0..stages.min(16) {
            let st = offs[20] as usize + 20 * rd16(m, e + 0xE4 + 2 * k)? as usize;
            let uses_texa = (10..14).any(|j| m.get(st + j) == Some(&4));
            if !uses_texa {
                continue;
            }
            let oi = rd16(m, e + 0xBC + 2 * k)? as usize;
            let texmap = *m.get(offs[16] as usize + 4 * oi + 1).unwrap_or(&0xFF);
            if texmap >= 8 {
                continue;
            }
            let ti = rd16(m, e + 0x84 + 2 * texmap as usize)?;
            if ti == 0xFFFF {
                continue;
            }
            let tex = rd16(m, offs[15] as usize + 2 * ti as usize)? as usize;
            if cut.get(tex).copied().unwrap_or(0.0) > 0.01 {
                cutout = true;
            }
        }
        if cutout {
            out.push(ii);
        }
    }
    Ok(out)
}

fn alpha_test_fix(m: &mut Vec<u8>, inits: &[usize]) -> Result<(), FormatError> {
    let a = grow_table(m, 24, 8, &[vec![6, 128, 0, 7, 0, 0xFF, 0xFF, 0xFF]])?;
    let z = grow_table(m, 27, 1, &[vec![0]])?;
    let offs = mat3_offs(m)?;
    for &ii in inits {
        let e = offs[0] as usize + ii * INIT;
        wr16(m, e + 0x146, a as u16);
        if z <= 0xFF {
            m[e + 5] = z as u8;
        }
    }
    pad(m, 4);
    finish(m);
    Ok(())
}

fn flat_shapes(b: &Bmd, e: &EditModel) -> Vec<usize> {
    let mut out = Vec::new();
    for (si, s) in e.shapes.iter().enumerate() {
        let lit = b.shape_material.get(&si).and_then(|&mi| b.materials.get(mi)).and_then(|m| m.channels[0]).is_some_and(|c| c.enable != 0);
        if !lit || !s.has_normal || s.tris.len() < 8 {
            continue;
        }
        let mut by_pos: HashMap<[i64; 3], Vec<[f32; 3]>> = HashMap::new();
        for v in &s.verts {
            by_pos.entry(pkey(v.pos)).or_default().push(v.nrm);
        }
        let (mut flat, mut total) = (0usize, 0usize);
        for t in &s.tris {
            let p = t.map(|k| s.verts[k as usize].pos);
            let fnrm = unit(cross(sub(p[1], p[0]), sub(p[2], p[0])));
            if fnrm == [0.0; 3] {
                continue;
            }
            for &k in t {
                let v = &s.verts[k as usize];
                total += 1;
                let split = by_pos.get(&pkey(v.pos)).is_some_and(|ns| ns.iter().any(|n| {
                    let c = dot(unit(*n), unit(v.nrm));
                    c > -0.5 && c < 0.99
                }));
                if split && dot(unit(v.nrm), fnrm).abs() > 0.999 {
                    flat += 1;
                }
            }
        }
        if total > 0 && flat * 2 > total {
            out.push(si);
        }
    }
    out
}

fn backfaced_shapes(e: &EditModel) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (si, s) in e.shapes.iter().enumerate() {
        if !s.has_normal {
            continue;
        }
        let n = backfaced_corners(s).len();
        if n > 0 {
            out.push((si, n));
        }
    }
    out
}

fn backfaced_corners(s: &crate::bmdedit::EditShape) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (ti, t) in s.tris.iter().enumerate() {
        let p = t.map(|k| s.verts[k as usize].pos);
        let back = unit(cross(sub(p[1], p[0]), sub(p[2], p[0])));
        if back == [0.0; 3] {
            continue;
        }
        for (c, &k) in t.iter().enumerate() {
            let n = unit(s.verts[k as usize].nrm);
            if n != [0.0; 3] && dot(n, back) > 1e-3 {
                out.push((ti, c));
            }
        }
    }
    out
}

fn face_front(e: &mut EditModel, shapes: &[usize]) -> (usize, usize) {
    let (mut turned, mut tipped) = (0, 0);
    for &si in shapes {
        let s = &mut e.shapes[si];
        let corners = s.tris.len() * 3;
        if backfaced_corners(s).len() * 2 > corners {
            for t in s.tris.iter_mut() {
                t.swap(1, 2);
            }
            turned += 1;
        }
        let mut copies: HashMap<(u32, [i64; 3]), u32> = HashMap::new();
        for (ti, c) in backfaced_corners(s) {
            let t = s.tris[ti];
            let p = t.map(|k| s.verts[k as usize].pos);
            let front = unit(cross(sub(p[2], p[0]), sub(p[1], p[0])));
            let k = t[c];
            let n = unit(s.verts[k as usize].nrm);
            let d = dot(n, front);
            let mut r = unit([n[0] - 2.0 * d * front[0], n[1] - 2.0 * d * front[1], n[2] - 2.0 * d * front[2]]);
            if dot(r, front) < 0.05 {
                r = front;
            }
            let key = (k, pkey(r));
            let nk = match copies.get(&key) {
                Some(&nk) => nk,
                None => {
                    let mut v = s.verts[k as usize].clone();
                    v.nrm = r;
                    s.verts.push(v);
                    let nk = (s.verts.len() - 1) as u32;
                    copies.insert(key, nk);
                    nk
                }
            };
            s.tris[ti][c] = nk;
            tipped += 1;
        }
    }
    (turned, tipped)
}

fn smooth(e: &mut EditModel, shapes: &[usize]) {
    for &si in shapes {
        let s = &mut e.shapes[si];
        let mut faces: HashMap<[i64; 3], Vec<[f32; 3]>> = HashMap::new();
        let mut oriented = Vec::with_capacity(s.tris.len());
        for t in &s.tris {
            let p = t.map(|k| s.verts[k as usize].pos);
            let c = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            let avg = t.iter().fold([0.0; 3], |a, &k| add(a, s.verts[k as usize].nrm));
            let c = if dot(c, avg) < 0.0 { [-c[0], -c[1], -c[2]] } else { c };
            oriented.push(c);
            for &k in t {
                faces.entry(pkey(s.verts[k as usize].pos)).or_default().push(c);
            }
        }
        let mut corner_side: Vec<Option<[f32; 3]>> = vec![None; s.verts.len()];
        for (ti, t) in s.tris.iter().enumerate() {
            for &k in t {
                corner_side[k as usize].get_or_insert(oriented[ti]);
            }
        }
        for (k, v) in s.verts.iter_mut().enumerate() {
            let Some(side) = corner_side[k] else { continue };
            let sum = faces.get(&pkey(v.pos)).map(|fs| fs.iter().filter(|f| dot(unit(**f), unit(side)) > -0.5).fold([0.0; 3], |a, f| add(a, *f))).unwrap_or(side);
            let n = unit(sum);
            if n != [0.0; 3] {
                v.nrm = n;
            }
        }
    }
}

fn pkey(p: [f32; 3]) -> [i64; 3] {
    p.map(|x| (x as f64 * 1e3).round() as i64)
}
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt();
    if l > 1e-12 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0; 3]
    }
}

fn duplicate_textures(b: &Bmd, d: &[u8]) -> usize {
    let mut seen: HashMap<&[u8], usize> = HashMap::new();
    let mut offsets = HashSet::new();
    let mut dups = 0;
    for h in &b.textures {
        if !offsets.insert(h.data_offset) {
            continue;
        }
        let (mut w, mut hh, mut size) = (h.width as u32, h.height as u32, 0);
        for _ in 0..h.mip_count.max(1) {
            size += crate::gxtex::data_size(h.format, w, hh).unwrap_or(0);
            w = (w / 2).max(1);
            hh = (hh / 2).max(1);
        }
        let Some(data) = d.get(h.data_offset..h.data_offset + size) else { continue };
        if seen.insert(data, h.data_offset).is_some() {
            dups += 1;
        }
    }
    dups
}

fn inf1_packets(b: &Bmd, f: &File) -> Result<Option<u32>, FormatError> {
    let Some(s) = f.sec(b"SHP1") else { return Ok(None) };
    let ns = rd16(s, 8)? as usize;
    let shp = rd32(s, 12)? as usize;
    let mut packets = 0u32;
    for i in 0..ns {
        packets += rd16(s, shp + i * 0x28 + 2)? as u32;
    }
    Ok((packets != b.inf1_counts.0).then_some(packets))
}

fn root_bounds(b: &Bmd, f: &File) -> Result<Option<([f32; 6], f32)>, FormatError> {
    let Some(j) = f.sec(b"JNT1") else { return Ok(None) };
    let e = rd32(j, 0x0C)? as usize;
    let rf = |o: usize| rd32(j, e + o).map(f32::from_bits);
    let stored = [rf(0x28)?, rf(0x2C)?, rf(0x30)?, rf(0x34)?, rf(0x38)?, rf(0x3C)?];
    if stored.iter().all(|&v| v == 0.0) {
        return Ok(None);
    }
    let (mut lo, mut hi, mut far) = ([f32::MAX; 3], [f32::MIN; 3], 0f32);
    for g in b.build_geometry() {
        for p in &g.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
            far = far.max((p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt());
        }
    }
    if lo[0] > hi[0] {
        return Ok(None);
    }
    let tol = |k: usize| 1.0 + 0.01 * (hi[k] - lo[k]).abs();
    let holds = (0..3).all(|k| stored[k] <= lo[k] + tol(k) && stored[3 + k] >= hi[k] - tol(k));
    Ok(if holds { None } else { Some(([lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]], far)) })
}

fn root_bounds_fix(f: &mut File, bx: [f32; 6], radius: f32) -> Result<(), FormatError> {
    let j = f.sec_mut(b"JNT1").expect("JNT1");
    let e = rd32(j, 0x0C)? as usize;
    wr32(j, e + 0x24, radius.to_bits());
    for (k, v) in bx.iter().enumerate() {
        wr32(j, e + 0x28 + 4 * k, v.to_bits());
    }
    Ok(())
}

pub const CULL_NONE: u32 = 0;
pub const CULL_BACK: u32 = 2;

pub fn set_cull(d: &[u8], material: usize, mode: u32) -> Result<Vec<u8>, FormatError> {
    let mut f = split(d)?;
    let mut m = f.sec(b"MAT3").cloned().ok_or_else(|| FormatError("the model has no materials (MAT3)".into()))?;
    let n = rd16(&m, 8)? as usize;
    if material >= n {
        return err(format!("the model has {n} materials, not {}", material + 1));
    }
    let offs = mat3_offs(&m)?;
    let entries = table_len(&m, &offs, 0) / INIT;
    let remap: Vec<usize> = (0..n).map(|i| rd16(&m, offs[1] as usize + 2 * i).map(|x| x as usize)).collect::<Result<_, _>>()?;
    let mut entry = remap[material];
    if entry >= entries {
        return err("the material points past the material table");
    }
    if remap.iter().enumerate().any(|(i, &e)| e == entry && i != material) {
        let at = offs[0] as usize + entry * INIT;
        let copy = m[at..at + INIT].to_vec();
        entry = grow_table(&mut m, 0, INIT, &[copy])?;
        let offs = mat3_offs(&m)?;
        wr16(&mut m, offs[1] as usize + 2 * material, entry as u16);
    }
    let offs = mat3_offs(&m)?;
    let culls = table_len(&m, &offs, 4) / 4;
    let mut slot = None;
    for k in 0..culls {
        if rd32(&m, offs[4] as usize + 4 * k)? == mode {
            slot = Some(k);
            break;
        }
    }
    let slot = match slot {
        Some(k) => k,
        None => grow_table(&mut m, 4, 4, &[mode.to_be_bytes().to_vec()])?,
    };
    let offs = mat3_offs(&m)?;
    m[offs[0] as usize + entry * INIT + 1] = slot as u8;
    finish(&mut m);
    *f.sec_mut(b"MAT3").expect("MAT3") = m;
    Ok(join(&f))
}

pub fn problems(d: &[u8]) -> Result<Vec<String>, FormatError> {
    let b = bmd::read(d, "model")?;
    let f = split(d)?;
    let mut out = Vec::new();
    if let Some(p) = drw_problem(&f)? {
        out.push(p);
    }
    let reps = inf1_repeats(&f)?;
    if !reps.is_empty() {
        out.push(format!("INF1: {} material listings repeat under one joint (the game would freeze)", reps.len()));
    }
    match indirect_state(&f)? {
        IndState::Fine => {}
        IndState::Drop(w) | IndState::Extend(w, _) => out.push(w),
    }
    if let Some(m) = f.sec(b"MAT3") {
        let ub = unbound(m, b.textures.len())?;
        if !ub.is_empty() {
            out.push(format!("{} TEV stages sample a texture slot with no texture bound", ub.len()));
        }
        let cut = texture_cutout(&b, d);
        let ma = missing_alpha_test(m, &cut)?;
        if !ma.is_empty() {
            out.push(format!("{} cut-out materials have no alpha test", ma.len()));
        }
    }
    if let Ok(e) = EditModel::from_bmd(&b) {
        let fl = flat_shapes(&b, &e);
        if !fl.is_empty() {
            out.push(format!("{} lit shapes are flat shaded (one normal per face)", fl.len()));
        }
        let bf: usize = backfaced_shapes(&e).iter().map(|x| x.1).sum();
        if bf > 0 {
            out.push(format!("{bf} vertex normals point away from their face (backfaced: lit as if from behind)"));
        }
    }
    let dt = duplicate_textures(&b, d);
    if dt > 0 {
        out.push(format!("{dt} texture images are stored more than once"));
    }
    if let Some(p) = inf1_packets(&b, &f)? {
        out.push(format!("INF1 says {} packets, the model has {p}", b.inf1_counts.0));
    }
    if root_bounds(&b, &f)?.is_some() {
        out.push("the root joint's bounding box doesn't cover the model (it would be culled / pop out of view)".into());
    }
    Ok(out)
}

fn notes(b: &Bmd, d: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut could_cmpr = Vec::new();
    for (i, t) in b.decode_textures(d).into_iter().enumerate() {
        let Ok(t) = t else { continue };
        let fmt = t.header.format;
        let opaque = t.levels.first().is_some_and(|l| l.rgba.chunks(4).all(|p| p[3] == 255));
        if opaque && matches!(fmt, 4 | 5 | 6) {
            could_cmpr.push(b.texture_names.get(i).cloned().unwrap_or_else(|| i.to_string()));
        }
        if t.header.width > 1024 || t.header.height > 1024 {
            out.push(format!("texture {} is {}x{} (1024 is the most)", t.name, t.header.width, t.header.height));
        }
    }
    if !could_cmpr.is_empty() {
        out.push(format!("opaque textures that could be CMPR (smaller, slightly different look): {}", could_cmpr.join(", ")));
    }
    out
}

pub fn failsafe(d: &[u8], original: Option<&[u8]>) -> Result<(Vec<u8>, Report), FormatError> {
    let mut cur = d.to_vec();
    let mut rep = Report::default();
    let b = bmd::read(&cur, "model")?;
    let orig = original.and_then(|o| bmd::read(o, "original").ok().map(|ob| (o, ob)));
    let orig_back: Vec<usize> = orig.as_ref().and_then(|(_, ob)| EditModel::from_bmd(ob).ok()).map(|e| backfaced_shapes(&e).into_iter().map(|x| x.0).collect()).unwrap_or_default();
    let (orig_flat, orig_cut): (Vec<usize>, Vec<usize>) = match &orig {
        Some((o, ob)) => (
            EditModel::from_bmd(ob).map(|e| flat_shapes(ob, &e)).unwrap_or_default(),
            split(o).ok().and_then(|f| f.sec(b"MAT3").cloned()).and_then(|m| missing_alpha_test(&m, &texture_cutout(ob, o)).ok()).unwrap_or_default(),
        ),
        None => (Vec::new(), Vec::new()),
    };
    let orig_bounds = orig.as_ref().is_some_and(|(o, ob)| split(o).ok().and_then(|f| root_bounds(ob, &f).ok()).flatten().is_some());

    if let Ok(mut e) = EditModel::from_bmd(&b) {
        let all = flat_shapes(&b, &e);
        let (fl, kept): (Vec<usize>, Vec<usize>) = all.into_iter().partition(|s| !orig_flat.contains(s));
        if !kept.is_empty() {
            rep.notes.push(format!("{} lit shapes are flat shaded as the opened model was (left as they are)", kept.len()));
        }
        if !fl.is_empty() {
            smooth(&mut e, &fl);
        }
        let (bf, bkept): (Vec<(usize, usize)>, Vec<(usize, usize)>) = backfaced_shapes(&e).into_iter().partition(|x| !orig_back.contains(&x.0));
        if !bkept.is_empty() {
            rep.notes.push(format!("{} vertex normals face away from their face as in the opened model (left as they are)", bkept.iter().map(|x| x.1).sum::<usize>()));
        }
        let (turned, tipped) = if bf.is_empty() { (0, 0) } else { face_front(&mut e, &bf.iter().map(|x| x.0).collect::<Vec<_>>()) };
        if !fl.is_empty() || turned + tipped > 0 {
            match bmdedit::write(&cur, &b, &e) {
                Ok(out) => {
                    cur = out;
                    if !fl.is_empty() {
                        rep.fixed.push(format!("smooth normals on {} flat-shaded shapes", fl.len()));
                    }
                    if turned > 0 {
                        rep.fixed.push(format!("{turned} shapes had their triangles wound against their normals: turned round"));
                    }
                    if tipped > 0 {
                        rep.fixed.push(format!("{tipped} backfaced vertex normals tipped back to the front"));
                    }
                }
                Err(er) => rep.left.push(format!("normals could not be fixed: {er}")),
            }
        }
    }

    let mut f = split(&cur)?;
    if let Some(p) = drw_problem(&f)? {
        drw_fix(&mut f)?;
        rep.fixed.push(p);
    }
    let n = inf1_fix(&mut f)?;
    if n > 0 {
        rep.fixed.push(format!("{n} repeated material listings under one joint given their own entries (freeze)"));
    }
    if let Some(w) = indirect_fix(&mut f)? {
        rep.fixed.push(w);
    }
    cur = join(&f);

    let b = bmd::read(&cur, "model")?;
    let mut f = split(&cur)?;
    if let Some(m) = f.sec_mut(b"MAT3") {
        let ub = unbound(m, b.textures.len())?;
        if !ub.is_empty() {
            unbound_fix(m, &ub)?;
            rep.fixed.push(format!("{} TEV stages sampled an unbound texture slot (they no longer sample)", ub.len()));
        }
    }
    let cut = texture_cutout(&b, &cur);
    if let Some(m) = f.sec_mut(b"MAT3") {
        let (ma, kept): (Vec<usize>, Vec<usize>) = missing_alpha_test(m, &cut)?.into_iter().partition(|i| !orig_cut.contains(i));
        if !kept.is_empty() {
            rep.notes.push(format!("{} materials draw texture alpha without an alpha test as the opened model did (left as they are)", kept.len()));
        }
        if !ma.is_empty() {
            alpha_test_fix(m, &ma)?;
            rep.fixed.push(format!("alpha test added to {} cut-out materials", ma.len()));
        }
    }
    cur = join(&f);

    let b = bmd::read(&cur, "model")?;
    let dt = duplicate_textures(&b, &cur);
    if dt > 0 {
        cur = crate::texedit::replace_textures(&cur, &b, &HashMap::new())?;
        rep.fixed.push(format!("{dt} duplicate texture images stored once"));
    }

    let b = bmd::read(&cur, "model")?;
    let mut f = split(&cur)?;
    if let Some(p) = inf1_packets(&b, &f)? {
        let inf = f.sec_mut(b"INF1").expect("INF1");
        wr32(inf, 0x0C, p);
        rep.fixed.push(format!("INF1 packet count set to {p}"));
        cur = join(&f);
    }

    let b = bmd::read(&cur, "model")?;
    let mut f = split(&cur)?;
    if root_bounds(&b, &f)?.is_some() && orig_bounds {
        rep.notes.push("the root joint's bounding box is smaller than the model, as the opened model's was (left as it is)".into());
    } else if let Some((bx, r)) = root_bounds(&b, &f)? {
        root_bounds_fix(&mut f, bx, r)?;
        rep.fixed.push("root joint's bounding box fitted to the model (culling)".into());
        cur = join(&f);
    }

    rep.left = problems(&cur)?
        .into_iter()
        .filter(|p| !((p.contains("flat shaded") && !orig_flat.is_empty()) || (p.contains("backfaced") && !orig_back.is_empty()) || (p.contains("no alpha test") && !orig_cut.is_empty()) || (p.contains("bounding box") && orig_bounds)))
        .collect();
    let b = bmd::read(&cur, "model")?;
    rep.notes.extend(notes(&b, &cur));
    if rep.fixed.is_empty() {
        cur = d.to_vec();
    }
    Ok((cur, rep))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bmdw::{self, AlphaMode, BuildMaterial, BuildMesh, BuildModel, BuildTexture};

    fn cube(mat: usize, x: f32, flat: bool) -> BuildMesh {
        let mut m = BuildMesh { material: mat, ..Default::default() };
        let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
            ([0., 0., 1.], [1., 0., 0.], [0., 1., 0.]),
            ([0., 0., -1.], [-1., 0., 0.], [0., 1., 0.]),
            ([1., 0., 0.], [0., 0., -1.], [0., 1., 0.]),
            ([-1., 0., 0.], [0., 0., 1.], [0., 1., 0.]),
            ([0., 1., 0.], [1., 0., 0.], [0., 0., -1.]),
            ([0., -1., 0.], [1., 0., 0.], [0., 0., 1.]),
        ];
        for (n, u, v) in faces {
            let base = m.positions.len() as u32;
            for (a, b) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                let p = [x + 10. * (n[0] + a * u[0] + b * v[0]), 10. * (n[1] + a * u[1] + b * v[1]), 10. * (n[2] + a * u[2] + b * v[2])];
                m.positions.push(p);
                m.normals.push(if flat { n } else { unit(sub(p, [x, 0., 0.])) });
                m.colors.push([255; 4]);
                m.uvs.push([(a + 1.) / 2., (b + 1.) / 2.]);
            }
            m.tris.push([base, base + 1, base + 2]);
            m.tris.push([base, base + 2, base + 3]);
        }
        m
    }

    fn tex(name: &str, alpha_hole: bool) -> BuildTexture {
        let mut rgba = Vec::new();
        for y in 0..16 {
            for x in 0..16 {
                let a = if alpha_hole && x < 8 { 0 } else { 255 };
                rgba.extend_from_slice(&[(x * 16) as u8, (y * 16) as u8, 80, a]);
            }
        }
        BuildTexture { name: name.into(), width: 16, height: 16, rgba, wrap: 1 }
    }

    fn mat(name: &str, texture: Option<usize>, alpha: AlphaMode) -> BuildMaterial {
        BuildMaterial { name: name.into(), texture, cull: 0, alpha }
    }

    fn model() -> Vec<u8> {
        let m = BuildModel {
            meshes: vec![cube(0, 0., false), cube(0, 30., false), cube(1, 60., false)],
            materials: vec![mat("wood", Some(0), AlphaMode::Opaque), mat("leaf", Some(1), AlphaMode::Cutout)],
            textures: vec![tex("wood", false), tex("leaf", true)],
        };
        bmdw::write(&m).unwrap()
    }

    fn geometry(d: &[u8]) -> Vec<Vec<[f32; 3]>> {
        bmd::read(d, "x").unwrap().build_geometry().into_iter().map(|p| p.positions).collect()
    }

    fn patch(d: &[u8], f: impl FnOnce(&mut File)) -> Vec<u8> {
        let mut file = split(d).unwrap();
        f(&mut file);
        join(&file)
    }

    #[test]
    fn our_writer_passes_and_is_left_alone() {
        let d = model();
        assert_eq!(problems(&d).unwrap(), Vec::<String>::new());
        let (out, rep) = failsafe(&d, None).unwrap();
        assert!(rep.fixed.is_empty() && rep.left.is_empty(), "{rep:?}");
        assert_eq!(out, d);
    }

    #[test]
    fn backfaced_normals_are_turned_to_the_front() {
        let d = model();
        let b = bmd::read(&d, "x").unwrap();
        let mut e = EditModel::from_bmd(&b).unwrap();
        assert!(backfaced_shapes(&e).is_empty(), "the writer's own model has none");
        let good_n: Vec<[f32; 3]> = e.shapes[0].verts.iter().map(|v| v.nrm).collect();
        for v in e.shapes[0].verts.iter_mut().take(3) {
            v.nrm = [-v.nrm[0], -v.nrm[1], -v.nrm[2]];
        }
        for t in e.shapes[1].tris.iter_mut() {
            t.swap(1, 2);
        }
        let bad = bmdedit::write(&d, &b, &e).unwrap();
        assert!(!good_n.is_empty());
        assert!(problems(&bad).unwrap().iter().any(|p| p.contains("backfaced")), "{:?}", problems(&bad));
        let (fixed, rep) = failsafe(&bad, None).unwrap();
        assert!(rep.fixed.iter().any(|p| p.contains("backfaced")) && rep.fixed.iter().any(|p| p.contains("turned round")) && rep.left.is_empty(), "{rep:?}");
        assert_eq!(problems(&fixed).unwrap(), Vec::<String>::new());
        let fe = EditModel::from_bmd(&bmd::read(&fixed, "f").unwrap()).unwrap();
        let ob = EditModel::from_bmd(&b).unwrap();
        let ns = |e: &EditModel| -> Vec<[i64; 3]> {
            let mut v: Vec<[i64; 3]> = e.shapes[1].verts.iter().map(|v| pkey(v.nrm)).collect();
            v.sort();
            v.dedup();
            v
        };
        assert_eq!(ns(&fe), ns(&ob), "a turned-round shape keeps its normals");
        let (_, rep) = failsafe(&bad, Some(&bad)).unwrap();
        assert!(!rep.fixed.iter().any(|p| p.contains("backfaced")) && rep.left.is_empty(), "{rep:?}");
    }

    #[test]
    fn backface_culling_per_material() {
        let d = model();
        let b = bmd::read(&d, "x").unwrap();
        assert!(b.materials.iter().all(|m| m.cull == CULL_NONE), "Cubify writes culling off");
        let on = set_cull(&d, 1, CULL_BACK).unwrap();
        let ob = bmd::read(&on, "x").unwrap();
        assert_eq!(ob.materials.iter().map(|m| m.cull).collect::<Vec<_>>(), vec![CULL_NONE, CULL_BACK, CULL_NONE]);
        assert_eq!(geometry(&on), geometry(&d));
        assert_eq!(problems(&on).unwrap(), Vec::<String>::new());
        let off = set_cull(&on, 1, CULL_NONE).unwrap();
        assert!(bmd::read(&off, "x").unwrap().materials.iter().all(|m| m.cull == CULL_NONE));
        assert!(set_cull(&d, 9, CULL_BACK).is_err());
    }

    #[test]
    fn root_box_covers_the_model() {
        let m = BuildModel { meshes: vec![cube(0, 0., false), cube(0, 900., false)], materials: vec![mat("wood", Some(0), AlphaMode::Opaque)], textures: vec![tex("wood", false)] };
        let d = bmdw::write(&m).unwrap();
        let b = bmd::read(&d, "x").unwrap();
        let joints = vec![("root".to_string(), None, [0.0; 3]), ("arm".to_string(), Some(0), [0.0, 5.0, 0.0])];
        let rigged = crate::skeleton::new_skeleton(&d, &b, &joints).unwrap();
        assert_eq!(problems(&rigged).unwrap(), Vec::<String>::new());
        let small = patch(&rigged, |f| root_bounds_fix(f, [-1.0, -1.0, -1.0, 1.0, 1.0, 1.0], 1.0).unwrap());
        assert!(problems(&small).unwrap().iter().any(|p| p.contains("bounding box")));
        let (fixed, rep) = failsafe(&small, None).unwrap();
        assert!(rep.fixed.iter().any(|p| p.contains("bounding box")) && rep.left.is_empty(), "{rep:?}");
        assert_eq!(problems(&fixed).unwrap(), Vec::<String>::new());
        let (_, rep) = failsafe(&small, Some(&small)).unwrap();
        assert!(rep.fixed.is_empty() && rep.left.is_empty(), "{rep:?}");
        let zero = patch(&rigged, |f| root_bounds_fix(f, [0.0; 6], 0.0).unwrap());
        assert_eq!(problems(&zero).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn every_cubify_writer_passes() {
        let d = model();
        let b = bmd::read(&d, "x").unwrap();
        let e = EditModel::from_bmd(&b).unwrap();
        let edited = bmdedit::write(&d, &b, &e).unwrap();
        assert_eq!(problems(&edited).unwrap(), Vec::<String>::new(), "bmdedit");
        let joints = vec![("root".to_string(), None, [0.0; 3]), ("arm".to_string(), Some(0), [0.0, 5.0, 0.0])];
        let rigged = crate::skeleton::new_skeleton(&d, &b, &joints).unwrap();
        assert_eq!(problems(&rigged).unwrap(), Vec::<String>::new(), "skeleton");
        let rb = bmd::read(&rigged, "r").unwrap();
        let mut re = EditModel::from_bmd(&rb).unwrap();
        for (k, v) in re.shapes[0].verts.iter_mut().enumerate() {
            v.skin = bmdedit::Skin::Weights(vec![(0, 0.25 + 0.5 * (k % 2) as f32), (1, 0.75 - 0.5 * (k % 2) as f32)]);
        }
        let weighted = bmdedit::write(&rigged, &rb, &re).unwrap();
        assert!(bmd::read(&weighted, "w").unwrap().envelopes.len() >= 2);
        assert_eq!(problems(&weighted).unwrap(), Vec::<String>::new(), "weighted");
        let pics = HashMap::from([(0usize, crate::texedit::NewTexture { width: 16, height: 16, rgba: vec![200; 16 * 16 * 4], format: None })]);
        let painted = crate::texedit::replace_textures(&d, &b, &pics).unwrap();
        assert_eq!(problems(&painted).unwrap(), Vec::<String>::new(), "texedit");
    }

    #[test]
    fn drw1_out_of_order_is_rewritten_and_draws_the_same() {
        let d = model();
        let bad = patch(&d, |f| {
            let w = f.sec_mut(b"DRW1").unwrap();
            let (fo, io) = (rd32(w, 12).unwrap() as usize, rd32(w, 16).unwrap() as usize);
            let mut body = w[..fo].to_vec();
            wr16(&mut body, 8, 3);
            body.truncate(0x18);
            let f_off = body.len();
            body.extend_from_slice(&[0, 0, 0]);
            pad(&mut body, 2);
            let i_off = body.len();
            for _ in 0..3 {
                body.extend_from_slice(&0u16.to_be_bytes());
            }
            wr32(&mut body, 12, f_off as u32);
            wr32(&mut body, 16, i_off as u32);
            let _ = io;
            finish(&mut body);
            *w = body;
            let slots = packet_slots(f).unwrap();
            let s = f.sec_mut(b"SHP1").unwrap();
            for (p, _) in slots {
                wr16(s, p, 2);
            }
        });
        assert!(problems(&bad).unwrap().iter().any(|p| p.contains("DRW1")));
        let (out, rep) = failsafe(&bad, None).unwrap();
        assert!(rep.left.is_empty(), "{rep:?}");
        assert_eq!(geometry(&out), geometry(&d));
        assert_eq!(bmd::read(&out, "x").unwrap().draw_matrices.len(), 1);
    }

    #[test]
    fn a_material_twice_under_a_joint_is_split() {
        let d = model();
        let bad = patch(&d, |f| {
            let nodes = inf1_nodes(f).unwrap();
            let second = nodes.iter().filter(|n| n.0 == 0x11).nth(1).unwrap().2;
            wr16(f.sec_mut(b"INF1").unwrap(), second + 2, 0);
        });
        assert!(problems(&bad).unwrap().iter().any(|p| p.contains("INF1")));
        let (out, rep) = failsafe(&bad, None).unwrap();
        assert!(rep.left.is_empty(), "{rep:?}");
        assert!(inf1_repeats(&split(&out).unwrap()).unwrap().is_empty());
        let b = bmd::read(&out, "x").unwrap();
        assert_eq!(b.materials.len(), 4);
        assert_eq!(b.materials[3].name, b.materials[0].name);
        assert_eq!(geometry(&out), geometry(&d));
    }

    #[test]
    fn a_moved_indirect_pointer_is_put_back() {
        let d = model();
        let bad = patch(&d, |f| {
            let m = f.sec_mut(b"MAT3").unwrap();
            let names = rd32(m, 0x14).unwrap();
            wr32(m, 0x18, names + 8);
        });
        assert!(bmd::read(&bad, "x").unwrap().indirect_table_on);
        let (out, rep) = failsafe(&bad, None).unwrap();
        assert!(rep.left.is_empty() && !rep.fixed.is_empty(), "{rep:?}");
        assert!(!bmd::read(&out, "x").unwrap().indirect_table_on);
    }

    #[test]
    fn an_unbound_texture_slot_stops_being_sampled() {
        let d = model();
        let bad = patch(&d, |f| {
            let m = f.sec_mut(b"MAT3").unwrap();
            let offs = mat3_offs(m).unwrap();
            wr16(m, offs[0] as usize + 0x84, 0xFFFF);
        });
        assert!(problems(&bad).unwrap().iter().any(|p| p.contains("no texture bound")));
        let (out, rep) = failsafe(&bad, None).unwrap();
        assert!(rep.left.is_empty(), "{rep:?}");
        let b = bmd::read(&out, "x").unwrap();
        assert_eq!(b.materials[0].order[0].texmap, 0xFF);
        assert_eq!(b.materials[2].order[0].texmap, 0, "the cut-out material keeps its texture");
    }

    #[test]
    fn a_cutout_without_alpha_test_gets_one_only_when_cubify_caused_it() {
        let d = model();
        let bad = patch(&d, |f| {
            let m = f.sec_mut(b"MAT3").unwrap();
            let offs = mat3_offs(m).unwrap();
            let always = grow_table(m, 24, 8, &[vec![7, 0, 1, 7, 0, 0xFF, 0xFF, 0xFF]]).unwrap();
            wr16(m, offs[0] as usize + INIT + 0x146, always as u16);
            finish(m);
        });
        assert!(problems(&bad).unwrap().iter().any(|p| p.contains("alpha test")));
        let (out, rep) = failsafe(&bad, None).unwrap();
        assert!(rep.left.is_empty(), "{rep:?}");
        assert_eq!(bmd::read(&out, "x").unwrap().materials[2].alpha_compare.0, 6);
        let (out2, rep2) = failsafe(&bad, Some(&bad)).unwrap();
        assert_eq!(out2, bad);
        assert!(rep2.notes.iter().any(|n| n.contains("alpha test")), "{rep2:?}");
    }

    #[test]
    fn flat_shading_is_smoothed_on_new_models() {
        let m = BuildModel { meshes: vec![cube(0, 0., true)], materials: vec![mat("m", None, AlphaMode::Opaque)], textures: vec![] };
        let d = bmdw::write(&m).unwrap();
        assert!(problems(&d).unwrap().iter().any(|p| p.contains("flat")));
        let (out, rep) = failsafe(&d, None).unwrap();
        assert!(rep.left.is_empty(), "{rep:?}");
        let b = bmd::read(&out, "x").unwrap();
        let e = EditModel::from_bmd(&b).unwrap();
        let v = &e.shapes[0].verts[0];
        assert!(v.nrm.iter().filter(|c| c.abs() > 0.3).count() == 3, "{:?}", v.nrm);
        assert_eq!(geometry(&out).concat().len(), geometry(&d).concat().len());
        let (out2, rep2) = failsafe(&out, None).unwrap();
        assert!(rep2.fixed.is_empty());
        assert_eq!(out2, out);
    }

    #[test]
    fn identical_images_are_stored_once() {
        let m = BuildModel {
            meshes: vec![cube(0, 0., false), cube(1, 30., false)],
            materials: vec![mat("a", Some(0), AlphaMode::Opaque), mat("b", Some(1), AlphaMode::Opaque)],
            textures: vec![tex("a", false), tex("b", false)],
        };
        let d = bmdw::write(&m).unwrap();
        let b = bmd::read(&d, "x").unwrap();
        if duplicate_textures(&b, &d) == 0 {
            return;
        }
        let (out, rep) = failsafe(&d, None).unwrap();
        assert!(rep.left.is_empty(), "{rep:?}");
        assert!(out.len() < d.len());
        let a = bmd::read(&out, "x").unwrap();
        let (ta, tb) = (a.decode_textures(&out), b.decode_textures(&d));
        for (x, y) in ta.iter().zip(tb.iter()) {
            assert_eq!(x.as_ref().unwrap().levels[0].rgba, y.as_ref().unwrap().levels[0].rgba);
        }
    }
}
