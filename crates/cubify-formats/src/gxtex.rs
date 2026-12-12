use crate::bytes::{err, i16_at, i8_at, u16_at, u32_at, u8_at, FormatError};

#[derive(Debug, Clone, Default)]
pub struct TexHeader {
    pub format: u8,
    pub width: u16,
    pub height: u16,
    pub wrap_s: u8,
    pub wrap_t: u8,
    pub palette_format: u8,
    pub palette_count: u16,
    pub palette_offset: usize,
    pub mipmap: u8,
    pub bias_clamp: u8,
    pub max_aniso: u8,
    pub min_filter: u8,
    pub mag_filter: u8,
    pub min_lod: f32,
    pub max_lod: f32,
    pub mip_count: u8,
    pub lod_bias: f32,
    pub data_offset: usize,
}

#[derive(Debug, Clone)]
pub struct Level {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Texture {
    pub name: String,
    pub header: TexHeader,
    pub levels: Vec<Level>,
}

pub fn read_header(d: &[u8], h: usize, base: usize) -> Result<TexHeader, FormatError> {
    Ok(TexHeader {
        format: u8_at(d, h)?,
        width: u16_at(d, h + 2)?,
        height: u16_at(d, h + 4)?,
        wrap_s: u8_at(d, h + 6)?,
        wrap_t: u8_at(d, h + 7)?,
        palette_format: u8_at(d, h + 9)?,
        palette_count: u16_at(d, h + 10)?,
        palette_offset: base + u32_at(d, h + 12)? as usize,
        mipmap: u8_at(d, h + 0x10)?,
        bias_clamp: u8_at(d, h + 0x12)?,
        max_aniso: u8_at(d, h + 0x13)?,
        min_filter: u8_at(d, h + 0x14)?,
        mag_filter: u8_at(d, h + 0x15)?,
        min_lod: i8_at(d, h + 0x16)? as f32 / 8.0,
        max_lod: i8_at(d, h + 0x17)? as f32 / 8.0,
        mip_count: u8_at(d, h + 0x18)?,
        lod_bias: i16_at(d, h + 0x1A)? as f32 / 100.0,
        data_offset: base + u32_at(d, h + 0x1C)? as usize,
    })
}

fn block(fmt: u8) -> Option<(u32, u32)> {
    Some(match fmt {
        0 | 8 | 14 => (8, 8),
        1 | 2 | 9 => (8, 4),
        3 | 4 | 5 | 6 | 10 => (4, 4),
        _ => return None,
    })
}

pub fn data_size(fmt: u8, w: u32, h: u32) -> Option<usize> {
    let (bw, bh) = block(fmt)?;
    let blocks = w.div_ceil(bw) as usize * h.div_ceil(bh) as usize;
    Some(blocks * if fmt == 6 { 64 } else { 32 })
}

fn rgb565(v: u16) -> [u8; 4] {
    [
        (((v >> 11) & 31) as u32 * 255 / 31) as u8,
        (((v >> 5) & 63) as u32 * 255 / 63) as u8,
        ((v & 31) as u32 * 255 / 31) as u8,
        255,
    ]
}

fn rgb5a3(v: u16) -> [u8; 4] {
    if v & 0x8000 != 0 {
        [
            (((v >> 10) & 31) as u32 * 255 / 31) as u8,
            (((v >> 5) & 31) as u32 * 255 / 31) as u8,
            ((v & 31) as u32 * 255 / 31) as u8,
            255,
        ]
    } else {
        [
            ((v >> 8) & 15) as u8 * 17,
            ((v >> 4) & 15) as u8 * 17,
            (v & 15) as u8 * 17,
            (((v >> 12) & 7) as u32 * 255 / 7) as u8,
        ]
    }
}

fn pal_color(d: &[u8], pal_off: usize, pal_fmt: u8, idx: usize) -> Result<[u8; 4], FormatError> {
    let v = u16_at(d, pal_off + 2 * idx)?;
    Ok(match pal_fmt {
        0 => {
            let i = (v & 255) as u8;
            [i, i, i, (v >> 8) as u8]
        }
        1 => rgb565(v),
        _ => rgb5a3(v),
    })
}

pub fn decode(d: &[u8], mut p: usize, fmt: u8, w: u32, h: u32, pal_off: usize, pal_fmt: u8) -> Result<Vec<u8>, FormatError> {
    let (bw, bh) = match block(fmt) {
        Some(b) => b,
        None => return err(format!("texture format {fmt} is not supported")),
    };
    let (wu, hu) = (w as usize, h as usize);
    let mut img = vec![0u8; wu * hu * 4];
    let mut put = |x: u32, y: u32, c: [u8; 4]| {
        if x < w && y < h {
            let i = (y as usize * wu + x as usize) * 4;
            img[i..i + 4].copy_from_slice(&c);
        }
    };
    if fmt == 14 {
        let mut by = 0;
        while by < h {
            let mut bx = 0;
            while bx < w {
                for sb in 0..4u32 {
                    let sx = bx + (sb & 1) * 4;
                    let sy = by + (sb >> 1) * 4;
                    let c0 = u16_at(d, p)?;
                    let c1 = u16_at(d, p + 2)?;
                    let bits = u32_at(d, p + 4)?;
                    p += 8;
                    let a = rgb565(c0);
                    let b = rgb565(c1);
                    let mix = |num_a: u32, num_b: u32, den: u32| -> [u8; 4] {
                        let mut c = [0u8; 4];
                        for i in 0..3 {
                            c[i] = ((num_a * a[i] as u32 + num_b * b[i] as u32) / den) as u8;
                        }
                        c[3] = 255;
                        c
                    };
                    let pal = if c0 > c1 {
                        [a, b, mix(2, 1, 3), mix(1, 2, 3)]
                    } else {
                        [a, b, mix(1, 1, 2), [0, 0, 0, 0]]
                    };
                    for k in 0..16u32 {
                        put(sx + (k & 3), sy + (k >> 2), pal[((bits >> (30 - 2 * k)) & 3) as usize]);
                    }
                }
                bx += 8;
            }
            by += 8;
        }
        return Ok(img);
    }
    let mut by = 0;
    while by < h {
        let mut bx = 0;
        while bx < w {
            if fmt == 6 {
                for k in 0..16usize {
                    let c = [u8_at(d, p + 2 * k + 1)?, u8_at(d, p + 32 + 2 * k)?, u8_at(d, p + 33 + 2 * k)?, u8_at(d, p + 2 * k)?];
                    put(bx + (k as u32 & 3), by + (k as u32 >> 2), c);
                }
                p += 64;
                bx += bw;
                continue;
            }
            for yy in 0..bh {
                for xx in 0..bw {
                    let i = (yy * bw + xx) as usize;
                    let nib = |byte: u8| (byte >> (4 * (1 - (xx & 1)))) & 15;
                    let c = match fmt {
                        0 => {
                            let v = nib(u8_at(d, p + (i >> 1))?) * 17;
                            [v, v, v, v]
                        }
                        1 => {
                            let v = u8_at(d, p + i)?;
                            [v, v, v, v]
                        }
                        2 => {
                            let v = u8_at(d, p + i)?;
                            let ii = (v & 15) * 17;
                            [ii, ii, ii, (v >> 4) * 17]
                        }
                        3 => {
                            let a = u8_at(d, p + 2 * i)?;
                            let ii = u8_at(d, p + 2 * i + 1)?;
                            [ii, ii, ii, a]
                        }
                        4 => rgb565(u16_at(d, p + 2 * i)?),
                        5 => rgb5a3(u16_at(d, p + 2 * i)?),
                        8 => pal_color(d, pal_off, pal_fmt, nib(u8_at(d, p + (i >> 1))?) as usize)?,
                        9 => pal_color(d, pal_off, pal_fmt, u8_at(d, p + i)? as usize)?,
                        10 => pal_color(d, pal_off, pal_fmt, (u16_at(d, p + 2 * i)? & 0x3FFF) as usize)?,
                        _ => [255, 0, 255, 255],
                    };
                    put(bx + xx, by + yy, c);
                }
            }
            p += 32;
            bx += bw;
        }
        by += bh;
    }
    Ok(img)
}

pub fn levels(d: &[u8], t: &TexHeader) -> Result<Vec<Level>, FormatError> {
    let mut out = Vec::new();
    let (mut p, mut w, mut h) = (t.data_offset, t.width as u32, t.height as u32);
    for _ in 0..t.mip_count.max(1) {
        let size = data_size(t.format, w, h).ok_or_else(|| FormatError(format!("texture format {} is not supported", t.format)))?;
        if p + size > d.len() {
            break;
        }
        out.push(Level { width: w, height: h, rgba: decode(d, p, t.format, w, h, t.palette_offset, t.palette_format)? });
        p += size;
        w = (w >> 1).max(1);
        h = (h >> 1).max(1);
    }
    Ok(out)
}

pub fn read_bti(d: &[u8], name: &str) -> Result<Texture, FormatError> {
    let header = read_header(d, 0, 0)?;
    let levels = levels(d, &header)?;
    Ok(Texture { name: name.to_string(), header, levels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_formats() {
        assert_eq!(rgb565(0xFFFF), [255, 255, 255, 255]);
        assert_eq!(rgb565(0xF800), [255, 0, 0, 255]);
        assert_eq!(rgb5a3(0x8000 | (31 << 5)), [0, 255, 0, 255]);
        assert_eq!(rgb5a3(0x7F00), [255, 0, 0, 255]);
    }

    #[test]
    fn i8_texture() {
        let data: Vec<u8> = (0..32).collect();
        let img = decode(&data, 0, 1, 8, 4, 0, 0).unwrap();
        assert_eq!(&img[0..4], &[0, 0, 0, 0]);
        assert_eq!(&img[(1 * 8 + 3) * 4..(1 * 8 + 3) * 4 + 4], &[11, 11, 11, 11]);
    }

    #[test]
    fn cmpr_solid_block() {
        let mut data = Vec::new();
        for _ in 0..4 {
            data.extend_from_slice(&0xF800u16.to_be_bytes());
            data.extend_from_slice(&0u16.to_be_bytes());
            data.extend_from_slice(&0u32.to_be_bytes());
        }
        let img = decode(&data, 0, 14, 8, 8, 0, 0).unwrap();
        assert!(img.chunks(4).all(|c| c == [255, 0, 0, 255]));
    }

    #[test]
    fn short_data_is_an_error() {
        assert!(decode(&[0u8; 8], 0, 1, 8, 4, 0, 0).is_err());
    }
}
