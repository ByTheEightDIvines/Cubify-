use std::collections::HashMap;

use crate::bmd::Bmd;
use crate::bytes::{u16_at, u32_at, FormatError};
use crate::gxtex::{self, TexHeader};

#[derive(Debug, Clone)]
pub struct NewTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub format: Option<u8>,
}

pub const FORMATS: [(u8, &str); 8] = [
    (0, "I4 (grey, 4 bit)"),
    (1, "I8 (grey)"),
    (2, "IA4 (grey + alpha, 4 bit)"),
    (3, "IA8 (grey + alpha)"),
    (4, "RGB565 (colour, no alpha)"),
    (5, "RGB5A3 (colour + some alpha)"),
    (6, "RGBA8 (full colour + alpha)"),
    (14, "CMPR (compressed, small)"),
];

fn block(fmt: u8) -> (u32, u32) {
    match fmt {
        0 | 14 => (8, 8),
        1 | 2 => (8, 4),
        _ => (4, 4),
    }
}

fn px(rgba: &[u8], w: u32, h: u32, x: u32, y: u32) -> [u8; 4] {
    let (x, y) = (x.min(w - 1), y.min(h - 1));
    let i = ((y * w + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

fn grey(p: [u8; 4]) -> u8 {
    ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29 + 128) >> 8) as u8
}

fn q(v: u8, bits: u32) -> u16 {
    let m = (1u32 << bits) - 1;
    ((v as u32 * m + 127) / 255) as u16
}

fn to565(p: [u8; 4]) -> u16 {
    q(p[0], 5) << 11 | q(p[1], 6) << 5 | q(p[2], 5)
}

fn to5a3(p: [u8; 4]) -> u16 {
    if p[3] >= 0xF8 {
        0x8000 | q(p[0], 5) << 10 | q(p[1], 5) << 5 | q(p[2], 5)
    } else {
        q(p[3], 3) << 12 | q(p[0], 4) << 8 | q(p[1], 4) << 4 | q(p[2], 4)
    }
}

fn from565(v: u16) -> [i32; 3] {
    let (r, g, b) = (((v >> 11) & 31) as i32, ((v >> 5) & 63) as i32, (v & 31) as i32);
    [(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)]
}

fn cmpr_block(c: &[[u8; 4]; 16]) -> [u8; 8] {
    let clear = c.iter().any(|p| p[3] < 128);
    let solid: Vec<[i32; 3]> = c.iter().filter(|p| p[3] >= 128).map(|p| [p[0] as i32, p[1] as i32, p[2] as i32]).collect();
    if solid.is_empty() {
        return [0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
    }
    let mean = solid.iter().fold([0i64; 3], |a, p| [a[0] + p[0] as i64, a[1] + p[1] as i64, a[2] + p[2] as i64]).map(|x| (x / solid.len() as i64) as i32);
    let mut far = (0usize, -1i64);
    for (i, p) in solid.iter().enumerate() {
        let d: i64 = (0..3).map(|k| ((p[k] - mean[k]) as i64).pow(2)).sum();
        if d > far.1 {
            far = (i, d);
        }
    }
    let a = solid[far.0];
    let mut far2 = (far.0, -1i64);
    for (i, p) in solid.iter().enumerate() {
        let d: i64 = (0..3).map(|k| ((p[k] - a[k]) as i64).pow(2)).sum();
        if d > far2.1 {
            far2 = (i, d);
        }
    }
    let b = solid[far2.0];
    let pa = [a[0] as u8, a[1] as u8, a[2] as u8, 255];
    let pb = [b[0] as u8, b[1] as u8, b[2] as u8, 255];
    let (mut c0, mut c1) = (to565(pa), to565(pb));
    if clear {
        if c0 > c1 {
            std::mem::swap(&mut c0, &mut c1);
        }
    } else if c0 < c1 {
        std::mem::swap(&mut c0, &mut c1);
    }
    let (p0, p1) = (from565(c0), from565(c1));
    let pal: Vec<Option<[i32; 3]>> = if !clear && c0 > c1 {
        vec![Some(p0), Some(p1), Some([(2 * p0[0] + p1[0]) / 3, (2 * p0[1] + p1[1]) / 3, (2 * p0[2] + p1[2]) / 3]), Some([(p0[0] + 2 * p1[0]) / 3, (p0[1] + 2 * p1[1]) / 3, (p0[2] + 2 * p1[2]) / 3])]
    } else {
        vec![Some(p0), Some(p1), Some([(p0[0] + p1[0]) / 2, (p0[1] + p1[1]) / 2, (p0[2] + p1[2]) / 2]), None]
    };
    let mut word = 0u32;
    for (k, p) in c.iter().enumerate() {
        let idx = if p[3] < 128 && pal[3].is_none() {
            3
        } else {
            let col = [p[0] as i32, p[1] as i32, p[2] as i32];
            let mut best = (0usize, i64::MAX);
            for (i, e) in pal.iter().enumerate() {
                if let Some(e) = e {
                    let d: i64 = (0..3).map(|j| ((col[j] - e[j]) as i64).pow(2)).sum();
                    if d < best.1 {
                        best = (i, d);
                    }
                }
            }
            best.0
        };
        word |= (idx as u32) << (30 - 2 * k as u32);
    }
    let mut o = [0u8; 8];
    o[..2].copy_from_slice(&c0.to_be_bytes());
    o[2..4].copy_from_slice(&c1.to_be_bytes());
    o[4..].copy_from_slice(&word.to_be_bytes());
    o
}

pub fn encode(fmt: u8, w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, FormatError> {
    if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
        return Err(FormatError(format!("bad picture {w}x{h}")));
    }
    let p = |x: u32, y: u32| px(rgba, w, h, x, y);
    let (bw, bh) = block(fmt);
    let mut out = Vec::new();
    if fmt == 14 {
        for ty in (0..h).step_by(8) {
            for tx in (0..w).step_by(8) {
                for sb in 0..4u32 {
                    let (sx, sy) = (tx + (sb & 1) * 4, ty + (sb >> 1) * 4);
                    let mut c = [[0u8; 4]; 16];
                    for k in 0..16u32 {
                        c[k as usize] = p(sx + (k & 3), sy + (k >> 2));
                    }
                    out.extend_from_slice(&cmpr_block(&c));
                }
            }
        }
        return Ok(out);
    }
    for by in (0..h).step_by(bh as usize) {
        for bx in (0..w).step_by(bw as usize) {
            if fmt == 6 {
                let mut gb = Vec::with_capacity(32);
                for k in 0..16u32 {
                    let c = p(bx + (k & 3), by + (k >> 2));
                    out.push(c[3]);
                    out.push(c[0]);
                    gb.push(c[1]);
                    gb.push(c[2]);
                }
                out.extend_from_slice(&gb);
                continue;
            }
            let mut nib_hi: Option<u8> = None;
            for yy in 0..bh {
                for xx in 0..bw {
                    let c = p(bx + xx, by + yy);
                    match fmt {
                        0 => {
                            let v = q(grey(c), 4) as u8;
                            match nib_hi.take() {
                                None => nib_hi = Some(v),
                                Some(hi) => out.push(hi << 4 | v),
                            }
                        }
                        1 => out.push(grey(c)),
                        2 => out.push((q(c[3], 4) as u8) << 4 | q(grey(c), 4) as u8),
                        3 => {
                            out.push(c[3]);
                            out.push(grey(c));
                        }
                        4 => out.extend_from_slice(&to565(c).to_be_bytes()),
                        5 => out.extend_from_slice(&to5a3(c).to_be_bytes()),
                        _ => return Err(FormatError(format!("can't write texture format {fmt}"))),
                    }
                }
            }
        }
    }
    Ok(out)
}

pub fn half(w: u32, h: u32, rgba: &[u8]) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    for y in 0..nh {
        for x in 0..nw {
            let mut s = [0u32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let c = px(rgba, w, h, (x * 2 + dx).min(w - 1), (y * 2 + dy).min(h - 1));
                let a = c[3] as u32;
                for k in 0..3 {
                    s[k] += c[k] as u32 * a;
                }
                s[3] += a;
            }
            let i = ((y * nw + x) * 4) as usize;
            for k in 0..3 {
                out[i + k] = if s[3] == 0 { 0 } else { ((s[k] + s[3] / 2) / s[3]) as u8 };
            }
            out[i + 3] = ((s[3] + 2) / 4) as u8;
        }
    }
    (nw, nh, out)
}

pub fn target_format(original: &TexHeader, t: &NewTexture) -> u8 {
    match t.format {
        Some(f) => f,
        None if matches!(original.format, 8 | 9 | 10) => 5,
        None => original.format,
    }
}

pub fn encode_levels(fmt: u8, t: &NewTexture, levels: u32) -> Result<(Vec<u8>, u32), FormatError> {
    let mut data = encode(fmt, t.width, t.height, &t.rgba)?;
    let (mut w, mut h, mut img) = (t.width, t.height, t.rgba.clone());
    let mut n = 1;
    while n < levels.max(1) && (w > 1 || h > 1) {
        let (nw, nh, ni) = half(w, h, &img);
        data.extend_from_slice(&encode(fmt, nw, nh, &ni)?);
        (w, h, img) = (nw, nh, ni);
        n += 1;
    }
    Ok((data, n))
}

fn put_u16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_be_bytes());
}
fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

pub fn replace_textures(d: &[u8], bmd: &Bmd, new: &HashMap<usize, NewTexture>) -> Result<Vec<u8>, FormatError> {
    let o = bmd.section(b"TEX1").ok_or_else(|| FormatError("the model has no textures".into()))?;
    let sec_len = u32_at(d, o + 4)? as usize;
    let n = u16_at(d, o + 8)? as usize;
    let ho = o + u32_at(d, o + 12)? as usize;
    let names_at = o + u32_at(d, o + 16)? as usize;
    let names_end = {
        let cnt = u16_at(d, names_at)? as usize;
        let mut end = names_at + 4 + 4 * cnt;
        for k in 0..cnt {
            let so = names_at + u16_at(d, names_at + 4 + 4 * k + 2)? as usize;
            let z = d.get(so..).and_then(|r| r.iter().position(|&c| c == 0)).ok_or_else(|| FormatError("TEX1 name cut short".into()))?;
            end = end.max(so + z + 1);
        }
        end
    };
    let names = d.get(names_at..names_end).ok_or_else(|| FormatError("TEX1 name table is cut short".into()))?.to_vec();

    let mut s = Vec::with_capacity(sec_len + 1024);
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
    for i in 0..n {
        s.extend_from_slice(d.get(ho + 32 * i..ho + 32 * i + 32).ok_or_else(|| FormatError("TEX1 header cut short".into()))?);
    }
    let mut copied: HashMap<Vec<u8>, usize> = HashMap::new();
    let align = |s: &mut Vec<u8>| {
        while s.len() % 32 != 0 {
            s.push(0);
        }
    };
    for i in 0..n {
        let hdr = &bmd.textures[i];
        let h = h0 + 32 * i;
        if let Some(t) = new.get(&i) {
            let fmt = target_format(hdr, t);
            let want = if hdr.mip_count > 1 { hdr.mip_count as u32 } else { 1 };
            let (data, levels) = encode_levels(fmt, t, want)?;
            align(&mut s);
            let at = s.len();
            s.extend_from_slice(&data);
            s[h] = fmt;
            s[h + 1] = if t.rgba.chunks(4).any(|p| p[3] < 255) && matches!(fmt, 2 | 3 | 5 | 6 | 14) { 1 } else { 0 };
            put_u16(&mut s, h + 2, t.width as u16);
            put_u16(&mut s, h + 4, t.height as u16);
            s[h + 8] = 0;
            s[h + 9] = 0;
            put_u16(&mut s, h + 10, 0);
            put_u32(&mut s, h + 12, 0);
            s[h + 0x10] = (levels > 1) as u8;
            if levels <= 1 {
                s[h + 0x14] = s[h + 0x14].min(1);
                s[h + 0x17] = 0;
            } else {
                s[h + 0x17] = ((levels - 1) * 8) as u8;
            }
            s[h + 0x18] = levels as u8;
            put_u32(&mut s, h + 0x1C, (at - h) as u32);
        } else {
            let mut lv = Vec::new();
            let (mut w, mut hh) = (hdr.width as u32, hdr.height as u32);
            let mut size = 0;
            for _ in 0..hdr.mip_count.max(1) {
                size += gxtex::data_size(hdr.format, w, hh).unwrap_or(0);
                w = (w / 2).max(1);
                hh = (hh / 2).max(1);
            }
            let size = size.min(d.len().saturating_sub(hdr.data_offset));
            lv.push((hdr.data_offset, size));
            let block = d[hdr.data_offset..hdr.data_offset + size].to_vec();
            let new_at = match copied.get(&block) {
                Some(&a) => a,
                None => {
                    align(&mut s);
                    let a = s.len();
                    s.extend_from_slice(&block);
                    copied.insert(block, a);
                    a
                }
            };
            put_u32(&mut s, h + 0x1C, (new_at - h) as u32);
            if hdr.palette_count > 0 {
                let psize = hdr.palette_count as usize * 2;
                let pal = d.get(hdr.palette_offset..hdr.palette_offset + psize).ok_or_else(|| FormatError("palette cut short".into()))?.to_vec();
                let pa = match copied.get(&pal) {
                    Some(&a) => a,
                    None => {
                        align(&mut s);
                        let a = s.len();
                        s.extend_from_slice(&pal);
                        copied.insert(pal, a);
                        a
                    }
                };
                put_u32(&mut s, h + 12, (pa - h) as u32);
            }
        }
    }
    while s.len() % 4 != 0 {
        s.push(0);
    }
    let nt = s.len();
    s.extend_from_slice(&names);
    while s.len() % 32 != 0 {
        s.push(0);
    }
    let sl = s.len() as u32;
    put_u32(&mut s, 4, sl);
    put_u32(&mut s, 16, nt as u32);

    let mut out = Vec::with_capacity(d.len() + s.len());
    out.extend_from_slice(&d[..o]);
    out.extend_from_slice(&s);
    out.extend_from_slice(&d[o + sec_len..]);
    let total = out.len() as u32;
    put_u32(&mut out, 8, total);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: u32, h: u32) -> Vec<u8> {
        let mut v = Vec::new();
        for y in 0..h {
            for x in 0..w {
                v.extend_from_slice(&[(x * 255 / w.max(2).saturating_sub(1).max(1)) as u8, (y * 255 / h.max(2).saturating_sub(1).max(1)) as u8, ((x + y) * 7 % 256) as u8, if x < w / 4 { 0 } else { 255 }]);
            }
        }
        v
    }

    fn err_of(a: &[u8], b: &[u8], alpha: bool) -> f64 {
        let mut s = 0.0;
        let mut n = 0.0;
        for (p, q) in a.chunks(4).zip(b.chunks(4)) {
            let k = if alpha { 4 } else { 3 };
            for i in 0..k {
                s += (p[i] as f64 - q[i] as f64).powi(2);
                n += 1.0;
            }
        }
        (s / n).sqrt()
    }

    #[test]
    fn every_format_round_trips() {
        let (w, h) = (24, 20);
        let img = picture(w, h);
        for (fmt, name) in FORMATS {
            let data = encode(fmt, w, h, &img).unwrap();
            assert_eq!(data.len(), gxtex::data_size(fmt, w, h).unwrap(), "{name} size");
            let back = gxtex::decode(&data, 0, fmt, w, h, 0, 0).unwrap();
            let e = match fmt {
                6 => err_of(&img, &back, true),
                4 => err_of(&img, &back, false),
                14 => {
                    let keep = |v: &[u8]| -> Vec<u8> { v.chunks(4).zip(img.chunks(4)).filter(|(_, o)| o[3] == 255).flat_map(|(p, _)| p.to_vec()).collect() };
                    err_of(&keep(&img), &keep(&back), false)
                }
                5 => err_of(&img, &back, true),
                _ => {
                    let g: Vec<u8> = img.chunks(4).flat_map(|p| {
                        let v = grey([p[0], p[1], p[2], p[3]]);
                        [v, v, v, if fmt == 0 || fmt == 1 { v } else { p[3] }]
                    }).collect();
                    err_of(&g, &back, true)
                }
            };
            let limit = match fmt {
                6 => 0.01,
                1 | 3 => 1.0,
                4 | 5 => 6.0,
                0 | 2 => 10.0,
                _ => 25.0,
            };
            assert!(e <= limit, "{name}: error {e}");
        }
    }

    #[test]
    fn cmpr_keeps_clear_pixels_clear() {
        let img = picture(16, 16);
        let back = gxtex::decode(&encode(14, 16, 16, &img).unwrap(), 0, 14, 16, 16, 0, 0).unwrap();
        for (p, q) in img.chunks(4).zip(back.chunks(4)) {
            assert_eq!(p[3] < 128, q[3] < 128);
        }
    }

    #[test]
    fn mips_halve() {
        let t = NewTexture { width: 32, height: 16, rgba: picture(32, 16), format: Some(6) };
        let (data, n) = encode_levels(6, &t, 10).unwrap();
        assert_eq!(n, 6);
        let want: usize = [(32, 16), (16, 8), (8, 4), (4, 2), (2, 1), (1, 1)].iter().map(|&(w, h)| gxtex::data_size(6, w, h).unwrap()).sum();
        assert_eq!(data.len(), want);
    }

    #[test]
    fn real_models_replace() {
        use crate::bmd;
        let Ok(list) = std::env::var("CUBIFY_TEST_BMDS") else { return };
        for path in list.split(',') {
            let d = crate::yaz0::decompress_if_needed(&std::fs::read(path).unwrap()).unwrap();
            let b = bmd::read(&d, path).unwrap();
            if b.textures.is_empty() {
                continue;
            }
            let old = b.decode_textures(&d);
            let l0 = old[0].as_ref().unwrap().levels[0].clone();
            let (w, h) = (l0.width * 2, l0.height * 2);
            let mut big = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                for x in 0..w {
                    let s = (((y / 2) * l0.width + x / 2) * 4) as usize;
                    let t = ((y * w + x) * 4) as usize;
                    big[t..t + 4].copy_from_slice(&l0.rgba[s..s + 4]);
                }
            }
            let mut m = HashMap::new();
            m.insert(0usize, NewTexture { width: w, height: h, rgba: big.clone(), format: Some(6) });
            let out = replace_textures(&d, &b, &m).unwrap();
            let b2 = bmd::read(&out, path).unwrap();
            assert_eq!(b2.textures.len(), b.textures.len());
            let new = b2.decode_textures(&out);
            let t0 = new[0].as_ref().unwrap();
            assert_eq!((t0.levels[0].width, t0.levels[0].height), (w, h));
            assert_eq!(t0.levels[0].rgba, big, "{path}: RGBA8 is exact");
            for i in 1..b.textures.len() {
                let (a, c) = (old[i].as_ref().unwrap(), new[i].as_ref().unwrap());
                assert_eq!(a.levels.len(), c.levels.len(), "{path} tex {i}");
                for (la, lc) in a.levels.iter().zip(&c.levels) {
                    assert_eq!(la.rgba, lc.rgba, "{path} tex {i} unchanged");
                }
            }
            for tag in [b"INF1", b"VTX1", b"EVP1", b"DRW1", b"JNT1", b"SHP1", b"MAT3"] {
                let (Some(x), Some(y)) = (b.section(tag), b2.section(tag)) else { continue };
                let lx = u32_at(&d, x + 4).unwrap() as usize;
                assert_eq!(&d[x..x + lx], &out[y..y + lx], "{path} {}", String::from_utf8_lossy(tag));
            }
            let mut m2 = HashMap::new();
            m2.insert(0usize, NewTexture { width: l0.width, height: l0.height, rgba: l0.rgba.clone(), format: None });
            let out2 = replace_textures(&d, &b, &m2).unwrap();
            bmd::read(&out2, path).unwrap();
            println!("{path}: {} textures, {} -> {} bytes (same size, own format)", b.textures.len(), d.len(), out2.len());
        }
    }
}
