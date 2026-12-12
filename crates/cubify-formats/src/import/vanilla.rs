use crate::bmd;
use crate::bytes::{err, FormatError};
use crate::skeleton::{self, JointSpec};

use super::{invert, mul, point, trs, Mat, Place, Scene, IDENT};

#[derive(Debug, Clone)]
pub struct Vanilla {
    pub name: String,
    pub joints: Vec<JointSpec>,
    pub worlds: Vec<Mat>,
    pub points: Vec<[f32; 3]>,
}

#[derive(Debug, Clone)]
pub struct Matched {
    pub align: Mat,
    pub skeleton: bool,
    pub notes: Vec<String>,
}

const SAMPLE: usize = 1500;

fn sample(points: Vec<[f32; 3]>, n: usize) -> Vec<[f32; 3]> {
    if points.len() <= n {
        return points;
    }
    let step = points.len() as f64 / n as f64;
    (0..n).map(|i| points[(i as f64 * step) as usize]).collect()
}

pub fn mat_of(m: &bmd::Mat4) -> Mat {
    let mut r = [0.0f32; 16];
    for i in 0..16 {
        r[i] = m[i] as f32;
    }
    r
}

pub fn read_vanilla(d: &[u8], name: &str) -> Result<Vanilla, FormatError> {
    let b = bmd::read(d, name)?;
    let joints = skeleton::joint_specs(d, &b)?;
    let mut worlds: Vec<Mat> = Vec::with_capacity(joints.len());
    for j in &joints {
        let local = mat_of(&bmd::srt(j.scale, j.rotation, j.translation));
        let w = match j.parent.and_then(|p| worlds.get(p)) {
            Some(pw) => mul(pw, &local),
            None => local,
        };
        worlds.push(w);
    }
    if worlds.len() != joints.len() {
        return err("the vanilla model lists a joint before its parent");
    }
    let mut pts = Vec::new();
    for g in b.build_geometry() {
        pts.extend(g.positions);
    }
    if pts.is_empty() {
        return err("the vanilla model has no geometry");
    }
    Ok(Vanilla { name: name.to_string(), joints, worlds, points: sample(pts, SAMPLE) })
}

pub fn joint_key(n: &str) -> String {
    let tail = n.rsplit(['|', ':']).next().unwrap_or(n);
    tail.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>().to_ascii_lowercase()
}

pub fn joint_map(scene: &Scene, v: &Vanilla) -> Vec<Option<usize>> {
    let keys: Vec<String> = v.joints.iter().map(|j| joint_key(&j.name)).collect();
    let direct: Vec<Option<usize>> = scene.joints.iter().map(|j| keys.iter().position(|k| *k == joint_key(&j.name))).collect();
    (0..scene.joints.len())
        .map(|mut j| {
            for _ in 0..scene.joints.len() {
                if let Some(m) = direct[j] {
                    return Some(m);
                }
                match scene.joints[j].parent {
                    Some(p) if p < scene.joints.len() => j = p,
                    _ => return None,
                }
            }
            None
        })
        .collect()
}

fn base(place: Place) -> Mat {
    let s = if place.scale.is_finite() && place.scale > 0.0 { place.scale } else { 1.0 };
    mul(&super::scale([s; 3]), &super::axes(place.up_z))
}

fn top_eigenvector(mut a: [[f64; 4]; 4]) -> [f64; 4] {
    let mut v = [[0.0f64; 4]; 4];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..50 {
        let off: f64 = (0..4).flat_map(|i| (0..4).filter(move |&j| j != i).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
        if off < 1e-18 {
            break;
        }
        for p in 0..4 {
            for q in p + 1..4 {
                if a[p][q].abs() < 1e-30 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..4 {
                    let (akp, akq) = (a[k][p], a[k][q]);
                    a[k][p] = c * akp - s * akq;
                    a[k][q] = s * akp + c * akq;
                }
                for k in 0..4 {
                    let (apk, aqk) = (a[p][k], a[q][k]);
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
                for row in v.iter_mut() {
                    let (vkp, vkq) = (row[p], row[q]);
                    row[p] = c * vkp - s * vkq;
                    row[q] = s * vkp + c * vkq;
                }
            }
        }
    }
    let best = (0..4).max_by(|&i, &j| a[i][i].partial_cmp(&a[j][j]).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
    [v[0][best], v[1][best], v[2][best], v[3][best]]
}

pub fn fit(src: &[[f32; 3]], dst: &[[f32; 3]], with_scale: bool) -> Mat {
    let n = src.len().min(dst.len());
    if n == 0 {
        return IDENT;
    }
    let mean = |p: &[[f32; 3]]| {
        let mut c = [0.0f64; 3];
        for q in &p[..n] {
            for k in 0..3 {
                c[k] += q[k] as f64;
            }
        }
        c.map(|x| x / n as f64)
    };
    let (ca, cb) = (mean(src), mean(dst));
    let mut s = [[0.0f64; 3]; 3];
    let (mut aa, mut bb) = (0.0f64, 0.0f64);
    for i in 0..n {
        let a = [0, 1, 2].map(|k| src[i][k] as f64 - ca[k]);
        let b = [0, 1, 2].map(|k| dst[i][k] as f64 - cb[k]);
        for x in 0..3 {
            for y in 0..3 {
                s[x][y] += a[x] * b[y];
            }
        }
        aa += a.iter().map(|x| x * x).sum::<f64>();
        bb += b.iter().map(|x| x * x).sum::<f64>();
    }
    let (sxx, sxy, sxz, syx, syy, syz, szx, szy, szz) = (s[0][0], s[0][1], s[0][2], s[1][0], s[1][1], s[1][2], s[2][0], s[2][1], s[2][2]);
    let nm = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let q = top_eigenvector(nm);
    let r = trs([0.0; 3], [q[1] as f32, q[2] as f32, q[3] as f32, q[0] as f32], [1.0; 3]);
    let sc = if with_scale && aa > 1e-12 { (bb / aa).sqrt() as f32 } else { 1.0 };
    let rs = mul(&super::scale([sc; 3]), &r);
    let rc = point(&rs, ca.map(|x| x as f32));
    let t = [0, 1, 2].map(|k| cb[k] as f32 - rc[k]);
    mul(&super::translate(t), &rs)
}

fn spread(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return f32::MAX;
    }
    let mut sum = 0.0f64;
    for p in a {
        let mut best = f32::MAX;
        for q in b {
            let d = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2);
            best = best.min(d);
        }
        sum += best.sqrt() as f64;
    }
    (sum / a.len() as f64) as f32
}

fn closest<'a>(p: [f32; 3], b: &'a [[f32; 3]]) -> &'a [f32; 3] {
    let mut best = (f32::MAX, &b[0]);
    for q in b {
        let d = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2);
        if d < best.0 {
            best = (d, q);
        }
    }
    best.1
}

fn square_turns() -> Vec<Mat> {
    let mut out = Vec::new();
    let perms = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    for p in perms {
        for signs in 0..8 {
            let mut m = IDENT;
            for r in 0..3 {
                for c in 0..3 {
                    m[r * 4 + c] = 0.0;
                }
                let sg = if signs & (1 << r) != 0 { -1.0 } else { 1.0 };
                m[r * 4 + p[r]] = sg;
            }
            let det = m[0] * (m[5] * m[10] - m[6] * m[9]) - m[1] * (m[4] * m[10] - m[6] * m[8]) + m[2] * (m[4] * m[9] - m[5] * m[8]);
            if det > 0.0 {
                out.push(m);
            }
        }
    }
    out
}

fn bounds(p: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for q in p {
        for k in 0..3 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    (lo, hi)
}

fn turn_name(m: &Mat) -> String {
    let tr = (m[0] + m[5] + m[10]).clamp(-1.0, 3.0);
    let ang = ((tr - 1.0) / 2.0).clamp(-1.0, 1.0).acos().to_degrees();
    format!("{ang:.0}°")
}

pub fn match_vanilla(scene: &Scene, place: Place, v: &Vanilla) -> Matched {
    match_vanilla_ranked(scene, place, v, 0)
}

pub fn match_vanilla_ranked(scene: &Scene, place: Place, v: &Vanilla, rank: usize) -> Matched {
    let b0 = base(place);
    let mut notes = Vec::new();

    if !scene.joints.is_empty() && v.joints.len() > 1 {
        let keys: Vec<String> = v.joints.iter().map(|j| joint_key(&j.name)).collect();
        let (mut src, mut dst) = (Vec::new(), Vec::new());
        for j in &scene.joints {
            if let Some(k) = keys.iter().position(|x| *x == joint_key(&j.name)) {
                src.push(point(&b0, [j.world[3], j.world[7], j.world[11]]));
                dst.push([v.worlds[k][3], v.worlds[k][7], v.worlds[k][11]]);
            }
        }
        if src.len() >= 3 {
            let resid = |m: &Mat, i: usize| {
                let p = point(m, src[i]);
                ((p[0] - dst[i][0]).powi(2) + (p[1] - dst[i][1]).powi(2) + (p[2] - dst[i][2]).powi(2)).sqrt()
            };
            let mut keep: Vec<usize> = (0..src.len()).collect();
            let mut align = fit(&src, &dst, true);
            for _ in 0..3 {
                let mut r: Vec<f32> = keep.iter().map(|&i| resid(&align, i)).collect();
                r.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let limit = (3.0 * r[r.len() / 2]).max(1.0);
                let next: Vec<usize> = (0..src.len()).filter(|&i| resid(&align, i) <= limit).collect();
                if next.len() < 3 || next == keep {
                    break;
                }
                keep = next;
                let (s2, d2): (Vec<[f32; 3]>, Vec<[f32; 3]>) = keep.iter().map(|&i| (src[i], dst[i])).unzip();
                align = fit(&s2, &d2, true);
            }
            let err: f32 = keep.iter().map(|&i| resid(&align, i)).sum::<f32>() / keep.len() as f32;
            let off = src.len() - keep.len();
            if off > 0 {
                notes.push(format!("{off} joints sit somewhere else than the vanilla ones of the same name and were left out of the fit (the vanilla skeleton is used either way)"));
            }
            let map = joint_map(scene, v);
            let followers: Vec<&str> = scene.joints.iter().zip(&map).filter(|(j, m)| m.is_some() && !keys.contains(&joint_key(&j.name))).map(|(j, _)| j.name.as_str()).collect();
            let lost = map.iter().filter(|m| m.is_none()).count();
            notes.push(format!(
                "matched {} by its skeleton: {} of {} joints by name (joints land {:.1} units from the vanilla ones on average); the .bmd uses {}'s skeleton ({} joints) so the game's animations fit",
                v.name,
                src.len(),
                scene.joints.len(),
                err,
                v.name,
                v.joints.len()
            ));
            if !followers.is_empty() {
                let list: Vec<&str> = followers.iter().copied().take(6).collect();
                notes.push(format!("{} joints aren't in the vanilla skeleton and follow their parent: {}{}", followers.len(), list.join(", "), if followers.len() > 6 { "…" } else { "" }));
            }
            if lost > 0 {
                notes.push(format!("{lost} joints have no matching parent: their weights go to the root"));
            }
            return Matched { align, skeleton: true, notes };
        }
        notes.push(format!("only {} joints share a name with {}'s, so the shape decides the match and the import keeps its own skeleton", src.len(), v.name));
    }

    let mut pts: Vec<[f32; 3]> = Vec::new();
    for m in &scene.meshes {
        for p in &m.pos {
            pts.push(point(&b0, *p));
        }
    }
    let pts = sample(pts, SAMPLE);
    if pts.is_empty() {
        notes.push("the import has no geometry to match".into());
        return Matched { align: IDENT, skeleton: false, notes };
    }
    let (vlo, vhi) = bounds(&v.points);
    let (ilo, ihi) = bounds(&pts);
    let diag = |lo: [f32; 3], hi: [f32; 3]| ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt();
    let s = if diag(ilo, ihi) > 1e-6 { diag(vlo, vhi) / diag(ilo, ihi) } else { 1.0 };
    let vc = [0, 1, 2].map(|k| (vlo[k] + vhi[k]) / 2.0);
    let ic = [0, 1, 2].map(|k| (ilo[k] + ihi[k]) / 2.0);
    let coarse: Vec<[f32; 3]> = sample(pts.clone(), 250);
    let vcoarse: Vec<[f32; 3]> = sample(v.points.clone(), 250);
    let mut starts: Vec<Mat> = Vec::new();
    for q in square_turns() {
        starts.push(q);
        for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            for deg in [30.0, 60.0] {
                starts.push(mul(&super::axis_angle(axis, deg), &q));
            }
        }
    }
    let mut tries: Vec<(f32, Mat, Mat, f32)> = Vec::new();
    for size in [s, 1.0] {
        for &q in &starts {
            let m = mul(&super::translate(vc), &mul(&super::scale([size; 3]), &mul(&q, &super::translate(ic.map(|x| -x)))));
            let moved: Vec<[f32; 3]> = coarse.iter().map(|p| point(&m, *p)).collect();
            let score = spread(&moved, &vcoarse) + spread(&vcoarse, &moved);
            tries.push((score, m, q, size));
        }
    }
    tries.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let refine = |start: f32, m0: Mat| -> (f32, Mat) {
        let (mut score, mut align) = (start, m0);
        for _ in 0..30 {
            let moved: Vec<[f32; 3]> = pts.iter().map(|p| point(&align, *p)).collect();
            let targets: Vec<[f32; 3]> = moved.iter().map(|p| *closest(*p, &v.points)).collect();
            let step = fit(&moved, &targets, false);
            let next = mul(&step, &align);
            let moved2: Vec<[f32; 3]> = coarse.iter().map(|p| point(&next, *p)).collect();
            let sc = spread(&moved2, &vcoarse) + spread(&vcoarse, &moved2);
            if sc >= score - 1e-4 {
                break;
            }
            score = sc;
            align = next;
        }
        (score, align)
    };
    let mut done: Vec<(f32, Mat, Mat, f32)> = tries.iter().take(8).map(|t| {
        let (sc, m) = refine(t.0, t.1);
        (sc, m, t.2, t.3)
    }).collect();
    done.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut kept: Vec<(f32, Mat, Mat, f32)> = Vec::new();
    for d in done {
        let same = kept.iter().any(|k| (0..3).all(|r| (0..3).all(|c| (k.1[r * 4 + c] - d.1[r * 4 + c]).abs() < 0.05 * s.max(1e-6))));
        if !same {
            kept.push(d);
        }
    }
    if let Some(best) = kept.first().map(|k| k.0) {
        let angle = |m: &Mat, sz: f32| {
            let tr = (m[0] + m[5] + m[10]) / sz.max(1e-6);
            ((tr - 1.0) / 2.0).clamp(-1.0, 1.0).acos()
        };
        let tie = best * 1.05 + 0.05;
        if let Some(i) = (0..kept.len()).filter(|&i| kept[i].0 <= tie).min_by(|&a, &b| angle(&kept[a].1, kept[a].3).partial_cmp(&angle(&kept[b].1, kept[b].3)).unwrap_or(std::cmp::Ordering::Equal)) {
            let k = kept.remove(i);
            kept.insert(0, k);
        }
    }
    let pick = rank % kept.len().max(1);
    let (score, align, _, s) = kept[pick];
    let turn = {
        let mut m = align;
        for k in [0, 1, 2, 4, 5, 6, 8, 9, 10] {
            m[k] /= s.max(1e-6);
        }
        m
    };
    let tries = &kept;
    let size = diag(vlo, vhi);
    notes.push(format!(
        "matched {} by its shape{}: turned {}, sized ×{:.2}; surfaces {:.1} units apart on average ({:.0}% of its size){}",
        v.name,
        if pick > 0 { format!(" (angle {} of {})", pick + 1, tries.len()) } else { String::new() },
        turn_name(&turn),
        s,
        score / 2.0,
        100.0 * score / 2.0 / size.max(1e-6),
        if score / 2.0 > 0.08 * size { " — the shapes differ a lot, so check it with \"Show vanilla\"" } else { "" }
    ));
    Matched { align, skeleton: false, notes }
}

pub fn skeleton_for(scene: &Scene, v: &Vanilla) -> (Vec<JointSpec>, Vec<usize>) {
    let map = joint_map(scene, v);
    (v.joints.clone(), map.iter().map(|m| m.unwrap_or(0)).collect())
}

pub fn undo(m: &Mat) -> Mat {
    invert(m).unwrap_or(IDENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::{Joint, Mesh};

    fn blob() -> Vec<[f32; 3]> {
        let mut p = Vec::new();
        for i in 0..40 {
            p.push([i as f32, 0.0, 0.0]);
            p.push([0.0, i as f32 * 0.5, 0.0]);
            p.push([0.0, 0.0, i as f32 * 0.25]);
            p.push([i as f32 * 0.3, i as f32 * 0.2, 0.0]);
        }
        p
    }

    #[test]
    fn horn_finds_a_similarity() {
        let a = blob();
        let m = mul(&super::super::translate([5.0, -3.0, 2.0]), &mul(&super::super::scale([2.0; 3]), &super::super::axis_angle([0.3, 1.0, 0.2], 70.0)));
        let b: Vec<[f32; 3]> = a.iter().map(|p| point(&m, *p)).collect();
        let f = fit(&a, &b, true);
        for (p, q) in a.iter().zip(&b) {
            let r = point(&f, *p);
            assert!((0..3).all(|k| (r[k] - q[k]).abs() < 1e-2), "{r:?} {q:?}");
        }
    }

    fn vanilla_from(points: Vec<[f32; 3]>) -> Vanilla {
        Vanilla { name: "v.bmd".into(), joints: vec![JointSpec { name: "root".into(), parent: None, kind: 0, compensate: 0, scale: [1.0; 3], rotation: [0.0; 3], translation: [0.0; 3] }], worlds: vec![IDENT], points }
    }

    #[test]
    fn shape_match_turns_and_places() {
        let v = blob();
        let m = mul(&super::super::translate([30.0, 10.0, -7.0]), &mul(&super::super::scale([0.5; 3]), &super::super::axis_angle([1.0, 0.0, 0.0], 90.0)));
        let mesh = Mesh { pos: v.iter().map(|p| point(&m, *p)).collect(), ..Default::default() };
        let scene = Scene { meshes: vec![mesh], ..Default::default() };
        let r = match_vanilla(&scene, Place { scale: 1.0, up_z: false, align: IDENT }, &vanilla_from(v.clone()));
        let placed: Vec<[f32; 3]> = scene.meshes[0].pos.iter().map(|p| point(&r.align, *p)).collect();
        for (p, q) in placed.iter().zip(&v) {
            assert!((0..3).all(|k| (p[k] - q[k]).abs() < 0.5), "{p:?} {q:?} {:?}", r.notes);
        }
        assert!(!r.skeleton);
        let m = mul(&super::super::translate([-4.0, 2.0, 9.0]), &super::super::axis_angle([0.2, 1.0, 0.1], 37.0));
        let mesh = Mesh { pos: v.iter().map(|p| point(&m, *p)).collect(), ..Default::default() };
        let scene = Scene { meshes: vec![mesh], ..Default::default() };
        let r = match_vanilla(&scene, Place { scale: 1.0, up_z: false, align: IDENT }, &vanilla_from(v.clone()));
        for (p, q) in scene.meshes[0].pos.iter().map(|p| point(&r.align, *p)).zip(&v) {
            assert!((0..3).all(|k| (p[k] - q[k]).abs() < 0.5), "{p:?} {q:?} {:?}", r.notes);
        }
    }

    #[test]
    fn skeleton_match_by_names() {
        let joints = ["center", "backbone1", "neck", "head", "armL"];
        let pos = [[0.0, 90.0, 0.0], [0.0, 110.0, 0.0], [0.0, 140.0, 0.0], [0.0, 150.0, 0.0], [20.0, 135.0, 0.0]];
        let parents = [None, Some(0), Some(1), Some(2), Some(1)];
        let mut worlds = Vec::new();
        let mut specs = Vec::new();
        for i in 0..5 {
            let pw: Mat = parents[i].map(|p: usize| worlds[p]).unwrap_or(IDENT);
            let local_t = [0, 1, 2].map(|k| pos[i][k] - pw[[3, 7, 11][k]]);
            specs.push(JointSpec { name: joints[i].into(), parent: parents[i], kind: 1, compensate: 0, scale: [1.0; 3], rotation: [0.0; 3], translation: local_t });
            worlds.push(super::super::translate(pos[i]));
        }
        let v = Vanilla { name: "al.bmd".into(), joints: specs, worlds, points: pos.to_vec() };
        let names = ["Armature|center", "Armature|backbone1", "Armature|neck", "Armature|head", "Armature|armL", "hair_tip"];
        let mut sj = Vec::new();
        for i in 0..6 {
            let p = if i < 5 { pos[i].map(|x| x / 100.0) } else { [0.0, 1.6, -0.1] };
            sj.push(Joint { name: names[i].into(), parent: if i < 5 { parents[i] } else { Some(3) }, world: super::super::translate(p) });
        }
        let scene = Scene { joints: sj, meshes: vec![Mesh { pos: vec![[0.0, 1.0, 0.0]], ..Default::default() }], ..Default::default() };
        let r = match_vanilla(&scene, Place { scale: 1.0, up_z: false, align: IDENT }, &v);
        assert!(r.skeleton, "{:?}", r.notes);
        let p = point(&r.align, [0.0, 1.5, 0.0]);
        assert!((p[1] - 150.0).abs() < 0.01 && p[0].abs() < 0.01, "{p:?}");
        let (_, idx) = skeleton_for(&scene, &v);
        assert_eq!(idx, vec![0, 1, 2, 3, 4, 3]);
        assert!(r.notes.iter().any(|n| n.contains("hair_tip")));
    }
}
