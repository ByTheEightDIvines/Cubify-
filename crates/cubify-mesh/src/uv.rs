use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use crate::mesh::*;

fn ek(a: u32, b: u32) -> (u32, u32) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

pub fn set_seams(m: &mut Mesh, on: bool) -> usize {
    let mut edges = Vec::new();
    for t in m.tris.iter() {
        let p = m.tri_points(t);
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            if m.sel[a as usize] && m.sel[b as usize] {
                edges.push(ek(a, b));
            }
        }
    }
    edges.sort_unstable();
    edges.dedup();
    let s = Arc::make_mut(&mut m.seams);
    let mut n = 0;
    for e in edges {
        if if on { s.insert(e) } else { s.remove(&e) } {
            n += 1;
        }
    }
    n
}

pub fn charts(m: &Mesh, faces: &[usize]) -> Vec<Vec<usize>> {
    let fset: HashSet<usize> = faces.iter().copied().collect();
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for &f in faces {
        let p = m.tri_points(&m.tris[f]);
        for k in 0..3 {
            by_edge.entry(ek(p[k], p[(k + 1) % 3])).or_default().push(f);
        }
    }
    let mut seen: HashSet<usize> = HashSet::new();
    let mut out = Vec::new();
    for &f in faces {
        if !seen.insert(f) {
            continue;
        }
        let mut chart = vec![f];
        let mut q = VecDeque::from([f]);
        while let Some(g) = q.pop_front() {
            let p = m.tri_points(&m.tris[g]);
            for k in 0..3 {
                let e = ek(p[k], p[(k + 1) % 3]);
                if m.seams.contains(&e) {
                    continue;
                }
                for &h in by_edge.get(&e).map(|v| v.as_slice()).unwrap_or(&[]) {
                    if fset.contains(&h) && seen.insert(h) {
                        chart.push(h);
                        q.push_back(h);
                    }
                }
            }
        }
        out.push(chart);
    }
    out
}

fn lscm(m: &Mesh, chart: &[usize]) -> HashMap<u32, [f32; 2]> {
    let mut pts: Vec<u32> = chart.iter().flat_map(|&f| m.tri_points(&m.tris[f])).collect();
    pts.sort_unstable();
    pts.dedup();
    let idx: HashMap<u32, usize> = pts.iter().enumerate().map(|(i, &p)| (p, i)).collect();
    let n = pts.len();
    let mut out = HashMap::new();
    if n < 3 {
        for &p in &pts {
            out.insert(p, [0.0, 0.0]);
        }
        return out;
    }
    let far = |from: V3| -> usize {
        (0..n).max_by(|&a, &b| {
            let d = |i: usize| len(sub(m.points[pts[i] as usize], from));
            d(a).partial_cmp(&d(b)).unwrap_or(std::cmp::Ordering::Equal)
        }).unwrap_or(0)
    };
    let p0 = far(m.points[pts[0] as usize]);
    let p1 = far(m.points[pts[p0] as usize]);
    let dist = len(sub(m.points[pts[p1] as usize], m.points[pts[p0] as usize])).max(1e-6);
    let mut rows: Vec<Vec<(usize, f64)>> = Vec::with_capacity(chart.len() * 2);
    for &f in chart {
        let p = m.tri_points(&m.tris[f]);
        let (a, b, c) = (m.points[p[0] as usize], m.points[p[1] as usize], m.points[p[2] as usize]);
        let e1 = sub(b, a);
        let l1 = len(e1);
        if l1 < 1e-9 {
            continue;
        }
        let xa = scale(e1, 1.0 / l1);
        let nrm = norm(cross(e1, sub(c, a)));
        if len(nrm) < 0.5 {
            continue;
        }
        let ya = cross(nrm, xa);
        let q = [(0.0f64, 0.0f64), (l1 as f64, 0.0), (dot(sub(c, a), xa) as f64, dot(sub(c, a), ya) as f64)];
        let area2 = (q[1].0 * q[2].1 - q[2].0 * q[1].1).abs();
        if area2 < 1e-12 {
            continue;
        }
        let s = 1.0 / area2.sqrt();
        let w: Vec<(f64, f64)> = (0..3).map(|j| ((q[(j + 2) % 3].0 - q[(j + 1) % 3].0) * s, (q[(j + 2) % 3].1 - q[(j + 1) % 3].1) * s)).collect();
        let vi: Vec<usize> = p.iter().map(|x| idx[x]).collect();
        rows.push((0..3).flat_map(|j| [(vi[j], w[j].0), (n + vi[j], -w[j].1)]).collect());
        rows.push((0..3).flat_map(|j| [(vi[j], w[j].1), (n + vi[j], w[j].0)]).collect());
    }
    let pinned: HashMap<usize, f64> = [(p0, 0.0), (n + p0, 0.0), (p1, dist as f64), (n + p1, 0.0)].into_iter().collect();
    let free: Vec<usize> = (0..2 * n).filter(|i| !pinned.contains_key(i)).collect();
    let col: HashMap<usize, usize> = free.iter().enumerate().map(|(k, &i)| (i, k)).collect();
    let nf = free.len();
    let mut a_rows: Vec<Vec<(usize, f64)>> = Vec::with_capacity(rows.len());
    let mut bvec: Vec<f64> = Vec::with_capacity(rows.len());
    for r in &rows {
        let mut rr = Vec::with_capacity(r.len());
        let mut b = 0.0;
        for &(i, v) in r {
            match pinned.get(&i) {
                Some(&x) => b -= v * x,
                None => rr.push((col[&i], v)),
            }
        }
        a_rows.push(rr);
        bvec.push(b);
    }
    let at_mul = |r: &[f64]| -> Vec<f64> {
        let mut o = vec![0.0; nf];
        for (ri, row) in a_rows.iter().enumerate() {
            for &(c, v) in row {
                o[c] += v * r[ri];
            }
        }
        o
    };
    let a_mul = |y: &[f64]| -> Vec<f64> { a_rows.iter().map(|row| row.iter().map(|&(c, v)| v * y[c]).sum()).collect() };
    let mut y = vec![0.0f64; nf];
    {
        let nn = m.selection_normal_of(chart);
        let u = norm(if nn[1].abs() < 0.9 { cross(nn, [0.0, 1.0, 0.0]) } else { cross(nn, [1.0, 0.0, 0.0]) });
        let v = cross(nn, u);
        for (i, &p) in pts.iter().enumerate() {
            let q = m.points[p as usize];
            if let Some(&k) = col.get(&i) {
                y[k] = dot(q, u) as f64;
            }
            if let Some(&k) = col.get(&(n + i)) {
                y[k] = dot(q, v) as f64;
            }
        }
    }
    let atb = at_mul(&bvec);
    let ay = a_mul(&y);
    let mut r: Vec<f64> = atb.iter().zip(at_mul(&ay)).map(|(b, x)| b - x).collect();
    let mut d = r.clone();
    let mut rr: f64 = r.iter().map(|x| x * x).sum();
    let tol = (atb.iter().map(|x| x * x).sum::<f64>() * 1e-14).max(1e-24);
    for _ in 0..(4 * nf).clamp(50, 5000) {
        if rr <= tol {
            break;
        }
        let ad = at_mul(&a_mul(&d));
        let dad: f64 = d.iter().zip(&ad).map(|(a, b)| a * b).sum();
        if dad.abs() < 1e-30 {
            break;
        }
        let alpha = rr / dad;
        for k in 0..nf {
            y[k] += alpha * d[k];
            r[k] -= alpha * ad[k];
        }
        let rr2: f64 = r.iter().map(|x| x * x).sum();
        let beta = rr2 / rr;
        rr = rr2;
        for k in 0..nf {
            d[k] = r[k] + beta * d[k];
        }
    }
    for (i, &p) in pts.iter().enumerate() {
        let get = |j: usize| pinned.get(&j).copied().unwrap_or_else(|| y[col[&j]]);
        out.insert(p, [get(i) as f32, get(n + i) as f32]);
    }
    out
}

fn flatten_into(m: &Mesh, chart: Vec<usize>, depth: u32, out: &mut Vec<Laid>) {
    match flatten_chart(m, &chart, depth >= 2) {
        Some(uv) => out.push(Laid { faces: chart, uv }),
        None => {
            let dir = |f: usize| -> usize {
                let n = scale(m.tri_cross(&m.tris[f]), m.winding);
                let k = (0..3).max_by(|&a, &b| n[a].abs().partial_cmp(&n[b].abs()).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
                k * 2 + (n[k] < 0.0) as usize
            };
            let mut groups: Vec<Vec<usize>> = vec![Vec::new(); 6];
            for &f in &chart {
                groups[dir(f)].push(f);
            }
            let parts: Vec<Vec<usize>> = groups.into_iter().filter(|g| !g.is_empty()).flat_map(|g| charts(m, &g)).collect();
            if parts.len() <= 1 {
                let uv = flatten_chart(m, &chart, true).unwrap_or_default();
                out.push(Laid { faces: chart, uv });
                return;
            }
            for p in parts {
                flatten_into(m, p, depth + 1, out);
            }
        }
    }
}

fn flatten_chart(m: &Mesh, chart: &[usize], force: bool) -> Option<HashMap<u32, [f32; 2]>> {
    let area = |uv: &HashMap<u32, [f32; 2]>| -> (f32, f32, usize) {
        let (mut pos, mut neg, mut flips) = (0.0f32, 0.0f32, 0usize);
        for &f in chart {
            let p = m.tri_points(&m.tris[f]);
            let u: Vec<[f32; 2]> = p.iter().map(|x| uv[x]).collect();
            let a = (u[1][0] - u[0][0]) * (u[2][1] - u[0][1]) - (u[2][0] - u[0][0]) * (u[1][1] - u[0][1]);
            if a >= 0.0 {
                pos += a;
            } else {
                neg -= a;
                flips += 1;
            }
        }
        (pos, neg, flips)
    };
    let a3: f32 = chart.iter().map(|&f| len(m.tri_cross(&m.tris[f]))).sum();
    let mut uv = lscm(m, chart);
    let (pos, neg, flips) = area(&uv);
    let (big, small) = if neg > pos { (neg, pos) } else { (pos, neg) };
    let folded = big < a3 * 1e-3 || small > big * 0.05 || (flips.min(chart.len() - flips) * 10 > chart.len());
    if folded && !force {
        return None;
    }
    if folded {
        let nn = m.selection_normal_of(chart);
        let u = norm(if nn[1].abs() < 0.9 { cross(nn, [0.0, 1.0, 0.0]) } else { cross(nn, [1.0, 0.0, 0.0]) });
        let v = cross(nn, u);
        for (p, q) in uv.iter_mut() {
            let x = m.points[*p as usize];
            *q = [dot(x, u), dot(x, v)];
        }
    }
    let (pos, neg, _) = area(&uv);
    if neg > pos {
        for q in uv.values_mut() {
            q[0] = -q[0];
        }
    }
    let auv = pos.max(neg).max(1e-12);
    let k = (a3 / auv).sqrt();
    if k.is_finite() && k > 0.0 {
        for q in uv.values_mut() {
            *q = [q[0] * k, q[1] * k];
        }
    }
    Some(uv)
}

impl Mesh {
    pub fn selection_normal_of(&self, faces: &[usize]) -> V3 {
        let mut n = [0.0; 3];
        for &f in faces {
            n = add(n, scale(self.tri_cross(&self.tris[f]), self.winding));
        }
        let n = norm(n);
        if len(n) < 0.5 {
            [0.0, 1.0, 0.0]
        } else {
            n
        }
    }
}

struct Laid {
    faces: Vec<usize>,
    uv: HashMap<u32, [f32; 2]>,
}

fn tidy(uv: &mut HashMap<u32, [f32; 2]>) -> [f32; 2] {
    let mut best = (f32::MAX, 0.0f32);
    for step in 0..18 {
        let a = step as f32 * 5.0f32.to_radians();
        let (s, c) = a.sin_cos();
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for q in uv.values() {
            let r = [q[0] * c - q[1] * s, q[0] * s + q[1] * c];
            for k in 0..2 {
                lo[k] = lo[k].min(r[k]);
                hi[k] = hi[k].max(r[k]);
            }
        }
        let area = (hi[0] - lo[0]) * (hi[1] - lo[1]);
        if area < best.0 {
            best = (area, a);
        }
    }
    let (s, c) = best.1.sin_cos();
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for q in uv.values_mut() {
        *q = [q[0] * c - q[1] * s, q[0] * s + q[1] * c];
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    for q in uv.values_mut() {
        *q = [q[0] - lo[0], q[1] - lo[1]];
    }
    [(hi[0] - lo[0]).max(1e-6), (hi[1] - lo[1]).max(1e-6)]
}

fn pack(laid: &mut [Laid], margin: f32) {
    let mut sizes: Vec<[f32; 2]> = laid.iter_mut().map(|l| tidy(&mut l.uv)).collect();
    let total: f32 = sizes.iter().map(|s| s[0] * s[1]).sum();
    let side = (total * 1.25).sqrt().max(sizes.iter().map(|s| s[0].max(s[1])).fold(0.0, f32::max));
    let pad = side * margin;
    let mut order: Vec<usize> = (0..laid.len()).collect();
    order.sort_by(|&a, &b| sizes[b][1].partial_cmp(&sizes[a][1]).unwrap_or(std::cmp::Ordering::Equal));
    let (mut x, mut y, mut shelf) = (pad, pad, 0.0f32);
    let mut placed = vec![[0.0f32; 2]; laid.len()];
    let mut used_w = 0.0f32;
    for &i in &order {
        let s = sizes[i];
        if x + s[0] + pad > side && x > pad {
            x = pad;
            y += shelf + pad;
            shelf = 0.0;
        }
        placed[i] = [x, y];
        x += s[0] + pad;
        used_w = used_w.max(x);
        shelf = shelf.max(s[1]);
    }
    let used_h = y + shelf + pad;
    let k = 1.0 / used_w.max(used_h).max(1e-6);
    for (i, l) in laid.iter_mut().enumerate() {
        for q in l.uv.values_mut() {
            *q = [(q[0] + placed[i][0]) * k, (q[1] + placed[i][1]) * k];
        }
        let _ = &mut sizes[i];
    }
}

fn apply(m: &mut Mesh, laid: &[Laid], set: usize) {
    let mut owner: HashMap<usize, usize> = HashMap::new();
    for (ci, l) in laid.iter().enumerate() {
        for &f in &l.faces {
            owner.insert(f, ci);
        }
    }
    let mut users: HashMap<u32, HashSet<usize>> = HashMap::new();
    for (fi, t) in m.tris.iter().enumerate() {
        let o = owner.get(&fi).copied().unwrap_or(usize::MAX);
        for &c in &t.c {
            users.entry(c).or_default().insert(o);
        }
    }
    let mut copies: HashMap<(u32, usize), u32> = HashMap::new();
    for (ci, l) in laid.iter().enumerate() {
        for &f in &l.faces {
            let t = m.tris[f];
            let mut nc = t.c;
            for k in 0..3 {
                let c = t.c[k];
                let p = m.corners[c as usize].point;
                let shared = users.get(&c).is_some_and(|u| u.len() > 1);
                let target = if shared {
                    *copies.entry((c, ci)).or_insert_with(|| m.clone_corner(c, p))
                } else {
                    c
                };
                if let Some(&uv) = l.uv.get(&p) {
                    Arc::make_mut(&mut m.corners)[target as usize].uv[set] = uv;
                }
                nc[k] = target;
            }
            Arc::make_mut(&mut m.tris)[f] = Tri { shape: t.shape, c: nc };
        }
    }
}

pub fn unwrap(m: &mut Mesh, set: usize, margin: f32) -> usize {
    let mut faces = m.selected_faces();
    if faces.is_empty() {
        faces = (0..m.tris.len()).collect();
    }
    let cs = charts(m, &faces);
    let mut laid: Vec<Laid> = Vec::new();
    for c in cs {
        flatten_into(m, c, 0, &mut laid);
    }
    pack(&mut laid, margin);
    apply(m, &laid, set);
    laid.len()
}

pub fn project_from_view(m: &mut Mesh, set: usize, right: V3, up: V3) -> usize {
    let faces = m.selected_faces();
    if faces.is_empty() {
        return 0;
    }
    let mut uv: HashMap<u32, [f32; 2]> = HashMap::new();
    for &f in &faces {
        for p in m.tri_points(&m.tris[f]) {
            let q = m.points[p as usize];
            uv.insert(p, [dot(q, right), -dot(q, up)]);
        }
    }
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for q in uv.values() {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    let s = 1.0 / (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-6);
    for q in uv.values_mut() {
        *q = [(q[0] - lo[0]) * s, (q[1] - lo[1]) * s];
    }
    apply(m, &[Laid { faces: faces.clone(), uv }], set);
    1
}

pub fn selected_corners(m: &Mesh) -> Vec<u32> {
    let mut c: Vec<u32> = m.selected_faces().iter().flat_map(|&f| m.tris[f].c).collect();
    c.sort_unstable();
    c.dedup();
    c
}

pub fn uv_center(m: &Mesh, set: usize) -> [f32; 2] {
    let c = selected_corners(m);
    if c.is_empty() {
        return [0.5, 0.5];
    }
    let s = c.iter().fold([0.0f32; 2], |a, &x| {
        let u = m.corners[x as usize].uv[set];
        [a[0] + u[0], a[1] + u[1]]
    });
    [s[0] / c.len() as f32, s[1] / c.len() as f32]
}

pub fn transform_uvs(m: &mut Mesh, set: usize, offset: [f32; 2], angle: f32, scale_by: [f32; 2]) -> usize {
    let cs = selected_corners(m);
    let c = uv_center(m, set);
    let (s, co) = angle.sin_cos();
    let corners = Arc::make_mut(&mut m.corners);
    for &x in &cs {
        let u = corners[x as usize].uv[set];
        let d = [(u[0] - c[0]) * scale_by[0], (u[1] - c[1]) * scale_by[1]];
        let r = [d[0] * co - d[1] * s, d[0] * s + d[1] * co];
        corners[x as usize].uv[set] = [c[0] + r[0] + offset[0], c[1] + r[1] + offset[1]];
    }
    cs.len()
}

pub fn stretch(m: &Mesh, set: usize, faces: &[usize]) -> Vec<f32> {
    let ratio: Vec<f32> = faces
        .iter()
        .map(|&f| {
            let t = m.tris[f];
            let u: Vec<[f32; 2]> = t.c.iter().map(|&c| m.corners[c as usize].uv[set]).collect();
            let a_uv = ((u[1][0] - u[0][0]) * (u[2][1] - u[0][1]) - (u[2][0] - u[0][0]) * (u[1][1] - u[0][1])).abs();
            let a_3d = len(m.tri_cross(&t));
            if a_3d < 1e-12 {
                1.0
            } else {
                a_uv / a_3d
            }
        })
        .collect();
    let mut sorted = ratio.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med = sorted.get(sorted.len() / 2).copied().unwrap_or(1.0).max(1e-12);
    ratio.into_iter().map(|r| r / med).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cubify_formats::bmdedit::{EditModel, EditShape, EditVertex, Skin};

    fn grid(n: usize) -> Mesh {
        let mut s = EditShape { matrix_type: 0, has_normal: true, has_c0: false, has_c1: false, has_uv: [true, false, false, false, false, false, false, false], verts: vec![], tris: vec![] };
        for j in 0..=n {
            for i in 0..=n {
                s.verts.push(EditVertex { pos: [i as f32, 0.0, j as f32], nrm: [0.0, 1.0, 0.0], c0: [1.0; 4], c1: [1.0; 4], uv: [[0.0; 2]; 8], skin: Skin::Rigid(0) });
            }
        }
        let w = (n + 1) as u32;
        for j in 0..n as u32 {
            for i in 0..n as u32 {
                let (a, b, c, d) = (j * w + i, j * w + i + 1, (j + 1) * w + i + 1, (j + 1) * w + i);
                s.tris.push([a, c, b]);
                s.tris.push([a, d, c]);
            }
        }
        Mesh::from_edit(&EditModel { shapes: vec![s] })
    }

    #[test]
    fn flat_grid_unwraps_without_stretch() {
        let mut m = grid(6);
        m.select_all();
        assert_eq!(unwrap(&mut m, 0, 0.01), 1);
        let faces: Vec<usize> = (0..m.tris.len()).collect();
        let st = stretch(&m, 0, &faces);
        assert!(st.iter().all(|&s| (s - 1.0).abs() < 0.02), "a flat grid must unwrap with no stretch: {:?}", &st[..4]);
        assert!(m.corners.iter().all(|c| (-1e-4..=1.0001).contains(&c.uv[0][0]) && (-1e-4..=1.0001).contains(&c.uv[0][1])));
    }

    #[test]
    fn seams_split_charts_and_get_their_own_corners() {
        let mut m = grid(4);
        let mid: Vec<u32> = (0..m.points.len() as u32).filter(|&p| (m.points[p as usize][0] - 2.0).abs() < 1e-4).collect();
        m.set_selection(&mid, false);
        assert!(set_seams(&mut m, true) >= 4);
        m.select_all();
        assert_eq!(unwrap(&mut m, 0, 0.02), 2);
        let p = mid[1];
        let used: HashSet<u32> = m.tris.iter().flat_map(|t| t.c).collect();
        let uvs: HashSet<[i32; 2]> = used.iter().map(|&c| &m.corners[c as usize]).filter(|c| c.point == p).map(|c| c.uv[0].map(|x| (x * 1e4) as i32)).collect();
        assert_eq!(uvs.len(), 2);
    }

    #[test]
    fn real_models_unwrap() {
        use cubify_formats::{bmd, bmdedit};
        let Ok(list) = std::env::var("CUBIFY_TEST_BMDS") else { return };
        for path in list.split(',') {
            let d = cubify_formats::yaz0::decompress_if_needed(&std::fs::read(path).unwrap()).unwrap();
            let b = bmd::read(&d, path).unwrap();
            let e = bmdedit::EditModel::from_bmd(&b).unwrap();
            let mut m = Mesh::from_edit(&e);
            let seams = m.seams.len();
            let n = unwrap(&mut m, 0, 0.01);
            let used: HashSet<u32> = m.tris.iter().flat_map(|t| t.c).collect();
            assert!(used.iter().all(|&c| { let u = m.corners[c as usize].uv[0]; (-1e-3..=1.001).contains(&u[0]) && (-1e-3..=1.001).contains(&u[1]) }), "{path}");
            assert!(used.iter().all(|&c| m.corners[c as usize].uv[0].iter().all(|x| x.is_finite())), "{path}: nan uv");
            let faces: Vec<usize> = (0..m.tris.len()).collect();
            let st = stretch(&m, 0, &faces);
            let mut s2 = st.clone();
            s2.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let p90 = s2[s2.len() * 9 / 10];
            println!("{path}: {} tris, {seams} seams, {n} pieces, stretch p90 {p90:.2}", m.tris.len());
            let out = bmdedit::write(&d, &b, &m.to_edit(&e)).unwrap();
            let b2 = bmd::read(&out, path).unwrap();
            assert_eq!(b2.shapes.iter().map(|s| s.tris.len()).sum::<usize>(), m.tris.len());
        }
    }

    #[test]
    fn project_and_transform() {
        let mut m = grid(3);
        m.select_all();
        assert_eq!(project_from_view(&mut m, 0, [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]), 1);
        let c0 = uv_center(&m, 0);
        assert!((c0[0] - 0.5).abs() < 1e-4 && (c0[1] - 0.5).abs() < 1e-4);
        transform_uvs(&mut m, 0, [0.25, 0.0], 0.0, [0.5, 0.5]);
        let c1 = uv_center(&m, 0);
        assert!((c1[0] - 0.75).abs() < 1e-4);
        let faces: Vec<usize> = (0..m.tris.len()).collect();
        let st = stretch(&m, 0, &faces);
        assert!(st.iter().all(|&s| (s - 1.0).abs() < 0.01));
    }

    #[test]
    fn a_curved_strip_unwraps_flat() {
        let mut m = grid(8);
        let pts: Vec<V3> = m.points.iter().map(|p| {
            let a = p[0] / 8.0 * std::f32::consts::PI;
            [a.cos() * 8.0 / std::f32::consts::PI, a.sin() * 8.0 / std::f32::consts::PI, p[2]]
        }).collect();
        m.points = Arc::new(pts);
        m.select_all();
        unwrap(&mut m, 0, 0.01);
        let faces: Vec<usize> = (0..m.tris.len()).collect();
        let st = stretch(&m, 0, &faces);
        let worst = st.iter().fold(0.0f32, |a, &s| a.max((s - 1.0).abs()));
        assert!(worst < 0.1, "curved strip stretched by {worst}");
    }
}

/// Carries on the texture of the faces round the selection: fits how the neighbouring faces (same shape, within a
/// couple of rings) lay the texture over the surface (a flat projection: texture = a·x + b·z + c, on the two axes
/// across the selection's main facing) and lays the selected faces the same way. Also takes the neighbours'
/// vertex colour at the nearest point. Returns the number of faces changed (0 = too few neighbours).
pub fn match_neighbours(m: &mut Mesh, set: usize) -> usize {
    let faces = m.selected_faces();
    if faces.is_empty() {
        return 0;
    }
    let fs: HashSet<usize> = faces.iter().copied().collect();
    let n = m.selection_normal();
    let ax = if n[1].abs() >= n[0].abs() && n[1].abs() >= n[2].abs() { [0, 2] } else if n[0].abs() >= n[2].abs() { [1, 2] } else { [0, 1] };
    let mut done = 0;
    let shapes: HashSet<u32> = faces.iter().map(|&f| m.tris[f].shape).collect();
    for shape in shapes {
        let mine: Vec<usize> = faces.iter().copied().filter(|&f| m.tris[f].shape == shape).collect();
        let mut pts: HashSet<u32> = mine.iter().flat_map(|&f| m.tri_points(&m.tris[f])).collect();
        let mut near: Vec<usize> = Vec::new();
        for _ in 0..3 {
            near = (0..m.tris.len()).filter(|f| !fs.contains(f) && m.tris[*f].shape == shape && m.tri_points(&m.tris[*f]).iter().any(|p| pts.contains(p))).collect();
            if near.len() >= 6 {
                break;
            }
            for &f in &near {
                pts.extend(m.tri_points(&m.tris[f]));
            }
        }
        // least squares for u and v: [x z 1] -> uv
        let mut ata = [[0f64; 3]; 3];
        let mut atu = [[0f64; 3]; 2];
        let mut samples: Vec<(V3, [f32; 4])> = Vec::new();
        for &f in &near {
            for &c in &m.tris[f].c {
                let co = &m.corners[c as usize];
                let p = m.points[co.point as usize];
                let r = [p[ax[0]] as f64, p[ax[1]] as f64, 1.0];
                for i in 0..3 {
                    for j in 0..3 {
                        ata[i][j] += r[i] * r[j];
                    }
                    atu[0][i] += r[i] * co.uv[set][0] as f64;
                    atu[1][i] += r[i] * co.uv[set][1] as f64;
                }
                samples.push((p, co.c0));
            }
        }
        let Some(inv) = inv3(ata) else { continue };
        let coef: Vec<[f64; 3]> = (0..2).map(|k| [0, 1, 2].map(|i| (0..3).map(|j| inv[i][j] * atu[k][j]).sum::<f64>())).collect();
        // own corners for the selected faces, then lay them
        let used_elsewhere: HashSet<u32> = (0..m.tris.len()).filter(|f| !fs.contains(f)).flat_map(|f| m.tris[f].c).collect();
        for &f in &mine {
            for k in 0..3 {
                let c = m.tris[f].c[k];
                let c = if used_elsewhere.contains(&c) {
                    let p = m.corners[c as usize].point;
                    let nc = m.clone_corner(c, p);
                    Arc::make_mut(&mut m.tris)[f].c[k] = nc;
                    nc
                } else {
                    c
                };
                let p = m.points[m.corners[c as usize].point as usize];
                let r = [p[ax[0]] as f64, p[ax[1]] as f64, 1.0];
                let uv = [(coef[0][0] * r[0] + coef[0][1] * r[1] + coef[0][2]) as f32, (coef[1][0] * r[0] + coef[1][1] * r[1] + coef[1][2]) as f32];
                let col = samples.iter().min_by(|a, b| len(sub(a.0, p)).partial_cmp(&len(sub(b.0, p))).unwrap_or(std::cmp::Ordering::Equal)).map(|s| s.1);
                let co = &mut Arc::make_mut(&mut m.corners)[c as usize];
                co.uv[set] = uv;
                if let Some(col) = col {
                    co.c0 = col;
                }
            }
            done += 1;
        }
    }
    let pts: Vec<u32> = faces.iter().flat_map(|&f| m.tri_points(&m.tris[f])).collect();
    m.mark_dirty(&pts);
    done
}

fn inv3(a: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0]) + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
    if det.abs() < 1e-9 {
        return None;
    }
    let d = 1.0 / det;
    Some([
        [(a[1][1] * a[2][2] - a[1][2] * a[2][1]) * d, (a[0][2] * a[2][1] - a[0][1] * a[2][2]) * d, (a[0][1] * a[1][2] - a[0][2] * a[1][1]) * d],
        [(a[1][2] * a[2][0] - a[1][0] * a[2][2]) * d, (a[0][0] * a[2][2] - a[0][2] * a[2][0]) * d, (a[0][2] * a[1][0] - a[0][0] * a[1][2]) * d],
        [(a[1][0] * a[2][1] - a[1][1] * a[2][0]) * d, (a[0][1] * a[2][0] - a[0][0] * a[2][1]) * d, (a[0][0] * a[1][1] - a[0][1] * a[1][0]) * d],
    ])
}
