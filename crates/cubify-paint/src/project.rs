use std::collections::HashSet;

use crate::{bilinear, over, Blend, Px};

#[derive(Debug, Clone, PartialEq)]
pub struct Stencil {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<Px>,
    pub center: [f32; 2],
    pub size: f32,
    pub aspect: f32,
    pub angle: f32,
    pub opacity: f32,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Stencil {
    pub fn new(width: u32, height: u32, pixels: Vec<Px>) -> Stencil {
        Stencil { width, height, pixels, center: [0.5, 0.5], size: 0.6, aspect: 1.0, angle: 0.0, opacity: 1.0, flip_x: false, flip_y: false }
    }

    pub fn sample(&self, x: f32, y: f32, vw: f32, vh: f32) -> Px {
        let (sw, sh) = self.screen_size(vw, vh);
        let (dx, dy) = (x - self.center[0] * vw, y - self.center[1] * vh);
        let (s, c) = (-self.angle).sin_cos();
        let (rx, ry) = (dx * c - dy * s, dx * s + dy * c);
        let mut u = rx / sw + 0.5;
        let mut v = ry / sh + 0.5;
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return [0.0; 4];
        }
        if self.flip_x {
            u = 1.0 - u;
        }
        if self.flip_y {
            v = 1.0 - v;
        }
        bilinear(&self.pixels, self.width, self.height, u * self.width as f32 - 0.5, v * self.height as f32 - 0.5, true)
    }

    pub fn screen_size(&self, _vw: f32, vh: f32) -> (f32, f32) {
        let h = self.size * vh;
        (h * self.width as f32 / self.height.max(1) as f32 * self.aspect, h)
    }

    pub fn corners(&self, vw: f32, vh: f32) -> [[f32; 2]; 4] {
        let (sw, sh) = self.screen_size(vw, vh);
        let (s, c) = self.angle.sin_cos();
        let cen = [self.center[0] * vw, self.center[1] * vh];
        [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]].map(|[a, b]| {
            let (x, y) = (a * sw, b * sh);
            [cen[0] + x * c - y * s, cen[1] + x * s + y * c]
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ProjTri {
    pub uv: [[f32; 2]; 3],
    pub pos: [[f32; 3]; 3],
    pub normal: [f32; 3],
    pub face: usize,
    pub target: bool,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub max_angle: f32,
    pub fade: bool,
    pub only: Option<HashSet<usize>>,
    pub protect: HashSet<usize>,
    pub padding: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options { max_angle: 80.0, fade: true, only: None, protect: HashSet::new(), padding: 2 }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub texels: usize,
    pub faces: usize,
    pub hidden: usize,
    pub turned_away: usize,
}

fn edge(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

pub fn depth_buffer(tris: &[ProjTri], vw: u32, vh: u32, to_screen: &dyn Fn([f32; 3]) -> Option<[f32; 3]>) -> Vec<f32> {
    let mut z = vec![f32::INFINITY; (vw * vh) as usize];
    for t in tris {
        let Some(s) = t.pos.iter().map(|p| to_screen(*p)).collect::<Option<Vec<_>>>() else { continue };
        let q: Vec<[f32; 2]> = s.iter().map(|p| [p[0], p[1]]).collect();
        let area = edge(q[0], q[1], q[2]);
        if area.abs() < 1e-9 {
            continue;
        }
        let x0 = q.iter().map(|p| p[0]).fold(f32::MAX, f32::min).floor().max(0.0) as u32;
        let x1 = (q.iter().map(|p| p[0]).fold(f32::MIN, f32::max).ceil() as i64).clamp(0, vw as i64) as u32;
        let y0 = q.iter().map(|p| p[1]).fold(f32::MAX, f32::min).floor().max(0.0) as u32;
        let y1 = (q.iter().map(|p| p[1]).fold(f32::MIN, f32::max).ceil() as i64).clamp(0, vh as i64) as u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let (w0, w1, w2) = (edge(q[1], q[2], p) / area, edge(q[2], q[0], p) / area, edge(q[0], q[1], p) / area);
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let d = w0 * s[0][2] + w1 * s[1][2] + w2 * s[2][2];
                let i = (y * vw + x) as usize;
                if d < z[i] {
                    z[i] = d;
                }
            }
        }
    }
    z
}

#[allow(clippy::too_many_arguments)]
pub fn project(
    layer: &mut [Px],
    tw: u32,
    th: u32,
    tris: &[ProjTri],
    stencil: &Stencil,
    vw: u32,
    vh: u32,
    eye: [f32; 3],
    to_screen: &dyn Fn([f32; 3]) -> Option<[f32; 3]>,
    opts: &Options,
    bias: f32,
) -> Report {
    let z = depth_buffer(tris, vw, vh, to_screen);
    let mut rep = Report::default();
    let cos_max = opts.max_angle.clamp(0.0, 90.0).to_radians().cos();
    let mut best = vec![-1.0f32; (tw * th) as usize];
    let mut col = vec![[0.0f32; 4]; (tw * th) as usize];
    for t in tris.iter().filter(|t| t.target) {
        if opts.protect.contains(&t.face) || opts.only.as_ref().is_some_and(|o| !o.contains(&t.face)) {
            continue;
        }
        let c: [f32; 3] = std::array::from_fn(|k| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3.0);
        let to_eye: [f32; 3] = std::array::from_fn(|k| eye[k] - c[k]);
        let (nl, el) = (t.normal.iter().map(|x| x * x).sum::<f32>().sqrt(), to_eye.iter().map(|x| x * x).sum::<f32>().sqrt());
        if nl < 1e-12 || el < 1e-12 {
            continue;
        }
        let facing = (0..3).map(|k| t.normal[k] * to_eye[k]).sum::<f32>() / (nl * el);
        if facing <= cos_max.max(1e-4) {
            rep.turned_away += 1;
            continue;
        }
        let w_angle = if opts.fade { ((facing - cos_max) / (1.0 - cos_max).max(1e-4)).clamp(0.0, 1.0).sqrt() } else { 1.0 };
        let Some(s) = t.pos.iter().map(|p| to_screen(*p)).collect::<Option<Vec<_>>>() else { continue };
        let q: Vec<[f32; 2]> = t.uv.iter().map(|u| [u[0] * tw as f32, u[1] * th as f32]).collect();
        let area = edge(q[0], q[1], q[2]);
        if area.abs() < 1e-9 {
            continue;
        }
        let (mnx, mxx) = (q.iter().map(|p| p[0]).fold(f32::MAX, f32::min), q.iter().map(|p| p[0]).fold(f32::MIN, f32::max));
        let (mny, mxy) = (q.iter().map(|p| p[1]).fold(f32::MAX, f32::min), q.iter().map(|p| p[1]).fold(f32::MIN, f32::max));
        if (mxx - mnx) * (mxy - mny) > 16_000_000.0 {
            continue;
        }
        let mut any = false;
        let mut hidden_any = false;
        for y in mny.floor() as i64..mxy.ceil() as i64 {
            for x in mnx.floor() as i64..mxx.ceil() as i64 {
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let (w0, w1, w2) = (edge(q[1], q[2], p) / area, edge(q[2], q[0], p) / area, edge(q[0], q[1], p) / area);
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }
                let pos: [f32; 3] = std::array::from_fn(|k| t.pos[0][k] * w0 + t.pos[1][k] * w1 + t.pos[2][k] * w2);
                let Some(sp) = to_screen(pos) else { continue };
                let (sx, sy) = (sp[0], sp[1]);
                if sx < 0.0 || sy < 0.0 || sx >= vw as f32 || sy >= vh as f32 {
                    continue;
                }
                let zi = (sy as u32 * vw + sx as u32) as usize;
                let near = [-1i32, 0, 1].iter().flat_map(|&dy| [-1i32, 0, 1].map(move |dx| (dx, dy))).filter_map(|(dx, dy)| {
                    let (xx, yy) = (sx as i32 + dx, sy as i32 + dy);
                    (xx >= 0 && yy >= 0 && xx < vw as i32 && yy < vh as i32).then(|| z[(yy as u32 * vw + xx as u32) as usize])
                }).filter(|d| d.is_finite()).fold(f32::NEG_INFINITY, f32::max);
                let near = if near.is_finite() { near } else { z[zi] };
                if sp[2] > near + bias {
                    hidden_any = true;
                    continue;
                }
                let sc = stencil.sample(sx, sy, vw as f32, vh as f32);
                let wgt = sc[3] * stencil.opacity * w_angle;
                if wgt <= 0.0 {
                    continue;
                }
                let tx = x.rem_euclid(tw as i64) as u32;
                let ty = y.rem_euclid(th as i64) as u32;
                let i = (ty * tw + tx) as usize;
                if wgt > best[i] {
                    best[i] = wgt;
                    col[i] = [sc[0], sc[1], sc[2], wgt];
                    any = true;
                }
            }
        }
        let _ = s;
        if any {
            rep.faces += 1;
        } else if hidden_any {
            rep.hidden += 1;
        }
    }
    let mut filled: Vec<bool> = best.iter().map(|&b| b > 0.0).collect();
    for _ in 0..opts.padding {
        let prev = filled.clone();
        let src = col.clone();
        for y in 0..th {
            for x in 0..tw {
                let i = (y * tw + x) as usize;
                if prev[i] {
                    continue;
                }
                let mut acc = [0.0f32; 4];
                let mut n = 0.0;
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (xx, yy) = (x as i32 + dx, y as i32 + dy);
                    if xx < 0 || yy < 0 || xx >= tw as i32 || yy >= th as i32 {
                        continue;
                    }
                    let j = (yy as u32 * tw + xx as u32) as usize;
                    if prev[j] {
                        for k in 0..4 {
                            acc[k] += src[j][k];
                        }
                        n += 1.0;
                    }
                }
                if n > 0.0 {
                    col[i] = acc.map(|v| v / n);
                    filled[i] = true;
                }
            }
        }
    }
    for (i, f) in filled.iter().enumerate() {
        if *f {
            let c = col[i];
            layer[i] = over(layer[i], [c[0], c[1], c[2], 1.0], c[3], Blend::Normal);
            if best[i] > 0.0 {
                rep.texels += 1;
            }
        }
    }
    rep
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam(p: [f32; 3]) -> Option<[f32; 3]> {
        Some([(p[0] + 1.0) * 50.0, (1.0 - p[1]) * 50.0, 10.0 - p[2]])
    }

    fn quad(z: f32, uv0: f32, face: usize, normal_z: f32) -> [ProjTri; 2] {
        let p = [[-1.0, 1.0, z], [1.0, 1.0, z], [1.0, -1.0, z], [-1.0, -1.0, z]];
        let u = [[uv0, 0.0], [uv0 + 0.5, 0.0], [uv0 + 0.5, 1.0], [uv0, 1.0]];
        [
            ProjTri { uv: [u[0], u[1], u[2]], pos: [p[0], p[1], p[2]], normal: [0.0, 0.0, normal_z], face, target: true },
            ProjTri { uv: [u[0], u[2], u[3]], pos: [p[0], p[2], p[3]], normal: [0.0, 0.0, normal_z], face: face + 1, target: true },
        ]
    }

    fn red() -> Stencil {
        let mut s = Stencil::new(2, 2, vec![[1.0, 0.0, 0.0, 1.0]; 4]);
        s.size = 1.0;
        s
    }

    #[test]
    fn a_facing_quad_gets_the_picture() {
        let tris = quad(0.0, 0.0, 0, 1.0);
        let mut layer = vec![[0.0f32; 4]; 32 * 16];
        let r = project(&mut layer, 32, 16, &tris, &red(), 100, 100, [0.0, 0.0, 10.0], &cam, &Options::default(), 0.01);
        assert_eq!(r.faces, 2);
        assert!(layer[8 * 32 + 4][0] == 1.0 && layer[8 * 32 + 4][3] > 0.99, "{:?}", layer[8 * 32 + 4]);
        assert_eq!(layer[8 * 32 + 28][3], 0.0);
    }

    #[test]
    fn turned_away_and_hidden_faces_get_nothing() {
        let mut tris = quad(1.0, 0.0, 0, 1.0).to_vec();
        tris.extend(quad(-1.0, 0.5, 2, 1.0));
        let mut layer = vec![[0.0f32; 4]; 32 * 16];
        let r = project(&mut layer, 32, 16, &tris, &red(), 100, 100, [0.0, 0.0, 10.0], &cam, &Options { padding: 0, ..Default::default() }, 0.01);
        assert_eq!(r.faces, 2);
        assert_eq!(r.hidden, 2);
        assert_eq!(layer[8 * 32 + 24][3], 0.0, "the hidden quad stays clean");
        let tris = quad(0.0, 0.0, 0, -1.0);
        let mut layer = vec![[0.0f32; 4]; 32 * 16];
        let r = project(&mut layer, 32, 16, &tris, &red(), 100, 100, [0.0, 0.0, 10.0], &cam, &Options::default(), 0.01);
        assert_eq!((r.faces, r.turned_away), (0, 2));
    }

    #[test]
    fn only_and_protect() {
        let tris = quad(0.0, 0.0, 0, 1.0);
        let mut layer = vec![[0.0f32; 4]; 32 * 16];
        let o = Options { protect: [1usize].into_iter().collect(), padding: 0, ..Default::default() };
        let r = project(&mut layer, 32, 16, &tris, &red(), 100, 100, [0.0, 0.0, 10.0], &cam, &o, 0.01);
        assert_eq!(r.faces, 1);
        assert_eq!(layer[14 * 32 + 1][3], 0.0);
        assert!(layer[32 + 14][3] > 0.99);
    }

    #[test]
    fn stencil_placement() {
        let mut s = red();
        s.size = 0.5;
        s.center = [0.25, 0.5];
        assert_eq!(s.sample(10.0, 50.0, 100.0, 100.0)[3], 1.0);
        assert_eq!(s.sample(60.0, 50.0, 100.0, 100.0)[3], 0.0);
        let c = s.corners(100.0, 100.0);
        assert!((c[0][0] - 0.0).abs() < 1e-4 && (c[2][0] - 50.0).abs() < 1e-4);
    }
}
