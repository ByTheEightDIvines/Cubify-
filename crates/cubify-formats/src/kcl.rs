use crate::bytes::{err, FormatError};

pub const PRISM_LIMIT: usize = 16384;

#[derive(Debug, Clone, Default)]
pub struct Kcl {
    pub tris: Vec<[[f32; 3]; 3]>,
    pub attr: Vec<u16>,
    pub normals: Vec<[f32; 3]>,
    pub prisms: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Code(pub [u32; 5]);

fn bits(v: u32, at: u32, n: u32) -> u32 {
    (v >> at) & ((1 << n) - 1)
}

impl Code {
    pub fn exit(&self) -> u32 {
        bits(self.0[0], 0, 6)
    }
    pub fn poly_col(&self) -> u32 {
        bits(self.0[0], 6, 8)
    }
    pub fn cam_through(&self) -> bool {
        bits(self.0[0], 15, 1) != 0
    }
    pub fn link_through(&self) -> bool {
        bits(self.0[0], 16, 1) != 0
    }
    pub fn horse_no_entry(&self) -> bool {
        bits(self.0[0], 21, 1) != 0
    }
    pub fn special(&self) -> u32 {
        bits(self.0[0], 24, 4)
    }
    pub fn wall(&self) -> u32 {
        bits(self.0[1], 8, 4)
    }
    pub fn att0(&self) -> u32 {
        bits(self.0[1], 12, 4)
    }
    pub fn att1(&self) -> u32 {
        bits(self.0[1], 16, 3)
    }
    pub fn ground(&self) -> u32 {
        bits(self.0[1], 19, 5)
    }
    pub fn water(&self) -> bool {
        bits(self.0[4], 8, 1) != 0
    }
    pub fn sound(&self) -> u32 {
        bits(self.0[4], 11, 8)
    }
    pub fn room(&self) -> u32 {
        bits(self.0[4], 20, 8)
    }
}

fn u16_at(d: &[u8], o: usize) -> Result<u16, FormatError> {
    d.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]])).ok_or_else(|| FormatError("collision file ends early".into()))
}

fn u32_at(d: &[u8], o: usize) -> Result<u32, FormatError> {
    d.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| FormatError("collision file ends early".into()))
}

fn f32_at(d: &[u8], o: usize) -> Result<f32, FormatError> {
    u32_at(d, o).map(f32::from_bits)
}

fn v3(d: &[u8], base: usize, i: usize) -> Result<[f32; 3], FormatError> {
    let o = base + i * 12;
    Ok([f32_at(d, o)?, f32_at(d, o + 4)?, f32_at(d, o + 8)?])
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn read_kcl(d: &[u8]) -> Result<Kcl, FormatError> {
    if d.len() < 0x3C {
        return err("too short for a .kcl");
    }
    let (po, no, pr, oc) = (u32_at(d, 0)? as usize, u32_at(d, 4)? as usize, u32_at(d, 8)? as usize, u32_at(d, 12)? as usize);
    if pr >= d.len() || po >= d.len() || no >= d.len() {
        return err("the .kcl's section offsets point past its end");
    }
    let end = if oc > pr && oc <= d.len() { oc } else { d.len() };
    let n = ((end - pr) / 16).saturating_sub(1);
    let mut k = Kcl { prisms: n, ..Default::default() };
    for i in 1..=n {
        let o = pr + i * 16;
        let h = f32_at(d, o)?;
        let a = v3(d, po, u16_at(d, o + 4)? as usize)?;
        let fnn = v3(d, no, u16_at(d, o + 6)? as usize)?;
        let na = v3(d, no, u16_at(d, o + 8)? as usize)?;
        let nb = v3(d, no, u16_at(d, o + 10)? as usize)?;
        let nc = v3(d, no, u16_at(d, o + 12)? as usize)?;
        let attr = u16_at(d, o + 14)?;
        let (ca, cb) = (cross(na, fnn), cross(nb, fnn));
        let (da, db) = (dot(ca, nc), dot(cb, nc));
        if da == 0.0 || db == 0.0 {
            continue;
        }
        let b = [a[0] + cb[0] * (h / db), a[1] + cb[1] * (h / db), a[2] + cb[2] * (h / db)];
        let c = [a[0] + ca[0] * (h / da), a[1] + ca[1] * (h / da), a[2] + ca[2] * (h / da)];
        if b.iter().chain(c.iter()).any(|x| !x.is_finite()) {
            continue;
        }
        k.tris.push([a, b, c]);
        k.attr.push(attr);
        k.normals.push(fnn);
    }
    Ok(k)
}

pub fn read_plc(d: &[u8]) -> Result<Vec<Code>, FormatError> {
    if d.len() < 8 || &d[0..4] != b"SPLC" {
        return err("not a .plc (no SPLC header)");
    }
    let size = u16_at(d, 4)? as usize;
    let n = u16_at(d, 6)? as usize;
    if size < 20 {
        return err("the .plc's entries are smaller than 20 bytes");
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let o = 8 + i * size;
        out.push(Code([u32_at(d, o)?, u32_at(d, o + 4)?, u32_at(d, o + 8)?, u32_at(d, o + 12)?, u32_at(d, o + 16)?]));
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Floor,
    Wall,
    Roof,
}

pub fn kind(n: [f32; 3]) -> Kind {
    if n[1] >= 0.5 {
        Kind::Floor
    } else if n[1] <= -0.8 {
        Kind::Roof
    } else {
        Kind::Wall
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(v: &mut Vec<u8>, x: &[f32]) {
        for f in x {
            v.extend_from_slice(&f.to_be_bytes());
        }
    }

    fn one_prism(attr: u16) -> Vec<u8> {
        let a = [0.0f32, 0.0, 0.0];
        let fnn = [0.0f32, 1.0, 0.0];
        let ea = [0.0f32, 0.0, 1.0];
        let eb = [-0.70710677f32, 0.0, -0.70710677];
        let ec = [1.0f32, 0.0, 0.0];
        let mut d = vec![0u8; 0x3C];
        let po = d.len();
        put(&mut d, &a);
        let no = d.len();
        for n in [fnn, ea, eb, ec] {
            put(&mut d, &n);
        }
        let pr = d.len();
        d.extend_from_slice(&[0u8; 16]);
        put(&mut d, &[100.0]);
        for x in [0u16, 0, 1, 2, 3, attr] {
            d.extend_from_slice(&x.to_be_bytes());
        }
        let oc = d.len();
        d.extend_from_slice(&[0u8; 8]);
        for (i, o) in [po, no, pr, oc].iter().enumerate() {
            d[i * 4..i * 4 + 4].copy_from_slice(&(*o as u32).to_be_bytes());
        }
        d
    }

    #[test]
    fn reads_a_prism_and_its_codes() {
        let k = read_kcl(&one_prism(1)).unwrap();
        assert_eq!(k.prisms, 1);
        assert_eq!(k.tris.len(), 1);
        assert_eq!(k.attr, vec![1]);
        assert_eq!(kind(k.normals[0]), Kind::Floor);
        assert_eq!(kind([0.0, -1.0, 0.0]), Kind::Roof);
        assert_eq!(kind([1.0, 0.0, 0.0]), Kind::Wall);
        let mut p = b"SPLC".to_vec();
        p.extend_from_slice(&20u16.to_be_bytes());
        p.extend_from_slice(&2u16.to_be_bytes());
        p.extend_from_slice(&[0u8; 20]);
        let c1: u32 = (2 << 8) | (6 << 12) | (8 << 19);
        for w in [1u32 << 16, c1, 0, 0, (1 << 8) | (6 << 20)] {
            p.extend_from_slice(&w.to_be_bytes());
        }
        let codes = read_plc(&p).unwrap();
        assert_eq!(codes.len(), 2);
        let c = codes[1];
        assert!(c.link_through() && c.water());
        assert_eq!((c.wall(), c.att0(), c.ground(), c.room()), (2, 6, 8, 6));
        assert_eq!(codes[0], Code::default());
    }
}
