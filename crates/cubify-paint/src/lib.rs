pub mod brush;
pub mod file;
pub mod project;

pub type Px = [f32; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Blend {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Add,
    Darken,
    Lighten,
}

impl Blend {
    pub const ALL: [Blend; 7] = [Blend::Normal, Blend::Multiply, Blend::Screen, Blend::Overlay, Blend::Add, Blend::Darken, Blend::Lighten];
    pub fn name(self) -> &'static str {
        match self {
            Blend::Normal => "Normal",
            Blend::Multiply => "Multiply",
            Blend::Screen => "Screen",
            Blend::Overlay => "Overlay",
            Blend::Add => "Add",
            Blend::Darken => "Darken",
            Blend::Lighten => "Lighten",
        }
    }
    pub fn id(self) -> u8 {
        Blend::ALL.iter().position(|&b| b == self).unwrap_or(0) as u8
    }
    pub fn from_id(i: u8) -> Blend {
        Blend::ALL.get(i as usize).copied().unwrap_or_default()
    }
    fn mix(self, b: f32, s: f32) -> f32 {
        match self {
            Blend::Normal => s,
            Blend::Multiply => b * s,
            Blend::Screen => 1.0 - (1.0 - b) * (1.0 - s),
            Blend::Overlay => {
                if b < 0.5 {
                    2.0 * b * s
                } else {
                    1.0 - 2.0 * (1.0 - b) * (1.0 - s)
                }
            }
            Blend::Add => (b + s).min(1.0),
            Blend::Darken => b.min(s),
            Blend::Lighten => b.max(s),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<Px>,
    pub center: [f32; 2],
    pub scale: [f32; 2],
    pub angle: f32,
    pub crop: [f32; 4],
}

impl Placed {
    pub fn fit(width: u32, height: u32, pixels: Vec<Px>, cw: u32, ch: u32) -> Placed {
        let k = (cw as f32 / width.max(1) as f32).min(ch as f32 / height.max(1) as f32);
        Placed { width, height, pixels, center: [cw as f32 / 2.0, ch as f32 / 2.0], scale: [k, k], angle: 0.0, crop: [0.0, 0.0, 1.0, 1.0] }
    }

    pub fn sample(&self, x: f32, y: f32) -> Px {
        let (s, c) = (-self.angle).sin_cos();
        let (dx, dy) = (x - self.center[0], y - self.center[1]);
        let (rx, ry) = (dx * c - dy * s, dx * s + dy * c);
        let u = rx / self.scale[0] + self.width as f32 / 2.0;
        let v = ry / self.scale[1] + self.height as f32 / 2.0;
        let (fu, fv) = (u / self.width as f32, v / self.height as f32);
        if fu < self.crop[0] || fv < self.crop[1] || fu > self.crop[2] || fv > self.crop[3] {
            return [0.0; 4];
        }
        bilinear(&self.pixels, self.width, self.height, u - 0.5, v - 0.5, true)
    }
}

pub fn bilinear(p: &[Px], w: u32, h: u32, x: f32, y: f32, clamp: bool) -> Px {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let get = |xi: i64, yi: i64| -> Px {
        if clamp {
            let (xi, yi) = (xi.clamp(0, w as i64 - 1), yi.clamp(0, h as i64 - 1));
            p[(yi as u32 * w + xi as u32) as usize]
        } else if xi < 0 || yi < 0 || xi >= w as i64 || yi >= h as i64 {
            [0.0; 4]
        } else {
            p[(yi as u32 * w + xi as u32) as usize]
        }
    };
    let (xi, yi) = (x0 as i64, y0 as i64);
    let q = [get(xi, yi), get(xi + 1, yi), get(xi, yi + 1), get(xi + 1, yi + 1)];
    let wt = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
    let mut o = [0.0f32; 4];
    for k in 0..4 {
        let a = q[k][3] * wt[k];
        for c in 0..3 {
            o[c] += q[k][c] * a;
        }
        o[3] += a;
    }
    if o[3] > 1e-6 {
        for c in 0..3 {
            o[c] /= o[3];
        }
    }
    o
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub blend: Blend,
    pub lock_alpha: bool,
    pub pixels: Vec<Px>,
    pub placed: Option<Placed>,
    pub meta: String,
}

impl Layer {
    pub fn empty(name: &str, w: u32, h: u32) -> Layer {
        Layer { name: name.into(), visible: true, opacity: 1.0, blend: Blend::Normal, lock_alpha: false, pixels: vec![[0.0; 4]; (w * h) as usize], placed: None, meta: String::new() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub width: u32,
    pub height: u32,
    pub layers: Vec<Layer>,
    pub active: usize,
}

pub fn from_rgba8(rgba: &[u8]) -> Vec<Px> {
    rgba.chunks(4).map(|p| [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, p[3] as f32 / 255.0]).collect()
}

pub fn to_rgba8(p: &[Px]) -> Vec<u8> {
    p.iter().flat_map(|c| c.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)).collect()
}

impl Doc {
    pub fn from_texture(width: u32, height: u32, rgba: &[u8]) -> Doc {
        let mut base = Layer::empty("Texture", width, height);
        base.pixels = from_rgba8(rgba);
        Doc { width, height, layers: vec![base], active: 0 }
    }

    pub fn add_layer(&mut self, name: &str) -> usize {
        let at = (self.active + 1).min(self.layers.len());
        self.layers.insert(at, Layer::empty(name, self.width, self.height));
        self.active = at;
        at
    }

    pub fn add_image(&mut self, name: &str, width: u32, height: u32, rgba: &[u8]) -> usize {
        let at = self.add_layer(name);
        self.layers[at].placed = Some(Placed::fit(width, height, from_rgba8(rgba), self.width, self.height));
        self.render_placed(at);
        at
    }

    pub fn render_placed(&mut self, i: usize) {
        let (w, h) = (self.width, self.height);
        let Some(l) = self.layers.get_mut(i) else { return };
        let Some(pl) = &l.placed else { return };
        for y in 0..h {
            for x in 0..w {
                l.pixels[(y * w + x) as usize] = pl.sample(x as f32 + 0.5, y as f32 + 0.5);
            }
        }
    }

    pub fn bake(&mut self, i: usize) {
        if let Some(l) = self.layers.get_mut(i) {
            l.placed = None;
        }
    }

    pub fn remove_layer(&mut self, i: usize) {
        if self.layers.len() > 1 && i < self.layers.len() {
            self.layers.remove(i);
            self.active = self.active.min(self.layers.len() - 1);
        }
    }

    pub fn move_layer(&mut self, i: usize, up: bool) {
        let j = if up { i + 1 } else { i.wrapping_sub(1) };
        if i < self.layers.len() && j < self.layers.len() {
            self.layers.swap(i, j);
            self.active = j;
        }
    }

    pub fn duplicate_layer(&mut self, i: usize) {
        if let Some(l) = self.layers.get(i).cloned() {
            let mut l = l;
            l.name = format!("{} copy", l.name);
            self.layers.insert(i + 1, l);
            self.active = i + 1;
        }
    }

    pub fn merge_down(&mut self, i: usize) {
        if i == 0 || i >= self.layers.len() {
            return;
        }
        let top = self.layers.remove(i);
        let under = &mut self.layers[i - 1];
        under.placed = None;
        for (d, s) in under.pixels.iter_mut().zip(&top.pixels) {
            *d = over(*d, *s, top.opacity, top.blend);
        }
        self.active = i - 1;
    }

    pub fn composite(&self) -> Vec<Px> {
        self.composite_upto(self.layers.len())
    }

    pub fn composite_upto(&self, n: usize) -> Vec<Px> {
        let mut out = vec![[0.0f32; 4]; (self.width * self.height) as usize];
        for l in self.layers.iter().take(n).filter(|l| l.visible && l.opacity > 0.0) {
            for (d, s) in out.iter_mut().zip(&l.pixels) {
                *d = over(*d, *s, l.opacity, l.blend);
            }
        }
        out
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        let (ow, oh) = (self.width, self.height);
        let (kx, ky) = (w as f32 / ow as f32, h as f32 / oh as f32);
        for l in &mut self.layers {
            let mut np = vec![[0.0f32; 4]; (w * h) as usize];
            for y in 0..h {
                for x in 0..w {
                    np[(y * w + x) as usize] = bilinear(&l.pixels, ow, oh, (x as f32 + 0.5) / kx - 0.5, (y as f32 + 0.5) / ky - 0.5, true);
                }
            }
            l.pixels = np;
            if let Some(p) = &mut l.placed {
                p.center = [p.center[0] * kx, p.center[1] * ky];
                p.scale = [p.scale[0] * kx, p.scale[1] * ky];
            }
        }
        self.width = w;
        self.height = h;
        for i in 0..self.layers.len() {
            if self.layers[i].placed.is_some() {
                self.render_placed(i);
            }
        }
    }
}

pub fn over(d: Px, s: Px, opacity: f32, blend: Blend) -> Px {
    let sa = s[3] * opacity;
    if sa <= 0.0 {
        return d;
    }
    let da = d[3];
    let oa = sa + da * (1.0 - sa);
    if oa <= 1e-6 {
        return [0.0; 4];
    }
    let mut o = [0.0f32; 4];
    for c in 0..3 {
        let mixed = blend.mix(d[c], s[c]) * da + s[c] * (1.0 - da);
        o[c] = (mixed * sa + d[c] * da * (1.0 - sa)) / oa;
    }
    o[3] = oa;
    o
}

#[derive(Debug, Default, Clone)]
pub struct History {
    undo: Vec<(String, Doc)>,
    redo: Vec<(String, Doc)>,
}

impl History {
    pub const LIMIT: usize = 40;
    pub fn push(&mut self, label: &str, d: &Doc) {
        self.undo.push((label.into(), d.clone()));
        if self.undo.len() > Self::LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub fn undo(&mut self, d: &mut Doc) -> Option<String> {
        let (l, prev) = self.undo.pop()?;
        self.redo.push((l.clone(), std::mem::replace(d, prev)));
        Some(l)
    }
    pub fn redo(&mut self, d: &mut Doc) -> Option<String> {
        let (l, next) = self.redo.pop()?;
        self.undo.push((l.clone(), std::mem::replace(d, next)));
        Some(l)
    }
    pub fn can_undo(&self) -> Option<&str> {
        self.undo.last().map(|x| x.0.as_str())
    }
    pub fn can_redo(&self) -> Option<&str> {
        self.redo.last().map(|x| x.0.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_modes() {
        let d = [0.5, 0.5, 0.5, 1.0];
        let s = [1.0, 0.0, 0.5, 1.0];
        assert_eq!(over(d, s, 1.0, Blend::Normal), s);
        assert_eq!(over(d, s, 1.0, Blend::Multiply), [0.5, 0.0, 0.25, 1.0]);
        assert_eq!(over(d, s, 0.0, Blend::Normal), d);
        let half = over(d, s, 0.5, Blend::Normal);
        assert!((half[0] - 0.75).abs() < 1e-6 && (half[3] - 1.0).abs() < 1e-6);
        assert_eq!(over([0.0; 4], s, 1.0, Blend::Multiply), s);
    }

    #[test]
    fn layers_composite_and_merge() {
        let mut doc = Doc::from_texture(2, 1, &[255, 0, 0, 255, 0, 0, 255, 255]);
        let l = doc.add_layer("top");
        doc.layers[l].pixels[0] = [0.0, 1.0, 0.0, 1.0];
        doc.layers[l].opacity = 0.5;
        let c = doc.composite();
        assert!((c[0][0] - 0.5).abs() < 1e-6 && (c[0][1] - 0.5).abs() < 1e-6);
        assert_eq!(c[1], [0.0, 0.0, 1.0, 1.0]);
        doc.layers[l].visible = false;
        assert_eq!(doc.composite()[0], [1.0, 0.0, 0.0, 1.0]);
        doc.layers[l].visible = true;
        doc.merge_down(l);
        assert_eq!(doc.layers.len(), 1);
        assert_eq!(doc.composite(), c);
    }

    #[test]
    fn image_layer_places_and_resizes() {
        let mut doc = Doc::from_texture(8, 8, &[0u8; 8 * 8 * 4]);
        let i = doc.add_image("pic", 2, 2, &[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255]);
        let p = &doc.layers[i].pixels;
        assert_eq!(p[0], [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(p[7], [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(p[63], [1.0, 1.0, 1.0, 1.0]);
        doc.layers[i].placed.as_mut().unwrap().center[0] += 4.0;
        doc.render_placed(i);
        assert_eq!(doc.layers[i].pixels[0][3], 0.0);
        doc.resize(16, 16);
        assert_eq!((doc.width, doc.height, doc.layers[i].pixels.len()), (16, 16, 256));
        assert_eq!(doc.layers[i].pixels[0][3], 0.0);
        assert!(doc.layers[i].pixels[16 * 8 + 15][3] > 0.9);
    }

    #[test]
    fn undo_redo() {
        let mut d = Doc::from_texture(1, 1, &[10, 20, 30, 255]);
        let mut h = History::default();
        h.push("add", &d);
        d.add_layer("x");
        assert_eq!(d.layers.len(), 2);
        h.undo(&mut d);
        assert_eq!(d.layers.len(), 1);
        h.redo(&mut d);
        assert_eq!(d.layers.len(), 2);
    }
}
