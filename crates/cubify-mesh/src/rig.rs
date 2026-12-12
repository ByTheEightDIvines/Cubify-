use std::collections::HashMap;
use std::sync::Arc;

use cubify_formats::bmd::{self, Bmd, Mat4};
use cubify_formats::bmdedit::{invert, Skin};

use crate::mesh::*;

#[derive(Debug, Clone)]
pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub scale: [f32; 3],
    pub rotation: [f32; 3],
    pub translation: [f32; 3],
    pub world: Mat4,
}

#[derive(Debug, Clone, Default)]
pub struct Skeleton {
    pub joints: Vec<Joint>,
}

pub fn xform(m: &Mat4, p: V3) -> V3 {
    let (x, y, z) = (p[0] as f64, p[1] as f64, p[2] as f64);
    [(m[0] * x + m[1] * y + m[2] * z + m[3]) as f32, (m[4] * x + m[5] * y + m[6] * z + m[7]) as f32, (m[8] * x + m[9] * y + m[10] * z + m[11]) as f32]
}

fn head_of(m: &Mat4) -> V3 {
    [m[3] as f32, m[7] as f32, m[11] as f32]
}

impl Skeleton {
    pub fn from_bmd(b: &Bmd) -> Skeleton {
        Skeleton {
            joints: b
                .joints
                .iter()
                .enumerate()
                .map(|(i, j)| Joint { name: j.name.clone(), parent: j.parent, scale: j.scale, rotation: j.rotation, translation: j.translation, world: b.world.get(i).copied().unwrap_or(bmd::IDENTITY) })
                .collect(),
        }
    }

    pub fn head(&self, j: usize) -> V3 {
        head_of(&self.joints[j].world)
    }

    pub fn children(&self, j: usize) -> Vec<usize> {
        (0..self.joints.len()).filter(|&k| self.joints[k].parent == Some(j)).collect()
    }

    pub fn bone(&self, j: usize) -> (V3, V3) {
        let h = self.head(j);
        let kids = self.children(j);
        if !kids.is_empty() {
            let t = scale(kids.iter().fold([0.0; 3], |a, &k| add(a, self.head(k))), 1.0 / kids.len() as f32);
            return (h, t);
        }
        match self.joints[j].parent {
            Some(p) => {
                let d = sub(h, self.head(p));
                (h, add(h, scale(d, 0.3)))
            }
            None => (h, h),
        }
    }

    pub fn posed(&self, extra: &HashMap<usize, [f32; 3]>) -> Vec<Mat4> {
        let mut out: Vec<Mat4> = vec![bmd::IDENTITY; self.joints.len()];
        let mut done = vec![false; self.joints.len()];
        fn go(s: &Skeleton, j: usize, extra: &HashMap<usize, [f32; 3]>, out: &mut Vec<Mat4>, done: &mut Vec<bool>) {
            if done[j] {
                return;
            }
            let jt = &s.joints[j];
            let local = bmd::srt(jt.scale, jt.rotation, jt.translation);
            let local = match extra.get(&j) {
                Some(r) => bmd::mul(&local, &bmd::srt([1.0; 3], *r, [0.0; 3])),
                None => local,
            };
            let w = match jt.parent {
                Some(p) if p < s.joints.len() && p != j => {
                    go(s, p, extra, out, done);
                    bmd::mul(&out[p], &local)
                }
                _ => local,
            };
            out[j] = w;
            done[j] = true;
        }
        for j in 0..self.joints.len() {
            go(self, j, extra, &mut out, &mut done);
        }
        out
    }
}

pub const HEAT: f64 = 4.0;

fn seg_dist(p: V3, a: V3, b: V3) -> f32 {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 < 1e-12 { 0.0 } else { (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0) };
    len(sub(p, add(a, scale(ab, t))))
}

pub fn point_weights(m: &Mesh) -> Vec<Vec<(u16, f32)>> {
    let mut out: Vec<Option<Vec<(u16, f32)>>> = vec![None; m.points.len()];
    for c in m.corners.iter() {
        let p = c.point as usize;
        if p < out.len() && out[p].is_none() {
            out[p] = Some(match &c.skin {
                Skin::Rigid(j) => vec![(*j, 1.0)],
                Skin::Weights(w) => w.clone(),
            });
        }
    }
    out.into_iter().map(|w| w.unwrap_or_default()).collect()
}

pub fn tidy(w: &[(u16, f32)]) -> Vec<(u16, f32)> {
    let mut merged: HashMap<u16, f32> = HashMap::new();
    for &(j, v) in w {
        if v > 0.0 && v.is_finite() {
            *merged.entry(j).or_insert(0.0) += v;
        }
    }
    let mut v: Vec<(u16, f32)> = merged.into_iter().collect();
    v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then(a.0.cmp(&b.0)));
    v.truncate(4);
    v.retain(|x| x.1 >= 0.01);
    let s: f32 = v.iter().map(|x| x.1).sum();
    if s <= 0.0 {
        return v;
    }
    v.iter_mut().for_each(|x| x.1 /= s);
    v
}

pub fn set_point_weights(m: &mut Mesh, w: &[Option<Vec<(u16, f32)>>]) -> usize {
    let corners = Arc::make_mut(&mut m.corners);
    let mut n = 0;
    let mut touched = Vec::new();
    for c in corners.iter_mut() {
        let Some(Some(ws)) = w.get(c.point as usize) else { continue };
        let t = tidy(ws);
        if t.is_empty() {
            continue;
        }
        c.skin = if t.len() == 1 { Skin::Rigid(t[0].0) } else { Skin::Weights(t) };
        n += 1;
        touched.push(c.point);
    }
    touched.sort_unstable();
    touched.dedup();
    m.mark_dirty(&touched);
    n
}

pub fn auto_weights(m: &Mesh, sk: &Skeleton, only: Option<&[u32]>, bones: Option<&[usize]>) -> Vec<Option<Vec<(u16, f32)>>> {
    let np = m.points.len();
    let mut out = vec![None; np];
    if sk.joints.is_empty() || np == 0 {
        return out;
    }
    let bone_list: Vec<usize> = bones.map(|b| b.to_vec()).unwrap_or_else(|| (0..sk.joints.len()).collect());
    let segs: Vec<(V3, V3)> = bone_list.iter().map(|&j| sk.bone(j)).collect();
    let active: Vec<bool> = match only {
        Some(o) => {
            let mut a = vec![false; np];
            o.iter().for_each(|&p| a[p as usize] = true);
            a
        }
        None => vec![true; np],
    };
    let mut heat = vec![0.0f64; np];
    let mut nearest: Vec<Vec<usize>> = vec![Vec::new(); np];
    for i in 0..np {
        let p = m.points[i];
        let d: Vec<f32> = segs.iter().map(|&(a, b)| seg_dist(p, a, b)).collect();
        let dmin = d.iter().copied().fold(f32::MAX, f32::min).max(1e-4);
        nearest[i] = (0..d.len()).filter(|&k| d[k] <= dmin * 1.0001 + 1e-6).collect();
        heat[i] = 1.0 / (dmin as f64 * dmin as f64);
    }
    let nb = m.neighbours();
    let mut el = 0.0f64;
    let mut ne = 0.0f64;
    for (i, n) in nb.iter().enumerate() {
        for &j in n {
            el += len(sub(m.points[i], m.points[j as usize])) as f64;
            ne += 1.0;
        }
    }
    let mean = if ne > 0.0 { el / ne } else { 1.0 };
    let k = mean * mean * HEAT;
    for h in heat.iter_mut() {
        *h *= k;
    }
    let mut per_point: Vec<Vec<(u16, f32)>> = vec![Vec::new(); np];
    let mut used: Vec<bool> = vec![false; segs.len()];
    for n in &nearest {
        for &b in n {
            used[b] = true;
        }
    }
    let apply = |x: &[f64], y: &mut [f64]| {
        for i in 0..np {
            let mut s = (nb[i].len() as f64 + heat[i]) * x[i];
            for &j in &nb[i] {
                s -= x[j as usize];
            }
            y[i] = s;
        }
    };
    for (bi, &on) in used.iter().enumerate() {
        if !on {
            continue;
        }
        let rhs: Vec<f64> = (0..np).map(|i| if nearest[i].contains(&bi) { heat[i] / nearest[i].len() as f64 } else { 0.0 }).collect();
        let mut x: Vec<f64> = (0..np).map(|i| if nearest[i].contains(&bi) { 1.0 / nearest[i].len() as f64 } else { 0.0 }).collect();
        let mut ax = vec![0.0; np];
        apply(&x, &mut ax);
        let mut r: Vec<f64> = (0..np).map(|i| rhs[i] - ax[i]).collect();
        let mut d = r.clone();
        let mut rr: f64 = r.iter().map(|v| v * v).sum();
        let tol = rhs.iter().map(|v| v * v).sum::<f64>() * 1e-12;
        let mut ad = vec![0.0; np];
        for _ in 0..400 {
            if rr <= tol {
                break;
            }
            apply(&d, &mut ad);
            let dad: f64 = d.iter().zip(&ad).map(|(a, b)| a * b).sum();
            if dad.abs() < 1e-300 {
                break;
            }
            let a = rr / dad;
            for i in 0..np {
                x[i] += a * d[i];
                r[i] -= a * ad[i];
            }
            let rr2: f64 = r.iter().map(|v| v * v).sum();
            let beta = rr2 / rr;
            rr = rr2;
            for i in 0..np {
                d[i] = r[i] + beta * d[i];
            }
        }
        for i in 0..np {
            if x[i] > 0.005 {
                per_point[i].push((bone_list[bi] as u16, x[i] as f32));
            }
        }
    }
    for i in 0..np {
        if !active[i] {
            continue;
        }
        let mut w = tidy(&per_point[i]);
        if w.is_empty() {
            w = vec![(bone_list[nearest[i][0]] as u16, 1.0)];
        }
        out[i] = Some(w);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeightMode {
    #[default]
    Add,
    Subtract,
    Set,
    Smooth,
}

#[allow(clippy::too_many_arguments)]
pub fn paint_weight(m: &mut Mesh, joint: u16, mode: WeightMode, value: f32, center: V3, radius: f32, strength: f32, hardness: f32, symmetric: Option<u16>) -> usize {
    let cur = point_weights(m);
    let nb = if mode == WeightMode::Smooth { m.neighbours() } else { vec![] };
    let mut new: Vec<Option<Vec<(u16, f32)>>> = vec![None; cur.len()];
    let mut n = 0;
    let mut sides = vec![(center, joint)];
    if let Some(mj) = symmetric {
        sides.push(([-center[0], center[1], center[2]], mj));
    }
    for (c, jt) in sides {
        for (i, p) in m.points.iter().enumerate() {
            let d = len(sub(*p, c)) / radius.max(1e-6);
            if d >= 1.0 {
                continue;
            }
            let f = {
                let h = hardness.clamp(0.0, 0.999);
                if d <= h {
                    1.0
                } else {
                    let s = 1.0 - (d - h) / (1.0 - h);
                    s * s * (3.0 - 2.0 * s)
                }
            } * strength.clamp(0.0, 1.0);
            let w = new[i].clone().unwrap_or_else(|| cur[i].clone());
            let have = w.iter().find(|x| x.0 == jt).map(|x| x.1).unwrap_or(0.0);
            let target = match mode {
                WeightMode::Add => (have + f * 0.25).min(1.0),
                WeightMode::Subtract => (have - f * 0.25).max(0.0),
                WeightMode::Set => have + (value.clamp(0.0, 1.0) - have) * f,
                WeightMode::Smooth => {
                    let nn = &nb[i];
                    if nn.is_empty() {
                        have
                    } else {
                        let avg: f32 = nn.iter().map(|&q| cur[q as usize].iter().find(|x| x.0 == jt).map(|x| x.1).unwrap_or(0.0)).sum::<f32>() / nn.len() as f32;
                        have + (avg - have) * f
                    }
                }
            };
            new[i] = Some(set_one(&w, jt, target));
            n += 1;
        }
    }
    set_point_weights(m, &new);
    n
}

pub fn set_one(w: &[(u16, f32)], j: u16, v: f32) -> Vec<(u16, f32)> {
    let v = v.clamp(0.0, 1.0);
    let others: Vec<(u16, f32)> = w.iter().filter(|x| x.0 != j).copied().collect();
    let os: f32 = others.iter().map(|x| x.1).sum();
    let mut out = Vec::new();
    if v > 0.0 {
        out.push((j, v));
    }
    if os > 1e-6 {
        out.extend(others.iter().map(|&(k, x)| (k, x / os * (1.0 - v))));
    } else if v < 1.0 && !w.is_empty() && out.is_empty() {
        return w.to_vec();
    }
    if out.is_empty() {
        return w.to_vec();
    }
    out
}

pub fn mirror_joint(sk: &Skeleton, j: usize) -> Option<usize> {
    let n = &sk.joints.get(j)?.name;
    let swaps = [("L", "R"), ("R", "L"), ("_l", "_r"), ("_r", "_l"), ("Left", "Right"), ("Right", "Left")];
    for (a, b) in swaps {
        for (k, other) in sk.joints.iter().enumerate() {
            if k == j {
                continue;
            }
            if let Some(pos) = n.rfind(a) {
                let mut cand = n.clone();
                cand.replace_range(pos..pos + a.len(), b);
                if other.name == cand {
                    return Some(k);
                }
            }
        }
    }
    None
}

pub fn transfer_weights(m: &Mesh, reference: &Mesh, remap: &dyn Fn(u16) -> Option<u16>, only: Option<&[u32]>) -> Vec<Option<Vec<(u16, f32)>>> {
    let rw = point_weights(reference);
    let tris: Vec<[u32; 3]> = reference.tris.iter().map(|t| reference.tri_points(t)).collect();
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in reference.points.iter() {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let size = (0..3).map(|k| hi[k] - lo[k]).fold(0.0f32, f32::max).max(1e-3);
    let cell = size / 32.0;
    let key = |p: V3| -> [i32; 3] { std::array::from_fn(|k| ((p[k] - lo[k]) / cell).floor() as i32) };
    let mut grid: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    for (ti, t) in tris.iter().enumerate() {
        let ps = t.map(|p| reference.points[p as usize]);
        let (a, b) = (key(std::array::from_fn(|k| ps.iter().map(|p| p[k]).fold(f32::MAX, f32::min))), key(std::array::from_fn(|k| ps.iter().map(|p| p[k]).fold(f32::MIN, f32::max))));
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    grid.entry([x, y, z]).or_default().push(ti);
                }
            }
        }
    }
    let mut out = vec![None; m.points.len()];
    let todo: Vec<u32> = only.map(|o| o.to_vec()).unwrap_or_else(|| (0..m.points.len() as u32).collect());
    for &pi in &todo {
        let p = m.points[pi as usize];
        let c = key(p);
        let mut best: Option<(f32, usize, [f32; 3])> = None;
        for ring in 0..40 {
            for x in c[0] - ring..=c[0] + ring {
                for y in c[1] - ring..=c[1] + ring {
                    for z in c[2] - ring..=c[2] + ring {
                        if (x - c[0]).abs() != ring && (y - c[1]).abs() != ring && (z - c[2]).abs() != ring {
                            continue;
                        }
                        let Some(list) = grid.get(&[x, y, z]) else { continue };
                        for &ti in list {
                            let t = tris[ti];
                            let (q, bc) = closest_on_tri(p, reference.points[t[0] as usize], reference.points[t[1] as usize], reference.points[t[2] as usize]);
                            let d = len(sub(p, q));
                            if best.is_none_or(|b| d < b.0) {
                                best = Some((d, ti, bc));
                            }
                        }
                    }
                }
            }
            if let Some((d, _, _)) = best {
                if d < ring as f32 * cell {
                    break;
                }
            }
        }
        let Some((_, ti, bc)) = best else { continue };
        let mut acc: Vec<(u16, f32)> = Vec::new();
        for (k, &rp) in tris[ti].iter().enumerate() {
            for &(j, w) in &rw[rp as usize] {
                if let Some(nj) = remap(j) {
                    acc.push((nj, w * bc[k]));
                }
            }
        }
        let t = tidy(&acc);
        if !t.is_empty() {
            out[pi as usize] = Some(t);
        }
    }
    out
}

pub fn closest_on_tri(p: V3, a: V3, b: V3, c: V3) -> (V3, [f32; 3]) {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0]);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0.0, 1.0, 0.0]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (add(a, scale(ab, v)), [1.0 - v, v, 0.0]);
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0.0, 0.0, 1.0]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (add(a, scale(ac, w)), [1.0 - w, 0.0, w]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (add(b, scale(sub(c, b), w)), [0.0, 1.0 - w, w]);
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    (add(a, add(scale(ab, v), scale(ac, w))), [1.0 - v - w, v, w])
}

pub fn pose_points(m: &Mesh, sk: &Skeleton, posed: &[Mat4]) -> Vec<V3> {
    let deform: Vec<Mat4> = (0..sk.joints.len()).map(|j| bmd::mul(&posed[j], &invert(&sk.joints[j].world).unwrap_or(bmd::IDENTITY))).collect();
    let w = point_weights(m);
    m.points
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let mut acc = [0.0f32; 3];
            let mut tot = 0.0;
            for &(j, wt) in &w[i] {
                if let Some(d) = deform.get(j as usize) {
                    acc = add(acc, scale(xform(d, p), wt));
                    tot += wt;
                }
            }
            if tot > 1e-6 {
                scale(acc, 1.0 / tot)
            } else {
                p
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cubify_formats::bmdedit::{EditModel, EditShape, EditVertex};

    fn tube() -> (Mesh, Skeleton) {
        let mut s = EditShape { matrix_type: 0, has_normal: true, has_c0: false, has_c1: false, has_uv: [false; 8], verts: vec![], tris: vec![] };
        let n = 8u32;
        for ring in 0..10 {
            for k in 0..n {
                let a = k as f32 / n as f32 * std::f32::consts::TAU;
                s.verts.push(EditVertex { pos: [a.cos(), ring as f32, a.sin()], nrm: [a.cos(), 0.0, a.sin()], c0: [1.0; 4], c1: [1.0; 4], uv: [[0.0; 2]; 8], skin: Skin::Rigid(0) });
            }
        }
        for ring in 0..9u32 {
            for k in 0..n {
                let (a, b, c, d) = (ring * n + k, ring * n + (k + 1) % n, (ring + 1) * n + (k + 1) % n, (ring + 1) * n + k);
                s.tris.push([a, b, c]);
                s.tris.push([a, c, d]);
            }
        }
        let m = Mesh::from_edit(&EditModel { shapes: vec![s] });
        let mut w1 = bmd::IDENTITY;
        w1[7] = 5.0;
        let sk = Skeleton {
            joints: vec![
                Joint { name: "upperL".into(), parent: None, scale: [1.0; 3], rotation: [0.0; 3], translation: [0.0; 3], world: bmd::IDENTITY },
                Joint { name: "lowerL".into(), parent: Some(0), scale: [1.0; 3], rotation: [0.0; 3], translation: [0.0, 5.0, 0.0], world: w1 },
            ],
        };
        (m, sk)
    }

    fn weight_of(w: &[(u16, f32)], j: u16) -> f32 {
        w.iter().find(|x| x.0 == j).map(|x| x.1).unwrap_or(0.0)
    }

    #[test]
    fn auto_weights_blend_across_the_joint() {
        let (m, sk) = tube();
        let w = auto_weights(&m, &sk, None, None);
        let at = |y: f32| -> &Vec<(u16, f32)> { w[m.points.iter().position(|p| (p[1] - y).abs() < 1e-4).unwrap()].as_ref().unwrap() };
        assert!(weight_of(at(0.0), 0) > 0.9, "bottom on bone 0: {:?}", at(0.0));
        assert!(weight_of(at(9.0), 1) > 0.9, "top on bone 1: {:?}", at(9.0));
        let mid = at(5.0);
        assert!(weight_of(mid, 0) > 0.1 && weight_of(mid, 1) > 0.1, "a blend at the joint: {mid:?}");
        for x in w.iter().flatten() {
            assert!((x.iter().map(|v| v.1).sum::<f32>() - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn brush_and_mirror_names() {
        let (mut m, sk) = tube();
        let n = paint_weight(&mut m, 1, WeightMode::Set, 1.0, [1.0, 0.0, 0.0], 1.5, 1.0, 1.0, None);
        assert!(n > 0);
        let w = point_weights(&m);
        let i = m.points.iter().position(|p| (p[0] - 1.0).abs() < 1e-4 && p[1].abs() < 1e-4).unwrap();
        assert!(weight_of(&w[i], 1) > 0.99);
        assert_eq!(mirror_joint(&sk, 0), None);
        let sk2 = Skeleton { joints: vec![sk.joints[0].clone(), Joint { name: "upperR".into(), ..sk.joints[0].clone() }] };
        assert_eq!(mirror_joint(&sk2, 0), Some(1));
        assert_eq!(set_one(&[(0, 1.0)], 1, 0.25), vec![(1, 0.25), (0, 0.75)]);
    }

    #[test]
    fn pose_bends_the_top_only() {
        let (mut m, sk) = tube();
        let w = auto_weights(&m, &sk, None, None);
        set_point_weights(&mut m, &w);
        let mut extra = HashMap::new();
        extra.insert(1usize, [0.0, 0.0, std::f32::consts::FRAC_PI_2]);
        let posed = sk.posed(&extra);
        let p = pose_points(&m, &sk, &posed);
        let bottom = m.points.iter().position(|q| q[1].abs() < 1e-4).unwrap();
        let top = m.points.iter().position(|q| (q[1] - 9.0).abs() < 1e-4 && (q[0] - 1.0).abs() < 1e-4).unwrap();
        assert!(len(sub(p[bottom], m.points[bottom])) < 1e-3, "the bottom stays");
        assert!(p[top][1] < 7.5, "the top swings over: {:?}", p[top]);
    }

    #[test]
    fn transfer_copies_from_the_nearest_surface() {
        let (mut reference, sk) = tube();
        let w = auto_weights(&reference, &sk, None, None);
        set_point_weights(&mut reference, &w);
        let (mut m, _) = tube();
        let pts: Vec<V3> = m.points.iter().map(|p| [p[0] * 1.2, p[1], p[2] * 1.2]).collect();
        m.points = Arc::new(pts);
        let t = transfer_weights(&m, &reference, &|j| Some(j), None);
        for (i, x) in t.iter().enumerate() {
            let x = x.as_ref().unwrap();
            let r = &w[i].as_ref().unwrap();
            for j in 0..2u16 {
                assert!((weight_of(x, j) - weight_of(r, j)).abs() < 0.05, "point {i}: {x:?} vs {r:?}");
            }
        }
    }

    #[test]
    fn real_models_auto_weights_and_write() {
        use cubify_formats::{bmd, bmdedit};
        let Ok(list) = std::env::var("CUBIFY_TEST_BMDS") else { return };
        for path in list.split(',') {
            let d = cubify_formats::yaz0::decompress_if_needed(&std::fs::read(path).unwrap()).unwrap();
            let b = bmd::read(&d, path).unwrap();
            let e = bmdedit::EditModel::from_bmd(&b).unwrap();
            let mut m = Mesh::from_edit(&e);
            let sk = Skeleton::from_bmd(&b);
            let t0 = std::time::Instant::now();
            let w = auto_weights(&m, &sk, None, None);
            let ms = t0.elapsed().as_millis();
            assert!(w.iter().all(|x| x.as_ref().is_some_and(|v| !v.is_empty())), "{path}");
            let game = point_weights(&m);
            let same = w.iter().zip(&game).filter(|(a, g)| {
                let a = a.as_ref().unwrap();
                let top = |v: &[(u16, f32)]| v.iter().max_by(|x, y| x.1.partial_cmp(&y.1).unwrap()).map(|x| x.0);
                top(a) == top(g)
            }).count();
            set_point_weights(&mut m, &w);
            let out = bmdedit::write(&d, &b, &m.to_edit(&e)).unwrap();
            bmd::read(&out, path).unwrap();
            println!("{path}: {} points, {} joints, auto weights in {ms} ms, strongest joint = the game's on {:.0}%", m.points.len(), sk.joints.len(), 100.0 * same as f64 / m.points.len() as f64);
        }
    }
}
