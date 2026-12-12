use std::collections::HashMap;

use crate::{bilinear, over, Doc, Px};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Paint,
    Erase,
    Smudge,
    Clone,
    Blur,
    Sharpen,
    Dodge,
    Burn,
    Replace,
}

impl Tool {
    pub const ALL: [Tool; 9] = [Tool::Paint, Tool::Erase, Tool::Smudge, Tool::Clone, Tool::Blur, Tool::Sharpen, Tool::Dodge, Tool::Burn, Tool::Replace];
    pub fn name(self) -> &'static str {
        match self {
            Tool::Paint => "Paint",
            Tool::Erase => "Erase",
            Tool::Smudge => "Smudge",
            Tool::Clone => "Clone",
            Tool::Blur => "Blur",
            Tool::Sharpen => "Sharpen",
            Tool::Dodge => "Dodge",
            Tool::Burn => "Burn",
            Tool::Replace => "Recolour",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Dab {
    pub x: u32,
    pub y: u32,
    pub w: f32,
}

pub fn falloff(t: f32, hardness: f32) -> f32 {
    if t >= 1.0 {
        return 0.0;
    }
    let h = hardness.clamp(0.0, 0.999);
    if t <= h {
        return 1.0;
    }
    let k = (t - h) / (1.0 - h);
    let s = 1.0 - k;
    s * s * (3.0 - 2.0 * s)
}

pub fn flat_weights(w: u32, h: u32, cx: f32, cy: f32, radius: f32, hardness: f32, wrap: bool) -> Vec<Dab> {
    let r = radius.max(0.5);
    let mut out: Vec<Dab> = Vec::new();
    let (x0, x1) = ((cx - r).floor() as i64, (cx + r).ceil() as i64);
    let (y0, y1) = ((cy - r).floor() as i64, (cy + r).ceil() as i64);
    let mut seen: HashMap<(u32, u32), usize> = HashMap::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() / r;
            let wt = falloff(d, hardness);
            if wt <= 0.0 {
                continue;
            }
            let (px, py) = if wrap {
                (x.rem_euclid(w as i64) as u32, y.rem_euclid(h as i64) as u32)
            } else if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
                continue;
            } else {
                (x as u32, y as u32)
            };
            match seen.get(&(px, py)) {
                Some(&i) => out[i] = Dab { x: px, y: py, w: f32::max(out[i].w, wt) },
                None => {
                    seen.insert((px, py), out.len());
                    out.push(Dab { x: px, y: py, w: wt });
                }
            }
        }
    }
    out
}

#[derive(Debug, Clone, Copy)]
pub struct SurfaceTri {
    pub uv: [[f32; 2]; 3],
    pub pos: [[f32; 3]; 3],
}

pub fn surface_weights(w: u32, h: u32, tris: &[SurfaceTri], center: [f32; 3], radius: f32, hardness: f32) -> Vec<Dab> {
    let mut best: HashMap<(u32, u32), f32> = HashMap::new();
    let r2 = radius * radius;
    for t in tris {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in &t.pos {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let d2: f32 = (0..3).map(|k| (center[k] - center[k].clamp(lo[k], hi[k])).powi(2)).sum();
        if d2 > r2 {
            continue;
        }
        let q: Vec<[f32; 2]> = t.uv.iter().map(|u| [u[0] * w as f32, u[1] * h as f32]).collect();
        let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
        if area.abs() < 1e-9 {
            continue;
        }
        let (mnx, mxx) = (q.iter().map(|p| p[0]).fold(f32::MAX, f32::min), q.iter().map(|p| p[0]).fold(f32::MIN, f32::max));
        let (mny, mxy) = (q.iter().map(|p| p[1]).fold(f32::MAX, f32::min), q.iter().map(|p| p[1]).fold(f32::MIN, f32::max));
        let (x0, x1) = ((mnx - 1.0).floor() as i64, (mxx + 1.0).ceil() as i64);
        let (y0, y1) = ((mny - 1.0).floor() as i64, (mxy + 1.0).ceil() as i64);
        if (x1 - x0) * (y1 - y0) > 4_000_000 {
            continue;
        }
        for y in y0..y1 {
            for x in x0..x1 {
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let b1 = ((p[0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (p[1] - q[0][1])) / area;
                let b2 = ((q[1][0] - q[0][0]) * (p[1] - q[0][1]) - (p[0] - q[0][0]) * (q[1][1] - q[0][1])) / area;
                let b0 = 1.0 - b1 - b2;
                let pad = 1.5 / (area.abs().sqrt().max(1.0));
                if b0 < -pad || b1 < -pad || b2 < -pad {
                    continue;
                }
                let (c0, c1, c2) = (b0.clamp(0.0, 1.0), b1.clamp(0.0, 1.0), b2.clamp(0.0, 1.0));
                let s = (c0 + c1 + c2).max(1e-6);
                let pos: [f32; 3] = std::array::from_fn(|k| (t.pos[0][k] * c0 + t.pos[1][k] * c1 + t.pos[2][k] * c2) / s);
                let d = (0..3).map(|k| (pos[k] - center[k]).powi(2)).sum::<f32>().sqrt() / radius;
                let wt = falloff(d, hardness);
                if wt <= 0.0 {
                    continue;
                }
                let key = (x.rem_euclid(w as i64) as u32, y.rem_euclid(h as i64) as u32);
                let e = best.entry(key).or_insert(0.0);
                *e = e.max(wt);
            }
        }
    }
    let mut v: Vec<Dab> = best.into_iter().map(|((x, y), w)| Dab { x, y, w }).collect();
    v.sort_by_key(|d| (d.y, d.x));
    v
}

pub fn stroke_points(a: [f32; 2], b: [f32; 2], spacing: f32) -> Vec<[f32; 2]> {
    let d = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    let n = (d / spacing.max(0.25)).floor() as usize;
    (1..=n).map(|i| {
        let t = i as f32 * spacing.max(0.25) / d;
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }).collect()
}

#[derive(Debug, Clone)]
pub struct Brush {
    pub tool: Tool,
    pub color: Px,
    pub opacity: f32,
    pub strength: f32,
    pub sample_all: bool,
}

impl Default for Brush {
    fn default() -> Self {
        Brush { tool: Tool::Paint, color: [0.0, 0.0, 0.0, 1.0], opacity: 1.0, strength: 0.5, sample_all: true }
    }
}

#[derive(Debug, Clone)]
pub struct Stroke {
    pub layer: usize,
    pub clone_offset: [f32; 2],
    clone_src: Vec<Px>,
    cover: HashMap<(u32, u32), f32>,
    before: Vec<Px>,
}

impl Stroke {
    pub fn begin(doc: &mut Doc, brush: &Brush, clone_offset: [f32; 2]) -> Stroke {
        let layer = doc.active.min(doc.layers.len() - 1);
        doc.bake(layer);
        let clone_src = if brush.tool == Tool::Clone {
            if brush.sample_all {
                doc.composite()
            } else {
                doc.layers[layer].pixels.clone()
            }
        } else {
            vec![]
        };
        Stroke { layer, clone_offset, clone_src, cover: HashMap::new(), before: doc.layers[layer].pixels.clone() }
    }

    pub fn dab(&mut self, doc: &mut Doc, brush: &Brush, dabs: &[Dab], motion: [f32; 2]) {
        let (w, h) = (doc.width, doc.height);
        let layer = &mut doc.layers[self.layer];
        let lock = layer.lock_alpha;
        let snap: Vec<Px> = match brush.tool {
            Tool::Blur | Tool::Sharpen | Tool::Smudge => layer.pixels.clone(),
            _ => vec![],
        };
        let at = |p: &[Px], x: i64, y: i64| -> Px { p[(y.rem_euclid(h as i64) as u32 * w + x.rem_euclid(w as i64) as u32) as usize] };
        for d in dabs {
            let i = (d.y * w + d.x) as usize;
            let old = layer.pixels[i];
            let mut new = old;
            match brush.tool {
                Tool::Paint | Tool::Erase | Tool::Clone => {
                    let target = d.w * brush.opacity;
                    let c = self.cover.entry((d.x, d.y)).or_insert(0.0);
                    if target <= *c {
                        continue;
                    }
                    *c = target;
                    let base = self.before[i];
                    new = match brush.tool {
                        Tool::Paint => over(base, brush.color, target, crate::Blend::Normal),
                        Tool::Erase => [base[0], base[1], base[2], base[3] * (1.0 - target)],
                        _ => {
                            let sx = d.x as f32 + 0.5 + self.clone_offset[0];
                            let sy = d.y as f32 + 0.5 + self.clone_offset[1];
                            let src = bilinear(&self.clone_src, w, h, sx - 0.5, sy - 0.5, true);
                            over(base, src, target, crate::Blend::Normal)
                        }
                    };
                }
                Tool::Smudge => {
                    let src = bilinear(&snap, w, h, d.x as f32 - motion[0], d.y as f32 - motion[1], true);
                    let k = d.w * brush.strength;
                    new = std::array::from_fn(|c| old[c] + (src[c] - old[c]) * k);
                }
                Tool::Blur | Tool::Sharpen => {
                    let mut avg = [0.0f32; 4];
                    for dy in -1..=1i64 {
                        for dx in -1..=1i64 {
                            let p = at(&snap, d.x as i64 + dx, d.y as i64 + dy);
                            for c in 0..4 {
                                avg[c] += p[c] / 9.0;
                            }
                        }
                    }
                    let k = d.w * brush.strength;
                    new = if brush.tool == Tool::Blur {
                        std::array::from_fn(|c| old[c] + (avg[c] - old[c]) * k)
                    } else {
                        let mut n: Px = std::array::from_fn(|c| (old[c] + (old[c] - avg[c]) * k * 2.0).clamp(0.0, 1.0));
                        n[3] = old[3];
                        n
                    };
                }
                Tool::Dodge => {
                    let k = d.w * brush.strength * 0.3;
                    for c in 0..3 {
                        new[c] = old[c] + (1.0 - old[c]) * k;
                    }
                }
                Tool::Burn => {
                    let k = d.w * brush.strength * 0.3;
                    for c in 0..3 {
                        new[c] = old[c] * (1.0 - k);
                    }
                }
                Tool::Replace => {
                    let lum = |p: Px| 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2];
                    let cl = lum(brush.color).max(1e-3);
                    let target: [f32; 3] = std::array::from_fn(|c| (brush.color[c] * lum(old) / cl).clamp(0.0, 1.0));
                    let k = d.w * brush.opacity;
                    for c in 0..3 {
                        new[c] = old[c] + (target[c] - old[c]) * k;
                    }
                }
            }
            if lock {
                new[3] = old[3];
            }
            layer.pixels[i] = new.map(|v| v.clamp(0.0, 1.0));
        }
    }

    pub fn changed(&self, doc: &Doc) -> bool {
        doc.layers.get(self.layer).is_some_and(|l| l.pixels != self.before)
    }

    pub fn before(&self) -> &[Px] {
        &self.before
    }
}

pub fn fill(doc: &mut Doc, x: u32, y: u32, color: Px, opacity: f32, tolerance: f32, sample_all: bool) -> usize {
    let (w, h) = (doc.width, doc.height);
    if x >= w || y >= h {
        return 0;
    }
    let layer = doc.active.min(doc.layers.len() - 1);
    doc.bake(layer);
    let src = if sample_all { doc.composite() } else { doc.layers[layer].pixels.clone() };
    let seed = src[(y * w + x) as usize];
    let near = |p: Px| (0..4).map(|c| (p[c] - seed[c]).abs()).fold(0.0f32, f32::max) <= tolerance;
    let mut done = vec![false; (w * h) as usize];
    let mut stack = vec![(x, y)];
    let mut n = 0;
    let lock = doc.layers[layer].lock_alpha;
    while let Some((cx, cy)) = stack.pop() {
        let i = (cy * w + cx) as usize;
        if done[i] || !near(src[i]) {
            continue;
        }
        done[i] = true;
        n += 1;
        let old = doc.layers[layer].pixels[i];
        let mut new = over(old, color, opacity, crate::Blend::Normal);
        if lock {
            new[3] = old[3];
        }
        doc.layers[layer].pixels[i] = new;
        if cx > 0 {
            stack.push((cx - 1, cy));
        }
        if cy > 0 {
            stack.push((cx, cy - 1));
        }
        if cx + 1 < w {
            stack.push((cx + 1, cy));
        }
        if cy + 1 < h {
            stack.push((cx, cy + 1));
        }
    }
    n
}

pub fn pick(doc: &Doc, x: u32, y: u32, sample_all: bool) -> Px {
    let i = (y.min(doc.height - 1) * doc.width + x.min(doc.width - 1)) as usize;
    if sample_all {
        doc.composite()[i]
    } else {
        doc.layers[doc.active].pixels[i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Doc;

    fn grey_doc(n: u32) -> Doc {
        Doc::from_texture(n, n, &vec![128u8; (n * n * 4) as usize].iter().enumerate().map(|(i, &v)| if i % 4 == 3 { 255 } else { v }).collect::<Vec<_>>())
    }

    #[test]
    fn falloff_shape() {
        assert_eq!(falloff(0.0, 0.5), 1.0);
        assert_eq!(falloff(0.5, 0.5), 1.0);
        assert!(falloff(0.75, 0.5) > 0.0 && falloff(0.75, 0.5) < 1.0);
        assert_eq!(falloff(1.0, 0.5), 0.0);
    }

    #[test]
    fn paint_does_not_pile_up_within_a_stroke() {
        let mut doc = grey_doc(16);
        let b = Brush { color: [1.0, 0.0, 0.0, 1.0], opacity: 0.5, ..Default::default() };
        let mut s = Stroke::begin(&mut doc, &b, [0.0, 0.0]);
        let d = flat_weights(16, 16, 8.0, 8.0, 3.0, 1.0, false);
        for _ in 0..5 {
            s.dab(&mut doc, &b, &d, [0.0, 0.0]);
        }
        let p = doc.layers[0].pixels[8 * 16 + 8];
        assert!((p[0] - (0.502 * 0.5 + 0.5)).abs() < 0.01, "{p:?}");
        assert!(s.changed(&doc));
        assert_eq!(doc.layers[0].pixels[0], s.before()[0]);
    }

    #[test]
    fn erase_and_lock_alpha() {
        let mut doc = grey_doc(8);
        let b = Brush { tool: Tool::Erase, ..Default::default() };
        let mut s = Stroke::begin(&mut doc, &b, [0.0; 2]);
        s.dab(&mut doc, &b, &flat_weights(8, 8, 4.0, 4.0, 2.0, 1.0, false), [0.0; 2]);
        assert_eq!(doc.layers[0].pixels[4 * 8 + 4][3], 0.0);
        let mut doc = grey_doc(8);
        doc.layers[0].lock_alpha = true;
        let mut s = Stroke::begin(&mut doc, &b, [0.0; 2]);
        s.dab(&mut doc, &b, &flat_weights(8, 8, 4.0, 4.0, 2.0, 1.0, false), [0.0; 2]);
        assert_eq!(doc.layers[0].pixels[4 * 8 + 4][3], 1.0);
    }

    #[test]
    fn clone_copies_from_the_offset() {
        let mut doc = grey_doc(16);
        doc.layers[0].pixels[2 * 16 + 2] = [0.0, 1.0, 0.0, 1.0];
        let b = Brush { tool: Tool::Clone, ..Default::default() };
        let mut s = Stroke::begin(&mut doc, &b, [-8.0, -8.0]);
        s.dab(&mut doc, &b, &[Dab { x: 10, y: 10, w: 1.0 }], [0.0; 2]);
        assert_eq!(doc.layers[0].pixels[10 * 16 + 10], [0.0, 1.0, 0.0, 1.0]);
    }

    #[test]
    fn smudge_pulls_colour_along() {
        let mut doc = grey_doc(16);
        for y in 0..16 {
            for x in 0..8 {
                doc.layers[0].pixels[y * 16 + x] = [1.0, 0.0, 0.0, 1.0];
            }
        }
        let b = Brush { tool: Tool::Smudge, strength: 1.0, ..Default::default() };
        let mut s = Stroke::begin(&mut doc, &b, [0.0; 2]);
        s.dab(&mut doc, &b, &flat_weights(16, 16, 9.0, 8.0, 2.0, 1.0, false), [2.0, 0.0]);
        assert!(doc.layers[0].pixels[8 * 16 + 9][0] > 0.9);
    }

    #[test]
    fn blur_sharpen_dodge_burn_recolour() {
        let mut doc = grey_doc(8);
        doc.layers[0].pixels[4 * 8 + 4] = [1.0, 1.0, 1.0, 1.0];
        let run = |doc: &mut Doc, t: Tool, s: f32| {
            let b = Brush { tool: t, strength: s, color: [0.0, 0.0, 1.0, 1.0], ..Default::default() };
            let mut st = Stroke::begin(doc, &b, [0.0; 2]);
            st.dab(doc, &b, &[Dab { x: 4, y: 4, w: 1.0 }], [0.0; 2]);
            doc.layers[0].pixels[4 * 8 + 4]
        };
        let blurred = run(&mut doc.clone(), Tool::Blur, 1.0);
        assert!(blurred[0] < 1.0 && blurred[0] > 0.5);
        let mut d2 = doc.clone();
        d2.layers[0].pixels[4 * 8 + 4] = [0.6, 0.6, 0.6, 1.0];
        assert!(run(&mut d2.clone(), Tool::Sharpen, 1.0)[0] > 0.6);
        assert!(run(&mut d2.clone(), Tool::Dodge, 1.0)[0] > 0.6);
        assert!(run(&mut d2.clone(), Tool::Burn, 1.0)[0] < 0.6);
        let rc = run(&mut d2, Tool::Replace, 1.0);
        assert!(rc[2] > rc[0], "recoloured towards blue {rc:?}");
    }

    #[test]
    fn fill_stays_inside_its_region() {
        let mut doc = grey_doc(8);
        for y in 0..8 {
            doc.layers[0].pixels[y * 8 + 4] = [0.0, 0.0, 0.0, 1.0];
        }
        let n = fill(&mut doc, 0, 0, [1.0, 0.0, 0.0, 1.0], 1.0, 0.05, true);
        assert_eq!(n, 32);
        assert_eq!(doc.layers[0].pixels[7][0], 128.0 / 255.0);
        assert_eq!(pick(&doc, 0, 0, true), [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn surface_brush_crosses_a_seam() {
        let a = SurfaceTri { uv: [[0.0, 0.0], [0.25, 0.0], [0.0, 0.25]], pos: [[1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 0.0]] };
        let b = SurfaceTri { uv: [[0.75, 0.0], [1.0, 0.0], [0.75, 0.25]], pos: [[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [1.0, 1.0, 0.0]] };
        let d = surface_weights(64, 64, &[a, b], [1.0, 0.2, 0.0], 0.3, 0.5);
        assert!(d.iter().any(|d| d.x < 16) && d.iter().any(|d| d.x >= 48), "both sides of the seam get paint");
        let best = d.iter().max_by(|p, q| p.w.partial_cmp(&q.w).unwrap()).unwrap();
        assert!(best.w > 0.99);
    }

    #[test]
    fn stroke_spacing() {
        let p = stroke_points([0.0, 0.0], [10.0, 0.0], 2.5);
        assert_eq!(p.len(), 4);
        assert!((p[3][0] - 10.0).abs() < 1e-5);
    }
}
