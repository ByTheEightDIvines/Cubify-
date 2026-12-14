//! Room collision: KCL (the triangles, as "prisms") and PLC (the surface types they point at).
//!
//! The layout is the one `d_bg_w_kcol.cpp` (zeldaret/tp) reads. A prism is one triangle stored as a corner, a face
//! normal, three edge normals and a height; the game rebuilds the other two corners from those. Editing keeps every
//! prism that isn't touched EXACTLY as it was (same floats), so the game sees the same triangles there; only new
//! prisms are worked out from their corners. The writer builds a real octree (the same rules as the project's
//! kcloct.py) so lookups stay small.
//!
//! `ground` is a copy of the game's `dBgWKCol::GroundCross` for Link, so "can Link stand here?" is answered the way
//! the game answers it.

use crate::bytes::{err, slice, u16_at, u32_at, FormatError};

pub type V3 = [f32; 3];

/// Most prisms one KCL may hold: the game marks drawn prisms for Link's shadow in a u32[512] bitset
/// (dBgWKCol::ShdwDraw) with no bound check, so more than this can crash when his shadow falls on them.
pub const MAX_PRISMS: usize = 16_384;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prism {
    pub height: f32,
    pub pos: u16,
    pub normal: u16,
    pub e1: u16,
    pub e2: u16,
    pub e3: u16,
    /// Index into the PLC (surface type).
    pub attr: u16,
}

#[derive(Debug, Clone)]
pub struct Kcl {
    pub positions: Vec<V3>,
    pub normals: Vec<V3>,
    /// Prism 1.. of the file (the file's unused prism 0 isn't kept here): `prisms[i]` is the game's prism i + 1.
    pub prisms: Vec<Prism>,
    pub thickness: f32,
}

fn f32_at(d: &[u8], o: usize) -> Result<f32, FormatError> {
    Ok(f32::from_bits(u32_at(d, o)?))
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V3) -> Option<V3> {
    let l = dot(a, a).sqrt();
    (l > 1e-9 && l.is_finite()).then(|| scale(a, 1.0 / l))
}

/// The three corners of a prism, as the game rebuilds them (`dBgWKCol` / the project's kclraw.py).
pub fn corners(a: V3, n: V3, e1: V3, e3: V3, e2: V3, h: f32) -> Option<[V3; 3]> {
    let ca = cross(e1, n);
    let cb = cross(e2, n);
    let (da, db) = (dot(ca, e3), dot(cb, e3));
    if da.abs() < 1e-12 || db.abs() < 1e-12 {
        return None;
    }
    let b = add(a, scale(cb, h / db));
    let c = add(a, scale(ca, h / da));
    (b.iter().chain(c.iter()).all(|v| v.is_finite())).then_some([a, b, c])
}

pub fn read(d: &[u8]) -> Result<Kcl, FormatError> {
    let o_pos = u32_at(d, 0)? as usize;
    let o_nrm = u32_at(d, 4)? as usize;
    let o_pri = u32_at(d, 8)? as usize;
    let o_blk = u32_at(d, 12)? as usize;
    let thickness = f32_at(d, 16)?;
    if !(o_pos <= o_nrm && o_nrm <= o_pri + 16 && o_pri < o_blk && o_blk <= d.len()) {
        return err("not a KCL file (its section offsets are out of order)");
    }
    let mut prisms = Vec::new();
    let mut o = o_pri + 16;
    while o + 16 <= o_blk {
        let b = slice(d, o, 16)?;
        prisms.push(Prism {
            height: f32::from_bits(u32::from_be_bytes([b[0], b[1], b[2], b[3]])),
            pos: u16::from_be_bytes([b[4], b[5]]),
            normal: u16::from_be_bytes([b[6], b[7]]),
            e1: u16::from_be_bytes([b[8], b[9]]),
            e2: u16::from_be_bytes([b[10], b[11]]),
            e3: u16::from_be_bytes([b[12], b[13]]),
            attr: u16::from_be_bytes([b[14], b[15]]),
        });
        o += 16;
    }
    let npos = (o_nrm - o_pos) / 12;
    let nmax = prisms.iter().flat_map(|p| [p.normal, p.e1, p.e2, p.e3]).map(|i| i as usize + 1).max().unwrap_or(0);
    let room = (d.len().saturating_sub(o_nrm)) / 12;
    let nn = nmax.max((o_pri + 16 - o_nrm) / 12).min(room);
    let mut positions = Vec::with_capacity(npos);
    for i in 0..npos {
        let q = o_pos + 12 * i;
        positions.push([f32_at(d, q)?, f32_at(d, q + 4)?, f32_at(d, q + 8)?]);
    }
    let mut normals = Vec::with_capacity(nn);
    for i in 0..nn {
        let q = o_nrm + 12 * i;
        normals.push([f32_at(d, q)?, f32_at(d, q + 4)?, f32_at(d, q + 8)?]);
    }
    Ok(Kcl { positions, normals, prisms, thickness })
}

impl Kcl {
    /// Corners of prism `i` (0-based in `prisms`), as the game rebuilds them.
    pub fn tri(&self, i: usize) -> Option<[V3; 3]> {
        let p = self.prisms.get(i)?;
        let g = |k: u16| self.normals.get(k as usize).copied();
        corners(*self.positions.get(p.pos as usize)?, g(p.normal)?, g(p.e1)?, g(p.e3)?, g(p.e2)?, p.height)
    }

    pub fn normal(&self, i: usize) -> Option<V3> {
        self.prisms.get(i).and_then(|p| self.normals.get(p.normal as usize).copied())
    }

    /// Add a triangle (corners in any order are kept as given; the face normal follows A→B→C counter-clockwise
    /// seen from the front). Returns false for a degenerate triangle.
    pub fn add_tri(&mut self, a: V3, b: V3, c: V3, attr: u16) -> bool {
        let Some(n) = unit(cross(sub(b, a), sub(c, a))) else { return false };
        let (Some(e1), Some(e2), Some(e3)) = (unit(cross(sub(a, c), n)), unit(cross(sub(b, a), n)), unit(cross(sub(c, b), n))) else {
            return false;
        };
        let h = dot(sub(b, a), e3);
        if !h.is_finite() || h.abs() < 1e-4 {
            return false;
        }
        let pos = self.positions.len() as u16;
        self.positions.push(a);
        let base = self.normals.len() as u16;
        self.normals.extend_from_slice(&[n, e1, e2, e3]);
        self.prisms.push(Prism { height: h, pos, normal: base, e1: base + 1, e2: base + 2, e3: base + 3, attr });
        true
    }

    /// Drop the prisms whose index (0-based) is in `gone`.
    pub fn remove(&mut self, gone: &[usize]) -> usize {
        let mut kill = vec![false; self.prisms.len()];
        for &i in gone {
            if i < kill.len() {
                kill[i] = true;
            }
        }
        let before = self.prisms.len();
        let mut k = 0;
        self.prisms.retain(|_| {
            let keep = !kill[k];
            k += 1;
            keep
        });
        before - self.prisms.len()
    }

    /// Drop positions/normals nobody uses (exact floats kept for the rest).
    pub fn compact(&mut self) {
        let mut pmap = vec![u16::MAX; self.positions.len()];
        let mut nmap = vec![u16::MAX; self.normals.len()];
        let (mut pos, mut nrm) = (Vec::new(), Vec::new());
        let mut keyp = std::collections::HashMap::new();
        let mut keyn = std::collections::HashMap::new();
        for p in &mut self.prisms {
            let mp = |i: u16, map: &mut Vec<u16>, src: &Vec<V3>, dst: &mut Vec<V3>, key: &mut std::collections::HashMap<[u32; 3], u16>| -> u16 {
                if map[i as usize] == u16::MAX {
                    let v = src[i as usize];
                    let k = v.map(f32::to_bits);
                    let j = *key.entry(k).or_insert_with(|| {
                        dst.push(v);
                        (dst.len() - 1) as u16
                    });
                    map[i as usize] = j;
                }
                map[i as usize]
            };
            p.pos = mp(p.pos, &mut pmap, &self.positions, &mut pos, &mut keyp);
            p.normal = mp(p.normal, &mut nmap, &self.normals, &mut nrm, &mut keyn);
            p.e1 = mp(p.e1, &mut nmap, &self.normals, &mut nrm, &mut keyn);
            p.e2 = mp(p.e2, &mut nmap, &self.normals, &mut nrm, &mut keyn);
            p.e3 = mp(p.e3, &mut nmap, &self.normals, &mut nrm, &mut keyn);
        }
        self.positions = pos;
        self.normals = nrm;
    }

    /// The finished file: unused data dropped, a fresh octree. Refuses more than the game can take.
    pub fn write(&self) -> Result<Vec<u8>, FormatError> {
        let mut k = self.clone();
        k.compact();
        if k.prisms.len() >= MAX_PRISMS {
            return err(format!("{} collision triangles: the game allows fewer than {MAX_PRISMS} in one file", k.prisms.len()));
        }
        if k.positions.len() >= 65_536 || k.normals.len() >= 65_536 {
            return err("too many collision points or normals for one file (65,535 each)");
        }
        let tris: Vec<Option<[V3; 3]>> = (0..k.prisms.len()).map(|i| k.tri(i)).collect();
        Ok(write_tree(&k, &tris))
    }
}

// ---- octree writer (port of the project's kcloct.py: TOP 12, MIN 8, MAXT 24, PAD 8) ----

const TOP: u32 = 12;
const MIN: u32 = 8;
const MAXT: usize = 24;
const PAD: f32 = 8.0;

fn tri_box(t: &[V3; 3], c: V3, h: f32) -> bool {
    let v = [sub(t[0], c), sub(t[1], c), sub(t[2], c)];
    for ax in 0..3 {
        let mn = v[0][ax].min(v[1][ax]).min(v[2][ax]);
        let mx = v[0][ax].max(v[1][ax]).max(v[2][ax]);
        if mn > h || mx < -h {
            return false;
        }
    }
    let e = [sub(v[1], v[0]), sub(v[2], v[1]), sub(v[0], v[2])];
    let n = cross(e[0], e[1]);
    let d = dot(n, v[0]);
    let r = h * (n[0].abs() + n[1].abs() + n[2].abs());
    if d.abs() > r {
        return false;
    }
    for ed in e {
        for ax in 0..3 {
            let a = match ax {
                0 => [0.0, -ed[2], ed[1]],
                1 => [ed[2], 0.0, -ed[0]],
                _ => [-ed[1], ed[0], 0.0],
            };
            let p = [dot(v[0], a), dot(v[1], a), dot(v[2], a)];
            let rr = h * (a[0].abs() + a[1].abs() + a[2].abs());
            let (mn, mx) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
            if mn > rr || mx < -rr {
                return false;
            }
        }
    }
    true
}

enum Entry {
    Leaf(Vec<u16>),
    Node(usize),
}

fn write_tree(k: &Kcl, tris: &[Option<[V3; 3]>]) -> Vec<u8> {
    let live: Vec<usize> = (0..tris.len()).filter(|&i| tris[i].is_some()).collect();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for &i in &live {
        for p in tris[i].as_ref().unwrap() {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
    }
    if live.is_empty() {
        lo = [0.0; 3];
        hi = [1.0; 3];
    }
    let lo = lo.map(|v| v.floor() - 64.0);
    let ext: Vec<f32> = (0..3).map(|a| hi[a] - lo[a] + 64.0).collect();
    let pow2 = |x: f32| -> u32 { 1u32 << TOP.max((x.max(1.0)).log2().ceil() as u32) };
    let (sx, sy, sz) = (pow2(ext[0]), pow2(ext[1]), pow2(ext[2]));
    let bw = 1u32 << TOP;
    let (nx, ny, nz) = (sx / bw, sy / bw, sz / bw);
    let xs = nx.trailing_zeros();
    let xys = (nx * ny).trailing_zeros();
    let tl: Vec<Option<[V3; 3]>> = tris.iter().map(|t| t.map(|t| t.map(|p| sub(p, lo)))).collect();

    let mut groups: Vec<Option<Vec<Entry>>> = Vec::new();
    fn build(idx: Vec<usize>, corner: V3, shift: u32, tl: &[Option<[V3; 3]>], groups: &mut Vec<Option<Vec<Entry>>>) -> Entry {
        let h = (1u32 << shift) as f32 / 2.0;
        let c = add(corner, [h, h, h]);
        let idx: Vec<usize> = idx.into_iter().filter(|&i| tri_box(tl[i].as_ref().unwrap(), c, h + PAD)).collect();
        if idx.len() <= MAXT || shift <= MIN {
            return Entry::Leaf(idx.iter().map(|&i| (i + 1) as u16).collect());
        }
        let g = groups.len();
        groups.push(None);
        let half = (1u32 << (shift - 1)) as f32;
        let kids = (0..8)
            .map(|q| {
                let off = [(q & 1) as f32 * half, ((q >> 1) & 1) as f32 * half, ((q >> 2) & 1) as f32 * half];
                build(idx.clone(), add(corner, off), shift - 1, tl, groups)
            })
            .collect();
        groups[g] = Some(kids);
        Entry::Node(g)
    }
    let mut top = Vec::new();
    for c in 0..(nx * ny * nz) {
        let (cx, cy, cz) = (c & (nx - 1), (c >> xs) & (ny - 1), c >> xys);
        let corner = [(cx * bw) as f32, (cy * bw) as f32, (cz * bw) as f32];
        let (mn, mx) = (sub(corner, [PAD; 3]), add(corner, [bw as f32 + PAD; 3]));
        let sel: Vec<usize> = live
            .iter()
            .copied()
            .filter(|&i| {
                let t = tl[i].as_ref().unwrap();
                (0..3).all(|a| t.iter().map(|p| p[a]).fold(f32::MIN, f32::max) >= mn[a] && t.iter().map(|p| p[a]).fold(f32::MAX, f32::min) <= mx[a])
            })
            .collect();
        top.push(build(sel, corner, TOP, &tl, &mut groups));
    }
    let mut gaddr = Vec::new();
    let mut addr = 4 * top.len();
    for _ in &groups {
        gaddr.push(addr);
        addr += 32;
    }
    let lbase = addr;
    let mut ldata: Vec<u8> = vec![0, 0, 0, 0];
    let mut laddr: std::collections::HashMap<Vec<u16>, usize> = std::collections::HashMap::new();
    laddr.insert(Vec::new(), lbase);
    let mut list_addr = |t: &Vec<u16>, ldata: &mut Vec<u8>| -> usize {
        if let Some(&a) = laddr.get(t) {
            return a;
        }
        let a = lbase + ldata.len();
        ldata.extend_from_slice(&[0, 0]);
        for i in t {
            ldata.extend_from_slice(&i.to_be_bytes());
        }
        ldata.extend_from_slice(&[0, 0]);
        laddr.insert(t.clone(), a);
        a
    };
    let mut out = Vec::new();
    let mut entry = |e: &Entry, base: usize, out: &mut Vec<u8>, ldata: &mut Vec<u8>| {
        let v: u32 = match e {
            Entry::Leaf(t) => 0x8000_0000 | (list_addr(t, ldata) - base) as u32,
            Entry::Node(g) => (gaddr[*g] - base) as u32,
        };
        out.extend_from_slice(&v.to_be_bytes());
    };
    for e in &top {
        entry(e, 0, &mut out, &mut ldata);
    }
    for (gi, g) in groups.iter().enumerate() {
        for e in g.as_ref().unwrap() {
            entry(e, gaddr[gi], &mut out, &mut ldata);
        }
    }
    out.extend_from_slice(&ldata);

    let mut f = Vec::new();
    let o_pos = 0x38usize;
    let o_nrm = o_pos + 12 * k.positions.len();
    let o_pri = o_nrm + 12 * k.normals.len();
    let o_blk = (o_pri + 16 * (k.prisms.len() + 1) + 3) & !3;
    for v in [o_pos as u32, o_nrm as u32, o_pri as u32, o_blk as u32] {
        f.extend_from_slice(&v.to_be_bytes());
    }
    f.extend_from_slice(&k.thickness.to_bits().to_be_bytes());
    for v in lo {
        f.extend_from_slice(&v.to_bits().to_be_bytes());
    }
    for v in [!(sx - 1), !(sy - 1), !(sz - 1), TOP, xs, xys] {
        f.extend_from_slice(&v.to_be_bytes());
    }
    for p in k.positions.iter().chain(k.normals.iter()) {
        for v in p {
            f.extend_from_slice(&v.to_bits().to_be_bytes());
        }
    }
    f.extend_from_slice(&[0u8; 16]);
    for p in &k.prisms {
        f.extend_from_slice(&p.height.to_bits().to_be_bytes());
        for v in [p.pos, p.normal, p.e1, p.e2, p.e3, p.attr] {
            f.extend_from_slice(&v.to_be_bytes());
        }
    }
    f.resize(o_blk, 0);
    f.extend_from_slice(&out);
    f
}

// ---- PLC (surface types) ----

#[derive(Debug, Clone)]
pub struct Plc {
    pub magic: [u8; 4],
    /// Each entry's five codes (code0..code4).
    pub entries: Vec<[u32; 5]>,
}

pub fn read_plc(d: &[u8]) -> Result<Plc, FormatError> {
    let b = slice(d, 0, 4)?;
    let es = u16_at(d, 4)? as usize;
    let n = u16_at(d, 6)? as usize;
    if es < 20 {
        return err("not a PLC file (entry size under 20)");
    }
    let mut entries = Vec::with_capacity(n);
    for a in 0..n {
        let o = 8 + es * a;
        entries.push([u32_at(d, o)?, u32_at(d, o + 4)?, u32_at(d, o + 8)?, u32_at(d, o + 12)?, u32_at(d, o + 16)?]);
    }
    Ok(Plc { magic: [b[0], b[1], b[2], b[3]], entries })
}

impl Plc {
    /// Entries first, padding (0xFF, to 32 bytes) only after them: the project lost three entries once by
    /// appending them after the old padding.
    pub fn write(&self) -> Vec<u8> {
        let mut f = self.magic.to_vec();
        f.extend_from_slice(&20u16.to_be_bytes());
        f.extend_from_slice(&(self.entries.len() as u16).to_be_bytes());
        for e in &self.entries {
            for v in e {
                f.extend_from_slice(&v.to_be_bytes());
            }
        }
        while f.len() % 32 != 0 {
            f.push(0xFF);
        }
        f
    }

    /// Link passes through this surface (code0 bit 16).
    pub fn link_through(&self, attr: u16) -> bool {
        self.entries.get(attr as usize).is_some_and(|e| (e[0] >> 16) & 1 == 1)
    }

    /// A short plain-words description of a surface type (bit layout from zeldaret/tp d_bg_pc.h).
    pub fn describe(&self, attr: u16) -> String {
        let Some(e) = self.entries.get(attr as usize) else { return format!("type {attr} (missing)") };
        let bits = |v: u32, sh: u32, n: u32| (v >> sh) & ((1 << n) - 1);
        let mut s = vec![format!("material {}", bits(e[1], 12, 4))];
        for (v, label) in [(bits(e[1], 19, 5), "ground code"), (bits(e[1], 8, 4), "wall code"), (bits(e[4], 11, 8), "sound")] {
            if v != 0 {
                s.push(format!("{label} {v}"));
            }
        }
        for (on, label) in [
            (bits(e[0], 16, 1), "Link walks through"),
            (bits(e[0], 15, 1), "camera through"),
            (bits(e[0], 14, 1), "objects through"),
            (bits(e[0], 17, 1), "arrows through"),
            (bits(e[0], 21, 1), "horse can't enter"),
            (bits(e[0], 22, 1), "no shadow"),
            (bits(e[4], 8, 1), "water"),
        ] {
            if on == 1 {
                s.push(label.into());
            }
        }
        let exit = bits(e[0], 0, 6);
        if exit != 0x3F {
            s.push(format!("exit {exit}"));
        }
        format!("type {attr}: {}", s.join(", "))
    }
}

// ---- the game's ground check ----

/// What `dBgWKCol::GroundCross` gives Link at (x, z), looking down from y: (height, prism index 0-based, attr).
/// `d` is a written KCL file (the octree is walked exactly as the game walks it).
pub fn ground(d: &[u8], plc: &Plc, x: f32, y: f32, z: f32) -> Option<(f32, usize, u16)> {
    let o_pos = u32_at(d, 0).ok()? as usize;
    let o_nrm = u32_at(d, 4).ok()? as usize;
    let o_pri = u32_at(d, 8).ok()? as usize;
    let o_blk = u32_at(d, 12).ok()? as usize;
    let lo = [f32_at(d, 0x14).ok()?, f32_at(d, 0x18).ok()?, f32_at(d, 0x1C).ok()?];
    let (mx, my, mz) = (u32_at(d, 0x20).ok()?, u32_at(d, 0x24).ok()?, u32_at(d, 0x28).ok()?);
    let (sh, xs, xys) = (u32_at(d, 0x2C).ok()?, u32_at(d, 0x30).ok()?, u32_at(d, 0x34).ok()?);
    let p3 = |o: usize| -> Option<V3> { Some([f32_at(d, o).ok()?, f32_at(d, o + 4).ok()?, f32_at(d, o + 8).ok()?]) };
    let (fx, fy, fz) = (x - lo[0], y - lo[1], z - lo[2]);
    if fx < 0.0 || fz < 0.0 || fy < 0.0 {
        return None;
    }
    let (sx, sz) = (fx as u32, fz as u32);
    let mut sy = fy as u32;
    if sx > !mx || sz > !mz {
        return None;
    }
    if sy > !my {
        sy = !my;
    }
    let mut best: Option<(f32, usize, u16)> = None;
    let mut nowy = f32::MIN;
    let mut floor_s: i64 = 0;
    loop {
        let mut block = o_blk;
        let mut shift = sh;
        let mut off = 4 * (((sz >> shift) << xys) | ((sy >> shift) << xs) | (sx >> shift)) as usize;
        let v = loop {
            let v = u32_at(d, block + off).ok()? as i32;
            if v < 0 {
                break v;
            }
            block += v as usize;
            shift -= 1;
            off = ((((sz >> shift) & 1) << 2 | ((sy >> shift) & 1) << 1 | ((sx >> shift) & 1)) << 2) as usize;
        };
        let mut q = block + (v as u32 & 0x7FFF_FFFF) as usize;
        loop {
            q += 2;
            let i = u16_at(d, q).ok()? as usize;
            if i == 0 {
                break;
            }
            let o = o_pri + 16 * i;
            let l = f32_at(d, o).ok()?;
            let pi = u16_at(d, o + 4).ok()? as usize;
            let (fnr, e1, e2, e3) = (u16_at(d, o + 6).ok()? as usize, u16_at(d, o + 8).ok()? as usize, u16_at(d, o + 10).ok()? as usize, u16_at(d, o + 12).ok()? as usize);
            let at = u16_at(d, o + 14).ok()?;
            let f = p3(o_nrm + 12 * fnr)?;
            if f[1] < 0.014 || f[1] < 0.5 {
                continue;
            }
            let a = p3(o_pos + 12 * pi)?;
            let mut dv = [x - a[0], 0.0, z - a[2]];
            dv[1] = -(dv[0] * f[0] + dv[2] * f[2]) / f[1];
            if dot(dv, p3(o_nrm + 12 * e1)?) > 0.0075 || dot(dv, p3(o_nrm + 12 * e2)?) > 0.0075 {
                continue;
            }
            let t = dot(dv, p3(o_nrm + 12 * e3)?);
            if t > 0.0075 + l || t < -0.0075 {
                continue;
            }
            if plc.link_through(at) {
                continue;
            }
            let h = dv[1] + a[1];
            if nowy < h && h < y {
                nowy = h;
                best = Some((h, i - 1, at));
                floor_s = (h - lo[1]) as i64;
            }
        }
        let step = 1u32 << shift;
        let ny = (sy & !(step - 1)) as i64 - 1;
        if ny < floor_s || ny < 0 {
            break;
        }
        sy = ny as u32;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> (Kcl, Plc) {
        let mut k = Kcl { positions: vec![], normals: vec![], prisms: vec![], thickness: 1.0 };
        // a 2000 x 2000 floor at y 100, wound to face up
        k.add_tri([0.0, 100.0, 0.0], [0.0, 100.0, 2000.0], [2000.0, 100.0, 0.0], 0);
        k.add_tri([2000.0, 100.0, 0.0], [0.0, 100.0, 2000.0], [2000.0, 100.0, 2000.0], 1);
        let plc = Plc { magic: *b"SPLC", entries: vec![[0; 5], [1 << 16, 0, 0, 0, 0]] };
        (k, plc)
    }

    #[test]
    fn a_new_floor_reads_back_and_link_stands_on_it() {
        let (k, plc) = flat();
        assert!(k.normal(0).unwrap()[1] > 0.99, "faces up");
        let d = k.write().unwrap();
        let back = read(&d).unwrap();
        assert_eq!(back.prisms.len(), 2);
        for i in 0..2 {
            let (a, b) = (k.tri(i).unwrap(), back.tri(i).unwrap());
            for c in 0..3 {
                for x in 0..3 {
                    assert!((a[c][x] - b[c][x]).abs() < 1e-2);
                }
            }
        }
        let g = ground(&d, &plc, 500.0, 300.0, 500.0).expect("ground under the first triangle");
        assert!((g.0 - 100.0).abs() < 1e-3);
        assert_eq!(g.1, 0);
        // the second triangle is Link-through: no ground there
        assert!(ground(&d, &plc, 1800.0, 300.0, 1800.0).is_none());
        // above the start point only
        assert!(ground(&d, &plc, 500.0, 50.0, 500.0).is_none());
    }

    #[test]
    fn removing_keeps_the_rest_exact() {
        let (mut k, _) = flat();
        k.add_tri([0.0, 200.0, 0.0], [0.0, 200.0, 100.0], [100.0, 200.0, 0.0], 0);
        let keep = k.tri(2).unwrap();
        k.remove(&[0, 1]);
        k.compact();
        assert_eq!(k.prisms.len(), 1);
        assert_eq!(k.tri(0).unwrap(), keep);
    }

    #[test]
    fn plc_round_trips_with_padding_after_entries() {
        let p = Plc { magic: *b"SPLC", entries: vec![[1, 2, 3, 4, 5], [6, 7, 8, 9, 10], [11, 12, 13, 14, 15]] };
        let d = p.write();
        assert_eq!(d.len() % 32, 0);
        let b = read_plc(&d).unwrap();
        assert_eq!(b.entries, p.entries);
    }

    #[test]
    fn too_many_prisms_is_refused() {
        let mut k = Kcl { positions: vec![], normals: vec![], prisms: vec![], thickness: 1.0 };
        for i in 0..MAX_PRISMS {
            let x = (i % 128) as f32 * 10.0;
            let z = (i / 128) as f32 * 10.0;
            k.add_tri([x, 0.0, z], [x, 0.0, z + 9.0], [x + 9.0, 0.0, z], 0);
        }
        assert!(k.write().is_err());
    }

    /// Optional: a real room archive (set CUBIFY_TEST_ARC to an .arc holding a .kcl and its .plc). Every point of a
    /// grid gets the same ground from the rewritten file as from the original.
    #[test]
    fn a_real_room_rewrites_without_changing_the_ground() {
        let Ok(ap) = std::env::var("CUBIFY_TEST_ARC") else { return };
        let raw = std::fs::read(ap).unwrap();
        let arc = crate::rarc::read(&crate::yaz0::decompress_if_needed(&raw).unwrap()).unwrap();
        let file = |ext: &str| arc.files.iter().find(|f| f.path.to_ascii_lowercase().ends_with(ext)).map(|f| crate::yaz0::decompress_if_needed(&f.data).unwrap()).unwrap();
        let d0 = file(".kcl");
        let plc = read_plc(&file(".plc")).unwrap();
        let k = read(&d0).unwrap();
        let d1 = k.write().unwrap();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for i in 0..k.prisms.len() {
            if let Some(t) = k.tri(i) {
                for p in t {
                    for a in 0..3 {
                        lo[a] = lo[a].min(p[a]);
                        hi[a] = hi[a].max(p[a]);
                    }
                }
            }
        }
        if let Ok(dir) = std::env::var("CUBIFY_TEST_DUMP") {
            std::fs::write(format!("{dir}/t.kcl"), &d0).unwrap();
            std::fs::write(format!("{dir}/t.plc"), plc.write()).unwrap();
            let mut s = String::new();
            for gx in 0..20 {
                for gz in 0..20 {
                    let x = lo[0] + (hi[0] - lo[0]) * (gx as f32 + 0.37) / 20.0;
                    let z = lo[2] + (hi[2] - lo[2]) * (gz as f32 + 0.61) / 20.0;
                    let g = ground(&d0, &plc, x, hi[1] + 50.0, z);
                    s += &format!("{x} {} {z} {}\n", hi[1] + 50.0, g.map(|g| format!("{} {}", g.0, g.1 + 1)).unwrap_or("none".into()));
                }
            }
            std::fs::write(format!("{dir}/rust.txt"), s).unwrap();
        }
        let (mut same, mut diff) = (0, 0);
        for gx in 0..60 {
            for gz in 0..60 {
                let x = lo[0] + (hi[0] - lo[0]) * (gx as f32 + 0.37) / 60.0;
                let z = lo[2] + (hi[2] - lo[2]) * (gz as f32 + 0.61) / 60.0;
                let a = ground(&d0, &plc, x, hi[1] + 50.0, z).map(|g| (g.0 * 10.0).round());
                let b = ground(&d1, &plc, x, hi[1] + 50.0, z).map(|g| (g.0 * 10.0).round());
                if a == b {
                    same += 1;
                } else {
                    diff += 1;
                }
            }
        }
        eprintln!("same {same} differ {diff}");
        assert_eq!(diff, 0);
    }
}
