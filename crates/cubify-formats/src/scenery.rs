//! Scenery tools for game rooms: cut a piece (tree, bush, fern bunch) out of a model, place copies of pieces on a
//! room's ground, trace a strip along a ledge, check nothing floats, and bake soft shadow into vertex colours.

use std::collections::HashMap;

use crate::bmd::{self, Bmd};
use crate::bmdedit::{self, EditModel, EditShape, EditVertex, Skin};
use crate::bytes::{err, FormatError};
use crate::matmerge;

pub type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
fn norm(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-9 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 1.0, 0.0]
    }
}

/// A small, repeatable random number source (the same seed gives the same layout every time).
#[derive(Clone)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E3779B97F4A7C15).wrapping_add(0x632BE59BD9B4E019) | 1)
    }
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
    pub fn normal(&mut self) -> f32 {
        let u = self.next().max(1e-7);
        let v = self.next();
        (-2.0 * u.ln()).sqrt() * (std::f32::consts::TAU * v).cos()
    }
}

/// One triangle in world space with everything needed to draw it again.
#[derive(Debug, Clone, PartialEq)]
pub struct Tri {
    pub material: usize,
    pub p: [V3; 3],
    pub n: [V3; 3],
    pub c: [[f32; 4]; 3],
    pub uv: [[f32; 2]; 3],
}

/// Every triangle of a model, in world space.
pub fn triangles(b: &Bmd) -> Result<Vec<Tri>, FormatError> {
    let e = EditModel::from_bmd(b)?;
    let mut out = Vec::new();
    for (si, s) in e.shapes.iter().enumerate() {
        let m = b.shape_material.get(&si).copied().unwrap_or(0);
        for t in &s.tris {
            let v = |k: usize| &s.verts[t[k] as usize];
            out.push(Tri {
                material: m,
                p: [v(0).pos, v(1).pos, v(2).pos],
                n: [v(0).nrm, v(1).nrm, v(2).nrm],
                c: [v(0).c0, v(1).c0, v(2).c0],
                uv: [v(0).uv[0], v(1).uv[0], v(2).uv[0]],
            });
        }
    }
    Ok(out)
}

/// Cut-out materials (leaves, cards, ivy): drawn with an alpha test. Everything else counts as solid.
pub fn is_cutout(m: &bmd::Material) -> bool {
    !(m.alpha_compare.0 == 7 && m.alpha_compare.3 == 7)
}

// ---------------------------------------------------------------------------------------------------------------
// Ground: the height of the solid, upward-facing surface at any x,z.

pub struct Ground {
    cell: f32,
    x0: f32,
    z0: f32,
    nx: usize,
    nz: usize,
    bins: Vec<Vec<u32>>,
    tris: Vec<[V3; 3]>,
}

impl Ground {
    pub fn new(tris: Vec<[V3; 3]>, cell: f32) -> Ground {
        let mut lo = [f32::MAX; 2];
        let mut hi = [f32::MIN; 2];
        for t in &tris {
            for p in t {
                lo[0] = lo[0].min(p[0]);
                lo[1] = lo[1].min(p[2]);
                hi[0] = hi[0].max(p[0]);
                hi[1] = hi[1].max(p[2]);
            }
        }
        if tris.is_empty() {
            lo = [0.0; 2];
            hi = [0.0; 2];
        }
        let nx = (((hi[0] - lo[0]) / cell) as usize + 1).min(4096);
        let nz = (((hi[1] - lo[1]) / cell) as usize + 1).min(4096);
        let cell = cell.max((hi[0] - lo[0]) / 4096.0).max((hi[1] - lo[1]) / 4096.0);
        let mut g = Ground { cell, x0: lo[0], z0: lo[1], nx, nz, bins: vec![Vec::new(); nx * nz], tris: Vec::new() };
        for (i, t) in tris.iter().enumerate() {
            let (a, b) = g.span(t);
            for z in a.1..=b.1 {
                for x in a.0..=b.0 {
                    g.bins[z * nx + x].push(i as u32);
                }
            }
        }
        g.tris = tris;
        g
    }

    /// The solid, upward-facing triangles of a model (cut-out materials and walls left out).
    pub fn of_model(b: &Bmd, tris: &[Tri], skip: &dyn Fn(&str) -> bool) -> Ground {
        let mut out = Vec::new();
        for t in tris {
            let Some(m) = b.materials.get(t.material) else { continue };
            if is_cutout(m) || skip(&m.name) {
                continue;
            }
            let n = cross(sub(t.p[1], t.p[0]), sub(t.p[2], t.p[0]));
            let l = len(n);
            if l < 1e-6 || (n[1] / l).abs() < 0.05 {
                continue;
            }
            out.push(t.p);
        }
        Ground::new(out, 200.0)
    }

    fn cellxz(&self, x: f32, z: f32) -> (usize, usize) {
        let cx = ((x - self.x0) / self.cell).floor().clamp(0.0, (self.nx - 1) as f32) as usize;
        let cz = ((z - self.z0) / self.cell).floor().clamp(0.0, (self.nz - 1) as f32) as usize;
        (cx, cz)
    }

    fn span(&self, t: &[V3; 3]) -> ((usize, usize), (usize, usize)) {
        let mut lo = [f32::MAX; 2];
        let mut hi = [f32::MIN; 2];
        for p in t {
            lo[0] = lo[0].min(p[0]);
            lo[1] = lo[1].min(p[2]);
            hi[0] = hi[0].max(p[0]);
            hi[1] = hi[1].max(p[2]);
        }
        (self.cellxz(lo[0], lo[1]), self.cellxz(hi[0], hi[1]))
    }

    fn inside(&self, x: f32, z: f32) -> bool {
        x >= self.x0 && z >= self.z0 && x <= self.x0 + self.cell * self.nx as f32 && z <= self.z0 + self.cell * self.nz as f32
    }

    /// Every ground height at x,z, highest first.
    pub fn heights(&self, x: f32, z: f32) -> Vec<f32> {
        if self.tris.is_empty() || !self.inside(x, z) {
            return Vec::new();
        }
        let (cx, cz) = self.cellxz(x, z);
        let mut out = Vec::new();
        for &i in &self.bins[cz * self.nx + cx] {
            let [a, b, c] = self.tris[i as usize];
            let d = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
            if d.abs() < 1e-9 {
                continue;
            }
            let l1 = ((b[2] - c[2]) * (x - c[0]) + (c[0] - b[0]) * (z - c[2])) / d;
            let l2 = ((c[2] - a[2]) * (x - c[0]) + (a[0] - c[0]) * (z - c[2])) / d;
            let l3 = 1.0 - l1 - l2;
            let e = -1e-4;
            if l1 >= e && l2 >= e && l3 >= e {
                out.push(l1 * a[1] + l2 * b[1] + l3 * c[1]);
            }
        }
        out.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    /// The top ground height at x,z.
    pub fn top(&self, x: f32, z: f32) -> Option<f32> {
        self.heights(x, z).first().copied()
    }

    /// The ground at x,z nearest to height y (for overhangs and bridges: the surface the thing is standing on).
    pub fn near(&self, x: f32, z: f32, y: f32) -> Option<f32> {
        self.heights(x, z).into_iter().min_by(|a, b| (a - y).abs().partial_cmp(&(b - y).abs()).unwrap_or(std::cmp::Ordering::Equal))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Pieces

/// A reusable piece (tree, bush, fern bunch…): its triangles relative to its base (x,z centre, lowest point = 0),
/// and where its materials come from.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub name: String,
    /// The file the piece was cut from (a game archive or .bmd): its materials are copied from there.
    pub source: String,
    pub materials: Vec<String>,
    pub tris: Vec<Tri>,
}

impl Piece {
    pub fn radius(&self) -> f32 {
        self.tris.iter().flat_map(|t| t.p.iter()).map(|p| (p[0] * p[0] + p[2] * p[2]).sqrt()).fold(0.0, f32::max)
    }
    pub fn height(&self) -> f32 {
        self.tris.iter().flat_map(|t| t.p.iter()).map(|p| p[1]).fold(0.0, f32::max)
    }

    /// The piece turned by `yaw` degrees, scaled, and moved to `at`.
    pub fn placed(&self, at: V3, yaw: f32, scale: f32) -> Vec<Tri> {
        let (s, c) = yaw.to_radians().sin_cos();
        let rot = |p: V3| [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c];
        self.tris
            .iter()
            .map(|t| Tri {
                material: t.material,
                p: t.p.map(|p| {
                    let q = rot(p);
                    [q[0] * scale + at[0], q[1] * scale + at[1], q[2] * scale + at[2]]
                }),
                n: t.n.map(rot),
                c: t.c,
                uv: t.uv,
            })
            .collect()
    }
}

/// Groups triangles that touch (share a corner within `link` units) into separate things.
pub fn groups(tris: &[Tri], link: f32) -> Vec<Vec<usize>> {
    let n = tris.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let cell = link.max(0.01);
    let mut grid: HashMap<(i32, i32, i32), Vec<(usize, V3)>> = HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        for p in &t.p {
            let k = ((p[0] / cell).floor() as i32, (p[1] / cell).floor() as i32, (p[2] / cell).floor() as i32);
            grid.entry(k).or_default().push((i, *p));
        }
    }
    for (k, list) in &grid {
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(other) = grid.get(&(k.0 + dx, k.1 + dy, k.2 + dz)) else { continue };
                    for &(i, p) in list {
                        for &(j, q) in other {
                            if i < j && len(sub(p, q)) <= link {
                                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                                if a != b {
                                    parent[a] = b;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let mut out: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..n {
        let r = find(&mut parent, i);
        out.entry(r).or_default().push(i);
    }
    let mut v: Vec<Vec<usize>> = out.into_values().collect();
    v.sort_by_key(|g| g[0]);
    v
}

/// Cuts the thing at `at` out of a model: the triangles of the chosen materials touching the one nearest `at`, plus
/// (when `whole_footprint`) any other triangles of those materials standing over the same spot (a tree's leaves that
/// don't touch its trunk). The piece's base is its x,z centre at its lowest point.
pub fn cut_piece(b: &Bmd, source: &str, name: &str, at: V3, materials: Option<&[String]>, link: f32, whole_footprint: bool) -> Result<Piece, FormatError> {
    let all = triangles(b)?;
    let keep = |m: usize| -> bool {
        let Some(mat) = b.materials.get(m) else { return false };
        match materials {
            Some(list) => list.iter().any(|x| x == &mat.name),
            None => true,
        }
    };
    let idx: Vec<usize> = (0..all.len()).filter(|&i| keep(all[i].material)).collect();
    if idx.is_empty() {
        return err("none of those materials are in the model");
    }
    let sel: Vec<Tri> = idx.iter().map(|&i| all[i].clone()).collect();
    let dist = |t: &Tri| -> f32 {
        let c = [(t.p[0][0] + t.p[1][0] + t.p[2][0]) / 3.0, (t.p[0][1] + t.p[1][1] + t.p[2][1]) / 3.0, (t.p[0][2] + t.p[1][2] + t.p[2][2]) / 3.0];
        len(sub(c, at))
    };
    let seed = (0..sel.len()).min_by(|&a, &b| dist(&sel[a]).partial_cmp(&dist(&sel[b])).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
    let gs = groups(&sel, link);
    let mine = gs.iter().position(|g| g.contains(&seed)).unwrap_or(0);
    let mut picked: Vec<usize> = gs[mine].clone();
    if whole_footprint {
        let fp = |g: &[usize]| -> ([f32; 2], [f32; 2]) {
            let mut lo = [f32::MAX; 2];
            let mut hi = [f32::MIN; 2];
            for &i in g {
                for p in &sel[i].p {
                    lo = [lo[0].min(p[0]), lo[1].min(p[2])];
                    hi = [hi[0].max(p[0]), hi[1].max(p[2])];
                }
            }
            (lo, hi)
        };
        let (lo, hi) = fp(&picked);
        let bottom = |g: &[usize]| g.iter().flat_map(|&i| sel[i].p.iter()).map(|p| p[1]).fold(f32::MAX, f32::min);
        let seed_bottom = bottom(&picked);
        let (cx, cz) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
        let r = ((hi[0] - lo[0]).max(hi[1] - lo[1])) / 2.0;
        for (k, g) in gs.iter().enumerate() {
            if k == mine {
                continue;
            }
            let (a, b2) = fp(g);
            let (gx, gz) = ((a[0] + b2[0]) / 2.0, (a[1] + b2[1]) / 2.0);
            let gr = ((b2[0] - a[0]).max(b2[1] - a[1])) / 2.0;
            // only loose parts hanging above the thing's own base (a tree's leaves), not neighbours on the ground
            let inside = ((gx - cx).powi(2) + (gz - cz).powi(2)).sqrt() + gr <= r * 1.6 + 100.0 && bottom(g) > seed_bottom + 100.0;
            if inside {
                picked.extend(g);
            }
        }
    }
    let tris: Vec<&Tri> = picked.iter().map(|&i| &sel[i]).collect();
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for t in &tris {
        for p in &t.p {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let base = [(lo[0] + hi[0]) / 2.0, lo[1], (lo[2] + hi[2]) / 2.0];
    let mut mats: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for t in tris {
        let mn = b.materials[t.material].name.clone();
        let mi = match mats.iter().position(|x| *x == mn) {
            Some(i) => i,
            None => {
                mats.push(mn);
                mats.len() - 1
            }
        };
        out.push(Tri { material: mi, p: t.p.map(|p| sub(p, base)), n: t.n, c: t.c, uv: t.uv });
    }
    Ok(Piece { name: name.to_string(), source: source.to_string(), materials: mats, tris: out })
}

// ---------------------------------------------------------------------------------------------------------------
// Adding triangles to a room

/// Material wanted by new triangles: its name and the model it is copied from.
pub struct MatSource<'a> {
    pub name: String,
    pub donor: &'a [u8],
}

fn same_material(a: &Bmd, ai: usize, b: &Bmd, bi: usize) -> bool {
    let strip = |m: &bmd::Material| {
        let mut m = m.clone();
        m.index = 0;
        m.tex_no = [None; 8];
        format!("{m:?}")
    };
    let tn = |x: &Bmd, m: &bmd::Material| -> Vec<Option<String>> { m.tex_no.iter().map(|t| t.and_then(|t| x.texture_names.get(t as usize).cloned())).collect() };
    let (ma, mb) = (&a.materials[ai], &b.materials[bi]);
    strip(ma) == strip(mb) && tn(a, ma) == tn(b, mb)
}

/// Adds triangles to a model. Each triangle's material is `mats[t.material]`: when the model already has that material
/// (same name and same setup) it is used; otherwise it is copied in from its donor (renamed if the name is taken by a
/// different material). Triangles go into an existing shape of that material when there is one, else a new shape.
/// Returns the new model and the material names used.
pub fn add_triangles(model: &[u8], name: &str, mats: &[MatSource], tris: &[Tri]) -> Result<(Vec<u8>, Vec<String>), FormatError> {
    let mut d = model.to_vec();
    let mut index_of: Vec<usize> = Vec::with_capacity(mats.len());
    let mut used = Vec::new();
    for ms in mats {
        let target = bmd::read(&d, name)?;
        let donor = bmd::read(ms.donor, "donor")?;
        let di = donor.materials.iter().position(|m| m.name == ms.name).ok_or_else(|| FormatError(format!("the donor has no material {}", ms.name)))?;
        let found = target.materials.iter().position(|m| m.name == ms.name);
        let (idx, nm) = match found {
            Some(ti) if same_material(&target, ti, &donor, di) => (ti, ms.name.clone()),
            _ => {
                let mut nm = ms.name.clone();
                let mut k = 2;
                while let Some(ti) = target.materials.iter().position(|m| m.name == nm) {
                    if same_material(&target, ti, &donor, di) {
                        break;
                    }
                    nm = format!("{}_{k}", ms.name);
                    k += 1;
                }
                let (out, idx, _) = matmerge::add_material(&d, ms.donor, &ms.name, &nm)?;
                d = out;
                (idx, nm)
            }
        };
        index_of.push(idx);
        used.push(nm);
    }
    let b = bmd::read(&d, name)?;
    let mut e = EditModel::from_bmd(&b)?;
    let mut added: Vec<u16> = Vec::new();
    let mut by_mat: HashMap<usize, Vec<&Tri>> = HashMap::new();
    for t in tris {
        let mi = *index_of.get(t.material).ok_or_else(|| FormatError("a triangle uses a material that wasn't given".into()))?;
        by_mat.entry(mi).or_default().push(t);
    }
    let mut keys: Vec<usize> = by_mat.keys().copied().collect();
    keys.sort_unstable();
    for mi in keys {
        let list = &by_mat[&mi];
        let existing = (0..b.shapes.len()).find(|&si| b.shape_material.get(&si) == Some(&mi) && {
            let s = &e.shapes[si];
            s.has_normal && s.has_c0 && s.has_uv[0] && !s.has_c1 && s.has_uv[1..].iter().all(|x| !x) && s.matrix_type == 0
        });
        let si = match existing {
            Some(si) => si,
            None => {
                e.shapes.push(EditShape { matrix_type: 0, has_normal: true, has_c0: true, has_c1: false, has_uv: [true, false, false, false, false, false, false, false], verts: Vec::new(), tris: Vec::new() });
                added.push(mi as u16);
                e.shapes.len() - 1
            }
        };
        let s = &mut e.shapes[si];
        for t in list {
            let base = s.verts.len() as u32;
            for k in 0..3 {
                let mut uv = [[0f32; 2]; 8];
                uv[0] = t.uv[k];
                s.verts.push(EditVertex { pos: t.p[k], nrm: norm(t.n[k]), c0: t.c[k], c1: [1.0; 4], uv, skin: Skin::Rigid(0) });
            }
            s.tris.push([base, base + 1, base + 2]);
        }
    }
    let out = bmdedit::write_adding(&d, &b, &e, &added)?;
    Ok((out, used))
}

// ---------------------------------------------------------------------------------------------------------------
// Placing pieces on the ground

#[derive(Debug, Clone)]
pub struct ScatterOptions {
    /// Exact spots (x, z). When empty, spots are spread over `area` with `spacing`.
    pub points: Vec<[f32; 2]>,
    /// The area to fill: a polygon of (x, z) corners.
    pub area: Vec<[f32; 2]>,
    /// Smallest distance between spots (between clump centres when clumping).
    pub spacing: f32,
    /// Most spots (0 = as many as fit).
    pub count: usize,
    /// Clumps: how many copies per spot (min, max) and how far they spread from it.
    pub clump: Option<(usize, usize, f32)>,
    pub yaw: (f32, f32),
    pub scale: (f32, f32),
    /// How far the piece sinks below the lowest ground under it.
    pub sink: f32,
    /// Skip a spot when the ground under the piece's base drops more than this.
    pub max_drop: f32,
    /// Only on ground between these heights.
    pub min_height: Option<f32>,
    pub max_height: Option<f32>,
    pub seed: u64,
    /// Keep away from these (x, z, radius).
    pub avoid: Vec<[f32; 3]>,
}

impl Default for ScatterOptions {
    fn default() -> Self {
        ScatterOptions { points: Vec::new(), area: Vec::new(), spacing: 500.0, count: 0, clump: None, yaw: (0.0, 360.0), scale: (1.0, 1.0), sink: 10.0, max_drop: 120.0, min_height: None, max_height: None, seed: 1, avoid: Vec::new() }
    }
}

pub fn in_polygon(poly: &[[f32; 2]], x: f32, z: f32) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > z) != (b[1] > z) && x < (b[0] - a[0]) * (z - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Spots spread evenly at random over a polygon, at least `spacing` apart.
pub fn spread(poly: &[[f32; 2]], spacing: f32, max: usize, rng: &mut Rng) -> Vec<[f32; 2]> {
    if poly.len() < 3 || spacing <= 0.0 {
        return Vec::new();
    }
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in poly {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    let area = (hi[0] - lo[0]) * (hi[1] - lo[1]);
    let tries = ((area / (spacing * spacing)) * 6.0).clamp(10.0, 2_000_000.0) as usize;
    let cell = spacing / 1.5;
    let mut grid: HashMap<(i32, i32), Vec<[f32; 2]>> = HashMap::new();
    let mut out = Vec::new();
    for _ in 0..tries {
        if max > 0 && out.len() >= max {
            break;
        }
        let p = [rng.range(lo[0], hi[0]), rng.range(lo[1], hi[1])];
        if !in_polygon(poly, p[0], p[1]) {
            continue;
        }
        let k = ((p[0] / cell).floor() as i32, (p[1] / cell).floor() as i32);
        let near = (-2..=2).any(|dx| (-2..=2).any(|dz| grid.get(&(k.0 + dx, k.1 + dz)).is_some_and(|l| l.iter().any(|q| ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt() < spacing))));
        if near {
            continue;
        }
        grid.entry(k).or_default().push(p);
        out.push(p);
    }
    out
}

/// Where one copy of a piece sits: every corner of its base on or in the ground. None = it would hang (no ground
/// under a corner, or the ground drops too much under it).
pub fn seat(piece: &Piece, g: &Ground, x: f32, z: f32, yaw: f32, scale: f32, sink: f32, max_drop: f32) -> Option<f32> {
    let tris = piece.placed([x, 0.0, z], yaw, scale);
    let lowest = tris.iter().flat_map(|t| t.p.iter()).map(|p| p[1]).fold(f32::MAX, f32::min);
    let mut hs = Vec::new();
    for p in tris.iter().flat_map(|t| t.p.iter()) {
        if p[1] <= lowest + 40.0 * scale {
            hs.push(g.top(p[0], p[2])?);
        }
    }
    hs.push(g.top(x, z)?);
    let lo = hs.iter().copied().fold(f32::MAX, f32::min);
    let hi = hs.iter().copied().fold(f32::MIN, f32::max);
    if hi - lo > max_drop {
        return None;
    }
    Some(lo - sink - lowest)
}

/// One placed copy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub at: V3,
    pub yaw: f32,
    pub scale: f32,
}

/// Works out where copies of a piece go. Spots that would hang are skipped and counted.
pub fn scatter(piece: &Piece, g: &Ground, o: &ScatterOptions) -> (Vec<Placed>, usize) {
    let mut rng = Rng::new(o.seed);
    let centres = if o.points.is_empty() { spread(&o.area, o.spacing, o.count, &mut rng) } else { o.points.clone() };
    let mut spots = Vec::new();
    for c in centres {
        match o.clump {
            Some((a, b, r)) => {
                let n = a + ((b.saturating_sub(a) + 1) as f32 * rng.next()) as usize;
                for _ in 0..n.min(b.max(a)) {
                    spots.push([c[0] + rng.normal() * r, c[1] + rng.normal() * r]);
                }
            }
            None => spots.push(c),
        }
    }
    let mut out = Vec::new();
    let mut skipped = 0;
    for s in spots {
        let yaw = rng.range(o.yaw.0, o.yaw.1);
        let sc = rng.range(o.scale.0, o.scale.1);
        if o.avoid.iter().any(|a| ((a[0] - s[0]).powi(2) + (a[1] - s[1]).powi(2)).sqrt() < a[2]) {
            skipped += 1;
            continue;
        }
        if !o.area.is_empty() && !o.points.is_empty() && !in_polygon(&o.area, s[0], s[1]) {
            skipped += 1;
            continue;
        }
        match seat(piece, g, s[0], s[1], yaw, sc, o.sink, o.max_drop) {
            Some(y) => {
                let h = y + o.sink;
                if o.min_height.is_some_and(|m| h < m) || o.max_height.is_some_and(|m| h > m) {
                    skipped += 1;
                    continue;
                }
                out.push(Placed { at: [s[0], y, s[1]], yaw, scale: sc });
            }
            None => skipped += 1,
        }
    }
    (out, skipped)
}

// ---------------------------------------------------------------------------------------------------------------
// Along a ledge edge

#[derive(Debug, Clone)]
pub struct StripOptions {
    pub height: f32,
    /// Units along the path per texture repeat.
    pub repeat: f32,
    /// The part of the texture used, top to bottom (v).
    pub v_top: f32,
    pub v_bottom: f32,
    pub segment: f32,
    pub sink: f32,
    pub top_colour: [f32; 4],
    pub bottom_colour: [f32; 4],
}

impl Default for StripOptions {
    fn default() -> Self {
        StripOptions { height: 1300.0, repeat: 3200.0, v_top: 0.0, v_bottom: 0.24, segment: 380.0, sink: 60.0, top_colour: [1.0; 4], bottom_colour: [200.0 / 255.0, 200.0 / 255.0, 212.0 / 255.0, 1.0] }
    }
}

/// A standing strip (a treeline card, as Nintendo does along Ordon's plateau tops) following a path over the ground.
/// Its foot stays in the ground along its whole length: a stretch that would cross a dip or leave the map is left out.
/// Returns the triangles (material 0) and how many stretches were left out.
pub fn strip(path: &[[f32; 2]], g: &Ground, o: &StripOptions) -> (Vec<Tri>, usize) {
    let mut pts = vec![];
    for (i, p) in path.iter().enumerate() {
        if i == 0 {
            pts.push(*p);
            continue;
        }
        let q = *pts.last().unwrap_or(p);
        let d = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
        let n = (d / o.segment.max(1.0)).ceil().max(1.0) as usize;
        for k in 1..=n {
            let f = k as f32 / n as f32;
            pts.push([q[0] + (p[0] - q[0]) * f, q[1] + (p[1] - q[1]) * f]);
        }
    }
    let mut out = Vec::new();
    let mut left = 0;
    let mut u = 0.0f32;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let (u0, u1) = (u / o.repeat, (u + l) / o.repeat);
        u += l;
        let (Some(ga), Some(gb)) = (g.top(a[0], a[1]), g.top(b[0], b[1])) else {
            left += 1;
            continue;
        };
        let dips = (0..=8).any(|k| {
            let f = k as f32 / 8.0;
            match g.top(a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f) {
                Some(h) => h < ga + (gb - ga) * f - o.sink - 30.0,
                None => true,
            }
        });
        if dips {
            left += 1;
            continue;
        }
        let a0 = [a[0], ga - o.sink, a[1]];
        let a1 = [a[0], ga - o.sink + o.height, a[1]];
        let b0 = [b[0], gb - o.sink, b[1]];
        let b1 = [b[0], gb - o.sink + o.height, b[1]];
        let n = norm(cross(sub(b0, a0), [0.0, 1.0, 0.0]));
        let up = norm([n[0] * 0.53, 0.85, n[2] * 0.53]);
        let (ct, cb) = (o.top_colour, o.bottom_colour);
        out.push(Tri { material: 0, p: [a0, a1, b1], n: [up; 3], c: [cb, ct, ct], uv: [[u0, o.v_bottom], [u0, o.v_top], [u1, o.v_top]] });
        out.push(Tri { material: 0, p: [a0, b1, b0], n: [up; 3], c: [cb, ct, cb], uv: [[u0, o.v_bottom], [u1, o.v_top], [u1, o.v_bottom]] });
    }
    (out, left)
}

/// Spots along a path, `spacing` apart, each turned to face away from the higher side (for ivy hanging over a cliff top),
/// set `out` units toward the lower side. Returns (x, z, yaw degrees).
pub fn along(path: &[[f32; 2]], g: &Ground, spacing: f32, out: f32) -> Vec<[f32; 3]> {
    let mut res = Vec::new();
    let mut carry = 0.0f32;
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        if l < 1e-3 {
            continue;
        }
        let dir = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let mut s = carry;
        while s <= l {
            let p = [a[0] + dir[0] * s, a[1] + dir[1] * s];
            let side = [-dir[1], dir[0]];
            let h1 = g.top(p[0] + side[0] * 150.0, p[1] + side[1] * 150.0).unwrap_or(f32::MIN);
            let h2 = g.top(p[0] - side[0] * 150.0, p[1] - side[1] * 150.0).unwrap_or(f32::MIN);
            let o = if h1 < h2 { side } else { [-side[0], -side[1]] };
            let yaw = o[0].atan2(o[1]).to_degrees();
            res.push([p[0] + o[0] * out, p[1] + o[1] * out, yaw]);
            s += spacing;
        }
        carry = s - l;
    }
    res
}

// ---------------------------------------------------------------------------------------------------------------
// The no-floating check

#[derive(Debug, Clone)]
pub struct Floating {
    /// The corner that hangs: where it is and how high above the ground (None = no ground under it at all).
    pub at: V3,
    pub gap: Option<f32>,
    pub material: String,
    pub triangles: usize,
}

/// Finds scenery that isn't touching the ground. Terrain = the big connected surfaces; everything else is scenery.
/// Scenery standing over the same spot is judged together (a tree's canopy and branches hang in the air on purpose;
/// its trunk has to touch the ground). Every corner along the bottom of a thing must have ground within `tolerance`
/// under it.
pub fn floating(models: &[(&Bmd, Vec<Tri>)], tolerance: f32) -> Vec<Floating> {
    let mut all: Vec<(usize, &Tri)> = Vec::new();
    for (mi, (_, tris)) in models.iter().enumerate() {
        for t in tris {
            all.push((mi, t));
        }
    }
    let flat: Vec<Tri> = all.iter().map(|(_, t)| (*t).clone()).collect();
    let gs = groups(&flat, 1.0);
    let ext = |g: &[usize]| -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for &i in g {
            for p in &flat[i].p {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        (lo, hi)
    };
    let mut terrain = Vec::new();
    let mut scen: Vec<(Vec<usize>, [f32; 3], [f32; 3])> = Vec::new();
    for g in gs {
        let (lo, hi) = ext(&g);
        // scenery = anything with see-through (cut-out) parts, or a small solid thing (a trunk, a rock on its own)
        // (ground decals share the ground's corners and are cut-out too, so it takes mostly cut-out parts)
        let cutn = g.iter().filter(|&&i| {
            let (mi, t) = all[i];
            models[mi].0.materials.get(t.material).is_none_or(is_cutout)
        }).count();
        let cut = cutn * 2 > g.len();
        // a small piece of flat ground (a patch that doesn't share corners with the rest) is still ground
        let (mut up, mut tot) = (0.0f32, 0.0f32);
        for &i in &g {
            let t = &flat[i];
            let n = cross(sub(t.p[1], t.p[0]), sub(t.p[2], t.p[0]));
            let a = len(n);
            tot += a;
            if a > 1e-6 && n[1] / a > 0.6 {
                up += a;
            }
        }
        let flat_ground = tot > 0.0 && up >= 0.7 * tot;
        let small = g.len() < 400 && (hi[0] - lo[0]).max(hi[2] - lo[2]) < 1500.0 && !flat_ground;
        if !cut && !small {
            for &i in &g {
                let (mi, tt) = all[i];
                if models[mi].0.materials.get(tt.material).is_none_or(is_cutout) {
                    continue;
                }
                let t = &flat[i];
                let n = cross(sub(t.p[1], t.p[0]), sub(t.p[2], t.p[0]));
                if len(n) > 1e-6 && (n[1] / len(n)).abs() > 0.05 {
                    terrain.push(t.p);
                }
            }
        } else {
            scen.push((g, lo, hi));
        }
    }
    let ground = Ground::new(terrain, 200.0);
    // join scenery standing over the same spot (a tree's loose leaves and branches with its trunk)
    let n = scen.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let cell = 2000.0;
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (k, (_, lo, hi)) in scen.iter().enumerate() {
        for x in (lo[0] / cell).floor() as i32..=(hi[0] / cell).floor() as i32 {
            for z in (lo[2] / cell).floor() as i32..=(hi[2] / cell).floor() as i32 {
                grid.entry((x, z)).or_default().push(k);
            }
        }
    }
    for list in grid.values() {
        for (ai, &a) in list.iter().enumerate() {
            for &b in &list[ai + 1..] {
                let (la, ha) = (scen[a].1, scen[a].2);
                let (lb, hb) = (scen[b].1, scen[b].2);
                // most of one stands over the other's footprint, higher up (a tree's loose leaves over its trunk)
                let area = |l: [f32; 3], h: [f32; 3]| ((h[0] - l[0]).max(1.0)) * ((h[2] - l[2]).max(1.0));
                let ov = ((ha[0].min(hb[0]) - la[0].max(lb[0])).max(0.0)) * ((ha[2].min(hb[2]) - la[2].max(lb[2])).max(0.0));
                let small = area(la, ha).min(area(lb, hb));
                if ov >= 0.3 * small && (la[1] - lb[1]).abs() > 50.0 {
                    let (x, y) = (find(&mut parent, a), find(&mut parent, b));
                    if x != y {
                        parent[x] = y;
                    }
                }
            }
        }
    }
    let mut joined: HashMap<usize, Vec<usize>> = HashMap::new();
    for k in 0..n {
        let r = find(&mut parent, k);
        joined.entry(r).or_default().push(k);
    }
    let mut out = Vec::new();
    for parts in joined.values() {
        let tris: Vec<usize> = parts.iter().flat_map(|&k| scen[k].0.iter().copied()).collect();
        let lowest = tris.iter().flat_map(|&i| flat[i].p.iter()).map(|p| p[1]).fold(f32::MAX, f32::min);
        let mut worst: Option<(V3, Option<f32>, usize)> = None;
        for &i in &tris {
            for p in &flat[i].p {
                if p[1] > lowest + 40.0 {
                    continue;
                }
                let gap = match ground.near(p[0], p[2], p[1]) {
                    Some(h) if p[1] - h <= tolerance => continue,
                    Some(h) => Some(p[1] - h),
                    None => None,
                };
                let worse = match &worst {
                    None => true,
                    Some((_, None, _)) => false,
                    Some((_, Some(w), _)) => gap.is_none_or(|g| g > *w),
                };
                if worse {
                    worst = Some((*p, gap, i));
                }
            }
        }
        // hanging things (ivy over a cliff top) are fine when their top rests on the ground instead
        if worst.is_some() {
            let highest = tris.iter().flat_map(|&i| flat[i].p.iter()).map(|p| p[1]).fold(f32::MIN, f32::max);
            let hangs = tris.iter().flat_map(|&i| flat[i].p.iter()).filter(|p| p[1] >= highest - 40.0).any(|p| ground.near(p[0], p[2], p[1]).is_some_and(|h| (p[1] - h).abs() <= tolerance));
            if hangs && highest - lowest < 3000.0 {
                let cut_only = tris.iter().all(|&i| {
                    let (mi, t) = all[i];
                    models[mi].0.materials.get(t.material).is_none_or(is_cutout)
                });
                if cut_only {
                    worst = None;
                }
            }
        }
        if let Some((at, gap, i)) = worst {
            let (mi, t) = all[i];
            out.push(Floating { at, gap, material: models[mi].0.materials.get(t.material).map(|m| m.name.clone()).unwrap_or_default(), triangles: tris.len() });
        }
    }
    out.sort_by(|a, b| b.gap.unwrap_or(f32::MAX).partial_cmp(&a.gap.unwrap_or(f32::MAX)).unwrap_or(std::cmp::Ordering::Equal));
    out
}

// ---------------------------------------------------------------------------------------------------------------
// Soft shadow bake

#[derive(Debug, Clone)]
pub struct BakeOptions {
    pub distance: f32,
    pub rays: usize,
    /// How dark a fully covered corner gets (0 = no change, 1 = black).
    pub strength: f32,
    /// Only these materials get darker (empty = all).
    pub materials: Vec<String>,
}

impl Default for BakeOptions {
    fn default() -> Self {
        BakeOptions { distance: 800.0, rays: 16, strength: 0.45, materials: Vec::new() }
    }
}

struct Grid3 {
    cell: f32,
    map: HashMap<(i32, i32, i32), Vec<u32>>,
    tris: Vec<[V3; 3]>,
}

impl Grid3 {
    fn new(tris: Vec<[V3; 3]>, cell: f32) -> Grid3 {
        let mut map: HashMap<(i32, i32, i32), Vec<u32>> = HashMap::new();
        for (i, t) in tris.iter().enumerate() {
            let mut lo = [i32::MAX; 3];
            let mut hi = [i32::MIN; 3];
            for p in t {
                for k in 0..3 {
                    let c = (p[k] / cell).floor() as i32;
                    lo[k] = lo[k].min(c);
                    hi[k] = hi[k].max(c);
                }
            }
            if (hi[0] - lo[0]) as i64 * (hi[1] - lo[1]) as i64 * (hi[2] - lo[2]) as i64 > 4096 {
                continue;
            }
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    for z in lo[2]..=hi[2] {
                        map.entry((x, y, z)).or_default().push(i as u32);
                    }
                }
            }
        }
        Grid3 { cell, map, tris }
    }

    fn hit(&self, o: V3, d: V3, max: f32) -> bool {
        let step = self.cell * 0.5;
        let mut seen: Vec<u32> = Vec::new();
        let mut s = 0.0;
        let mut last = (i32::MIN, 0, 0);
        while s <= max {
            let p = [o[0] + d[0] * s, o[1] + d[1] * s, o[2] + d[2] * s];
            let k = ((p[0] / self.cell).floor() as i32, (p[1] / self.cell).floor() as i32, (p[2] / self.cell).floor() as i32);
            if k != last {
                last = k;
                if let Some(list) = self.map.get(&k) {
                    for &i in list {
                        if seen.contains(&i) {
                            continue;
                        }
                        seen.push(i);
                        if let Some(t) = ray_tri(o, d, &self.tris[i as usize]) {
                            if t > 1.0 && t < max {
                                return true;
                            }
                        }
                    }
                }
            }
            s += step;
        }
        false
    }
}

fn ray_tri(o: V3, d: V3, t: &[V3; 3]) -> Option<f32> {
    let e1 = sub(t[1], t[0]);
    let e2 = sub(t[2], t[0]);
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-8 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub(o, t[0]);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    Some(dot(e2, q) * inv)
}

/// Darkens the vertex colours of a model where its surface is covered (nooks, wall feet, under overhangs and trees),
/// as Nintendo bakes shade into its rooms. Solid triangles of `blockers` (other models of the room) cast shade too.
/// Only shapes that carry vertex colours change. Returns the new model and how many corners got darker.
pub fn bake_shadow(model: &[u8], name: &str, blockers: &[Vec<[V3; 3]>], o: &BakeOptions) -> Result<(Vec<u8>, usize), FormatError> {
    let b = bmd::read(model, name)?;
    let mut e = EditModel::from_bmd(&b)?;
    let mut occ: Vec<[V3; 3]> = Vec::new();
    for (si, s) in e.shapes.iter().enumerate() {
        let solid = b.shape_material.get(&si).and_then(|m| b.materials.get(*m)).is_some_and(|m| !is_cutout(m));
        if !solid {
            continue;
        }
        for t in &s.tris {
            occ.push([s.verts[t[0] as usize].pos, s.verts[t[1] as usize].pos, s.verts[t[2] as usize].pos]);
        }
    }
    for list in blockers {
        occ.extend_from_slice(list);
    }
    let grid = Grid3::new(occ, (o.distance / 4.0).max(50.0));
    let n = o.rays.max(1);
    let dirs: Vec<V3> = (0..n)
        .map(|i| {
            let f = (i as f32 + 0.5) / n as f32;
            let y = 1.0 - f * 0.85;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let a = i as f32 * 2.399_963;
            [r * a.cos(), y, r * a.sin()]
        })
        .collect();
    let mut changed = 0;
    for (si, s) in e.shapes.iter_mut().enumerate() {
        if !s.has_c0 {
            continue;
        }
        let mname = b.shape_material.get(&si).and_then(|m| b.materials.get(*m)).map(|m| m.name.clone()).unwrap_or_default();
        if !o.materials.is_empty() && !o.materials.contains(&mname) {
            continue;
        }
        let mut cache: HashMap<[i32; 3], f32> = HashMap::new();
        for v in s.verts.iter_mut() {
            let key = [(v.pos[0] * 2.0) as i32, (v.pos[1] * 2.0) as i32, (v.pos[2] * 2.0) as i32];
            let f = *cache.entry(key).or_insert_with(|| {
                let nrm = norm(v.nrm);
                let o2 = [v.pos[0] + nrm[0] * 8.0, v.pos[1] + nrm[1] * 8.0, v.pos[2] + nrm[2] * 8.0];
                let mut hits = 0;
                let mut tot = 0;
                for d in &dirs {
                    let d = if dot(*d, nrm) < 0.0 { [-d[0], d[1].abs(), -d[2]] } else { *d };
                    tot += 1;
                    if grid.hit(o2, d, o.distance) {
                        hits += 1;
                    }
                }
                1.0 - o.strength * hits as f32 / tot as f32
            });
            if f < 0.999 {
                changed += 1;
                for k in 0..3 {
                    v.c0[k] *= f;
                }
            }
        }
    }
    Ok((bmdedit::write(model, &b, &e)?, changed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_ground(h: f32) -> Ground {
        let s = 5000.0;
        Ground::new(vec![[[-s, h, -s], [-s, h, s], [s, h, s]], [[-s, h, -s], [s, h, s], [s, h, -s]]], 200.0)
    }

    fn bush() -> Piece {
        let c = [1.0; 4];
        let mk = |p: [V3; 3]| Tri { material: 0, p, n: [[0.0, 1.0, 0.0]; 3], c: [c; 3], uv: [[0.0, 0.0]; 3] };
        Piece { name: "bush".into(), source: "x".into(), materials: vec!["m".into()], tris: vec![mk([[-100.0, 0.0, 0.0], [100.0, 0.0, 0.0], [0.0, 200.0, 0.0]]), mk([[0.0, 0.0, -100.0], [0.0, 0.0, 100.0], [0.0, 200.0, 0.0]])] }
    }

    #[test]
    fn heights() {
        let g = flat_ground(50.0);
        assert!((g.top(10.0, 20.0).unwrap() - 50.0).abs() < 1e-3);
        assert!(g.top(9000.0, 0.0).is_none());
    }

    #[test]
    fn seats_on_the_ground_and_skips_the_edge() {
        let g = flat_ground(50.0);
        let p = bush();
        let y = seat(&p, &g, 0.0, 0.0, 30.0, 1.0, 10.0, 120.0).unwrap();
        assert!((y - 40.0).abs() < 1e-3);
        assert!(seat(&p, &g, 4950.0, 4950.0, 0.0, 1.0, 10.0, 120.0).is_none());
    }

    #[test]
    fn clumps_spread_and_stay_apart() {
        let g = flat_ground(0.0);
        let o = ScatterOptions { area: vec![[-3000.0, -3000.0], [3000.0, -3000.0], [3000.0, 3000.0], [-3000.0, 3000.0]], spacing: 800.0, ..Default::default() };
        let (pl, _) = scatter(&bush(), &g, &o);
        assert!(pl.len() > 20);
        for (i, a) in pl.iter().enumerate() {
            for b in &pl[i + 1..] {
                assert!(((a.at[0] - b.at[0]).powi(2) + (a.at[2] - b.at[2]).powi(2)).sqrt() >= 800.0 - 1e-3);
            }
        }
    }

    #[test]
    fn strip_leaves_out_a_dip() {
        // two plateaus with a trench between them
        let t = |x0: f32, x1: f32, h: f32| vec![[[x0, h, -500.0], [x0, h, 500.0], [x1, h, 500.0]], [[x0, h, -500.0], [x1, h, 500.0], [x1, h, -500.0]]];
        let mut tris = t(0.0, 1000.0, 500.0);
        tris.extend(t(1000.0, 1400.0, -500.0));
        tris.extend(t(1400.0, 3000.0, 500.0));
        let g = Ground::new(tris, 100.0);
        let (s, left) = strip(&[[100.0, 0.0], [2900.0, 0.0]], &g, &StripOptions::default());
        assert!(left > 0 && !s.is_empty());
        for tr in &s {
            for p in &tr.p {
                assert!(p[1] >= 500.0 - 60.0 - 1e-3, "the strip dips into the trench");
            }
        }
    }

    fn load(p: &str) -> Vec<u8> {
        crate::yaz0::decompress_if_needed(&std::fs::read(p).unwrap()).unwrap()
    }

    #[test]
    fn real_cut_place_check() {
        let (Ok(tg), Ok(dn)) = (std::env::var("CUBIFY_TEST_TARGET"), std::env::var("CUBIFY_TEST_DONOR")) else { return };
        let (t, d) = (load(&tg), load(&dn));
        let tb = bmd::read(&t, "t").unwrap();
        let db = bmd::read(&d, "d").unwrap();
        // the target as built must have nothing floating
        let tt = triangles(&tb).unwrap();
        let before = floating(&[(&tb, tt.clone())], 60.0);
        eprintln!("floating before: {}", before.len());
        for f in before.iter().take(5) {
            eprintln!("  {:?}", f);
        }
        // cut one of Faron's fern bunches
        let dt = triangles(&db).unwrap();
        let fern = db.materials.iter().position(|m| m.name == "bb_MA00_kusaset_v").unwrap();
        let at = dt.iter().find(|x| x.material == fern).unwrap().p[0];
        let piece = cut_piece(&db, &dn, "fern", at, Some(&["bb_MA00_kusaset_v".to_string()]), 160.0, false).unwrap();
        eprintln!("piece: {} tris, radius {:.0}, height {:.0}", piece.tris.len(), piece.radius(), piece.height());
        assert!(!piece.tris.is_empty());
        let g = Ground::of_model(&tb, &tt, &|_| false);
        let (lo, hi) = tt.iter().flat_map(|x| x.p.iter()).fold(([f32::MAX; 2], [f32::MIN; 2]), |(l, h), p| ([l[0].min(p[0]), l[1].min(p[2])], [h[0].max(p[0]), h[1].max(p[2])]));
        let o = ScatterOptions { area: vec![[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]], spacing: 2500.0, clump: Some((2, 4, 200.0)), min_height: Some(0.0), ..Default::default() };
        let (pl, skipped) = scatter(&piece, &g, &o);
        eprintln!("placed {} skipped {}", pl.len(), skipped);
        assert!(!pl.is_empty());
        let mut tris = Vec::new();
        for p in &pl {
            tris.extend(piece.placed(p.at, p.yaw, p.scale));
        }
        let mats: Vec<MatSource> = piece.materials.iter().map(|m| MatSource { name: m.clone(), donor: &d }).collect();
        let (out, used) = add_triangles(&t, "t", &mats, &tris).unwrap();
        eprintln!("materials used {:?}; {} -> {} bytes", used, t.len(), out.len());
        let ob = bmd::read(&out, "o").unwrap();
        let ot = triangles(&ob).unwrap();
        assert_eq!(ot.len(), tt.len() + tris.len());
        let after = floating(&[(&ob, ot)], 60.0);
        eprintln!("floating after: {}", after.len());
        assert!(after.len() <= before.len(), "the placed ferns float");
        std::fs::write("/tmp/bmds/placed_test.bmd", &out).unwrap();
        // the soft shadow bake runs and keeps the model readable
        let (baked, n) = bake_shadow(&out, "o", &[], &BakeOptions { rays: 8, ..Default::default() }).unwrap();
        eprintln!("shadow bake darkened {n} corners");
        bmd::read(&baked, "b").unwrap();
    }

    #[test]
    fn real_rooms_float() {
        let Ok(list) = std::env::var("CUBIFY_TEST_ROOMS") else { return };
        let ds: Vec<Vec<u8>> = list.split(',').map(load).collect();
        let bs: Vec<Bmd> = ds.iter().map(|d| bmd::read(d, "r").unwrap()).collect();
        let ms: Vec<(&Bmd, Vec<Tri>)> = bs.iter().map(|b| (b, triangles(b).unwrap())).collect();
        let t = std::time::Instant::now();
        let f = floating(&ms, 60.0);
        eprintln!("floating across the rooms: {} ({:.1}s)", f.len(), t.elapsed().as_secs_f32());
        for x in f.iter().take(12) {
            eprintln!("  {:?}", x);
        }
    }
}

/// Options for `backdrop`: layered hillside grown out from the edge of the existing ground.
#[derive(Debug, Clone)]
pub struct BackdropOptions {
    /// Corners of the area to build in (x, z); nothing is built outside it (keep the sea out of it).
    pub area: Vec<[f32; 2]>,
    pub cell: f32,
    pub tiers: usize,
    pub tier_height: f32,
    pub tier_width: f32,
    /// How much the tier lines wander (0 = straight, 1 = a whole tier width).
    pub wander: f32,
    /// Extra height that builds up slowly behind the last tier (the ridge).
    pub ridge: f32,
    pub depth: f32,
    pub sink: f32,
    pub uv: f32,
    /// Faces whose normal points up more than this get the flat material, the rest the cliff material.
    pub slope: f32,
    pub seed: u64,
}

fn hash2(x: i64, z: i64, seed: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ seed.wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h ^= h >> 32;
    (h & 0xFF_FFFF) as f32 / 16_777_215.0
}

/// Smooth value noise in 0..1 with cells of size `s`.
fn vnoise(x: f32, z: f32, s: f32, seed: u64) -> f32 {
    let (fx, fz) = (x / s, z / s);
    let (ix, iz) = (fx.floor() as i64, fz.floor() as i64);
    let (tx, tz) = (fx - ix as f32, fz - iz as f32);
    let (sx, sz) = (tx * tx * (3.0 - 2.0 * tx), tz * tz * (3.0 - 2.0 * tz));
    let a = hash2(ix, iz, seed) + (hash2(ix + 1, iz, seed) - hash2(ix, iz, seed)) * sx;
    let b = hash2(ix, iz + 1, seed) + (hash2(ix + 1, iz + 1, seed) - hash2(ix, iz + 1, seed)) * sx;
    a + (b - a) * sz
}

fn inside(poly: &[[f32; 2]], x: f32, z: f32) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a[1] > z) != (b[1] > z) && x < (b[0] - a[0]) * (z - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

/// Builds the backdrop: returns triangles with material 0 = flat (grass), 1 = cliff (rock).
pub fn backdrop(g: &Ground, o: &BackdropOptions) -> Vec<Tri> {
    if o.area.len() < 3 {
        return Vec::new();
    }
    let (mut x0, mut z0, mut x1, mut z1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in &o.area {
        x0 = x0.min(p[0]);
        z0 = z0.min(p[1]);
        x1 = x1.max(p[0]);
        z1 = z1.max(p[1]);
    }
    let c = o.cell.max(100.0);
    // one cell of margin so the edge of the existing ground is inside the grid
    let (x0, z0) = (x0 - c, z0 - c);
    let nx = ((x1 + c - x0) / c).ceil() as usize + 1;
    let nz = ((z1 + c - z0) / c).ceil() as usize + 1;
    let at = |i: usize, j: usize| (x0 + i as f32 * c, z0 + j as f32 * c);
    let idx = |i: usize, j: usize| j * nx + i;
    let mut ground: Vec<Option<f32>> = vec![None; nx * nz];
    for j in 0..nz {
        for i in 0..nx {
            let (x, z) = at(i, j);
            ground[idx(i, j)] = g.top(x, z);
        }
    }
    // distance to the existing ground (chamfer) and the height of the nearest ground point
    let big = f32::MAX / 4.0;
    let mut dist = vec![big; nx * nz];
    let mut h0 = vec![0.0f32; nx * nz];
    for k in 0..nx * nz {
        if let Some(h) = ground[k] {
            dist[k] = 0.0;
            h0[k] = h;
        }
    }
    let d1 = c;
    let d2 = c * std::f32::consts::SQRT_2;
    for pass in 0..2 {
        let js: Vec<usize> = if pass == 0 { (0..nz).collect() } else { (0..nz).rev().collect() };
        let is: Vec<usize> = if pass == 0 { (0..nx).collect() } else { (0..nx).rev().collect() };
        let nb: [(i64, i64, f32); 4] = if pass == 0 { [(-1, 0, d1), (0, -1, d1), (-1, -1, d2), (1, -1, d2)] } else { [(1, 0, d1), (0, 1, d1), (1, 1, d2), (-1, 1, d2)] };
        for &j in &js {
            for &i in &is {
                let k = idx(i, j);
                for (di, dj, w) in nb {
                    let (ii, jj) = (i as i64 + di, j as i64 + dj);
                    if ii < 0 || jj < 0 || ii >= nx as i64 || jj >= nz as i64 {
                        continue;
                    }
                    let kk = idx(ii as usize, jj as usize);
                    if dist[kk] + w < dist[k] {
                        dist[k] = dist[kk] + w;
                        h0[k] = h0[kk];
                    }
                }
            }
        }
    }
    // heights
    let mut y = vec![0.0f32; nx * nz];
    let tw = o.tier_width.max(c);
    for j in 0..nz {
        for i in 0..nx {
            let k = idx(i, j);
            let (x, z) = at(i, j);
            if let Some(h) = ground[k] {
                y[k] = h - o.sink;
                continue;
            }
            // the distance, made to wander so the tier lines are never straight
            let wn = (vnoise(x, z, tw * 1.7, o.seed) - 0.5) * 2.0 + (vnoise(x, z, tw * 0.6, o.seed + 7) - 0.5) * 0.8;
            let d = (dist[k] + wn * o.wander * tw).max(0.0);
            let t = d / tw;
            let tier = t.floor();
            let frac = t - tier;
            // flat bench for the first part of each tier, then a steep rise to the next
            let r = ((frac - 0.45) / 0.4).clamp(0.0, 1.0);
            let step = r * r * (3.0 - 2.0 * r);
            let mut lift = 0.0;
            for n in 0..o.tiers {
                let hn = o.tier_height * (0.75 + 0.5 * hash2(n as i64, (x / (tw * 3.0)).floor() as i64, o.seed + 3));
                if (n as f32) < tier {
                    lift += hn;
                } else if n as f32 == tier {
                    lift += hn * step;
                }
            }
            let past = (d - tw * o.tiers as f32).max(0.0);
            let ridge = o.ridge * (1.0 - (-past / (tw * 1.5)).exp());
            let bumps = (vnoise(x, z, tw * 0.8, o.seed + 11) - 0.5) * o.tier_height * 0.35;
            y[k] = h0[k] - o.sink + lift + ridge + bumps * (d / tw).min(1.0);
        }
    }
    let p = |i: usize, j: usize| {
        let (x, z) = at(i, j);
        [x, y[idx(i, j)], z]
    };
    let nrm = |i: usize, j: usize| {
        let i0 = i.saturating_sub(1);
        let i1 = (i + 1).min(nx - 1);
        let j0 = j.saturating_sub(1);
        let j1 = (j + 1).min(nz - 1);
        let dx = (y[idx(i1, j)] - y[idx(i0, j)]) / ((i1 - i0).max(1) as f32 * c);
        let dz = (y[idx(i, j1)] - y[idx(i, j0)]) / ((j1 - j0).max(1) as f32 * c);
        let l = (dx * dx + 1.0 + dz * dz).sqrt();
        [-dx / l, 1.0 / l, -dz / l]
    };
    let mut out = Vec::new();
    for j in 0..nz - 1 {
        for i in 0..nx - 1 {
            let ks = [idx(i, j), idx(i + 1, j), idx(i + 1, j + 1), idx(i, j + 1)];
            if ks.iter().all(|&k| ground[k].is_some()) {
                continue;
            }
            let (cx, cz) = at(i, j);
            let (mx, mz) = (cx + c * 0.5, cz + c * 0.5);
            if !inside(&o.area, mx, mz) {
                continue;
            }
            if ks.iter().all(|&k| ground[k].is_none() && dist[k] > o.depth) {
                continue;
            }
            let q = [p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)];
            let n = [nrm(i, j), nrm(i + 1, j), nrm(i + 1, j + 1), nrm(i, j + 1)];
            // wound so the face looks up: (0, 3, 2) and (0, 2, 1) for x right, z down the rows
            for t in [[0usize, 3, 2], [0, 2, 1]] {
                let (a, b, cc) = (q[t[0]], q[t[1]], q[t[2]]);
                let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let e2 = [cc[0] - a[0], cc[1] - a[1], cc[2] - a[2]];
                let fnm = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
                let fl = (fnm[0] * fnm[0] + fnm[1] * fnm[1] + fnm[2] * fnm[2]).sqrt().max(1e-6);
                let up = fnm[1] / fl;
                let mat = if up.abs() >= o.slope { 0 } else { 1 };
                let uv = |v: [f32; 3]| -> [f32; 2] {
                    if mat == 0 {
                        [v[0] / o.uv, v[2] / o.uv]
                    } else if (fnm[0] / fl).abs() > (fnm[2] / fl).abs() {
                        [v[2] / o.uv, -v[1] / o.uv]
                    } else {
                        [v[0] / o.uv, -v[1] / o.uv]
                    }
                };
                out.push(Tri { material: mat, p: [a, b, cc], n: [n[t[0]], n[t[1]], n[t[2]]], c: [[1.0; 4]; 3], uv: [uv(a), uv(b), uv(cc)] });
            }
        }
    }
    out
}
