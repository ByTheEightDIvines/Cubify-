use crate::bmdw::{AlphaMode, BuildMaterial, BuildMesh, BuildModel, BuildTexture};

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Box { size: [f32; 3] },
    Cylinder { radius: f32, height: f32, segments: u32 },
    Cone { radius: f32, height: f32, segments: u32 },
    Sphere { radius: f32, segments: u32, rings: u32 },
    Plane { size: [f32; 2] },
    Wedge { size: [f32; 3] },
    Torus { radius: f32, tube: f32, segments: u32, sides: u32 },
}

impl Shape {
    pub fn kind(&self) -> &'static str {
        match self {
            Shape::Box { .. } => "box",
            Shape::Cylinder { .. } => "cylinder",
            Shape::Cone { .. } => "cone",
            Shape::Sphere { .. } => "sphere",
            Shape::Plane { .. } => "plane",
            Shape::Wedge { .. } => "wedge",
            Shape::Torus { .. } => "torus",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub id: u32,
    pub name: String,
    pub shape: Shape,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    pub scale: [f32; 3],
    pub color: [u8; 4],
    pub texture: Option<String>,
    pub tile: f32,
    pub hidden: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Workshop {
    pub name: String,
    pub parts: Vec<Part>,
    pub next_id: u32,
    undo: Vec<Vec<Part>>,
    redo: Vec<Vec<Part>>,
    pub textures: Vec<BuildTexture>,
    pub cull: u8,
}

pub const BUILTIN: [&str; 8] = ["wood", "planks", "stone", "brick", "metal", "fabric", "grass", "white"];

impl Workshop {
    pub fn new(name: &str) -> Self {
        Self { name: name.to_string(), next_id: 1, ..Default::default() }
    }

    pub fn checkpoint(&mut self) {
        self.undo.push(self.parts.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(p) => {
                self.redo.push(std::mem::replace(&mut self.parts, p));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(p) => {
                self.undo.push(std::mem::replace(&mut self.parts, p));
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    pub fn add(&mut self, mut p: Part) -> u32 {
        self.checkpoint();
        p.id = self.next_id;
        self.next_id += 1;
        if p.name.is_empty() {
            p.name = format!("{}{}", p.shape.kind(), p.id);
        }
        self.parts.push(p);
        self.next_id - 1
    }

    pub fn find(&self, id: u32) -> Option<usize> {
        self.parts.iter().position(|p| p.id == id)
    }

    pub fn find_any(&self, key: &str) -> Option<usize> {
        key.parse::<u32>().ok().and_then(|id| self.find(id)).or_else(|| self.parts.iter().position(|p| p.name == key))
    }

    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let m = self.to_model();
        let mut it = m.meshes.iter().flat_map(|m| m.positions.iter());
        let first = *it.next()?;
        let (mut lo, mut hi) = (first, first);
        for p in it {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        Some((lo, hi))
    }

    fn texture(&self, name: &str) -> Option<BuildTexture> {
        if let Some(t) = self.textures.iter().find(|t| t.name.eq_ignore_ascii_case(name)) {
            return Some(t.clone());
        }
        builtin_texture(name)
    }

    pub fn to_model(&self) -> BuildModel {
        let mut model = BuildModel::default();
        let mut keys: Vec<(Option<String>, AlphaMode)> = Vec::new();
        for p in self.parts.iter().filter(|p| !p.hidden) {
            let tobj = p.texture.as_ref().and_then(|t| self.texture(t));
            let tex = tobj.as_ref().map(|t| t.name.clone());
            let tex_alpha = tobj.as_ref().is_some_and(|t| t.rgba.chunks(4).any(|c| c[3] < 255));
            let alpha = if p.color[3] < 255 {
                AlphaMode::Blend
            } else if tex_alpha {
                AlphaMode::Cutout
            } else {
                AlphaMode::Opaque
            };
            let key = (tex.clone(), alpha);
            let mi = match keys.iter().position(|k| *k == key) {
                Some(i) => i,
                None => {
                    keys.push(key);
                    let ti = tex.as_ref().map(|n| match model.textures.iter().position(|t| &t.name == n) {
                        Some(i) => i,
                        None => {
                            model.textures.push(tobj.clone().expect("named above"));
                            model.textures.len() - 1
                        }
                    });
                    let base = self.name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>();
                    let what = tex.clone().map(|t| t.trim_start_matches("cubify_").to_string()).unwrap_or_else(|| "color".into());
                    let suffix = match alpha {
                        AlphaMode::Opaque => "",
                        AlphaMode::Cutout => "_cut",
                        AlphaMode::Blend => "_xlu",
                    };
                    model.materials.push(BuildMaterial { name: format!("{base}_{what}{suffix}"), texture: ti, cull: self.cull, alpha });
                    model.meshes.push(BuildMesh { material: model.materials.len() - 1, ..Default::default() });
                    model.materials.len() - 1
                }
            };
            let mesh = model.meshes.iter_mut().find(|m| m.material == mi).expect("made above");
            append_part(mesh, p);
        }
        model
    }
}

pub fn part(shape: Shape) -> Part {
    Part { id: 0, name: String::new(), shape, pos: [0.0; 3], rot: [0.0; 3], scale: [1.0; 3], color: [255; 4], texture: None, tile: 100.0, hidden: false }
}

#[derive(Default)]
struct Local {
    p: Vec<[f32; 3]>,
    n: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    t: Vec<[u32; 3]>,
}

impl Local {
    fn quad(&mut self, c: [[f32; 3]; 4], n: [f32; 3], uv: [[f32; 2]; 4]) {
        let b = self.p.len() as u32;
        for k in 0..4 {
            self.p.push(c[k]);
            self.n.push(n);
            self.uv.push(uv[k]);
        }
        self.t.push([b, b + 1, b + 2]);
        self.t.push([b, b + 2, b + 3]);
    }
    fn tri(&mut self, c: [[f32; 3]; 3], n: [f32; 3], uv: [[f32; 2]; 3]) {
        let b = self.p.len() as u32;
        for k in 0..3 {
            self.p.push(c[k]);
            self.n.push(n);
            self.uv.push(uv[k]);
        }
        self.t.push([b, b + 1, b + 2]);
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt();
    if l > 1e-12 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn face(l: &mut Local, c: [[f32; 3]; 4]) {
    let n = norm(cross(sub(c[1], c[0]), sub(c[3], c[0])));
    let u = norm(sub(c[1], c[0]));
    let v = cross(n, u);
    let uv = c.map(|p| [dot(sub(p, c[0]), u), -dot(sub(p, c[0]), v)]);
    l.quad(c, n, uv);
}

fn shape_mesh(s: &Shape) -> Local {
    let mut l = Local::default();
    match *s {
        Shape::Box { size } => {
            let [x, y, z] = size.map(|v| v.abs() / 2.0);
            let c = |sx: f32, sy: f32, sz: f32| [sx * x, sy * y, sz * z];
            face(&mut l, [c(-1., -1., 1.), c(1., -1., 1.), c(1., 1., 1.), c(-1., 1., 1.)]);
            face(&mut l, [c(1., -1., -1.), c(-1., -1., -1.), c(-1., 1., -1.), c(1., 1., -1.)]);
            face(&mut l, [c(1., -1., 1.), c(1., -1., -1.), c(1., 1., -1.), c(1., 1., 1.)]);
            face(&mut l, [c(-1., -1., -1.), c(-1., -1., 1.), c(-1., 1., 1.), c(-1., 1., -1.)]);
            face(&mut l, [c(-1., 1., 1.), c(1., 1., 1.), c(1., 1., -1.), c(-1., 1., -1.)]);
            face(&mut l, [c(-1., -1., -1.), c(1., -1., -1.), c(1., -1., 1.), c(-1., -1., 1.)]);
        }
        Shape::Plane { size } => {
            let (x, z) = (size[0].abs() / 2.0, size[1].abs() / 2.0);
            face(&mut l, [[-x, 0.0, z], [x, 0.0, z], [x, 0.0, -z], [-x, 0.0, -z]]);
        }
        Shape::Wedge { size } => {
            let [x, y, z] = size.map(|v| v.abs() / 2.0);
            face(&mut l, [[-x, -y, -z], [x, -y, -z], [x, -y, z], [-x, -y, z]]);
            face(&mut l, [[x, -y, -z], [-x, -y, -z], [-x, y, -z], [x, y, -z]]);
            face(&mut l, [[-x, -y, z], [x, -y, z], [x, y, -z], [-x, y, -z]]);
            for sx in [-1.0f32, 1.0] {
                let c = [[sx * x, -y, z], [sx * x, -y, -z], [sx * x, y, -z]];
                let c = if sx > 0.0 { c } else { [c[0], c[2], c[1]] };
                let n = norm(cross(sub(c[1], c[0]), sub(c[2], c[0])));
                l.tri(c, n, c.map(|p| [p[2], -p[1]]));
            }
        }
        Shape::Cylinder { radius, height, segments } | Shape::Cone { radius, height, segments } => {
            let cone = matches!(s, Shape::Cone { .. });
            let n = segments.clamp(3, 64);
            let (r, h) = (radius.abs(), height.abs() / 2.0);
            let rt = if cone { 0.0 } else { r };
            let circ = std::f32::consts::TAU * r;
            let slope = if cone { r / (2.0 * h).max(1e-6) } else { 0.0 };
            for i in 0..n {
                let (a0, a1) = (i as f32 / n as f32 * std::f32::consts::TAU, (i + 1) as f32 / n as f32 * std::f32::consts::TAU);
                let (s0, c0, s1, c1) = (a0.sin(), a0.cos(), a1.sin(), a1.cos());
                let (u0, u1) = (i as f32 / n as f32 * circ, (i + 1) as f32 / n as f32 * circ);
                let b = l.p.len() as u32;
                let side = [[r * s0, -h, r * c0], [r * s1, -h, r * c1], [rt * s1, h, rt * c1], [rt * s0, h, rt * c0]];
                let nn = [norm([s0, slope, c0]), norm([s1, slope, c1]), norm([s1, slope, c1]), norm([s0, slope, c0])];
                let uv = [[u0, h], [u1, h], [u1, -h], [u0, -h]];
                for k in 0..4 {
                    l.p.push(side[k]);
                    l.n.push(nn[k]);
                    l.uv.push(uv[k]);
                }
                l.t.push([b, b + 1, b + 2]);
                if !cone {
                    l.t.push([b, b + 2, b + 3]);
                }
                l.tri([[0.0, -h, 0.0], [r * s1, -h, r * c1], [r * s0, -h, r * c0]], [0.0, -1.0, 0.0], [[0.0, 0.0], [r * s1, r * c1], [r * s0, r * c0]]);
                if !cone {
                    l.tri([[0.0, h, 0.0], [r * s0, h, r * c0], [r * s1, h, r * c1]], [0.0, 1.0, 0.0], [[0.0, 0.0], [r * s0, -r * c0], [r * s1, -r * c1]]);
                }
            }
        }
        Shape::Sphere { radius, segments, rings } => {
            let (ns, nr) = (segments.clamp(3, 64), rings.clamp(2, 48));
            let r = radius.abs();
            let circ = std::f32::consts::TAU * r;
            for j in 0..=nr {
                let v = j as f32 / nr as f32;
                let phi = v * std::f32::consts::PI;
                for i in 0..=ns {
                    let u = i as f32 / ns as f32;
                    let th = u * std::f32::consts::TAU;
                    let d = [phi.sin() * th.sin(), phi.cos(), phi.sin() * th.cos()];
                    l.p.push([d[0] * r, d[1] * r, d[2] * r]);
                    l.n.push(d);
                    l.uv.push([u * circ, v * circ / 2.0]);
                }
            }
            for j in 0..nr {
                for i in 0..ns {
                    let a = j * (ns + 1) + i;
                    let b = a + ns + 1;
                    if j != 0 {
                        l.t.push([a, b, a + 1]);
                    }
                    if j != nr - 1 {
                        l.t.push([a + 1, b, b + 1]);
                    }
                }
            }
        }
        Shape::Torus { radius, tube, segments, sides } => {
            let (ns, nt) = (segments.clamp(3, 96), sides.clamp(3, 48));
            let (rr, tr) = (radius.abs(), tube.abs());
            for i in 0..=ns {
                let u = i as f32 / ns as f32 * std::f32::consts::TAU;
                for j in 0..=nt {
                    let v = j as f32 / nt as f32 * std::f32::consts::TAU;
                    let c = [u.sin() * rr, 0.0, u.cos() * rr];
                    let d = [u.sin() * v.cos(), v.sin(), u.cos() * v.cos()];
                    l.p.push([c[0] + d[0] * tr, d[1] * tr, c[2] + d[2] * tr]);
                    l.n.push(d);
                    l.uv.push([i as f32 / ns as f32 * std::f32::consts::TAU * rr, j as f32 / nt as f32 * std::f32::consts::TAU * tr]);
                }
            }
            for i in 0..ns {
                for j in 0..nt {
                    let a = i * (nt + 1) + j;
                    let b = a + nt + 1;
                    l.t.push([a, b, a + 1]);
                    l.t.push([a + 1, b, b + 1]);
                }
            }
        }
    }
    l
}

pub fn rot_matrix(deg: [f32; 3]) -> [[f32; 3]; 3] {
    let [x, y, z] = deg.map(|d| d.to_radians());
    let (sx, cx, sy, cy, sz, cz) = (x.sin(), x.cos(), y.sin(), y.cos(), z.sin(), z.cos());
    let rx = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
    let ry = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
    let rz = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
    let mul = |a: [[f32; 3]; 3], b: [[f32; 3]; 3]| {
        let mut o = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                o[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
            }
        }
        o
    };
    mul(rz, mul(ry, rx))
}

fn mv(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}

fn append_part(mesh: &mut BuildMesh, p: &Part) {
    let l = shape_mesh(&p.shape);
    let r = rot_matrix(p.rot);
    let s = p.scale.map(|v| if v.abs() < 1e-6 { 1e-6 } else { v });
    let flip = s[0] * s[1] * s[2] < 0.0;
    let tile = if p.tile.abs() < 1e-3 { 100.0 } else { p.tile.abs() };
    let base = mesh.positions.len() as u32;
    for k in 0..l.p.len() {
        let q = l.p[k];
        let w = mv(&r, [q[0] * s[0], q[1] * s[1], q[2] * s[2]]);
        mesh.positions.push([w[0] + p.pos[0], w[1] + p.pos[1], w[2] + p.pos[2]]);
        let n = l.n[k];
        mesh.normals.push(norm(mv(&r, [n[0] / s[0], n[1] / s[1], n[2] / s[2]])));
        mesh.colors.push(p.color);
        let avg = (s[0].abs() + s[1].abs() + s[2].abs()) / 3.0;
        mesh.uvs.push([l.uv[k][0] * avg / tile, l.uv[k][1] * avg / tile]);
    }
    for t in &l.t {
        let t = if flip { [t[0], t[2], t[1]] } else { *t };
        mesh.tris.push([t[0] + base, t[1] + base, t[2] + base]);
    }
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}

fn noise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let g = |i: i32, j: i32| hash(i.rem_euclid(period), j.rem_euclid(period), seed);
    let a = g(x0, y0) + (g(x0 + 1, y0) - g(x0, y0)) * s(fx);
    let b = g(x0, y0 + 1) + (g(x0 + 1, y0 + 1) - g(x0, y0 + 1)) * s(fx);
    a + (b - a) * s(fy)
}

pub fn builtin_texture(name: &str) -> Option<BuildTexture> {
    let key = name.to_ascii_lowercase();
    if !BUILTIN.contains(&key.as_str()) {
        return None;
    }
    let n = 64usize;
    let mut rgba = vec![255u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 / n as f32, y as f32 / n as f32);
            let c: [f32; 3] = match key.as_str() {
                "wood" => {
                    let g = (fx * 6.0 + noise(fx * 4.0, fy * 16.0, 4, 1) * 1.6) * std::f32::consts::TAU;
                    let t = 0.5 + 0.5 * g.sin();
                    let k = 0.82 + 0.18 * t - 0.08 * noise(fx * 32.0, fy * 4.0, 32, 2);
                    [150.0 * k, 102.0 * k, 60.0 * k]
                }
                "planks" => {
                    let board = (fx * 4.0).floor();
                    let seam = (fx * 4.0).fract() < 0.05 || ((fy + board * 0.37).fract() < 0.03);
                    let g = 0.85 + 0.15 * ((fy * 3.0 + noise(fx * 8.0, fy * 8.0, 8, 3)) * std::f32::consts::TAU * 2.0).sin() - 0.1 * hash(board as i32, 0, 4);
                    if seam {
                        [60.0, 40.0, 25.0]
                    } else {
                        [158.0 * g, 112.0 * g, 70.0 * g]
                    }
                }
                "stone" => {
                    let v = 0.6 * noise(fx * 8.0, fy * 8.0, 8, 5) + 0.4 * noise(fx * 16.0, fy * 16.0, 16, 6);
                    let k = 0.65 + 0.45 * v;
                    [128.0 * k, 126.0 * k, 120.0 * k]
                }
                "brick" => {
                    let row = (fy * 8.0).floor();
                    let off = if row as i32 % 2 == 0 { 0.0 } else { 0.125 };
                    let mortar = (fy * 8.0).fract() < 0.12 || ((fx + off) * 4.0).fract() < 0.06;
                    if mortar {
                        [190.0, 185.0, 170.0]
                    } else {
                        let k = 0.85 + 0.25 * noise(fx * 16.0, fy * 16.0, 16, 7);
                        [150.0 * k, 70.0 * k, 50.0 * k]
                    }
                }
                "metal" => {
                    let k = 0.8 + 0.1 * noise(fx * 2.0, fy * 32.0, 2, 8) + 0.06 * hash(x as i32, y as i32, 9);
                    [160.0 * k, 165.0 * k, 172.0 * k]
                }
                "fabric" => {
                    let w = if (x / 2 + y / 2) % 2 == 0 { 1.0 } else { 0.88 };
                    let k = w * (0.9 + 0.1 * noise(fx * 8.0, fy * 8.0, 8, 10));
                    [170.0 * k, 160.0 * k, 140.0 * k]
                }
                "grass" => {
                    let k = 0.7 + 0.4 * noise(fx * 16.0, fy * 16.0, 16, 11) * (0.8 + 0.2 * hash(x as i32, y as i32, 12));
                    [80.0 * k, 130.0 * k, 50.0 * k]
                }
                _ => [255.0, 255.0, 255.0],
            };
            let i = (y * n + x) * 4;
            for k in 0..3 {
                rgba[i + k] = c[k].clamp(0.0, 255.0) as u8;
            }
        }
    }
    Some(BuildTexture { name: format!("cubify_{key}"), width: n as u16, height: n as u16, rgba, wrap: 1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{bmd, bmdw};

    fn chair() -> Workshop {
        let mut w = Workshop::new("chair");
        let mut seat = part(Shape::Box { size: [60.0, 6.0, 60.0] });
        seat.pos = [0.0, 50.0, 0.0];
        seat.texture = Some("wood".into());
        w.add(seat);
        for (x, z) in [(-25.0, -25.0), (25.0, -25.0), (-25.0, 25.0), (25.0, 25.0)] {
            let mut leg = part(Shape::Cylinder { radius: 3.0, height: 47.0, segments: 8 });
            leg.pos = [x, 23.5, z];
            leg.texture = Some("wood".into());
            w.add(leg);
        }
        let mut back = part(Shape::Box { size: [60.0, 50.0, 5.0] });
        back.pos = [0.0, 78.0, -27.5];
        back.color = [200, 60, 60, 255];
        w.add(back);
        w
    }

    #[test]
    fn a_chair_writes_and_reads_back() {
        let w = chair();
        assert_eq!(w.parts.len(), 6);
        let m = w.to_model();
        assert_eq!(m.materials.len(), 2);
        let d = bmdw::write(&m).unwrap();
        let b = bmd::read(&d, "chair.bmd").unwrap();
        assert_eq!(b.materials.len(), 2);
        let (lo, hi) = w.bounds().unwrap();
        assert!((lo[1] - 0.0).abs() < 0.01 && (hi[1] - 103.0).abs() < 0.01, "{lo:?} {hi:?}");
        let geo = b.build_geometry();
        let tris: usize = geo.iter().map(|g| g.positions.len() / 3).sum();
        let want: usize = m.meshes.iter().map(|m| m.tris.len()).sum();
        assert_eq!(tris, want);
    }

    #[test]
    fn undo_redo() {
        let mut w = chair();
        let n = w.parts.len();
        assert!(w.undo());
        assert_eq!(w.parts.len(), n - 1);
        assert!(w.redo());
        assert_eq!(w.parts.len(), n);
    }

    #[test]
    fn outward_normals_and_winding() {
        for s in [
            Shape::Box { size: [10.0, 20.0, 30.0] },
            Shape::Cylinder { radius: 5.0, height: 10.0, segments: 12 },
            Shape::Cone { radius: 5.0, height: 10.0, segments: 12 },
            Shape::Sphere { radius: 5.0, segments: 12, rings: 8 },
            Shape::Plane { size: [10.0, 10.0] },
            Shape::Wedge { size: [10.0, 10.0, 10.0] },
            Shape::Torus { radius: 10.0, tube: 2.0, segments: 16, sides: 8 },
        ] {
            for scale in [[1.0, 1.0, 1.0], [-1.0, 2.0, 1.0]] {
                let mut p = part(s.clone());
                p.scale = scale;
                p.rot = [20.0, 30.0, 40.0];
                let mut m = BuildMesh::default();
                append_part(&mut m, &p);
                for t in &m.tris {
                    let [a, b, c] = t.map(|i| m.positions[i as usize]);
                    let fnrm = cross(sub(b, a), sub(c, a));
                    if dot(fnrm, fnrm) < 1e-10 {
                        continue;
                    }
                    let vn = m.normals[t[0] as usize];
                    let vn = [vn[0] + m.normals[t[1] as usize][0] + m.normals[t[2] as usize][0], vn[1] + m.normals[t[1] as usize][1] + m.normals[t[2] as usize][1], vn[2] + m.normals[t[1] as usize][2] + m.normals[t[2] as usize][2]];
                    assert!(dot(fnrm, vn) > 0.0, "{} scale {:?}: a triangle faces against its normals", s.kind(), scale);
                }
            }
        }
    }

    #[test]
    fn builtins_exist() {
        for n in BUILTIN {
            let t = builtin_texture(n).unwrap();
            assert_eq!(t.rgba.len(), 64 * 64 * 4);
        }
        assert!(builtin_texture("nope").is_none());
    }
}
