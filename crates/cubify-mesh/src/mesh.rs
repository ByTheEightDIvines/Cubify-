use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use cubify_formats::bmdedit::{EditModel, EditShape, EditVertex, Skin};

pub type V3 = [f32; 3];

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn scale(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
pub fn norm(a: V3) -> V3 {
    let l = len(a);
    if l < 1e-12 {
        [0.0, 0.0, 0.0]
    } else {
        scale(a, 1.0 / l)
    }
}
pub fn lerp3(a: V3, b: V3, t: f32) -> V3 {
    add(a, scale(sub(b, a), t))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Corner {
    pub shape: u32,
    pub point: u32,
    pub nrm: V3,
    pub c0: [f32; 4],
    pub c1: [f32; 4],
    pub uv: [[f32; 2]; 8],
    pub skin: Skin,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tri {
    pub shape: u32,
    pub c: [u32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelMode {
    #[default]
    Vertex,
    Edge,
    Face,
}

#[derive(Debug, Clone)]
pub struct Mesh {
    pub points: Arc<Vec<V3>>,
    pub corners: Arc<Vec<Corner>>,
    pub tris: Arc<Vec<Tri>>,
    pub sel: Arc<Vec<bool>>,
    pub dirty: Arc<Vec<bool>>,
    pub mode: SelMode,
    pub winding: f32,
    pub shape_count: usize,
    pub seams: Arc<HashSet<(u32, u32)>>,
}

fn key(p: V3) -> [i64; 3] {
    p.map(|x| (x as f64 * 1e4).round() as i64)
}

impl Mesh {
    pub fn from_edit(e: &EditModel) -> Mesh {
        let mut points = Vec::new();
        let mut map: HashMap<[i64; 3], u32> = HashMap::new();
        let mut corners = Vec::new();
        let mut tris = Vec::new();
        for (si, s) in e.shapes.iter().enumerate() {
            let base = corners.len() as u32;
            for v in &s.verts {
                let pi = *map.entry(key(v.pos)).or_insert_with(|| {
                    points.push(v.pos);
                    (points.len() - 1) as u32
                });
                corners.push(Corner { shape: si as u32, point: pi, nrm: v.nrm, c0: v.c0, c1: v.c1, uv: v.uv, skin: v.skin.clone() });
            }
            for t in &s.tris {
                tris.push(Tri { shape: si as u32, c: [base + t[0], base + t[1], base + t[2]] });
            }
        }
        let n = points.len();
        let mut m = Mesh {
            points: Arc::new(points),
            corners: Arc::new(corners),
            tris: Arc::new(tris),
            sel: Arc::new(vec![false; n]),
            dirty: Arc::new(vec![false; n]),
            mode: SelMode::Vertex,
            winding: 1.0,
            shape_count: e.shapes.len(),
            seams: Arc::new(HashSet::new()),
        };
        m.seams = Arc::new(m.uv_splits(0));
        let mut score = 0f64;
        for t in m.tris.iter() {
            let g = m.tri_cross(t);
            let s: V3 = t.c.iter().fold([0.0; 3], |a, &c| add(a, m.corners[c as usize].nrm));
            score += dot(g, s) as f64;
        }
        m.winding = if score < 0.0 { -1.0 } else { 1.0 };
        m
    }

    pub fn to_edit(&self, template: &EditModel) -> EditModel {
        let normals = self.recomputed_normals();
        let mut shapes: Vec<EditShape> = template
            .shapes
            .iter()
            .map(|s| EditShape { matrix_type: s.matrix_type, has_normal: s.has_normal, has_c0: s.has_c0, has_c1: s.has_c1, has_uv: s.has_uv, verts: Vec::new(), tris: Vec::new() })
            .collect();
        let mut remap: Vec<Option<u32>> = vec![None; self.corners.len()];
        for t in self.tris.iter() {
            let s = t.shape as usize;
            if s >= shapes.len() {
                continue;
            }
            let mut idx = [0u32; 3];
            for k in 0..3 {
                let c = t.c[k] as usize;
                idx[k] = *remap[c].get_or_insert_with(|| {
                    let co = &self.corners[c];
                    shapes[s].verts.push(EditVertex {
                        pos: self.points[co.point as usize],
                        nrm: normals.get(&(c as u32)).copied().unwrap_or(co.nrm),
                        c0: co.c0,
                        c1: co.c1,
                        uv: co.uv,
                        skin: co.skin.clone(),
                    });
                    (shapes[s].verts.len() - 1) as u32
                });
            }
            shapes[s].tris.push(idx);
        }
        EditModel { shapes }
    }

    pub fn tri_cross(&self, t: &Tri) -> V3 {
        let p = |k: usize| self.points[self.corners[t.c[k] as usize].point as usize];
        cross(sub(p(1), p(0)), sub(p(2), p(0)))
    }

    pub fn tri_normal(&self, t: &Tri) -> V3 {
        scale(norm(self.tri_cross(t)), self.winding)
    }

    pub fn tri_points(&self, t: &Tri) -> [u32; 3] {
        t.c.map(|c| self.corners[c as usize].point)
    }

    fn recomputed_normals(&self) -> HashMap<u32, V3> {
        let mut out = HashMap::new();
        if !self.dirty.iter().any(|&d| d) {
            return out;
        }
        let group = |c: &Corner| (c.point, c.nrm.map(|x| (x * 1000.0).round() as i32));
        let mut sums: HashMap<(u32, [i32; 3]), V3> = HashMap::new();
        for t in self.tris.iter() {
            let pts = self.tri_points(t);
            if !pts.iter().any(|&p| self.dirty[p as usize]) {
                continue;
            }
            let n = scale(self.tri_cross(t), self.winding);
            for &c in &t.c {
                let co = &self.corners[c as usize];
                if self.dirty[co.point as usize] {
                    let e = sums.entry(group(co)).or_insert([0.0; 3]);
                    *e = add(*e, n);
                }
            }
        }
        for (i, co) in self.corners.iter().enumerate() {
            if self.dirty[co.point as usize] {
                if let Some(s) = sums.get(&group(co)) {
                    let n = norm(*s);
                    if len(n) > 0.5 {
                        out.insert(i as u32, n);
                    }
                }
            }
        }
        out
    }

    pub fn selected(&self) -> Vec<u32> {
        (0..self.points.len() as u32).filter(|&i| self.sel[i as usize]).collect()
    }

    pub fn selected_count(&self) -> usize {
        self.sel.iter().filter(|&&s| s).count()
    }

    pub fn face_selected(&self, t: &Tri) -> bool {
        self.tri_points(t).iter().all(|&p| self.sel[p as usize])
    }

    pub fn selected_faces(&self) -> Vec<usize> {
        (0..self.tris.len()).filter(|&i| self.face_selected(&self.tris[i])).collect()
    }

    pub fn set_selection(&mut self, pts: &[u32], extend: bool) {
        let s = Arc::make_mut(&mut self.sel);
        if !extend {
            s.iter_mut().for_each(|x| *x = false);
        }
        for &p in pts {
            if let Some(x) = s.get_mut(p as usize) {
                *x = true;
            }
        }
    }

    pub fn deselect(&mut self, pts: &[u32]) {
        let s = Arc::make_mut(&mut self.sel);
        for &p in pts {
            if let Some(x) = s.get_mut(p as usize) {
                *x = false;
            }
        }
    }

    pub fn select_all(&mut self) {
        Arc::make_mut(&mut self.sel).iter_mut().for_each(|x| *x = true);
    }
    pub fn select_none(&mut self) {
        Arc::make_mut(&mut self.sel).iter_mut().for_each(|x| *x = false);
    }
    pub fn select_invert(&mut self) {
        Arc::make_mut(&mut self.sel).iter_mut().for_each(|x| *x = !*x);
    }

    pub fn neighbours(&self) -> Vec<Vec<u32>> {
        let mut nb: Vec<Vec<u32>> = vec![Vec::new(); self.points.len()];
        for t in self.tris.iter() {
            let p = self.tri_points(t);
            for a in 0..3 {
                for b in 0..3 {
                    if a != b && !nb[p[a] as usize].contains(&p[b]) {
                        nb[p[a] as usize].push(p[b]);
                    }
                }
            }
        }
        nb
    }

    pub fn select_linked(&mut self) {
        let nb = self.neighbours();
        let mut q: VecDeque<u32> = self.selected().into();
        let s = Arc::make_mut(&mut self.sel);
        while let Some(p) = q.pop_front() {
            for &n in &nb[p as usize] {
                if !s[n as usize] {
                    s[n as usize] = true;
                    q.push_back(n);
                }
            }
        }
    }

    pub fn select_grow(&mut self) {
        let nb = self.neighbours();
        let add: Vec<u32> = self.selected().iter().flat_map(|&p| nb[p as usize].clone()).collect();
        self.set_selection(&add, true);
    }

    pub fn select_shrink(&mut self) {
        let nb = self.neighbours();
        let drop: Vec<u32> = self.selected().into_iter().filter(|&p| nb[p as usize].iter().any(|&n| !self.sel[n as usize])).collect();
        self.deselect(&drop);
    }

    pub fn mark_dirty(&mut self, pts: &[u32]) {
        let d = Arc::make_mut(&mut self.dirty);
        if d.len() < self.points.len() {
            d.resize(self.points.len(), false);
        }
        for &p in pts {
            if let Some(x) = d.get_mut(p as usize) {
                *x = true;
            }
        }
    }

    pub fn pivot(&self) -> V3 {
        let s = self.selected();
        if s.is_empty() {
            return [0.0; 3];
        }
        let sum = s.iter().fold([0.0; 3], |a, &p| add(a, self.points[p as usize]));
        scale(sum, 1.0 / s.len() as f32)
    }

    pub fn selection_normal(&self) -> V3 {
        let mut n = [0.0; 3];
        for t in self.tris.iter() {
            if self.tri_points(t).iter().any(|&p| self.sel[p as usize]) {
                n = add(n, scale(self.tri_cross(t), self.winding));
            }
        }
        let n = norm(n);
        if len(n) < 0.5 {
            [0.0, 1.0, 0.0]
        } else {
            n
        }
    }

    pub fn uv_splits(&self, set: usize) -> HashSet<(u32, u32)> {
        let mut first: HashMap<(u32, u32), ([f32; 2], [f32; 2], u32)> = HashMap::new();
        let mut out = HashSet::new();
        for t in self.tris.iter() {
            for k in 0..3 {
                let (ca, cb) = (&self.corners[t.c[k] as usize], &self.corners[t.c[(k + 1) % 3] as usize]);
                let (a, b) = (ca.point, cb.point);
                let key = if a < b { (a, b) } else { (b, a) };
                let (ua, ub) = if a < b { (ca.uv[set], cb.uv[set]) } else { (cb.uv[set], ca.uv[set]) };
                match first.get(&key) {
                    None => {
                        first.insert(key, (ua, ub, 1));
                    }
                    Some(&(fa, fb, _)) => {
                        let near = |x: [f32; 2], y: [f32; 2]| (x[0] - y[0]).abs() < 1e-5 && (x[1] - y[1]).abs() < 1e-5;
                        if !near(fa, ua) || !near(fb, ub) {
                            out.insert(key);
                        }
                    }
                }
            }
        }
        out
    }

    pub fn compact(&mut self) {
        let mut used_c = vec![false; self.corners.len()];
        for t in self.tris.iter() {
            t.c.iter().for_each(|&c| used_c[c as usize] = true);
        }
        let mut used_p = vec![false; self.points.len()];
        for (i, c) in self.corners.iter().enumerate() {
            if used_c[i] {
                used_p[c.point as usize] = true;
            }
        }
        let mut pmap = vec![u32::MAX; self.points.len()];
        let (mut pts, mut sel, mut dirty) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..self.points.len() {
            if used_p[i] {
                pmap[i] = pts.len() as u32;
                pts.push(self.points[i]);
                sel.push(self.sel[i]);
                dirty.push(self.dirty.get(i).copied().unwrap_or(false));
            }
        }
        let mut cmap = vec![u32::MAX; self.corners.len()];
        let mut cs = Vec::new();
        for (i, c) in self.corners.iter().enumerate() {
            if used_c[i] {
                cmap[i] = cs.len() as u32;
                let mut c = c.clone();
                c.point = pmap[c.point as usize];
                cs.push(c);
            }
        }
        let tris: Vec<Tri> = self.tris.iter().map(|t| Tri { shape: t.shape, c: t.c.map(|c| cmap[c as usize]) }).collect();
        let seams: HashSet<(u32, u32)> = self
            .seams
            .iter()
            .filter_map(|&(a, b)| {
                let (x, y) = (*pmap.get(a as usize)?, *pmap.get(b as usize)?);
                (x != u32::MAX && y != u32::MAX).then(|| if x < y { (x, y) } else { (y, x) })
            })
            .collect();
        self.seams = Arc::new(seams);
        self.points = Arc::new(pts);
        self.sel = Arc::new(sel);
        self.dirty = Arc::new(dirty);
        self.corners = Arc::new(cs);
        self.tris = Arc::new(tris);
    }

    pub fn add_point(&mut self, p: V3) -> u32 {
        Arc::make_mut(&mut self.points).push(p);
        Arc::make_mut(&mut self.sel).push(false);
        Arc::make_mut(&mut self.dirty).push(true);
        (self.points.len() - 1) as u32
    }

    pub fn clone_corner(&mut self, c: u32, p: u32) -> u32 {
        let mut co = self.corners[c as usize].clone();
        co.point = p;
        Arc::make_mut(&mut self.corners).push(co);
        (self.corners.len() - 1) as u32
    }

    pub fn mix_corner(&mut self, a: u32, b: u32, t: f32, p: u32) -> u32 {
        let (x, y) = (&self.corners[a as usize], &self.corners[b as usize]);
        let mut uv = x.uv;
        for k in 0..8 {
            uv[k] = [x.uv[k][0] + (y.uv[k][0] - x.uv[k][0]) * t, x.uv[k][1] + (y.uv[k][1] - x.uv[k][1]) * t];
        }
        let m4 = |a: [f32; 4], b: [f32; 4]| std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
        let skin = mix_skin(&x.skin, &y.skin, t);
        let co = Corner { shape: x.shape, point: p, nrm: norm(lerp3(x.nrm, y.nrm, t)), c0: m4(x.c0, y.c0), c1: m4(x.c1, y.c1), uv, skin };
        Arc::make_mut(&mut self.corners).push(co);
        (self.corners.len() - 1) as u32
    }

    pub fn corner_for(&mut self, p: u32, shape: u32) -> Option<u32> {
        let found = self.corners.iter().position(|c| c.point == p && c.shape == shape).or_else(|| self.corners.iter().position(|c| c.point == p))?;
        let mut co = self.corners[found].clone();
        co.shape = shape;
        Arc::make_mut(&mut self.corners).push(co);
        Some((self.corners.len() - 1) as u32)
    }
}

pub fn mix_skin(a: &Skin, b: &Skin, t: f32) -> Skin {
    let w = |s: &Skin| -> Vec<(u16, f32)> {
        match s {
            Skin::Rigid(j) => vec![(*j, 1.0)],
            Skin::Weights(v) => v.clone(),
        }
    };
    if a == b {
        return a.clone();
    }
    let mut out: Vec<(u16, f32)> = Vec::new();
    for (j, x) in w(a).into_iter().map(|(j, x)| (j, x * (1.0 - t))).chain(w(b).into_iter().map(|(j, x)| (j, x * t))) {
        match out.iter_mut().find(|e| e.0 == j) {
            Some(e) => e.1 += x,
            None => out.push((j, x)),
        }
    }
    out.retain(|e| e.1 > 1e-4);
    if out.len() == 1 {
        Skin::Rigid(out[0].0)
    } else {
        Skin::Weights(out)
    }
}

#[derive(Default)]
pub struct History {
    undo: Vec<(String, Mesh)>,
    redo: Vec<(String, Mesh)>,
}

impl History {
    pub const LIMIT: usize = 200;

    pub fn push(&mut self, label: &str, m: &Mesh) {
        self.undo.push((label.to_string(), m.clone()));
        if self.undo.len() > Self::LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self, m: &mut Mesh) -> Option<String> {
        let (label, prev) = self.undo.pop()?;
        self.redo.push((label.clone(), std::mem::replace(m, prev)));
        Some(label)
    }

    pub fn redo(&mut self, m: &mut Mesh) -> Option<String> {
        let (label, next) = self.redo.pop()?;
        self.undo.push((label.clone(), std::mem::replace(m, next)));
        Some(label)
    }

    pub fn can_undo(&self) -> Option<&str> {
        self.undo.last().map(|x| x.0.as_str())
    }
    pub fn can_redo(&self) -> Option<&str> {
        self.redo.last().map(|x| x.0.as_str())
    }
    pub fn len(&self) -> usize {
        self.undo.len()
    }
    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Falloff {
    #[default]
    Smooth,
    Sphere,
    Root,
    InverseSquare,
    Sharp,
    Linear,
    Constant,
}

impl Falloff {
    pub const ALL: [Falloff; 7] = [Falloff::Smooth, Falloff::Sphere, Falloff::Root, Falloff::InverseSquare, Falloff::Sharp, Falloff::Linear, Falloff::Constant];
    pub fn name(self) -> &'static str {
        match self {
            Falloff::Smooth => "Smooth",
            Falloff::Sphere => "Sphere",
            Falloff::Root => "Root",
            Falloff::InverseSquare => "Inverse square",
            Falloff::Sharp => "Sharp",
            Falloff::Linear => "Linear",
            Falloff::Constant => "Constant",
        }
    }
    pub fn weight(self, d: f32) -> f32 {
        let d = d.clamp(0.0, 1.0);
        let x = 1.0 - d;
        match self {
            Falloff::Smooth => 3.0 * x * x - 2.0 * x * x * x,
            Falloff::Sphere => (1.0 - d * d).max(0.0).sqrt(),
            Falloff::Root => x.sqrt(),
            Falloff::InverseSquare => x * (2.0 - x),
            Falloff::Sharp => x * x,
            Falloff::Linear => x,
            Falloff::Constant => 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Proportional {
    pub on: bool,
    pub radius: f32,
    pub falloff: Falloff,
    pub connected: bool,
}

impl Default for Proportional {
    fn default() -> Self {
        Self { on: false, radius: 20.0, falloff: Falloff::Smooth, connected: false }
    }
}

impl Mesh {
    pub fn weights(&self, prop: &Proportional) -> Vec<(u32, f32)> {
        let sel = self.selected();
        let mut out: Vec<(u32, f32)> = sel.iter().map(|&p| (p, 1.0)).collect();
        if !prop.on || prop.radius <= 0.0 || sel.is_empty() {
            return out;
        }
        let r = prop.radius;
        let dist: Vec<f32> = if prop.connected {
            let nb = self.neighbours();
            let mut d = vec![f32::MAX; self.points.len()];
            let mut q: VecDeque<u32> = VecDeque::new();
            for &p in &sel {
                d[p as usize] = 0.0;
                q.push_back(p);
            }
            while let Some(p) = q.pop_front() {
                for &n in &nb[p as usize] {
                    let nd = d[p as usize] + len(sub(self.points[n as usize], self.points[p as usize]));
                    if nd < d[n as usize] && nd <= r {
                        d[n as usize] = nd;
                        q.push_back(n);
                    }
                }
            }
            d
        } else {
            let cell = |p: V3| p.map(|x| (x / r).floor() as i64);
            let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
            for &p in &sel {
                grid.entry(cell(self.points[p as usize])).or_default().push(p);
            }
            self.points
                .iter()
                .map(|&q| {
                    let c = cell(q);
                    let mut best = f32::MAX;
                    for dx in -1..=1 {
                        for dy in -1..=1 {
                            for dz in -1..=1 {
                                if let Some(v) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                                    for &s in v {
                                        best = best.min(len(sub(q, self.points[s as usize])));
                                    }
                                }
                            }
                        }
                    }
                    best
                })
                .collect()
        };
        for (i, &d) in dist.iter().enumerate() {
            if !self.sel[i] && d < r {
                let w = prop.falloff.weight(d / r);
                if w > 1e-4 {
                    out.push((i as u32, w));
                }
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Xform {
    Move(V3),
    Rotate(V3, f32),
    Scale(V3),
}

pub fn rotate(v: V3, k: V3, a: f32) -> V3 {
    let (s, c) = a.sin_cos();
    add(add(scale(v, c), scale(cross(k, v), s)), scale(k, dot(k, v) * (1.0 - c)))
}

#[derive(Debug, Clone)]
pub struct Transform {
    base: Arc<Vec<V3>>,
    weights: Vec<(u32, f32)>,
    pivot: V3,
    mirror: Vec<Option<u32>>,
}

impl Mesh {
    pub fn begin_transform(&self, prop: &Proportional, x_mirror: bool, pivot: Option<V3>) -> Transform {
        let weights = self.weights(prop);
        let mirror = if x_mirror {
            let map: HashMap<[i64; 3], u32> = self.points.iter().enumerate().map(|(i, &p)| (key_coarse(p), i as u32)).collect();
            weights
                .iter()
                .map(|&(p, _)| {
                    let q = self.points[p as usize];
                    map.get(&key_coarse([-q[0], q[1], q[2]])).copied().filter(|&m| m != p)
                })
                .collect()
        } else {
            vec![None; weights.len()]
        };
        Transform { base: self.points.clone(), weights, pivot: pivot.unwrap_or_else(|| self.pivot()), mirror }
    }

    pub fn preview(&mut self, t: &Transform, x: Xform) {
        let pts = Arc::make_mut(&mut self.points);
        pts.clear();
        pts.extend_from_slice(&t.base);
        let apply = |p: V3, w: f32, mirrored: bool| -> V3 {
            let m = |v: V3| if mirrored { [-v[0], v[1], v[2]] } else { v };
            let piv = m(t.pivot);
            match x {
                Xform::Move(d) => add(p, scale(m(d), w)),
                Xform::Rotate(axis, a) => {
                    let ax = if mirrored { [axis[0], -axis[1], -axis[2]] } else { axis };
                    add(piv, rotate(sub(p, piv), norm(ax), a * w))
                }
                Xform::Scale(s) => {
                    let d = sub(p, piv);
                    add(piv, [d[0] * (1.0 + (s[0] - 1.0) * w), d[1] * (1.0 + (s[1] - 1.0) * w), d[2] * (1.0 + (s[2] - 1.0) * w)])
                }
            }
        };
        let mut moved = Vec::new();
        for (k, &(p, w)) in t.weights.iter().enumerate() {
            pts[p as usize] = apply(t.base[p as usize], w, false);
            moved.push(p);
            if let Some(m) = t.mirror[k] {
                if !t.weights.iter().any(|x| x.0 == m) {
                    pts[m as usize] = apply(t.base[m as usize], w, true);
                    moved.push(m);
                }
            }
        }
        self.mark_dirty(&moved);
    }

    pub fn cancel(&mut self, t: &Transform) {
        self.points = t.base.clone();
    }
}

fn key_coarse(p: V3) -> [i64; 3] {
    p.map(|x| (x as f64 * 100.0).round() as i64)
}

pub fn set_of(v: &[u32]) -> HashSet<u32> {
    v.iter().copied().collect()
}
