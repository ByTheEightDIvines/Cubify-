use std::collections::HashMap;

use crate::bytes::{err, u16_at, u32_at, FormatError};
use crate::gxtex;

const ENTRY: usize = 0x14C;
const IND: usize = 0x138;

/// Size of one element in each MAT3 table, by table number (0 = not an element table).
const ELEM: [usize; 30] = [
    ENTRY, 2, 0, IND, 4, 4, 1, 8, 4, 0x34, 1, 4, 4, 0x64, 0x64, 2, 4, 8, 4, 1, 20, 4, 4, 0x2C, 8, 4, 4, 1, 1, 0x10,
];

/// Every index a material entry holds: (offset in the entry, how many, 1 or 2 bytes each, table).
const FIELDS: [(usize, usize, usize, usize); 26] = [
    (0x01, 1, 1, 4),
    (0x02, 1, 1, 6),
    (0x03, 1, 1, 10),
    (0x04, 1, 1, 19),
    (0x05, 1, 1, 27),
    (0x06, 1, 1, 26),
    (0x07, 1, 1, 28),
    (0x08, 2, 2, 5),
    (0x0C, 4, 2, 7),
    (0x14, 2, 2, 8),
    (0x18, 8, 2, 9),
    (0x28, 8, 2, 11),
    (0x38, 8, 2, 12),
    (0x48, 10, 2, 13),
    (0x5C, 20, 2, 14),
    (0x84, 8, 2, 15),
    (0x94, 4, 2, 18),
    (0xBC, 16, 2, 16),
    (0xDC, 4, 2, 17),
    (0xE4, 16, 2, 20),
    (0x104, 16, 2, 21),
    (0x124, 4, 2, 22),
    (0x144, 1, 2, 23),
    (0x146, 1, 2, 24),
    (0x148, 1, 2, 25),
    (0x14A, 1, 2, 29),
];

pub fn section_at(d: &[u8], tag: &[u8; 4]) -> Option<(usize, usize)> {
    let n = u32_at(d, 12).ok()? as usize;
    let mut o = 0x20;
    for _ in 0..n {
        let size = u32_at(d, o + 4).ok()? as usize;
        if d.get(o..o + 4)? == tag {
            return Some((o, size));
        }
        if size == 0 {
            return None;
        }
        o += size;
    }
    None
}

fn names(d: &[u8], o: usize) -> Result<Vec<String>, FormatError> {
    let n = u16_at(d, o)? as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let so = o + u16_at(d, o + 4 + 4 * i + 2)? as usize;
        let rest = d.get(so..).ok_or_else(|| FormatError("name past the end".into()))?;
        let z = rest.iter().position(|&c| c == 0).ok_or_else(|| FormatError("name has no end".into()))?;
        out.push(String::from_utf8_lossy(&rest[..z]).into_owned());
    }
    Ok(out)
}

use crate::bmdw::name_table;

fn wrap_section(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut s = Vec::with_capacity(body.len() + 40);
    s.extend_from_slice(tag);
    s.extend_from_slice(&[0; 4]);
    s.extend_from_slice(body);
    while s.len() % 32 != 0 {
        s.push(0);
    }
    let n = s.len() as u32;
    s[4..8].copy_from_slice(&n.to_be_bytes());
    s
}

/// The material section split into its tables (raw bytes), keeping the order they sit in the file.
#[derive(Debug, Clone)]
pub struct Mat3 {
    pub count: u16,
    pub tables: [Option<Vec<u8>>; 30],
    pub order: Vec<usize>,
    pub names: Vec<String>,
}

impl Mat3 {
    pub fn read(d: &[u8]) -> Result<Mat3, FormatError> {
        let (o, size) = section_at(d, b"MAT3").ok_or_else(|| FormatError("the model has no MAT3".into()))?;
        let m = &d[o..o + size];
        let count = u16_at(m, 8)?;
        let mut offs = [0usize; 30];
        for (k, x) in offs.iter_mut().enumerate() {
            *x = u32_at(m, 0x0C + 4 * k)? as usize;
        }
        let mut present: Vec<usize> = offs.iter().copied().filter(|&x| x != 0).collect();
        present.sort_unstable();
        present.dedup();
        let end = |x: usize| present.iter().copied().find(|&y| y > x).unwrap_or(size);
        let mut tables: [Option<Vec<u8>>; 30] = Default::default();
        for k in 0..30 {
            if offs[k] != 0 {
                tables[k] = Some(m.get(offs[k]..end(offs[k])).ok_or_else(|| FormatError("MAT3 table past the end".into()))?.to_vec());
            }
        }
        let mut order: Vec<usize> = (0..30).filter(|&k| offs[k] != 0).collect();
        order.sort_by_key(|&k| offs[k]);
        let names = names(m, offs[2])?;
        Ok(Mat3 { count, tables, order, names })
    }

    fn table(&self, k: usize) -> &[u8] {
        self.tables[k].as_deref().unwrap_or(&[])
    }

    pub fn entry_of(&self, material: usize) -> Result<usize, FormatError> {
        Ok(u16_at(self.table(1), 2 * material)? as usize)
    }

    pub fn entry(&self, e: usize) -> Result<&[u8], FormatError> {
        self.table(0).get(e * ENTRY..(e + 1) * ENTRY).ok_or_else(|| FormatError(format!("material entry {e} is missing")))
    }

    pub fn elem(&self, k: usize, i: usize) -> Option<&[u8]> {
        let s = ELEM[k];
        self.tables[k].as_ref()?.get(i * s..(i + 1) * s)
    }

    /// Index of an element equal to `v` in table k, adding it at the end when there isn't one.
    fn intern(&mut self, k: usize, v: &[u8]) -> usize {
        let s = ELEM[k];
        let t = self.tables[k].get_or_insert_with(Vec::new);
        let whole = t.len() / s;
        if let Some(i) = (0..whole).find(|&i| &t[i * s..(i + 1) * s] == v) {
            return i;
        }
        t.truncate(whole * s);
        t.extend_from_slice(v);
        if !self.order.contains(&k) {
            self.order.push(k);
        }
        whole
    }

    pub fn write(&self) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&self.count.to_be_bytes());
        body.extend_from_slice(&[0xFF, 0xFF]);
        body.extend_from_slice(&[0u8; 4 * 30]);
        let mut offs = [0u32; 30];
        for &k in &self.order {
            let Some(t) = &self.tables[k] else { continue };
            while (body.len() + 8) % 4 != 0 {
                body.push(0);
            }
            offs[k] = (body.len() + 8) as u32;
            if k == 2 {
                body.extend_from_slice(&name_table(&self.names));
            } else {
                body.extend_from_slice(t);
            }
        }
        for (k, v) in offs.iter().enumerate() {
            body[4 + 4 * k..8 + 4 * k].copy_from_slice(&v.to_be_bytes());
        }
        wrap_section(b"MAT3", &body)
    }
}

/// One texture of TEX1: its 32-byte header, its pixels (empty = shared from the stage, the game binds it by name) and palette.
#[derive(Debug, Clone, PartialEq)]
pub struct TexBlob {
    pub name: String,
    pub header: [u8; 32],
    pub data: Vec<u8>,
    pub palette: Vec<u8>,
}

impl TexBlob {
    pub fn shared(&self) -> bool {
        self.data.is_empty()
    }
    fn same(&self, o: &TexBlob) -> bool {
        let mut a = self.header;
        let mut b = o.header;
        for h in [&mut a, &mut b] {
            h[0x0C..0x10].fill(0);
            h[0x1C..0x20].fill(0);
        }
        self.name == o.name && a == b && self.data == o.data && self.palette == o.palette
    }
}

pub fn read_textures(d: &[u8]) -> Result<Vec<TexBlob>, FormatError> {
    let Some((o, size)) = section_at(d, b"TEX1") else { return Ok(Vec::new()) };
    let n = u16_at(d, o + 8)? as usize;
    let ho = o + u32_at(d, o + 12)? as usize;
    let nm = names(d, o + u32_at(d, o + 16)? as usize)?;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let h = ho + 32 * i;
        let mut header = [0u8; 32];
        header.copy_from_slice(d.get(h..h + 32).ok_or_else(|| FormatError("TEX1 header cut short".into()))?);
        let t = gxtex::read_header(d, h, h)?;
        let doff = u32_at(d, h + 0x1C)?;
        let data = if doff == 0 {
            Vec::new()
        } else {
            let (mut w, mut hh) = (t.width as u32, t.height as u32);
            let mut len = 0;
            for _ in 0..t.mip_count.max(1) {
                len += gxtex::data_size(t.format, w, hh).ok_or_else(|| FormatError(format!("texture {i}: unknown format {}", t.format)))?;
                w = (w / 2).max(1);
                hh = (hh / 2).max(1);
            }
            let end = (t.data_offset + len).min(o + size);
            d.get(t.data_offset..end).ok_or_else(|| FormatError(format!("texture {i} data past the end")))?.to_vec()
        };
        let palette = if t.palette_count > 0 && u32_at(d, h + 0x0C)? != 0 {
            d.get(t.palette_offset..t.palette_offset + 2 * t.palette_count as usize).ok_or_else(|| FormatError("palette cut short".into()))?.to_vec()
        } else {
            Vec::new()
        };
        out.push(TexBlob { name: nm.get(i).cloned().unwrap_or_default(), header, data, palette });
    }
    Ok(out)
}

pub fn write_textures(t: &[TexBlob]) -> Vec<u8> {
    let n = t.len();
    let mut s = Vec::new();
    s.extend_from_slice(b"TEX1");
    s.extend_from_slice(&[0; 4]);
    s.extend_from_slice(&(n as u16).to_be_bytes());
    s.extend_from_slice(&[0xFF, 0xFF]);
    s.extend_from_slice(&0x20u32.to_be_bytes());
    s.extend_from_slice(&[0; 4]);
    while s.len() < 0x20 {
        s.push(0);
    }
    let h0 = s.len();
    for b in t {
        s.extend_from_slice(&b.header);
    }
    let mut placed: HashMap<Vec<u8>, usize> = HashMap::new();
    let mut put = |s: &mut Vec<u8>, blob: &[u8]| -> usize {
        if let Some(&a) = placed.get(blob) {
            return a;
        }
        while s.len() % 32 != 0 {
            s.push(0);
        }
        let a = s.len();
        s.extend_from_slice(blob);
        placed.insert(blob.to_vec(), a);
        a
    };
    for (i, b) in t.iter().enumerate() {
        let h = h0 + 32 * i;
        let d = if b.shared() { 0 } else { (put(&mut s, &b.data) - h) as u32 };
        s[h + 0x1C..h + 0x20].copy_from_slice(&d.to_be_bytes());
        let p = if b.palette.is_empty() { 0 } else { (put(&mut s, &b.palette) - h) as u32 };
        s[h + 0x0C..h + 0x10].copy_from_slice(&p.to_be_bytes());
    }
    while s.len() % 4 != 0 {
        s.push(0);
    }
    let nt = s.len() as u32;
    let names: Vec<String> = t.iter().map(|b| b.name.clone()).collect();
    s.extend_from_slice(&name_table(&names));
    while s.len() % 32 != 0 {
        s.push(0);
    }
    let sl = s.len() as u32;
    s[4..8].copy_from_slice(&sl.to_be_bytes());
    s[16..20].copy_from_slice(&nt.to_be_bytes());
    s
}

/// Swap whole sections of a model (same order), fixing the file size.
pub fn replace_sections(d: &[u8], new: &[(&[u8; 4], Vec<u8>)]) -> Result<Vec<u8>, FormatError> {
    let n = u32_at(d, 12)? as usize;
    let mut out = d.get(..0x20).ok_or_else(|| FormatError("the file is too short".into()))?.to_vec();
    let mut o = 0x20;
    for _ in 0..n {
        let size = u32_at(d, o + 4)? as usize;
        let tag = d.get(o..o + 4).ok_or_else(|| FormatError("section past the end".into()))?;
        match new.iter().find(|(t, _)| t.as_slice() == tag) {
            Some((_, b)) => out.extend_from_slice(b),
            None => out.extend_from_slice(d.get(o..o + size).ok_or_else(|| FormatError("section past the end".into()))?),
        }
        o += size;
    }
    let total = out.len() as u32;
    out[8..12].copy_from_slice(&total.to_be_bytes());
    Ok(out)
}

pub fn material_names(d: &[u8]) -> Result<Vec<String>, FormatError> {
    Ok(Mat3::read(d)?.names)
}

/// Copies donor material `mi`'s entry (every setting it points at, and its textures) into `t` as a new entry.
fn import_entry(t: &mut Mat3, dm: &Mat3, mi: usize, texs: &mut Vec<TexBlob>, dtex: &[TexBlob]) -> Result<usize, FormatError> {
    let de = dm.entry_of(mi)?;
    let src = dm.entry(de)?.to_vec();
    let mut e = src.clone();
    for &(at, cnt, wid, k) in &FIELDS {
        for j in 0..cnt {
            let p = at + wid * j;
            let ix = if wid == 1 { src[p] as usize } else { u16::from_be_bytes([src[p], src[p + 1]]) as usize };
            if wid == 2 && ix == 0xFFFF {
                continue;
            }
            let Some(v) = dm.elem(k, ix) else {
                if wid == 2 {
                    e[p..p + 2].copy_from_slice(&0xFFFFu16.to_be_bytes());
                }
                continue;
            };
            let mut v = v.to_vec();
            if k == 15 {
                let tn = u16::from_be_bytes([v[0], v[1]]) as usize;
                let blob = dtex.get(tn).ok_or_else(|| FormatError(format!("{} uses texture {tn}, which the donor doesn't have", dm.names.get(mi).cloned().unwrap_or_default())))?;
                let at = match texs.iter().position(|b| b.same(blob)) {
                    Some(i) => i,
                    None => {
                        texs.push(blob.clone());
                        texs.len() - 1
                    }
                };
                v = (at as u16).to_be_bytes().to_vec();
            }
            let ni = t.intern(k, &v);
            if wid == 1 {
                if ni > 0xFF {
                    return err("a material table grew past 255 entries");
                }
                e[p] = ni as u8;
            } else {
                e[p..p + 2].copy_from_slice(&(ni as u16).to_be_bytes());
            }
        }
    }
    let entries = t.tables[0].get_or_insert_with(Vec::new);
    entries.truncate(entries.len() / ENTRY * ENTRY);
    let new_entry = entries.len() / ENTRY;
    entries.extend_from_slice(&e);
    Ok(new_entry)
}

/// Copies material `name` from `donor` into `target`, exactly as Nintendo set it up (every TEV stage, colour, blend and
/// texture setting), with the textures it uses. Textures the stage shares (no pixels in the room) stay shared.
/// Returns the new model and the new material's number. When the target already has a material with `new_name`,
/// nothing is copied and that material's number comes back.
pub fn add_material(target: &[u8], donor: &[u8], name: &str, new_name: &str) -> Result<(Vec<u8>, usize, bool), FormatError> {
    let mut t = Mat3::read(target)?;
    if let Some(i) = t.names.iter().position(|n| n == new_name) {
        return Ok((target.to_vec(), i, false));
    }
    let dm = Mat3::read(donor)?;
    let mi = dm.names.iter().position(|n| n == name).ok_or_else(|| FormatError(format!("the donor has no material {name} (it has {})", dm.names.join(", "))))?;
    let mut texs = read_textures(target)?;
    let dtex = read_textures(donor)?;
    let new_entry = import_entry(&mut t, &dm, mi, &mut texs, &dtex)?;
    let remap = t.tables[1].get_or_insert_with(Vec::new);
    remap.truncate(2 * t.count as usize);
    remap.extend_from_slice(&(new_entry as u16).to_be_bytes());
    if let Some(ind) = t.tables[3].as_mut() {
        let have = t.count as usize;
        if ind.len() >= have * IND {
            ind.truncate(have * IND);
            let from = dm.tables[3].as_ref().and_then(|x| x.get(mi * IND..(mi + 1) * IND));
            match from {
                Some(x) => ind.extend_from_slice(x),
                None => {
                    let mut off = ind.get(..IND).map(|x| x.to_vec()).unwrap_or(vec![0; IND]);
                    off[0] = 0;
                    off[1] = 0;
                    ind.extend_from_slice(&off);
                }
            }
        }
    }
    let index = t.count as usize;
    t.count += 1;
    t.names.push(new_name.to_string());
    let out = replace_sections(target, &[(b"MAT3", t.write()), (b"TEX1", write_textures(&texs))])?;
    Ok((out, index, true))
}

/// SuperBMD's materials file in strict order, with the vanilla model as the file: output material `i` is vanilla
/// material `map[i]` exactly as Nintendo made it (its settings and textures), or, when `map[i]` is None, the built
/// model's own material `i` (from Blender). Textures are the vanilla ones (renamed by `tex_names`) plus the ones the
/// Blender materials use.
pub fn superbmd_materials(built: &[u8], vanilla: &[u8], map: &[Option<usize>], tex_names: &[String]) -> Result<Vec<u8>, FormatError> {
    let v = Mat3::read(vanilla)?;
    let d = Mat3::read(built)?;
    if d.count as usize != map.len() {
        return err(format!("the model has {} materials and {} were matched", d.count, map.len()));
    }
    let mut t = v.clone();
    let mut texs = read_textures(vanilla)?;
    for (k, n) in tex_names.iter().enumerate() {
        if let Some(x) = texs.get_mut(k) {
            x.name = n.clone();
        }
    }
    let dtex = read_textures(built)?;
    let vind = v.tables[3].clone().filter(|x| x.len() >= v.count as usize * IND);
    let dind = d.tables[3].clone().filter(|x| x.len() >= d.count as usize * IND);
    let (mut remap, mut names, mut ind) = (Vec::new(), Vec::new(), Vec::new());
    for (i, m) in map.iter().enumerate() {
        match *m {
            Some(k) => {
                let k = k.min(v.count as usize - 1);
                remap.extend_from_slice(&(v.entry_of(k)? as u16).to_be_bytes());
                names.push(v.names[k].clone());
                if let Some(x) = &vind {
                    ind.extend_from_slice(&x[k * IND..(k + 1) * IND]);
                }
            }
            None => {
                let e = import_entry(&mut t, &d, i, &mut texs, &dtex)?;
                remap.extend_from_slice(&(e as u16).to_be_bytes());
                names.push(d.names[i].clone());
                if let Some(x) = &vind {
                    match &dind {
                        Some(y) => ind.extend_from_slice(&y[i * IND..(i + 1) * IND]),
                        None => {
                            let mut off = x[..IND].to_vec();
                            off[0] = 0;
                            off[1] = 0;
                            ind.extend_from_slice(&off);
                        }
                    }
                }
            }
        }
    }
    t.count = map.len() as u16;
    t.tables[1] = Some(remap);
    t.names = names;
    if vind.is_some() {
        t.tables[3] = Some(ind);
    }
    replace_sections(built, &[(b"MAT3", t.write()), (b"TEX1", write_textures(&texs))])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bmd;

    fn load(p: &str) -> Option<Vec<u8>> {
        let raw = std::fs::read(p).ok()?;
        crate::yaz0::decompress_if_needed(&raw).ok()
    }

    #[test]
    fn mat3_and_tex1_round_trip() {
        let Ok(list) = std::env::var("CUBIFY_TEST_BMDS") else { return };
        for p in list.split(',') {
            let Some(d) = load(p) else { continue };
            let m = Mat3::read(&d).unwrap();
            let t = read_textures(&d).unwrap();
            let out = replace_sections(&d, &[(b"MAT3", m.write()), (b"TEX1", write_textures(&t))]).unwrap();
            let a = bmd::read(&d, p).unwrap();
            let b = bmd::read(&out, p).unwrap();
            assert_eq!(a.materials.len(), b.materials.len());
            for (x, y) in a.materials.iter().zip(&b.materials) {
                assert_eq!(format!("{x:?}"), format!("{y:?}"), "{p}: material {} changed", x.name);
            }
            let t2 = read_textures(&out).unwrap();
            assert_eq!(t2.len(), t.len());
            for (x, y) in t.iter().zip(&t2) {
                assert!(x.same(y), "{p}: texture {} changed", x.name);
            }
        }
    }

    #[test]
    fn copied_material_reads_the_same() {
        let (Ok(tg), Ok(dn), Ok(name)) = (std::env::var("CUBIFY_TEST_TARGET"), std::env::var("CUBIFY_TEST_DONOR"), std::env::var("CUBIFY_TEST_MAT")) else { return };
        let (t, d) = (load(&tg).unwrap(), load(&dn).unwrap());
        let (out, idx, added) = add_material(&t, &d, &name, &name).unwrap();
        assert!(added);
        let a = bmd::read(&d, &dn).unwrap();
        let b = bmd::read(&out, &tg).unwrap();
        let ma = a.materials.iter().find(|m| m.name == name).unwrap();
        let mb = &b.materials[idx];
        let strip = |m: &bmd::Material| {
            let mut m = m.clone();
            m.index = 0;
            m.tex_no = [None; 8];
            format!("{m:?}")
        };
        assert_eq!(strip(ma), strip(mb));
        for k in 0..8 {
            assert_eq!(ma.tex_no[k].is_some(), mb.tex_no[k].is_some());
            if let (Some(x), Some(y)) = (ma.tex_no[k], mb.tex_no[k]) {
                assert_eq!(a.texture_names[x as usize], b.texture_names[y as usize]);
            }
        }
        let old = bmd::read(&t, &tg).unwrap();
        for (x, y) in old.materials.iter().zip(&b.materials) {
            assert_eq!(format!("{x:?}"), format!("{y:?}"), "the target's own material {} changed", x.name);
        }
    }
}
