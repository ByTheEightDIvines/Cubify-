use crate::bmd::name_table;
use crate::bytes::{f32_at, i16_at, u16_at, u32_at, u8_at, FormatError};

#[derive(Debug, Clone, Copy, Default)]
pub struct KeyTable {
    pub n: usize,
    pub i: usize,
    pub tan: u16,
}

fn key_table(d: &[u8], o: usize) -> Result<KeyTable, FormatError> {
    Ok(KeyTable { n: u16_at(d, o)? as usize, i: u16_at(d, o + 2)? as usize, tan: u16_at(d, o + 4)? })
}

pub fn sample_keys(kt: &KeyTable, data: &[f32], t: f32, scale: f32) -> Option<f32> {
    if kt.n == 0 {
        return None;
    }
    let at = |k: usize| data.get(k).copied().unwrap_or(0.0);
    if kt.n == 1 {
        return Some(at(kt.i) * scale);
    }
    let st = if kt.tan != 0 { 4 } else { 3 };
    let key = |k: usize, f: usize| at(kt.i + k * st + f);
    if t <= key(0, 0) {
        return Some(key(0, 1) * scale);
    }
    let last = kt.n - 1;
    if t >= key(last, 0) {
        return Some(key(last, 1) * scale);
    }
    let mut a = 0;
    while a < kt.n - 2 && key(a + 1, 0) <= t {
        a += 1;
    }
    let dt = key(a + 1, 0) - key(a, 0);
    let u = (t - key(a, 0)) / dt;
    let (u2, u3) = (u * u, u * u * u);
    let t0 = key(a, if kt.tan != 0 { 3 } else { 2 }) * dt;
    let t1 = key(a + 1, 2) * dt;
    Some(((2.0 * u3 - 3.0 * u2 + 1.0) * key(a, 1) + (u3 - 2.0 * u2 + u) * t0 + (-2.0 * u3 + 3.0 * u2) * key(a + 1, 1) + (u3 - u2) * t1) * scale)
}

fn read_arr(d: &[u8], o: usize, n: usize, float: bool) -> Result<Vec<f32>, FormatError> {
    (0..n).map(|i| if float { f32_at(d, o + 4 * i) } else { i16_at(d, o + 2 * i).map(|v| v as f32) }).collect()
}

#[derive(Debug, Clone)]
pub struct TexTrack {
    pub mat: String,
    pub tm: u8,
    pub keys: [KeyTable; 6],
}

#[derive(Debug, Clone)]
pub struct ColorTrack {
    pub mat: String,
    pub reg: u8,
    pub konst: bool,
    pub ch: [KeyTable; 4],
    pub base: usize,
}

#[derive(Debug, Clone)]
pub struct PatTrack {
    pub mat: String,
    pub map: u8,
    pub frames: Vec<u16>,
}

#[derive(Debug, Clone)]
pub enum Kind {
    Btk { rot_scale: f32, tracks: Vec<TexTrack>, sc: Vec<f32>, ro: Vec<f32>, tr: Vec<f32> },
    Brk { tracks: Vec<ColorTrack>, data: Vec<Vec<f32>> },
    Btp { tracks: Vec<PatTrack> },
    Bck { rot_scale: f32, tracks: Vec<[KeyTable; 9]>, sc: Vec<f32>, ro: Vec<f32>, tr: Vec<f32> },
}

#[derive(Debug, Clone)]
pub struct Anim {
    pub name: String,
    pub looping: u8,
    pub len: u16,
    pub kind: Kind,
}

fn sections(d: &[u8]) -> Vec<([u8; 4], usize)> {
    let n = u32_at(d, 12).unwrap_or(0) as usize;
    let mut o = 0x20;
    let mut out = Vec::new();
    for _ in 0..n.min(64) {
        if o + 8 > d.len() {
            break;
        }
        let tag = [d[o], d[o + 1], d[o + 2], d[o + 3]];
        let sz = u32_at(d, o + 4).unwrap_or(0) as usize;
        out.push((tag, o));
        if sz == 0 {
            break;
        }
        o += sz;
    }
    out
}

pub fn read(d: &[u8], name: &str) -> Result<Option<Anim>, FormatError> {
    let s = sections(d);
    let find = |t: &[u8; 4]| s.iter().find(|(x, _)| x == t).map(|(_, o)| *o);
    let o32 = |o: usize, k: usize| -> Result<usize, FormatError> { Ok(o + u32_at(d, o + k)? as usize) };
    if let Some(o) = find(b"TTK1") {
        let looping = u8_at(d, o + 8)?;
        let rot_scale = (1u32 << u8_at(d, o + 9)?.min(31)) as f32;
        let len = u16_at(d, o + 0xA)?;
        let n = u16_at(d, o + 0xC)? as usize / 3;
        let sc = read_arr(d, o32(o, 0x28)?, u16_at(d, o + 0xE)? as usize, true)?;
        let ro = read_arr(d, o32(o, 0x2C)?, u16_at(d, o + 0x10)? as usize, false)?;
        let tr = read_arr(d, o32(o, 0x30)?, u16_at(d, o + 0x12)? as usize, true)?;
        let names = name_table(d, o32(o, 0x1C)?)?;
        let (idx, tab) = (o32(o, 0x20)?, o32(o, 0x14)?);
        let mut tracks = Vec::new();
        for i in 0..n {
            let e = tab + i * 0x36;
            let mut keys = [KeyTable::default(); 6];
            for (j, k) in keys.iter_mut().enumerate() {
                *k = key_table(d, e + 6 * j)?;
            }
            tracks.push(TexTrack { mat: names.get(i).cloned().unwrap_or_default(), tm: u8_at(d, idx + i)?, keys });
        }
        return Ok(Some(Anim { name: name.into(), looping, len, kind: Kind::Btk { rot_scale, tracks, sc, ro, tr } }));
    }
    if let Some(o) = find(b"TRK1") {
        let looping = u8_at(d, o + 8)?;
        let len = u16_at(d, o + 0xA)?;
        let (nr, nk) = (u16_at(d, o + 0xC)? as usize, u16_at(d, o + 0xE)? as usize);
        let mut data = Vec::new();
        for j in 0..8 {
            data.push(read_arr(d, o32(o, 0x38 + 4 * j)?, u16_at(d, o + 0x10 + 2 * j)? as usize, false)?);
        }
        let (rn, kn) = (name_table(d, o32(o, 0x30)?)?, name_table(d, o32(o, 0x34)?)?);
        let mut tracks = Vec::new();
        for (to, n, names, base, konst) in [(0x20, nr, &rn, 0, false), (0x24, nk, &kn, 4, true)] {
            for i in 0..n {
                let e = o32(o, to)? + i * 0x1C;
                let mut ch = [KeyTable::default(); 4];
                for (j, k) in ch.iter_mut().enumerate() {
                    *k = key_table(d, e + 6 * j)?;
                }
                tracks.push(ColorTrack { mat: names.get(i).cloned().unwrap_or_default(), reg: u8_at(d, e + 0x18)?, konst, ch, base });
            }
        }
        return Ok(Some(Anim { name: name.into(), looping, len, kind: Kind::Brk { tracks, data } }));
    }
    if let Some(o) = find(b"TPT1") {
        let looping = u8_at(d, o + 8)?;
        let len = u16_at(d, o + 0xA)?;
        let n = u16_at(d, o + 0xC)? as usize;
        let (tab, data) = (o32(o, 0x10)?, o32(o, 0x14)?);
        let names = name_table(d, o32(o, 0x1C)?)?;
        let mut tracks = Vec::new();
        for i in 0..n {
            let e = tab + 8 * i;
            let (kn, fi) = (u16_at(d, e)? as usize, u16_at(d, e + 2)? as usize);
            let frames = (0..kn).map(|k| u16_at(d, data + 2 * (fi + k))).collect::<Result<Vec<_>, _>>()?;
            tracks.push(PatTrack { mat: names.get(i).cloned().unwrap_or_default(), map: u8_at(d, e + 4)?, frames });
        }
        return Ok(Some(Anim { name: name.into(), looping, len, kind: Kind::Btp { tracks } }));
    }
    if let Some(o) = find(b"ANK1") {
        let looping = u8_at(d, o + 8)?;
        let rot_scale = (1u32 << u8_at(d, o + 9)?.min(31)) as f32;
        let len = u16_at(d, o + 0xA)?;
        let n = u16_at(d, o + 0xC)? as usize;
        let sc = read_arr(d, o32(o, 0x18)?, u16_at(d, o + 0xE)? as usize, true)?;
        let ro = read_arr(d, o32(o, 0x1C)?, u16_at(d, o + 0x10)? as usize, false)?;
        let tr = read_arr(d, o32(o, 0x20)?, u16_at(d, o + 0x12)? as usize, true)?;
        let tab = o32(o, 0x14)?;
        let mut tracks = Vec::new();
        for i in 0..n {
            let e = tab + 0x36 * i;
            let mut k9 = [KeyTable::default(); 9];
            for (j, k) in k9.iter_mut().enumerate() {
                *k = key_table(d, e + 6 * j)?;
            }
            tracks.push(k9);
        }
        return Ok(Some(Anim { name: name.into(), looping, len, kind: Kind::Bck { rot_scale, tracks, sc, ro, tr } }));
    }
    Ok(None)
}

impl Anim {
    pub fn time(&self, f: f32) -> f32 {
        if self.looping == 2 || self.looping == 0 {
            if self.len != 0 {
                f % self.len as f32
            } else {
                0.0
            }
        } else {
            f.min(self.len as f32)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hermite_hits_its_keys() {
        let kt = KeyTable { n: 2, i: 0, tan: 0 };
        let data = [0.0, 0.0, 0.0, 10.0, 5.0, 0.0];
        assert_eq!(sample_keys(&kt, &data, -1.0, 1.0), Some(0.0));
        assert_eq!(sample_keys(&kt, &data, 10.0, 1.0), Some(5.0));
        assert!((sample_keys(&kt, &data, 5.0, 1.0).unwrap() - 2.5).abs() < 1e-5);
    }
}
