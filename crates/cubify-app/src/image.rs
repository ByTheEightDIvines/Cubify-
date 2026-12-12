pub struct Image {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

impl Image {
    pub fn new(w: u32, h: u32, rgb: [u8; 3]) -> Self {
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..w * h {
            px.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
        Self { w, h, px }
    }

    pub fn set(&mut self, x: i32, y: i32, c: [u8; 3]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        self.px[i..i + 3].copy_from_slice(&c);
        self.px[i + 3] = 255;
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: [u8; 3]) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.set(xx, yy, c);
            }
        }
    }

    pub fn number(&mut self, n: usize, x: i32, y: i32, s: i32, c: [u8; 3]) {
        for (k, ch) in n.to_string().bytes().enumerate() {
            let g = DIGITS[(ch - b'0') as usize];
            let ox = x + k as i32 * 4 * s;
            for (row, bits) in g.iter().enumerate() {
                for col in 0..3 {
                    if bits & (0b100 >> col) != 0 {
                        self.rect(ox + col * s, y + row as i32 * s, s, s, c);
                    }
                }
            }
        }
    }

    pub fn number_size(n: usize, s: i32) -> (i32, i32) {
        let k = n.to_string().len() as i32;
        (k * 4 * s - s, 5 * s)
    }

    pub fn marker(&mut self, n: usize, x: f32, y: f32) {
        let s = 2;
        let (tw, th) = Self::number_size(n, s);
        let r = (tw.max(th) / 2 + 5) as f32;
        let cx = x.clamp(r, self.w as f32 - r - 1.0);
        let cy = y.clamp(r, self.h as f32 - r - 1.0);
        let ri = r.ceil() as i32 + 1;
        for dy in -ri..=ri {
            for dx in -ri..=ri {
                let d = ((dx * dx + dy * dy) as f32).sqrt();
                let (px, py) = (cx as i32 + dx, cy as i32 + dy);
                if d <= r - 2.0 {
                    self.set(px, py, [255, 220, 40]);
                } else if d <= r {
                    self.set(px, py, [0, 0, 0]);
                }
            }
        }
        self.number(n, cx as i32 - tw / 2, cy as i32 - th / 2, s, [0, 0, 0]);
    }

    pub fn paste(&mut self, src: &Image, x: i32, y: i32) {
        for sy in 0..src.h as i32 {
            for sx in 0..src.w as i32 {
                let i = ((sy as u32 * src.w + sx as u32) * 4) as usize;
                self.set(x + sx, y + sy, [src.px[i], src.px[i + 1], src.px[i + 2]]);
            }
        }
    }

    pub fn write_png(&self, path: &std::path::Path) -> Result<(), String> {
        let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), self.w, self.h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&self.px).map_err(|e| e.to_string())?;
        w.finish().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_stays_on_the_image_and_png_round_trips() {
        let mut im = Image::new(64, 48, [10, 20, 30]);
        im.marker(12, -50.0, 500.0);
        assert!(im.px.chunks(4).any(|p| p[..3] == [255, 220, 40]));
        let path = std::env::temp_dir().join("cubify_image_test.png");
        im.write_png(&path).unwrap();
        let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
        let mut r = dec.read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        let info = r.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (64, 48));
        assert_eq!(&buf[..info.buffer_size()], &im.px[..]);
    }
}
