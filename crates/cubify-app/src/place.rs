use std::collections::HashMap;
use std::sync::OnceLock;

use crate::env::{Dz, LAYERCH};

#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub dz: usize,
    pub tag: String,
    pub i: usize,
    pub sz: usize,
    pub o: usize,
    pub name: String,
    pub params: u32,
    pub pos: [f32; 3],
    pub rot: [i16; 3],
    pub set_id: u16,
    pub scale: Option<[u8; 3]>,
}

pub fn entry_size(tag: &str) -> usize {
    let p = |s: &str| tag.starts_with(s);
    if p("SCO") || p("TGS") || p("TGD") || p("Doo") {
        0x24
    } else if p("ACT") || p("TGO") || p("TRE") || p("PLY") {
        0x20
    } else {
        0
    }
}

pub fn chunk_layer(tag: &str) -> Option<usize> {
    let c = *tag.as_bytes().get(3)?;
    if tag != "Door" && (c.is_ascii_digit() || (b'a'..=b'e').contains(&c)) {
        LAYERCH.iter().position(|&x| x == c)
    } else {
        None
    }
}

fn be16(d: &[u8], o: usize) -> u16 {
    if o + 2 > d.len() { 0 } else { u16::from_be_bytes([d[o], d[o + 1]]) }
}
fn be32(d: &[u8], o: usize) -> u32 {
    if o + 4 > d.len() { 0 } else { u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) }
}

fn cstr8(d: &[u8], o: usize) -> String {
    let mut s = String::new();
    for k in 0..8 {
        let c = d.get(o + k).copied().unwrap_or(0);
        if c == 0 {
            break;
        }
        s.push(c as char);
    }
    s
}

pub fn read(dzs: &[&Dz], layer: usize) -> Vec<Placement> {
    let mut out = Vec::new();
    for (di, dz) in dzs.iter().enumerate() {
        let mut tags: Vec<(&String, usize)> = dz.chunks.iter().map(|(t, c)| (t, c.off)).collect();
        tags.sort_by_key(|&(t, off)| (dz.order.get(t.as_str()).copied().unwrap_or(usize::MAX), off));
        for (tag, _) in tags {
            let ch = &dz.chunks[tag];
            let sz = entry_size(tag);
            if sz == 0 {
                continue;
            }
            if chunk_layer(tag).is_some_and(|l| l != layer) {
                continue;
            }
            let d = &dz.d;
            for i in 0..ch.count {
                let o = ch.off + sz * i;
                if o + sz > d.len() {
                    break;
                }
                let f = |k: usize| f32::from_bits(be32(d, o + k));
                out.push(Placement {
                    dz: di,
                    tag: tag.clone(),
                    i,
                    sz,
                    o,
                    name: cstr8(d, o),
                    params: be32(d, o + 8),
                    pos: [f(12), f(16), f(20)],
                    rot: [be16(d, o + 24) as i16, be16(d, o + 26) as i16, be16(d, o + 28) as i16],
                    set_id: be16(d, o + 30),
                    scale: (sz == 0x24).then(|| [d[o + 32], d[o + 33], d[o + 34]]),
                });
            }
        }
    }
    out
}

pub fn write(dz: &mut Dz, p: &Placement) {
    let o = p.o;
    let d = &mut dz.d;
    if o + p.sz > d.len() {
        return;
    }
    let nb = p.name.as_bytes();
    for k in 0..8 {
        d[o + k] = if k < nb.len() { nb[k] } else { 0 };
    }
    d[o + 8..o + 12].copy_from_slice(&p.params.to_be_bytes());
    for k in 0..3 {
        d[o + 12 + 4 * k..o + 16 + 4 * k].copy_from_slice(&p.pos[k].to_be_bytes());
        d[o + 24 + 2 * k..o + 26 + 2 * k].copy_from_slice(&p.rot[k].to_be_bytes());
    }
    d[o + 30..o + 32].copy_from_slice(&p.set_id.to_be_bytes());
    if let Some(s) = p.scale {
        d[o + 32..o + 35].copy_from_slice(&s);
    }
    dz.dirty = true;
}

pub fn chunk_entries(dz: &Dz, tag: &str) -> Vec<Vec<u8>> {
    let (Some(ch), sz) = (dz.chunks.get(tag), entry_size(tag)) else { return Vec::new() };
    (0..ch.count).filter_map(|i| dz.d.get(ch.off + sz * i..ch.off + sz * (i + 1)).map(|s| s.to_vec())).collect()
}

pub fn resize_chunk(dz: &mut Dz, tag: &str, entries: &[Vec<u8>]) {
    let sz = entry_size(tag);
    let end = (dz.d.len() + 31) & !31;
    dz.d.resize(end, 0);
    for e in entries {
        let mut e = e.clone();
        e.resize(sz, 0);
        dz.d.extend_from_slice(&e);
    }
    let n = be32(&dz.d, 0) as usize;
    for i in 0..n {
        let o = 4 + 12 * i;
        if o + 12 <= dz.d.len() && &dz.d[o..o + 4] == tag.as_bytes() {
            dz.d[o + 4..o + 8].copy_from_slice(&(entries.len() as u32).to_be_bytes());
            dz.d[o + 8..o + 12].copy_from_slice(&(end as u32).to_be_bytes());
        }
    }
    if let Some(ch) = dz.chunks.get_mut(tag) {
        ch.count = entries.len();
        ch.off = end;
    }
    dz.dirty = true;
}

pub fn add(dz: &mut Dz, tag: &str, name: &str, pos: [f32; 3], params: u32) -> Result<(), String> {
    if !dz.chunks.contains_key(tag) {
        return Err(format!("this file has no {tag} list"));
    }
    let sz = entry_size(tag);
    let mut e = vec![0u8; sz];
    for (k, &c) in name.as_bytes().iter().take(8).enumerate() {
        e[k] = c;
    }
    e[8..12].copy_from_slice(&params.to_be_bytes());
    for k in 0..3 {
        e[12 + 4 * k..16 + 4 * k].copy_from_slice(&pos[k].to_be_bytes());
    }
    e[30..32].copy_from_slice(&0xFFFFu16.to_be_bytes());
    if sz == 0x24 {
        e[32..35].copy_from_slice(&[10, 10, 10]);
    }
    let mut es = chunk_entries(dz, tag);
    es.push(e);
    resize_chunk(dz, tag, &es);
    Ok(())
}

pub fn delete(dz: &mut Dz, p: &Placement) {
    let mut es = chunk_entries(dz, &p.tag);
    if p.i < es.len() {
        es.remove(p.i);
    }
    resize_chunk(dz, &p.tag, &es);
}

pub fn duplicate(dz: &mut Dz, p: &Placement) {
    let mut es = chunk_entries(dz, &p.tag);
    let Some(mut c) = es.get(p.i).cloned() else { return };
    c[12..16].copy_from_slice(&(p.pos[0] + 60.0).to_be_bytes());
    es.push(c);
    resize_chunk(dz, &p.tag, &es);
}

#[derive(Clone, Debug)]
pub struct Actor {
    pub proc: String,
    #[allow(dead_code)]
    pub sub: String,
    pub file: String,
    pub arcs: Vec<String>,
    pub bmds: Vec<String>,
}

pub fn actors() -> &'static HashMap<String, Actor> {
    static A: OnceLock<HashMap<String, Actor>> = OnceLock::new();
    A.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(include_str!("../data/actors.json")).unwrap_or_default();
        let st = |e: &serde_json::Value, k: &str| e.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let list = |e: &serde_json::Value, k: &str| -> Vec<String> {
            e.get(k).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
        };
        v.as_object()
            .map(|o| {
                o.iter()
                    .map(|(k, e)| (k.clone(), Actor { proc: st(e, "proc"), sub: st(e, "sub"), file: st(e, "file"), arcs: list(e, "arcs"), bmds: list(e, "bmds") }))
                    .collect()
            })
            .unwrap_or_default()
    })
}

pub fn actor_entry(name: &str) -> Option<&'static Actor> {
    let a = actors();
    if let Some(e) = a.get(name) {
        return Some(e);
    }
    let l = name.to_ascii_lowercase();
    a.iter().find(|(k, _)| k.to_ascii_lowercase() == l).map(|(_, v)| v)
}

pub fn actor_arcs(name: &str) -> Vec<String> {
    let mut a = actor_entry(name).map(|e| e.arcs.clone()).unwrap_or_default();
    if !a.iter().any(|x| x.eq_ignore_ascii_case(name)) {
        a.push(name.to_string());
    }
    a
}

pub fn matrix(pos: [f32; 3], rot: [i16; 3], scale: Option<[u8; 3]>) -> [f32; 16] {
    let r = rot.map(|v| v as f32 * std::f32::consts::PI / 32768.0);
    let (cx, cy, cz) = (r[0].cos(), r[1].cos(), r[2].cos());
    let (sx, sy, sz) = (r[0].sin(), r[1].sin(), r[2].sin());
    let s = scale.map(|s| s.map(|v| if v == 0 { 1.0 } else { v as f32 / 10.0 })).unwrap_or([1.0; 3]);
    let rz = [cz, -sz, 0.0, sz, cz, 0.0, 0.0, 0.0, 1.0];
    let rx = [1.0, 0.0, 0.0, 0.0, cx, -sx, 0.0, sx, cx];
    let ry = [cy, 0.0, sy, 0.0, 1.0, 0.0, -sy, 0.0, cy];
    let m3 = |a: &[f32; 9], b: &[f32; 9]| {
        let mut o = [0.0f32; 9];
        for i in 0..3 {
            for j in 0..3 {
                o[i * 3 + j] = a[i * 3] * b[j] + a[i * 3 + 1] * b[3 + j] + a[i * 3 + 2] * b[6 + j];
            }
        }
        o
    };
    let m = m3(&m3(&ry, &rx), &rz);
    [
        m[0] * s[0], m[3] * s[0], m[6] * s[0], 0.0,
        m[1] * s[1], m[4] * s[1], m[7] * s[1], 0.0,
        m[2] * s[2], m[5] * s[2], m[8] * s[2], 0.0,
        pos[0], pos[1], pos[2], 1.0,
    ]
}

pub fn mark_col(tag: &str) -> [f32; 4] {
    let p = |s: &str| tag.starts_with(s);
    if p("PLY") {
        [0.2, 0.9, 0.3, 1.0]
    } else if p("TRE") {
        [1.0, 0.85, 0.1, 1.0]
    } else if p("SCO") || p("TGS") {
        [0.3, 0.6, 1.0, 1.0]
    } else if p("Doo") || p("TGD") {
        [0.75, 0.4, 1.0, 1.0]
    } else {
        [1.0, 0.5, 0.15, 1.0]
    }
}

#[derive(Clone, Debug, Default)]
pub struct Extras {
    pub link: Option<([f32; 3], i16)>,
    pub mods: Vec<ModActor>,
    pub lights: Vec<ModLight>,
    pub light_check: bool,
    pub wall_slots: usize,
    pub game_cam: Option<[f32; 3]>,
    /// Red markers left by the no-floating check.
    pub flags: Vec<[f32; 3]>,
    /// Yellow markers: the corners or ledge points being clicked in the Scenery section.
    pub trace: Vec<[f32; 3]>,
}

#[derive(Clone, Debug)]
pub struct ModActor {
    pub arc: String,
    pub pos: [f32; 3],
    pub yaw: i16,
    pub scale: Option<f32>,
    pub light_from: Option<[f32; 3]>,
}

#[derive(Clone, Debug)]
pub struct ModLight {
    pub name: String,
    pub pos: [f32; 3],
    pub pl_pow: Option<f32>,
    pub col: Option<[f32; 3]>,
}

pub fn yaw_mtx(pos: [f32; 3], yaw: i16, sc: Option<f32>) -> [f32; 16] {
    let mut m = matrix(pos, [0, yaw, 0], None);
    if let Some(sc) = sc.filter(|&s| s != 0.0) {
        for v in m.iter_mut().take(12) {
            *v *= sc;
        }
    }
    m
}

pub struct Extra {
    pub test: Box<dyn Fn(&str) -> bool>,
    pub mtx: [f32; 16],
    pub light_from: Option<[f32; 3]>,
}

pub fn extra_placements(x: &Extras) -> Vec<Extra> {
    let mut out = Vec::new();
    if let Some((pos, yaw)) = x.link {
        out.push(Extra {
            test: Box::new(|s: &str| {
                let l = s.to_ascii_lowercase();
                let Some(k) = l.find("kmdl") else { return false };
                let rest = &l[k..];
                let Some(c) = rest.find(':') else { return false };
                let tail = &rest[c + 1..];
                ["al.bmd", "al_face.bmd", "al_head.bmd", "al_hands.bmd"].iter().any(|n| {
                    tail.ends_with(n) && {
                        let b = tail.len() - n.len();
                        b == 0 || !tail.as_bytes()[b - 1].is_ascii_alphanumeric() && tail.as_bytes()[b - 1] != b'_'
                    }
                })
            }),
            mtx: yaw_mtx(pos, yaw, None),
            light_from: None,
        });
    }
    for m in &x.mods {
        let arc = m.arc.to_ascii_lowercase();
        out.push(Extra {
            test: Box::new(move |s: &str| {
                let l = s.to_ascii_lowercase();
                l.match_indices(&arc).any(|(i, _)| {
                    let before_ok = i == 0 || matches!(l.as_bytes()[i - 1], b':' | b'/' | b'\\');
                    let after = &l[i + arc.len()..];
                    before_ok && (after.starts_with(':') || after.starts_with(".arc:"))
                })
            }),
            mtx: yaw_mtx(m.pos, m.yaw, m.scale),
            light_from: m.light_from,
        });
    }
    out
}

pub fn wall_light_picks(x: &Extras, eye: [f32; 3]) -> Vec<usize> {
    let n = x.wall_slots.min(2);
    if n == 0 || x.lights.is_empty() {
        return Vec::new();
    }
    let mut v: Vec<(f32, usize)> = x.lights.iter().enumerate().map(|(i, l)| (dist(l.pos, eye), i)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v.into_iter().take(n).map(|x| x.1).collect()
}

pub fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_layers_and_the_table() {
        assert_eq!(entry_size("ACTR"), 0x20);
        assert_eq!(entry_size("SCOB"), 0x24);
        assert_eq!(entry_size("Door"), 0x24);
        assert_eq!(entry_size("LGHT"), 0);
        assert_eq!(chunk_layer("ACT3"), Some(3));
        assert_eq!(chunk_layer("ACTb"), Some(11));
        assert_eq!(chunk_layer("ACTR"), None);
        assert_eq!(chunk_layer("Door"), None);
        assert!(actor_entry("Grass").is_some());
        assert!(actor_arcs("E_oc").iter().any(|a| a == "E_oc"));
        let m = matrix([1.0, 2.0, 3.0], [0, 16384, 0], Some([20, 10, 10]));
        assert!((m[2] + 2.0).abs() < 1e-5 && m[0].abs() < 1e-5 && m[12] == 1.0);
    }
}
