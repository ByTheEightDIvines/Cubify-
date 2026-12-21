use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::mesh::*;

pub fn delete_vertices(m: &mut Mesh) -> usize {
    let before = m.tris.len();
    let sel = m.sel.clone();
    let tris: Vec<Tri> = m.tris.iter().copied().filter(|t| !m.tri_points(t).iter().any(|&p| sel[p as usize])).collect();
    m.tris = Arc::new(tris);
    m.compact();
    before - m.tris.len()
}

pub fn delete_faces(m: &mut Mesh) -> usize {
    let before = m.tris.len();
    let tris: Vec<Tri> = m.tris.iter().copied().filter(|t| !m.face_selected(t)).collect();
    m.tris = Arc::new(tris);
    m.compact();
    before - m.tris.len()
}

fn weld(m: &mut Mesh, to: &HashMap<u32, u32>) {
    let cs = Arc::make_mut(&mut m.corners);
    for c in cs.iter_mut() {
        if let Some(&t) = to.get(&c.point) {
            c.point = t;
        }
    }
    let corners = m.corners.clone();
    let tris: Vec<Tri> = m
        .tris
        .iter()
        .copied()
        .filter(|t| {
            let p = t.c.map(|c| corners[c as usize].point);
            p[0] != p[1] && p[1] != p[2] && p[0] != p[2]
        })
        .collect();
    m.tris = Arc::new(tris);
    let targets: Vec<u32> = to.values().copied().collect();
    m.mark_dirty(&targets);
    m.compact();
}

pub fn merge_at_center(m: &mut Mesh) -> usize {
    let s = m.selected();
    if s.len() < 2 {
        return 0;
    }
    let c = m.pivot();
    let keep = s[0];
    Arc::make_mut(&mut m.points)[keep as usize] = c;
    let to: HashMap<u32, u32> = s.iter().skip(1).map(|&p| (p, keep)).collect();
    let n = to.len();
    weld(m, &to);
    n
}

pub fn merge_by_distance(m: &mut Mesh, dist: f32) -> usize {
    let s = m.selected();
    let cell = |p: V3| p.map(|x| (x / dist.max(1e-6)).floor() as i64);
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut to: HashMap<u32, u32> = HashMap::new();
    for &p in &s {
        let q = m.points[p as usize];
        let c = cell(q);
        let mut hit = None;
        'find: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(v) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                        for &o in v {
                            if len(sub(q, m.points[o as usize])) <= dist {
                                hit = Some(o);
                                break 'find;
                            }
                        }
                    }
                }
            }
        }
        match hit {
            Some(o) => {
                to.insert(p, o);
            }
            None => grid.entry(c).or_default().push(p),
        }
    }
    let n = to.len();
    if n > 0 {
        weld(m, &to);
    }
    n
}

pub fn subdivide(m: &mut Mesh) -> usize {
    let faces: HashSet<usize> = m.selected_faces().into_iter().collect();
    if faces.is_empty() {
        return 0;
    }
    let edge = |a: u32, b: u32| if a < b { (a, b) } else { (b, a) };
    let mut split: HashSet<(u32, u32)> = HashSet::new();
    for &f in &faces {
        let p = m.tri_points(&m.tris[f]);
        for k in 0..3 {
            split.insert(edge(p[k], p[(k + 1) % 3]));
        }
    }
    let mut mid_point: HashMap<(u32, u32), u32> = HashMap::new();
    for &(a, b) in &split {
        let p = lerp3(m.points[a as usize], m.points[b as usize], 0.5);
        let np = m.add_point(p);
        mid_point.insert((a, b), np);
    }
    let old = m.tris.clone();
    let mut tris = Vec::with_capacity(old.len() * 2);
    let mut new_sel = Vec::new();
    for (fi, t) in old.iter().enumerate() {
        let p = m.tri_points(t);
        let mids: Vec<Option<u32>> = (0..3).map(|k| mid_point.get(&edge(p[k], p[(k + 1) % 3])).copied()).collect();
        let nsplit = mids.iter().filter(|x| x.is_some()).count();
        if nsplit == 0 {
            tris.push(*t);
            continue;
        }
        let mut mc = [u32::MAX; 3];
        for k in 0..3 {
            if let Some(mp) = mids[k] {
                mc[k] = m.mix_corner(t.c[k], t.c[(k + 1) % 3], 0.5, mp);
            }
        }
        let c = t.c;
        let s = t.shape;
        let tri = |a: u32, b: u32, d: u32| Tri { shape: s, c: [a, b, d] };
        if nsplit == 3 {
            tris.push(tri(c[0], mc[0], mc[2]));
            tris.push(tri(mc[0], c[1], mc[1]));
            tris.push(tri(mc[2], mc[1], c[2]));
            tris.push(tri(mc[0], mc[1], mc[2]));
            if faces.contains(&fi) {
                new_sel.extend(mids.iter().flatten().copied());
            }
        } else if nsplit == 1 {
            let k = (0..3).find(|&k| mids[k].is_some()).unwrap_or(0);
            let (a, b, o) = (c[k], c[(k + 1) % 3], c[(k + 2) % 3]);
            tris.push(tri(a, mc[k], o));
            tris.push(tri(mc[k], b, o));
        } else {
            let k = (0..3).find(|&k| mids[k].is_none()).unwrap_or(0);
            let (a, b, o) = (c[k], c[(k + 1) % 3], c[(k + 2) % 3]);
            let (m1, m2) = (mc[(k + 1) % 3], mc[(k + 2) % 3]);
            tris.push(tri(m1, o, m2));
            tris.push(tri(a, b, m1));
            tris.push(tri(a, m1, m2));
        }
    }
    let n = tris.len() - old.len();
    m.tris = Arc::new(tris);
    m.set_selection(&new_sel, true);
    n
}

fn region_boundary(m: &Mesh, faces: &[usize]) -> Vec<(u32, u32, u32)> {
    let mut count: HashMap<(u32, u32), i32> = HashMap::new();
    for &f in faces {
        let p = m.tri_points(&m.tris[f]);
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            *count.entry(if a < b { (a, b) } else { (b, a) }).or_insert(0) += 1;
        }
    }
    let mut out = Vec::new();
    for &f in faces {
        let t = m.tris[f];
        let p = m.tri_points(&t);
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            if count[&if a < b { (a, b) } else { (b, a) }] == 1 {
                out.push((t.c[k], t.c[(k + 1) % 3], t.shape));
            }
        }
    }
    out
}

pub fn extrude_region(m: &mut Mesh) -> Vec<u32> {
    let faces = m.selected_faces();
    if faces.is_empty() {
        return Vec::new();
    }
    let boundary = region_boundary(m, &faces);
    let mut region_pts: Vec<u32> = faces.iter().flat_map(|&f| m.tri_points(&m.tris[f])).collect();
    region_pts.sort_unstable();
    region_pts.dedup();
    let mut cap: HashMap<u32, u32> = HashMap::new();
    for &p in &region_pts {
        let q = m.points[p as usize];
        let np = m.add_point(q);
        cap.insert(p, np);
    }
    let mut corner_map: HashMap<u32, u32> = HashMap::new();
    for &f in &faces {
        let t = m.tris[f];
        let mut nc = [0u32; 3];
        for k in 0..3 {
            let c = t.c[k];
            nc[k] = match corner_map.get(&c) {
                Some(&x) => x,
                None => {
                    let p = m.corners[c as usize].point;
                    let x = m.clone_corner(c, cap[&p]);
                    corner_map.insert(c, x);
                    x
                }
            };
        }
        Arc::make_mut(&mut m.tris)[f] = Tri { shape: t.shape, c: nc };
    }
    for (ca, cb, shape) in boundary {
        let (pa, pb) = (m.corners[ca as usize].point, m.corners[cb as usize].point);
        let a2 = m.clone_corner(ca, cap[&pa]);
        let b2 = m.clone_corner(cb, cap[&pb]);
        let ca2 = m.clone_corner(ca, pa);
        let cb2 = m.clone_corner(cb, pb);
        let tris = Arc::make_mut(&mut m.tris);
        tris.push(Tri { shape, c: [ca2, cb2, b2] });
        tris.push(Tri { shape, c: [ca2, b2, a2] });
    }
    let new_pts: Vec<u32> = cap.values().copied().collect();
    m.select_none();
    m.set_selection(&new_pts, false);
    m.mark_dirty(&region_pts);
    m.mark_dirty(&new_pts);
    new_pts
}

pub fn inset(m: &mut Mesh, amount: f32) -> usize {
    let faces = m.selected_faces();
    if faces.is_empty() {
        return 0;
    }
    let boundary = region_boundary(m, &faces);
    let mut inward: HashMap<u32, Vec<V3>> = HashMap::new();
    for &f in &faces {
        let t = m.tris[f];
        let p = m.tri_points(&t);
        for k in 0..3 {
            let (a, b, o) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
            if boundary.iter().any(|&(ca, cb, _)| m.corners[ca as usize].point == a && m.corners[cb as usize].point == b) {
                let (pa, pb, po) = (m.points[a as usize], m.points[b as usize], m.points[o as usize]);
                let e = norm(sub(pb, pa));
                let to_o = sub(po, pa);
                let perp = norm(sub(to_o, scale(e, dot(to_o, e))));
                for q in [a, b] {
                    inward.entry(q).or_default().push(perp);
                }
            }
        }
    }
    let before: Vec<u32> = m.selected();
    let cap = extrude_region(m);
    let n = cap.len();
    let pts = Arc::make_mut(&mut m.points);
    for (i, &old) in before.iter().enumerate() {
        let _ = i;
        if let Some(perps) = inward.get(&old) {
            let dir = norm(perps.iter().fold([0.0; 3], |a, &p| add(a, p)));
            let k = perps.iter().map(|&p| dot(dir, p)).fold(1.0f32, f32::min).max(0.2);
            let pos = pts[old as usize];
            if let Some(&c) = cap.iter().find(|&&c| pts[c as usize] == pos) {
                pts[c as usize] = add(pos, scale(dir, amount / k));
            }
        }
    }
    m.mark_dirty(&cap);
    n
}

/// The selected points as one closed loop along the mesh's open edges (edges only one face uses), in order.
fn boundary_loop(m: &Mesh, sel: &[u32], shape: u32) -> Option<Vec<u32>> {
    let want: HashSet<u32> = sel.iter().copied().collect();
    let mut count: HashMap<(u32, u32), u32> = HashMap::new();
    for t in m.tris.iter().filter(|t| t.shape == shape) {
        let p = m.tri_points(t);
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            if a != b {
                *count.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    let mut nb: HashMap<u32, Vec<u32>> = HashMap::new();
    for (&(a, b), &n) in &count {
        if n == 1 && want.contains(&a) && want.contains(&b) {
            nb.entry(a).or_default().push(b);
            nb.entry(b).or_default().push(a);
        }
    }
    // selected points that aren't on the hole's edge (none of their edges is open) are left out
    if nb.len() < 3 || nb.values().any(|x| x.len() != 2) {
        return None;
    }
    let start = *sel.iter().find(|p| nb.contains_key(p))?;
    let mut ring = vec![start];
    let mut prev = start;
    let mut cur = nb[&start][0];
    while cur != start {
        ring.push(cur);
        let next = if nb[&cur][0] != prev { nb[&cur][0] } else { nb[&cur][1] };
        prev = cur;
        cur = next;
        if ring.len() > nb.len() {
            return None;
        }
    }
    (ring.len() == nb.len()).then_some(ring)
}

/// The hole's edge when several layers (shapes) border it: an edge between two selected points is on the hole's
/// edge when every face using it (any shape) lies on the same side of it, seen along the fill's facing.
fn boundary_loop_any(m: &Mesh, sel: &[u32], u: V3, v: V3) -> Option<Vec<u32>> {
    let want: HashSet<u32> = sel.iter().copied().collect();
    let flat = |p: u32| {
        let q = m.points[p as usize];
        [dot(q, u), dot(q, v)]
    };
    let mut sides: HashMap<(u32, u32), (bool, bool)> = HashMap::new();
    for t in m.tris.iter() {
        let p = m.tri_points(t);
        for k in 0..3 {
            let (a, b, c) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
            if a == b || !want.contains(&a) || !want.contains(&b) {
                continue;
            }
            let key = (a.min(b), a.max(b));
            let (pa, pb, pc) = (flat(key.0), flat(key.1), flat(c));
            let cr = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pb[1] - pa[1]) * (pc[0] - pa[0]);
            let e = sides.entry(key).or_insert((false, false));
            if cr > 1e-3 {
                e.0 = true;
            } else if cr < -1e-3 {
                e.1 = true;
            }
        }
    }
    let mut nb: HashMap<u32, Vec<u32>> = HashMap::new();
    for (&(a, b), &(l, r)) in &sides {
        if l != r {
            nb.entry(a).or_default().push(b);
            nb.entry(b).or_default().push(a);
        }
    }
    // selected points that aren't on the hole's edge (none of their edges is open) are left out
    if nb.len() < 3 || nb.values().any(|x| x.len() != 2) {
        return None;
    }
    let start = *sel.iter().find(|p| nb.contains_key(p))?;
    let mut ring = vec![start];
    let (mut prev, mut cur) = (start, nb[&start][0]);
    while cur != start {
        ring.push(cur);
        let next = if nb[&cur][0] != prev { nb[&cur][0] } else { nb[&cur][1] };
        prev = cur;
        cur = next;
        if ring.len() > nb.len() {
            return None;
        }
    }
    (ring.len() == nb.len()).then_some(ring)
}

/// Ear clipping of a simple polygon given in 2D (either winding); keeps the polygon's own order in each triangle.
pub fn ear_clip(poly: &[[f32; 2]]) -> Option<Vec<[usize; 3]>> {
    let n = poly.len();
    if n < 3 {
        return None;
    }
    let area: f32 = (0..n).map(|i| poly[i][0] * poly[(i + 1) % n][1] - poly[(i + 1) % n][0] * poly[i][1]).sum();
    let ccw = area > 0.0;
    let cr = |o: [f32; 2], a: [f32; 2], b: [f32; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::new();
    while idx.len() > 3 {
        let k_n = idx.len();
        let mut cut = None;
        for k in 0..k_n {
            let (i0, i1, i2) = (idx[(k + k_n - 1) % k_n], idx[k], idx[(k + 1) % k_n]);
            let c = cr(poly[i0], poly[i1], poly[i2]);
            if (c > 0.0) != ccw || c.abs() < 1e-9 {
                continue;
            }
            let blocked = idx.iter().any(|&j| {
                if j == i0 || j == i1 || j == i2 {
                    return false;
                }
                let p = poly[j];
                let (d1, d2, d3) = (cr(poly[i0], poly[i1], p), cr(poly[i1], poly[i2], p), cr(poly[i2], poly[i0], p));
                if ccw { d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0 } else { d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0 }
            });
            if !blocked {
                cut = Some((k, [i0, i1, i2]));
                break;
            }
        }
        let (k, t) = cut?;
        out.push(t);
        idx.remove(k);
    }
    out.push([idx[0], idx[1], idx[2]]);
    Some(out)
}

pub fn fill(m: &mut Mesh) -> usize {
    fill_in(m, None)
}

/// Fill, with the new faces in the given shape (a model part / material), e.g. once for the ground and once for
/// an overlay layer lying on it. None = the shape of the faces next to the hole.
pub fn fill_in(m: &mut Mesh, want_shape: Option<u32>) -> usize {
    fill_report(m, want_shape).0
}

/// Fill, also saying whether the outline was the hole's own edge (true) or points sorted round their middle.
pub fn fill_report(m: &mut Mesh, want_shape: Option<u32>) -> (usize, bool) {
    fill_toward(m, want_shape, None)
}

/// Fill; `eye` = where the camera is, so a face made only of new (loose) points faces it, as Blender's does.
pub fn fill_toward(m: &mut Mesh, want_shape: Option<u32>, eye: Option<V3>) -> (usize, bool) {
    let s = m.selected();
    if s.len() < 3 {
        return (0, false);
    }
    let shape = want_shape.unwrap_or_else(|| m.tris.iter().find(|t| m.tri_points(t).iter().any(|p| s.contains(p))).map(|t| t.shape).unwrap_or(0));
    let centre = m.pivot();
    let touches_faces = m.tris.iter().any(|t| m.tri_points(t).iter().any(|p| s.contains(p)));
    let n = if touches_faces {
        m.selection_normal()
    } else {
        // loose points: the plane they lie in (Newell over them round their middle), turned to face the camera
        let mut best = [0.0f32; 3];
        for i in 0..s.len() {
            for j in i + 1..s.len() {
                for k in j + 1..s.len() {
                    let c = cross(sub(m.points[s[j] as usize], m.points[s[i] as usize]), sub(m.points[s[k] as usize], m.points[s[i] as usize]));
                    if len(c) > len(best) {
                        best = c;
                    }
                }
            }
        }
        let mut n = if len(best) > 0.0 { norm(best) } else { [0.0, 1.0, 0.0] };
        let toward = eye.map(|e| sub(e, centre)).unwrap_or([0.0, 1.0, 0.0]);
        if dot(n, toward) < 0.0 {
            n = scale(n, -1.0);
        }
        n
    };
    let u = norm(if n[1].abs() < 0.9 { cross(n, [0.0, 1.0, 0.0]) } else { cross(n, [1.0, 0.0, 0.0]) });
    let v = cross(n, u);
    // the hole's own edge, walked in order (works for any outline, not only round ones); else by angle
    let own = boundary_loop(m, &s, shape);
    let own_shape = own.is_some();
    let found = own.or_else(|| boundary_loop_any(m, &s, u, v));
    let followed = found.is_some();
    let mut ring = found.unwrap_or_else(|| {
        let mut r = s.clone();
        r.sort_by(|&a, &b| {
            let ang = |p: u32| {
                let d = sub(m.points[p as usize], centre);
                dot(d, v).atan2(dot(d, u))
            };
            ang(a).partial_cmp(&ang(b)).unwrap_or(std::cmp::Ordering::Equal)
        });
        r
    });
    // the faces round the hole decide which way the new ones face (each edge votes): a face that already runs
    // a -> b along the hole means the new one must run b -> a
    let (mut same, mut against) = (0, 0);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        for t in m.tris.iter().filter(|t| t.shape == shape || !own_shape) {
            let p = m.tri_points(t);
            for k in 0..3 {
                if p[k] == a && p[(k + 1) % 3] == b {
                    same += 1;
                } else if p[k] == b && p[(k + 1) % 3] == a {
                    against += 1;
                }
            }
        }
    }
    let decided = same + against > 0;
    let reverse = same > against;
    if reverse {
        ring.reverse();
    }
    let mut new_tris = Vec::new();
    // a point with no corner yet (added on its own) gets a fresh one
    let mk = |m: &mut Mesh, p: u32| {
        m.corner_for(p, shape).or_else(|| {
            Arc::make_mut(&mut m.corners).push(new_corner(shape, p, n, [0.0, 0.0]));
            Some((m.corners.len() - 1) as u32)
        })
    };
    if ring.len() <= 4 {
        let c: Vec<u32> = ring.iter().filter_map(|&p| mk(m, p)).collect();
        if c.len() == 3 {
            new_tris.push(Tri { shape, c: [c[0], c[1], c[2]] });
        } else if c.len() == 4 {
            new_tris.push(Tri { shape, c: [c[0], c[1], c[2]] });
            new_tris.push(Tri { shape, c: [c[0], c[2], c[3]] });
        }
    } else if let Some(ears) = ear_clip(&ring.iter().map(|&p| { let d = sub(m.points[p as usize], centre); [dot(d, u), dot(d, v)] }).collect::<Vec<_>>()) {
        // no new point in the middle: the hole is closed with its own corners only
        let c: Vec<Option<u32>> = ring.iter().map(|&p| mk(m, p)).collect();
        for [a, b, d] in ears {
            if let (Some(a), Some(b), Some(d)) = (c[a], c[b], c[d]) {
                new_tris.push(Tri { shape, c: [a, b, d] });
            }
        }
    } else {
        let cp = m.add_point(centre);
        let Some(src) = mk(m, ring[0]) else { return (0, followed) };
        let cc = m.clone_corner(src, cp);
        for i in 0..ring.len() {
            let (Some(a), Some(b)) = (mk(m, ring[i]), mk(m, ring[(i + 1) % ring.len()])) else { continue };
            new_tris.push(Tri { shape, c: [cc, a, b] });
        }
    }
    if !decided {
        // nothing round the hole to follow: face the way decided above (the camera, for loose points)
        let facing: f32 = new_tris.iter().map(|t| dot(scale(m.tri_cross(t), m.winding), n)).sum();
        if facing < 0.0 {
            new_tris.iter_mut().for_each(|t| t.c.swap(1, 2));
        }
    }
    let k = new_tris.len();
    Arc::make_mut(&mut m.tris).extend(new_tris);
    m.mark_dirty(&ring);
    (k, followed)
}

pub fn flip(m: &mut Mesh) -> usize {
    let faces = m.selected_faces();
    for &f in &faces {
        let t = m.tris[f];
        let c: Vec<u32> = t
            .c
            .iter()
            .map(|&c| {
                let p = m.corners[c as usize].point;
                let x = m.clone_corner(c, p);
                let co = &mut Arc::make_mut(&mut m.corners)[x as usize];
                co.nrm = scale(co.nrm, -1.0);
                x
            })
            .collect();
        Arc::make_mut(&mut m.tris)[f] = Tri { shape: t.shape, c: [c[0], c[2], c[1]] };
    }
    faces.len()
}

pub fn smooth(m: &mut Mesh, factor: f32, iterations: usize) -> usize {
    let s = m.selected();
    let nb = m.neighbours();
    for _ in 0..iterations.max(1) {
        let pts = m.points.clone();
        let out = Arc::make_mut(&mut m.points);
        for &p in &s {
            let n = &nb[p as usize];
            if n.is_empty() {
                continue;
            }
            let avg = scale(n.iter().fold([0.0; 3], |a, &q| add(a, pts[q as usize])), 1.0 / n.len() as f32);
            out[p as usize] = lerp3(pts[p as usize], avg, factor.clamp(0.0, 1.0));
        }
    }
    m.mark_dirty(&s);
    s.len()
}

pub fn flatten(m: &mut Mesh) -> usize {
    let s = m.selected();
    let c = m.pivot();
    let n = m.selection_normal();
    let out = Arc::make_mut(&mut m.points);
    for &p in &s {
        let d = sub(out[p as usize], c);
        out[p as usize] = sub(out[p as usize], scale(n, dot(d, n)));
    }
    m.mark_dirty(&s);
    s.len()
}

pub fn mirror(m: &mut Mesh, axis: usize) -> usize {
    let s = m.selected();
    let c = m.pivot();
    let out = Arc::make_mut(&mut m.points);
    for &p in &s {
        out[p as usize][axis] = 2.0 * c[axis] - out[p as usize][axis];
    }
    let pts = m.points.clone();
    let faces: Vec<usize> = m.selected_faces().into_iter().filter(|&f| m.tri_points(&m.tris[f]).iter().any(|&p| (pts[p as usize][axis] - c[axis]).abs() > 1e-6)).collect();
    let cs = Arc::make_mut(&mut m.corners);
    let mut done = HashSet::new();
    for &f in &faces {
        let t = &mut Arc::make_mut(&mut m.tris)[f];
        t.c.swap(1, 2);
        for &x in &t.c {
            if done.insert(x) {
                cs[x as usize].nrm[axis] = -cs[x as usize].nrm[axis];
            }
        }
    }
    m.mark_dirty(&s);
    s.len()
}

pub fn duplicate(m: &mut Mesh) -> usize {
    let faces = m.selected_faces();
    let mut pmap: HashMap<u32, u32> = HashMap::new();
    let mut new_tris = Vec::new();
    for &f in &faces {
        let t = m.tris[f];
        let mut nc = [0u32; 3];
        for k in 0..3 {
            let p = m.corners[t.c[k] as usize].point;
            let np = match pmap.get(&p) {
                Some(&x) => x,
                None => {
                    let x = m.add_point(m.points[p as usize]);
                    pmap.insert(p, x);
                    x
                }
            };
            nc[k] = m.clone_corner(t.c[k], np);
        }
        new_tris.push(Tri { shape: t.shape, c: nc });
    }
    Arc::make_mut(&mut m.tris).extend(new_tris);
    let new_pts: Vec<u32> = pmap.values().copied().collect();
    m.set_selection(&new_pts, false);
    faces.len()
}

pub fn bisect(m: &mut Mesh, point: V3, normal: V3) -> usize {
    let n = norm(normal);
    let sel_faces: HashSet<usize> = m.selected_faces().into_iter().collect();
    let chosen: HashSet<[u32; 3]> = sel_faces.iter().map(|&f| m.tris[f].c).collect();
    let all = sel_faces.is_empty();
    cut_plane(m, point, n, &|_m: &Mesh, t: &Tri, _x: V3, _y: V3| all || chosen.contains(&t.c))
}

fn newell(m: &Mesh, lp: &[u32]) -> V3 {
    let mut n = [0.0f32; 3];
    for i in 0..lp.len() {
        let a = m.points[lp[i] as usize];
        let b = m.points[lp[(i + 1) % lp.len()] as usize];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    norm(n)
}

pub fn triangulate_loop(m: &Mesh, lp: &[u32]) -> Vec<[usize; 3]> {
    let n = newell(m, lp);
    let u = norm(if n[1].abs() < 0.9 { cross(n, [0.0, 1.0, 0.0]) } else { cross(n, [1.0, 0.0, 0.0]) });
    let v = cross(n, u);
    let p2: Vec<[f32; 2]> = lp.iter().map(|&p| {
        let q = m.points[p as usize];
        [dot(q, u), dot(q, v)]
    }).collect();
    let cross2 = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let inside = |p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]| cross2(a, b, p) > 1e-9 && cross2(b, c, p) > 1e-9 && cross2(c, a, p) > 1e-9;
    let mut idx: Vec<usize> = (0..lp.len()).collect();
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < 10000 {
        guard += 1;
        let k = idx.len();
        let mut clipped = false;
        for i in 0..k {
            let (a, b, c) = (idx[(i + k - 1) % k], idx[i], idx[(i + 1) % k]);
            if cross2(p2[a], p2[b], p2[c]) <= 1e-9 {
                continue;
            }
            if idx.iter().any(|&o| o != a && o != b && o != c && inside(p2[o], p2[a], p2[b], p2[c])) {
                continue;
            }
            out.push([a, b, c]);
            idx.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            for i in 1..idx.len() - 1 {
                out.push([idx[0], idx[i], idx[i + 1]]);
            }
            return out;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

fn loops_from(next: &HashMap<u32, u32>) -> Vec<Vec<u32>> {
    let mut seen: HashSet<u32> = HashSet::new();
    let mut out = Vec::new();
    let mut starts: Vec<u32> = next.keys().copied().collect();
    starts.sort_unstable();
    for s in starts {
        if seen.contains(&s) {
            continue;
        }
        let mut lp = vec![s];
        seen.insert(s);
        let mut cur = s;
        let mut closed = false;
        while let Some(&n) = next.get(&cur) {
            if n == s {
                closed = true;
                break;
            }
            if !seen.insert(n) {
                break;
            }
            lp.push(n);
            cur = n;
        }
        if closed && lp.len() >= 3 {
            out.push(lp);
        }
    }
    out
}

pub fn dissolve_vertices(m: &mut Mesh) -> usize {
    let sel = m.sel.clone();
    let doomed: Vec<usize> = (0..m.tris.len()).filter(|&i| m.tri_points(&m.tris[i]).iter().any(|&p| sel[p as usize])).collect();
    if doomed.is_empty() {
        return 0;
    }
    let shape = m.tris[doomed[0]].shape;
    let mut next: HashMap<u32, u32> = HashMap::new();
    let doomed_set: HashSet<usize> = doomed.iter().copied().collect();
    let mut edge_use: HashMap<(u32, u32), usize> = HashMap::new();
    for (i, t) in m.tris.iter().enumerate() {
        let p = m.tri_points(t);
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            if doomed_set.contains(&i) && !sel[a as usize] && !sel[b as usize] {
                next.insert(a, b);
            }
            *edge_use.entry(if a < b { (a, b) } else { (b, a) }).or_insert(0) += 1;
        }
    }
    let loops = loops_from(&next);
    let tris: Vec<Tri> = m.tris.iter().enumerate().filter(|(i, _)| !doomed_set.contains(i)).map(|(_, t)| *t).collect();
    m.tris = Arc::new(tris);
    let mut made = 0;
    for lp in loops {
        for [a, b, c] in triangulate_loop(m, &lp) {
            let (Some(x), Some(y), Some(z)) = (m.corner_for(lp[a], shape), m.corner_for(lp[b], shape), m.corner_for(lp[c], shape)) else { continue };
            Arc::make_mut(&mut m.tris).push(Tri { shape, c: [x, y, z] });
            made += 1;
        }
        m.mark_dirty(&lp);
    }
    m.compact();
    made
}

pub fn knife(m: &mut Mesh, eye: V3, a: V3, b: V3) -> usize {
    let n = norm(cross(a, b));
    if len(n) < 0.5 {
        return 0;
    }
    let before = |d: V3| dot(cross(a, d), n) < -1e-6;
    let after = |d: V3| dot(cross(d, b), n) < -1e-6;
    cut_plane(m, eye, n, &|m: &Mesh, t: &Tri, x: V3, y: V3| {
        let p = m.tri_points(t);
        let c = scale(add(add(m.points[p[0] as usize], m.points[p[1] as usize]), m.points[p[2] as usize]), 1.0 / 3.0);
        let (dx, dy) = (sub(x, eye), sub(y, eye));
        dot(m.tri_normal(t), sub(eye, c)) > 0.0 && !(before(dx) && before(dy)) && !(after(dx) && after(dy))
    })
}

fn cut_plane(m: &mut Mesh, point: V3, n: V3, keep: &dyn Fn(&Mesh, &Tri, V3, V3) -> bool) -> usize {
    let side = |m: &Mesh, p: u32| dot(sub(m.points[p as usize], point), n);
    let mut cut_pts: HashMap<(u32, u32), u32> = HashMap::new();
    let old = m.tris.clone();
    let mut tris = Vec::with_capacity(old.len() + 16);
    let mut new_sel = Vec::new();
    let mut count = 0;
    for t in old.iter() {
        let p = m.tri_points(t);
        let d = [side(m, p[0]), side(m, p[1]), side(m, p[2])];
        let pos = d.iter().filter(|&&x| x > 1e-5).count();
        let neg = d.iter().filter(|&&x| x < -1e-5).count();
        if pos == 0 || neg == 0 {
            tris.push(*t);
            continue;
        }
        let lone = (0..3).find(|&k| (d[k] > 1e-5 && pos == 1) || (d[k] < -1e-5 && neg == 1)).unwrap_or(0);
        let (ia, ib, ic) = (lone, (lone + 1) % 3, (lone + 2) % 3);
        let at = |i: usize, j: usize| lerp3(m.points[p[i] as usize], m.points[p[j] as usize], d[i] / (d[i] - d[j]));
        if !keep(m, t, at(ia, ib), at(ia, ic)) {
            tris.push(*t);
            continue;
        }
        count += 1;
        let mut cut = |m: &mut Mesh, i: usize, j: usize| -> u32 {
            let (pi, pj) = (p[i], p[j]);
            let tt = d[i] / (d[i] - d[j]);
            let key = if pi < pj { (pi, pj) } else { (pj, pi) };
            let np = *cut_pts.entry(key).or_insert_with(|| m.add_point(lerp3(m.points[pi as usize], m.points[pj as usize], tt)));
            new_sel.push(np);
            m.mix_corner(t.c[i], t.c[j], tt, np)
        };
        let ab = cut(m, ia, ib);
        let ac = cut(m, ia, ic);
        let s = t.shape;
        tris.push(Tri { shape: s, c: [t.c[ia], ab, ac] });
        tris.push(Tri { shape: s, c: [ab, t.c[ib], t.c[ic]] });
        tris.push(Tri { shape: s, c: [ab, t.c[ic], ac] });
    }
    let tris = split_at_points(m, tris, &cut_pts);
    m.tris = Arc::new(tris);
    if count > 0 {
        m.set_selection(&new_sel, false);
    }
    count
}

fn split_at_points(m: &mut Mesh, tris: Vec<Tri>, on_edge: &HashMap<(u32, u32), u32>) -> Vec<Tri> {
    let mut out = Vec::with_capacity(tris.len());
    for t in tris {
        let p = m.tri_points(&t);
        let mids: Vec<Option<u32>> = (0..3)
            .map(|k| {
                let (a, b) = (p[k], p[(k + 1) % 3]);
                on_edge.get(&if a < b { (a, b) } else { (b, a) }).copied()
            })
            .collect();
        let n = mids.iter().filter(|x| x.is_some()).count();
        if n == 0 {
            out.push(t);
            continue;
        }
        let mut mc = [u32::MAX; 3];
        for k in 0..3 {
            if let Some(mp) = mids[k] {
                let (a, b) = (m.points[p[k] as usize], m.points[p[(k + 1) % 3] as usize]);
                let tt = len(sub(m.points[mp as usize], a)) / len(sub(b, a)).max(1e-9);
                mc[k] = m.mix_corner(t.c[k], t.c[(k + 1) % 3], tt, mp);
            }
        }
        let c = t.c;
        let s = t.shape;
        let tri = |a: u32, b: u32, d: u32| Tri { shape: s, c: [a, b, d] };
        if n == 1 {
            let k = (0..3).find(|&k| mids[k].is_some()).unwrap_or(0);
            let (a, b, o) = (c[k], c[(k + 1) % 3], c[(k + 2) % 3]);
            out.push(tri(a, mc[k], o));
            out.push(tri(mc[k], b, o));
        } else if n == 2 {
            let k = (0..3).find(|&k| mids[k].is_none()).unwrap_or(0);
            let (a, b, o) = (c[k], c[(k + 1) % 3], c[(k + 2) % 3]);
            let (m1, m2) = (mc[(k + 1) % 3], mc[(k + 2) % 3]);
            out.push(tri(m1, o, m2));
            out.push(tri(a, b, m1));
            out.push(tri(a, m1, m2));
        } else {
            out.push(tri(c[0], mc[0], mc[2]));
            out.push(tri(mc[0], c[1], mc[1]));
            out.push(tri(mc[2], mc[1], c[2]));
            out.push(tri(mc[0], mc[1], mc[2]));
        }
    }
    out
}

pub fn bevel_vertices(m: &mut Mesh, width: f32) -> usize {
    let targets = m.selected();
    let mut done = 0;
    let mut new_sel = Vec::new();
    for p in targets {
        let fan: Vec<(usize, [u32; 3])> = m
            .tris
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let k = (0..3).find(|&k| m.corners[t.c[k] as usize].point == p)?;
                Some((i, [t.c[k], t.c[(k + 1) % 3], t.c[(k + 2) % 3]]))
            })
            .collect();
        if fan.len() < 3 {
            continue;
        }
        let mut seen: HashMap<u32, i32> = HashMap::new();
        for (_, c) in &fan {
            for &x in &c[1..] {
                *seen.entry(m.corners[x as usize].point).or_insert(0) += 1;
            }
        }
        if seen.values().any(|&v| v != 2) {
            continue;
        }
        let pp = m.points[p as usize];
        let mut q_of: HashMap<u32, u32> = HashMap::new();
        for &nb in seen.keys() {
            let np = m.points[nb as usize];
            let l = len(sub(np, pp)).max(1e-6);
            let q = lerp3(pp, np, (width / l).min(0.45));
            let qi = m.add_point(q);
            q_of.insert(nb, qi);
        }
        let mut cap_next: HashMap<u32, u32> = HashMap::new();
        let mut shape = 0;
        let mut new_tris = Vec::new();
        for &(_, [cp, ca, cb]) in &fan {
            let (pa, pb) = (m.corners[ca as usize].point, m.corners[cb as usize].point);
            let (qa, qb) = (q_of[&pa], q_of[&pb]);
            let l_a = len(sub(m.points[pa as usize], pp)).max(1e-6);
            let l_b = len(sub(m.points[pb as usize], pp)).max(1e-6);
            let cqa = m.mix_corner(cp, ca, (width / l_a).min(0.45), qa);
            let cqb = m.mix_corner(cp, cb, (width / l_b).min(0.45), qb);
            shape = m.corners[cp as usize].shape;
            let s = shape;
            new_tris.push(Tri { shape: s, c: [cqa, ca, cb] });
            new_tris.push(Tri { shape: s, c: [cqa, cb, cqb] });
            cap_next.insert(qa, qb);
        }
        let fan_idx: HashSet<usize> = fan.iter().map(|f| f.0).collect();
        let mut tris: Vec<Tri> = m.tris.iter().enumerate().filter(|(i, _)| !fan_idx.contains(i)).map(|(_, t)| *t).collect();
        tris.extend(new_tris);
        m.tris = Arc::new(tris);
        for lp in loops_from(&cap_next) {
            for [a, b, c] in triangulate_loop(m, &lp) {
                let (Some(x), Some(y), Some(z)) = (m.corner_for(lp[a], shape), m.corner_for(lp[b], shape), m.corner_for(lp[c], shape)) else { continue };
                Arc::make_mut(&mut m.tris).push(Tri { shape, c: [x, y, z] });
            }
            new_sel.extend(lp.iter().copied());
        }
        let qs: Vec<u32> = q_of.values().copied().collect();
        m.mark_dirty(&qs);
        done += 1;
    }
    m.compact();
    if done > 0 {
        let _ = new_sel;
    }
    done
}

#[derive(Debug, Clone, Copy)]
pub struct Quad {
    pub p: [u32; 4],
    pub c: [u32; 4],
    pub tris: [usize; 2],
}

pub fn find_quads(m: &Mesh) -> Vec<Quad> {
    let mut by_edge: HashMap<(u32, u32), Vec<(usize, usize)>> = HashMap::new();
    for (i, t) in m.tris.iter().enumerate() {
        let p = m.tri_points(t);
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            by_edge.entry(if a < b { (a, b) } else { (b, a) }).or_default().push((i, k));
        }
    }
    let longest = |i: usize| -> usize {
        let p = m.tri_points(&m.tris[i]);
        (0..3).max_by(|&x, &y| {
            let l = |k: usize| len(sub(m.points[p[(k + 1) % 3] as usize], m.points[p[k] as usize]));
            l(x).partial_cmp(&l(y)).unwrap_or(std::cmp::Ordering::Equal)
        }).unwrap_or(0)
    };
    let mut cands: Vec<(f32, Quad)> = Vec::new();
    for (_, users) in by_edge.iter() {
        if users.len() != 2 {
            continue;
        }
        let ((t1, k1), (t2, k2)) = (users[0], users[1]);
        if m.tris[t1].shape != m.tris[t2].shape || longest(t1) != k1 || longest(t2) != k2 {
            continue;
        }
        let (a, b) = (m.tri_points(&m.tris[t1]), m.tri_points(&m.tris[t2]));
        let (u, v, x) = (a[k1], a[(k1 + 1) % 3], a[(k1 + 2) % 3]);
        if b[k2] != v || b[(k2 + 1) % 3] != u {
            continue;
        }
        let y = b[(k2 + 2) % 3];
        let n1 = m.tri_normal(&m.tris[t1]);
        let n2 = m.tri_normal(&m.tris[t2]);
        let flat = dot(n1, n2);
        if flat < 0.9 {
            continue;
        }
        let (pu, pv, px, py) = (m.points[u as usize], m.points[v as usize], m.points[x as usize], m.points[y as usize]);
        let s1 = dot(cross(sub(pv, pu), sub(px, pu)), n1);
        let s2 = dot(cross(sub(pv, pu), sub(py, pu)), n1);
        let s3 = dot(cross(sub(py, px), sub(pu, px)), n1);
        let s4 = dot(cross(sub(py, px), sub(pv, px)), n1);
        if s1 * s2 >= 0.0 || s3 * s4 >= 0.0 {
            continue;
        }
        let ca = m.tris[t1].c;
        let cb = m.tris[t2].c;
        let q = Quad { p: [u, y, v, x], c: [ca[k1], cb[(k2 + 2) % 3], ca[(k1 + 1) % 3], ca[(k1 + 2) % 3]], tris: [t1, t2] };
        cands.push((flat, q));
    }
    cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut used = vec![false; m.tris.len()];
    let mut out = Vec::new();
    for (_, q) in cands {
        if used[q.tris[0]] || used[q.tris[1]] {
            continue;
        }
        used[q.tris[0]] = true;
        used[q.tris[1]] = true;
        out.push(q);
    }
    out
}

pub fn edge_ring(m: &Mesh, quads: &[Quad], a: u32, b: u32) -> (Vec<(u32, u32)>, Vec<(usize, usize)>) {
    let ek = |x: u32, y: u32| if x < y { (x, y) } else { (y, x) };
    let mut side: HashMap<(u32, u32), Vec<(usize, usize)>> = HashMap::new();
    for (qi, q) in quads.iter().enumerate() {
        for k in 0..4 {
            side.entry(ek(q.p[k], q.p[(k + 1) % 4])).or_default().push((qi, k));
        }
    }
    let _ = m;
    let mut edges = vec![(a, b)];
    let mut crossed: Vec<(usize, usize)> = Vec::new();
    let mut seen_q: HashSet<usize> = HashSet::new();
    for dir in 0..2 {
        let (mut ea, mut eb) = if dir == 0 { (a, b) } else { (a, b) };
        let mut first = true;
        loop {
            let Some(users) = side.get(&ek(ea, eb)) else { break };
            let pick = users.iter().copied().filter(|(qi, _)| !seen_q.contains(qi)).nth(if first && dir == 1 { 1 } else { 0 }).or_else(|| if first && dir == 1 { None } else { users.iter().copied().find(|(qi, _)| !seen_q.contains(qi)) });
            first = false;
            let Some((qi, k)) = pick else { break };
            seen_q.insert(qi);
            let q = quads[qi];
            let (s0, s1) = (q.p[k], q.p[(k + 1) % 4]);
            let (o0, o1) = if s0 == ea { (q.p[(k + 3) % 4], q.p[(k + 2) % 4]) } else { (q.p[(k + 2) % 4], q.p[(k + 3) % 4]) };
            let _ = s1;
            crossed.push((qi, k));
            if ek(o0, o1) == ek(a, b) {
                break;
            }
            if dir == 0 {
                edges.push((o0, o1));
            } else {
                edges.insert(0, (o0, o1));
            }
            ea = o0;
            eb = o1;
        }
        if edges.len() > 1 && ek(edges[0].0, edges[0].1) == ek(edges[edges.len() - 1].0, edges[edges.len() - 1].1) {
            break;
        }
    }
    (edges, crossed)
}

pub fn loop_cut(m: &mut Mesh, cuts: usize, slide: f32) -> Result<usize, String> {
    let s = m.selected();
    if s.len() != 2 {
        return Err("select one edge (its two points) to cut across".into());
    }
    let quads = find_quads(m);
    let (ring, crossed) = edge_ring(m, &quads, s[0], s[1]);
    if crossed.is_empty() {
        return Err("that edge isn't the side of a four-sided face, so there's no ring to cut".into());
    }
    let cuts = cuts.clamp(1, 32);
    let fracs: Vec<f32> = if cuts == 1 { vec![slide.clamp(0.02, 0.98)] } else { (1..=cuts).map(|i| i as f32 / (cuts + 1) as f32).collect() };
    let ek = |x: u32, y: u32| if x < y { (x, y) } else { (y, x) };
    let mut pts_on: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for &(a, b) in &ring {
        let mut v = Vec::new();
        for &f in &fracs {
            let np = m.add_point(lerp3(m.points[a as usize], m.points[b as usize], f));
            v.push(np);
        }
        pts_on.insert((a, b), v);
    }
    let get = |a: u32, b: u32| -> Option<Vec<u32>> {
        if let Some(v) = pts_on.get(&(a, b)) {
            return Some(v.clone());
        }
        pts_on.get(&(b, a)).map(|v| v.iter().rev().copied().collect())
    };
    let mut new_sel: Vec<u32> = pts_on.values().flatten().copied().collect();
    new_sel.sort_unstable();
    let mut remove: HashSet<usize> = HashSet::new();
    let mut add: Vec<Tri> = Vec::new();
    for &(qi, k) in &crossed {
        let q = quads[qi];
        let (ia, ib, ic, id) = (k, (k + 1) % 4, (k + 2) % 4, (k + 3) % 4);
        let (Some(ab), Some(dc)) = (get(q.p[ia], q.p[ib]), get(q.p[id], q.p[ic])) else { continue };
        remove.insert(q.tris[0]);
        remove.insert(q.tris[1]);
        let shape = m.tris[q.tris[0]].shape;
        let mut side_ab = vec![q.c[ia]];
        let mut side_dc = vec![q.c[id]];
        for (j, &f) in fracs.iter().enumerate() {
            side_ab.push(m.mix_corner(q.c[ia], q.c[ib], f, ab[j]));
            side_dc.push(m.mix_corner(q.c[id], q.c[ic], f, dc[j]));
        }
        side_ab.push(q.c[ib]);
        side_dc.push(q.c[ic]);
        for j in 0..side_ab.len() - 1 {
            let (a0, a1, d1, d0) = (side_ab[j], side_ab[j + 1], side_dc[j + 1], side_dc[j]);
            add.push(Tri { shape, c: [a0, a1, d1] });
            add.push(Tri { shape, c: [a0, d1, d0] });
        }
    }
    let n = crossed.len();
    let tris: Vec<Tri> = m.tris.iter().enumerate().filter(|(i, _)| !remove.contains(i)).map(|(_, t)| *t).chain(add).collect();
    let mut on_edge: HashMap<(u32, u32), u32> = HashMap::new();
    if cuts == 1 {
        for (&(a, b), v) in &pts_on {
            on_edge.insert(ek(a, b), v[0]);
        }
    }
    let tris = split_at_points(m, tris, &on_edge);
    m.tris = Arc::new(tris);
    m.set_selection(&new_sel, false);
    m.mark_dirty(&new_sel);
    Ok(n)
}

pub fn bevel_edges(m: &mut Mesh, width: f32) -> Result<usize, String> {
    let ek = |x: u32, y: u32| if x < y { (x, y) } else { (y, x) };
    let mut face_use: HashMap<(u32, u32), i32> = HashMap::new();
    let mut all_use: HashMap<(u32, u32), Vec<(usize, usize)>> = HashMap::new();
    for (i, t) in m.tris.iter().enumerate() {
        let p = m.tri_points(t);
        let fs = m.face_selected(t);
        for k in 0..3 {
            let e = ek(p[k], p[(k + 1) % 3]);
            if fs {
                *face_use.entry(e).or_insert(0) += 1;
            }
            all_use.entry(e).or_default().push((i, k));
        }
    }
    let quads = find_quads(m);
    let diag: HashSet<(u32, u32)> = quads.iter().map(|q| ek(q.p[0], q.p[2])).chain(quads.iter().map(|q| ek(q.p[1], q.p[3]))).collect();
    let sel = m.sel.clone();
    let bev: HashSet<(u32, u32)> = all_use
        .iter()
        .filter(|(e, users)| sel[e.0 as usize] && sel[e.1 as usize] && users.len() == 2 && face_use.get(e).copied().unwrap_or(0) < 2 && !diag.contains(e))
        .map(|(e, _)| *e)
        .collect();
    if bev.is_empty() {
        return Err("select an edge (two points that share an edge with a face on each side)".into());
    }
    let pts: HashSet<u32> = bev.iter().flat_map(|e| [e.0, e.1]).collect();
    let mut copy_of: HashMap<(u32, usize), u32> = HashMap::new();
    for &p in &pts {
        let fan: Vec<(usize, u32, u32)> = m
            .tris
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let q = m.tri_points(t);
                let k = (0..3).find(|&k| q[k] == p)?;
                Some((i, q[(k + 1) % 3], q[(k + 2) % 3]))
            })
            .collect();
        let my: Vec<u32> = fan.iter().flat_map(|&(_, x, y)| [x, y]).filter(|&n| bev.contains(&ek(p, n))).collect::<HashSet<u32>>().into_iter().collect();
        let pp = m.points[p as usize];
        let mut split: Vec<u32> = my.clone();
        if my.len() == 1 {
            let s_dir = norm(sub(m.points[my[0] as usize], pp));
            let opp = fan
                .iter()
                .flat_map(|&(_, x, y)| [x, y])
                .filter(|&n| n != my[0] && !diag.contains(&ek(p, n)))
                .min_by(|&a, &b| {
                    let d = |n: u32| dot(norm(sub(m.points[n as usize], pp)), s_dir);
                    d(a).partial_cmp(&d(b)).unwrap_or(std::cmp::Ordering::Equal)
                });
            let Some(opp) = opp else { continue };
            let o_dir = norm(sub(m.points[opp as usize], pp));
            let sin = len(cross(s_dir, o_dir)).max(0.2);
            let l = len(sub(m.points[opp as usize], pp));
            let np = m.add_point(add(pp, scale(o_dir, (width / sin).min(0.45 * l))));
            for &(i, _, _) in &fan {
                copy_of.insert((p, i), np);
            }
            split.clear();
            let _ = split;
            continue;
        }
        let next_of: HashMap<u32, (usize, u32)> = fan.iter().map(|&(i, x, y)| (x, (i, y))).collect();
        let Some(&start) = my.first() else { continue };
        let mut sectors: Vec<Vec<usize>> = vec![Vec::new()];
        let mut bounds: Vec<(u32, u32)> = Vec::new();
        let mut cur = start;
        let mut sector_start = start;
        let mut guard = 0;
        loop {
            guard += 1;
            let Some(&(ti, y)) = next_of.get(&cur) else { break };
            sectors.last_mut().unwrap().push(ti);
            if bev.contains(&ek(p, y)) {
                bounds.push((sector_start, y));
                if y == start {
                    break;
                }
                sectors.push(Vec::new());
                sector_start = y;
            }
            cur = y;
            if guard > 1000 {
                break;
            }
        }
        if bounds.len() != sectors.len() {
            continue;
        }
        for (si, sector) in sectors.iter().enumerate() {
            let (e1, e2) = bounds[si];
            let d1 = norm(sub(m.points[e1 as usize], pp));
            let d2 = norm(sub(m.points[e2 as usize], pp));
            let inner: Vec<u32> = sector.iter().filter_map(|&ti| fan.iter().find(|f| f.0 == ti).map(|f| f.2)).filter(|&y| y != e2).collect();
            let pick = inner.iter().copied().max_by(|&a, &b| {
                let sc = |n: u32| {
                    let d = norm(sub(m.points[n as usize], pp));
                    len(cross(d, d1)).min(len(cross(d, d2)))
                };
                sc(a).partial_cmp(&sc(b)).unwrap_or(std::cmp::Ordering::Equal)
            });
            let pos = match pick {
                Some(n) => {
                    let d = norm(sub(m.points[n as usize], pp));
                    let sin = len(cross(d, d1)).min(len(cross(d, d2))).max(0.2);
                    let l = len(sub(m.points[n as usize], pp));
                    add(pp, scale(d, (width / sin).min(0.45 * l)))
                }
                None => {
                    let bis = norm(add(d1, d2));
                    let half = (dot(d1, d2).clamp(-1.0, 1.0).acos() / 2.0).sin().max(0.2);
                    add(pp, scale(bis, width / half))
                }
            };
            let np = m.add_point(pos);
            for &ti in sector {
                copy_of.insert((p, ti), np);
            }
        }
    }
    let mut new_corner: HashMap<(u32, u32), u32> = HashMap::new();
    let mut tris: Vec<Tri> = m.tris.to_vec();
    for (i, t) in tris.iter_mut().enumerate() {
        for k in 0..3 {
            let c = t.c[k];
            let p = m.corners[c as usize].point;
            if let Some(&np) = copy_of.get(&(p, i)) {
                let nc = match new_corner.get(&(c, np)) {
                    Some(&x) => x,
                    None => {
                        let x = m.clone_corner(c, np);
                        new_corner.insert((c, np), x);
                        x
                    }
                };
                t.c[k] = nc;
            }
        }
    }
    let mut strips = Vec::new();
    for &e in &bev {
        let users = &all_use[&e];
        let ((t1, k1), (t2, _)) = (users[0], users[1]);
        let p1 = m.tri_points(&m.tris[t1]);
        let (a, b) = (p1[k1], p1[(k1 + 1) % 3]);
        let find = |ti: usize, p: u32| -> Option<u32> { tris[ti].c.iter().copied().find(|&c| { let cp = m.corners[c as usize].point; cp == copy_of.get(&(p, ti)).copied().unwrap_or(p) }) };
        let (Some(a1), Some(b1), Some(a2), Some(b2)) = (find(t1, a), find(t1, b), find(t2, a), find(t2, b)) else { continue };
        let shape = m.tris[t1].shape;
        let pa1 = m.corners[a1 as usize].point;
        let pa2 = m.corners[a2 as usize].point;
        let pb1 = m.corners[b1 as usize].point;
        let pb2 = m.corners[b2 as usize].point;
        if pa1 != pa2 {
            strips.push(Tri { shape, c: [b1, a1, a2] });
        }
        if pb1 != pb2 {
            strips.push(Tri { shape, c: [b1, a2, b2] });
        } else if pa1 != pa2 {
        }
        if pa1 == pa2 && pb1 != pb2 {
            strips.pop();
            strips.push(Tri { shape, c: [b1, a1, b2] });
        }
    }
    let n = bev.len();
    tris.extend(strips);
    m.tris = Arc::new(tris);
    let mut count: HashMap<(u32, u32), (u32, u32)> = HashMap::new();
    let mut seen_e: HashMap<(u32, u32), i32> = HashMap::new();
    for t in m.tris.iter() {
        let p = m.tri_points(t);
        for k in 0..3 {
            *seen_e.entry(ek(p[k], p[(k + 1) % 3])).or_insert(0) += 1;
            count.insert(ek(p[k], p[(k + 1) % 3]), (p[k], p[(k + 1) % 3]));
        }
    }
    let copies: HashSet<u32> = copy_of.values().copied().collect();
    let mut rim: HashMap<u32, u32> = HashMap::new();
    for (e, &c) in &seen_e {
        if c == 1 && copies.contains(&e.0) && copies.contains(&e.1) {
            let (a, b) = count[e];
            rim.insert(b, a);
        }
    }
    let shape0 = m.tris.first().map(|t| t.shape).unwrap_or(0);
    for lp in loops_from(&rim) {
        for [a, b, c] in triangulate_loop(m, &lp) {
            let (Some(x), Some(y), Some(z)) = (m.corner_for(lp[a], shape0), m.corner_for(lp[b], shape0), m.corner_for(lp[c], shape0)) else { continue };
            Arc::make_mut(&mut m.tris).push(Tri { shape: shape0, c: [x, y, z] });
        }
    }
    let new_pts: Vec<u32> = copies.into_iter().collect();
    m.compact();
    let _ = new_pts;
    m.select_none();
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cubify_formats::bmdedit::{EditModel, EditShape, EditVertex, Skin};

    fn cube() -> Mesh {
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            ([0.0, 0.0, 1.0], [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]]),
            ([0.0, 0.0, -1.0], [[1.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]]),
            ([1.0, 0.0, 0.0], [[1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]]),
            ([-1.0, 0.0, 0.0], [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]]),
            ([0.0, 1.0, 0.0], [[0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]),
            ([0.0, -1.0, 0.0], [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]]),
        ];
        let mut s = EditShape { matrix_type: 0, has_normal: true, has_c0: false, has_c1: false, has_uv: [true, false, false, false, false, false, false, false], verts: vec![], tris: vec![] };
        for (n, q) in faces {
            let b = s.verts.len() as u32;
            for (i, p) in q.iter().enumerate() {
                let mut uv = [[0.0; 2]; 8];
                uv[0] = [(i == 1 || i == 2) as i32 as f32, (i >= 2) as i32 as f32];
                s.verts.push(EditVertex { pos: *p, nrm: n, c0: [1.0; 4], c1: [1.0; 4], uv, skin: Skin::Rigid(0) });
            }
            s.tris.push([b, b + 1, b + 2]);
            s.tris.push([b, b + 2, b + 3]);
        }
        Mesh::from_edit(&EditModel { shapes: vec![s] })
    }

    fn closed(m: &Mesh) -> bool {
        let mut e: HashMap<(u32, u32), i32> = HashMap::new();
        for t in m.tris.iter() {
            let p = m.tri_points(t);
            for k in 0..3 {
                *e.entry((p[k], p[(k + 1) % 3])).or_insert(0) += 1;
            }
        }
        e.iter().all(|(&(a, b), &n)| n == 1 && e.get(&(b, a)) == Some(&1))
    }

    fn outward(m: &Mesh, centre: V3) -> bool {
        m.tris.iter().all(|t| {
            let p = m.tri_points(t);
            let c = scale(add(add(m.points[p[0] as usize], m.points[p[1] as usize]), m.points[p[2] as usize]), 1.0 / 3.0);
            dot(m.tri_normal(t), sub(c, centre)) > 0.0
        })
    }

    fn top(m: &mut Mesh) {
        let top: Vec<u32> = (0..m.points.len() as u32).filter(|&p| m.points[p as usize][1] > 0.5).collect();
        m.set_selection(&top, false);
    }

    #[test]
    fn welds_and_round_trips() {
        let m = cube();
        assert_eq!(m.points.len(), 8);
        assert_eq!(m.corners.len(), 24);
        assert_eq!(m.winding, 1.0);
        assert!(closed(&m));
        let tpl = EditModel { shapes: vec![EditShape { matrix_type: 0, has_normal: true, has_c0: false, has_c1: false, has_uv: [true, false, false, false, false, false, false, false], verts: vec![], tris: vec![] }] };
        let e = m.to_edit(&tpl);
        assert_eq!(e.shapes[0].verts.len(), 24);
        assert_eq!(e.shapes[0].tris.len(), 12);
    }

    #[test]
    fn clockwise_models_detected() {
        let mut m = cube();
        let tris: Vec<Tri> = m.tris.iter().map(|t| Tri { shape: t.shape, c: [t.c[0], t.c[2], t.c[1]] }).collect();
        m.tris = Arc::new(tris);
        let tpl = EditModel { shapes: vec![EditShape { matrix_type: 0, has_normal: true, has_c0: false, has_c1: false, has_uv: [false; 8], verts: vec![], tris: vec![] }] };
        let m2 = Mesh::from_edit(&m.to_edit(&tpl));
        assert_eq!(m2.winding, -1.0);
        assert!(outward(&m2, [0.5; 3]));
    }

    #[test]
    fn selection_and_history() {
        let mut m = cube();
        let mut h = History::default();
        h.push("select", &m);
        m.set_selection(&[0], false);
        h.push("grow", &m);
        m.select_grow();
        let grown = m.selected_count();
        assert!(grown > 1);
        h.push("linked", &m);
        m.select_linked();
        assert_eq!(m.selected_count(), 8);
        assert_eq!(h.undo(&mut m).as_deref(), Some("linked"));
        assert_eq!(m.selected_count(), grown);
        assert_eq!(h.undo(&mut m).as_deref(), Some("grow"));
        assert_eq!(m.selected_count(), 1);
        assert_eq!(h.redo(&mut m).as_deref(), Some("grow"));
        assert_eq!(m.selected_count(), grown);
        m.select_shrink();
        assert!(m.selected_count() < grown);
    }

    #[test]
    fn proportional_falloff() {
        assert_eq!(Falloff::Linear.weight(0.0), 1.0);
        assert_eq!(Falloff::Linear.weight(1.0), 0.0);
        assert!((Falloff::Smooth.weight(0.5) - 0.5).abs() < 1e-6);
        let mut m = cube();
        m.set_selection(&[0], false);
        let p = Proportional { on: true, radius: 1.2, falloff: Falloff::Linear, connected: false };
        let w = m.weights(&p);
        assert!(w.len() > 1 && w.len() < 8);
        assert!(w.iter().all(|&(_, x)| x > 0.0 && x <= 1.0));
    }

    #[test]
    fn move_rotate_scale_and_cancel() {
        let mut m = cube();
        top(&mut m);
        let t = m.begin_transform(&Proportional::default(), false, None);
        m.preview(&t, Xform::Move([0.0, 2.0, 0.0]));
        assert!(m.points.iter().filter(|p| p[1] > 2.5).count() == 4);
        m.preview(&t, Xform::Scale([2.0, 1.0, 2.0]));
        assert!(m.points.iter().any(|p| p[0] > 1.2));
        m.preview(&t, Xform::Rotate([0.0, 1.0, 0.0], std::f32::consts::PI));
        assert!(closed(&m));
        m.cancel(&t);
        assert_eq!(m.points.iter().filter(|p| p[1] > 0.5).count(), 4);
    }

    #[test]
    fn x_mirror_moves_partners() {
        let mut m = cube();
        let pts: Vec<V3> = m.points.iter().map(|p| [p[0] - 0.5, p[1], p[2]]).collect();
        m.points = Arc::new(pts);
        let right: Vec<u32> = (0..8).filter(|&p| m.points[p as usize][0] > 0.0 && m.points[p as usize][1] > 0.5).collect();
        m.set_selection(&right, false);
        let t = m.begin_transform(&Proportional::default(), true, None);
        m.preview(&t, Xform::Move([0.25, 0.0, 0.0]));
        assert!(m.points.iter().filter(|p| p[1] > 0.5).all(|p| (p[0].abs() - 0.75).abs() < 1e-5));
    }

    #[test]
    fn extrude_keeps_it_closed_and_outward() {
        let mut m = cube();
        top(&mut m);
        let cap = extrude_region(&mut m);
        assert_eq!(cap.len(), 4);
        let t = m.begin_transform(&Proportional::default(), false, None);
        m.preview(&t, Xform::Move([0.0, 1.0, 0.0]));
        assert_eq!(m.points.len(), 12);
        assert_eq!(m.tris.len(), 12 + 8);
        assert!(closed(&m), "extrude left holes or flipped edges");
        assert!(outward(&m, [0.5, 1.0, 0.5]), "a face points inward");
    }

    #[test]
    fn inset_and_subdivide_stay_closed() {
        let mut m = cube();
        top(&mut m);
        assert!(inset(&mut m, 0.2) > 0);
        assert!(closed(&m));
        assert!(m.points.iter().any(|p| p[1] > 0.5 && (p[0] - 0.2).abs() < 1e-4 && (p[2] - 0.2).abs() < 1e-4));
        assert!(m.points.iter().any(|p| p[1] > 0.5 && (p[0] - 0.8).abs() < 1e-4 && (p[2] - 0.8).abs() < 1e-4));
        let mut m = cube();
        top(&mut m);
        assert!(subdivide(&mut m) > 0);
        assert!(closed(&m), "subdivide left a crack");
        assert!(outward(&m, [0.5; 3]));
    }

    #[test]
    fn delete_merge_fill_flip() {
        let mut m = cube();
        top(&mut m);
        assert_eq!(delete_faces(&mut m), 2);
        assert!(!closed(&m));
        top(&mut m);
        assert_eq!(fill(&mut m), 2);
        assert!(closed(&m), "fill didn't close the hole the right way round");
        let mut m = cube();
        top(&mut m);
        assert_eq!(merge_at_center(&mut m), 3);
        assert_eq!(m.points.len(), 5);
        assert!(closed(&m));
        let mut m = cube();
        top(&mut m);
        flip(&mut m);
        assert!(!outward(&m, [0.5; 3]));
        let mut m = cube();
        m.set_selection(&[0], false);
        assert!(delete_vertices(&mut m) >= 3);
        assert_eq!(m.points.len(), 7);
    }

    #[test]
    fn bisect_splits_without_cracks() {
        let mut m = cube();
        let n = bisect(&mut m, [0.5, 0.5, 0.5], [0.0, 1.0, 0.0]);
        assert_eq!(n, 8);
        assert!(closed(&m), "bisect cracked the surface");
        assert_eq!(m.selected_count(), 8);
        assert!(m.selected().iter().all(|&p| (m.points[p as usize][1] - 0.5).abs() < 1e-5));
        let mut m = cube();
        let side: Vec<u32> = (0..8).filter(|&p| m.points[p as usize][0] > 0.5).collect();
        m.set_selection(&side, false);
        assert!(bisect(&mut m, [0.5, 0.5, 0.5], [0.0, 1.0, 0.0]) > 0);
        assert!(closed(&m), "bisect on part of the mesh cracked it");
    }

    #[test]
    fn dissolve_closes_the_hole() {
        let mut m = cube();
        top(&mut m);
        subdivide(&mut m);
        let centre: Vec<u32> = (0..m.points.len() as u32).filter(|&p| {
            let q = m.points[p as usize];
            q[1] > 0.99 && (q[0] - 0.5).abs() < 1e-4 && (q[2] - 0.5).abs() < 1e-4
        }).collect();
        assert_eq!(centre.len(), 1);
        m.set_selection(&centre, false);
        let pts = m.points.len();
        assert!(dissolve_vertices(&mut m) > 0);
        assert_eq!(m.points.len(), pts - 1);
        assert!(closed(&m), "dissolve left a hole");
        assert!(outward(&m, [0.5; 3]));
    }

    #[test]
    fn knife_cuts_only_between_its_ends() {
        let mut m = cube();
        let eye = [0.5, 5.0, 0.5];
        let a = norm(sub([0.2, 1.0, 0.5], eye));
        let b = norm(sub([0.8, 1.0, 0.5], eye));
        let n = knife(&mut m, eye, a, b);
        assert!(n >= 1 && n <= 2, "{n}");
        let mut m2 = cube();
        let a2 = norm(sub([3.0, 1.0, 0.5], eye));
        let b2 = norm(sub([4.0, 1.0, 0.5], eye));
        assert_eq!(knife(&mut m2, eye, a2, b2), 0);
        assert!(closed(&m), "knife cracked the surface");
        assert!(m.selected().iter().all(|&p| m.points[p as usize][1] > 0.99));
    }

    #[test]
    fn bevel_corner_stays_closed() {
        let mut m = cube();
        let corner: Vec<u32> = (0..8).filter(|&p| m.points[p as usize] == [1.0, 1.0, 1.0]).collect();
        let edges = m.neighbours()[corner[0] as usize].len();
        m.set_selection(&corner, false);
        assert_eq!(bevel_vertices(&mut m, 0.25), 1);
        assert_eq!(m.points.len(), 7 + edges);
        assert!(closed(&m), "bevel left a hole");
        assert!(outward(&m, [0.5; 3]), "bevel made an inward face");
        assert!(!m.points.iter().any(|p| *p == [1.0, 1.0, 1.0]));
    }

    #[test]
    fn quads_found_in_a_triangulated_cube() {
        let m = cube();
        let q = find_quads(&m);
        assert_eq!(q.len(), 6, "a cube is 6 quads");
    }

    #[test]
    fn loop_cut_round_a_cube() {
        let mut m = cube();
        let a = (0..8).find(|&p| m.points[p as usize] == [0.0, 0.0, 1.0]).unwrap();
        let b = (0..8).find(|&p| m.points[p as usize] == [0.0, 1.0, 1.0]).unwrap();
        m.set_selection(&[a, b], false);
        assert_eq!(loop_cut(&mut m, 1, 0.5), Ok(4));
        assert_eq!(m.points.len(), 12);
        assert!(closed(&m), "loop cut cracked the cube");
        assert!(outward(&m, [0.5; 3]));
        assert_eq!(m.selected_count(), 4);
        assert!(m.selected().iter().all(|&p| (m.points[p as usize][1] - 0.5).abs() < 1e-5));
        let mut m = cube();
        m.set_selection(&[a, b], false);
        assert_eq!(loop_cut(&mut m, 2, 0.5), Ok(4));
        assert_eq!(m.points.len(), 16);
        assert!(closed(&m));
    }

    #[test]
    fn bevel_an_edge_loop_and_a_single_edge() {
        let mut m = cube();
        top(&mut m);
        let n = bevel_edges(&mut m, 0.1).unwrap();
        assert_eq!(n, 4, "the top's diagonal must not be bevelled");
        assert!(closed(&m), "edge bevel (loop) left holes");
        assert!(outward(&m, [0.5; 3]), "edge bevel (loop) made inward faces");
        assert_eq!(m.points.len(), 12);
        let mut m = cube();
        let a = (0..8).find(|&p| m.points[p as usize] == [0.0, 1.0, 1.0]).unwrap();
        let b = (0..8).find(|&p| m.points[p as usize] == [1.0, 1.0, 1.0]).unwrap();
        m.set_selection(&[a, b], false);
        assert_eq!(bevel_edges(&mut m, 0.1).unwrap(), 1);
        assert!(closed(&m), "edge bevel (one edge) left holes");
        assert!(outward(&m, [0.5; 3]), "edge bevel (one edge) made inward faces");
    }

    #[test]
    fn smooth_flatten_mirror_duplicate() {
        let mut m = cube();
        m.select_all();
        smooth(&mut m, 0.5, 1);
        assert!(m.points.iter().all(|p| p.iter().all(|&x| (-0.01..=1.01).contains(&x))));
        let mut m = cube();
        top(&mut m);
        let t = m.begin_transform(&Proportional::default(), false, None);
        m.preview(&t, Xform::Rotate([1.0, 0.0, 0.0], 0.3));
        flatten(&mut m);
        let n = m.selection_normal();
        let c = m.pivot();
        assert!(m.selected().iter().all(|&p| dot(sub(m.points[p as usize], c), n).abs() < 1e-4));
        let mut m = cube();
        m.select_all();
        mirror(&mut m, 1);
        assert!(closed(&m));
        assert!(outward(&m, [0.5; 3]), "mirrored faces point inward");
        let mut m = cube();
        top(&mut m);
        mirror(&mut m, 1);
        assert!(closed(&m), "mirroring a flat face across its own plane changed it");
        let mut m = cube();
        top(&mut m);
        assert_eq!(duplicate(&mut m), 2);
        assert_eq!(m.points.len(), 12);
    }

    #[test]
    fn edited_mesh_writes_back_with_new_normals() {
        let mut m = cube();
        top(&mut m);
        let t = m.begin_transform(&Proportional::default(), false, None);
        m.preview(&t, Xform::Move([0.5, 0.0, 0.0]));
        let tpl = EditModel { shapes: vec![EditShape { matrix_type: 0, has_normal: true, has_c0: false, has_c1: false, has_uv: [true, false, false, false, false, false, false, false], verts: vec![], tris: vec![] }] };
        let e = m.to_edit(&tpl);
        let side = e.shapes[0].verts.iter().find(|v| v.pos[0] > 1.2 && v.nrm[0] > 0.5).unwrap();
        assert!(side.nrm[1] < -0.1, "{:?}", side.nrm);
        assert!(e.shapes[0].verts.iter().filter(|v| v.nrm[2] > 0.99).count() >= 4);
        assert!(e.shapes[0].verts.iter().filter(|v| v.pos[1] < 0.5 && v.nrm[1] < -0.9).count() >= 4);
    }
}

#[cfg(test)]
mod real {
    use super::*;
    use cubify_formats::{bmd, bmdedit};

    #[test]
    fn real_models_edit_and_write() {
        let Ok(list) = std::env::var("CUBIFY_TEST_BMDS") else { return };
        for path in list.split(',') {
            let d = cubify_formats::yaz0::decompress_if_needed(&std::fs::read(path).unwrap()).unwrap();
            let b = bmd::read(&d, path).unwrap();
            let e = bmdedit::EditModel::from_bmd(&b).unwrap();
            let mut m = Mesh::from_edit(&e);
            assert!(m.points.len() <= e.vertex_count());
            let t0 = m.tris[0];
            let p0 = m.tri_points(&t0);
            m.set_selection(&p0, false);
            m.select_grow();
            m.select_grow();
            let prop = Proportional { on: true, radius: 10.0, ..Default::default() };
            let t = m.begin_transform(&prop, false, None);
            m.preview(&t, Xform::Move([0.0, 3.0, 0.0]));
            let before = m.tris.len();
            if !m.selected_faces().is_empty() {
                extrude_region(&mut m);
                let t = m.begin_transform(&Proportional::default(), false, None);
                m.preview(&t, Xform::Move(scale(m.selection_normal(), 2.0)));
                subdivide(&mut m);
            }
            let out_e = m.to_edit(&e);
            let out = bmdedit::write(&d, &b, &out_e).unwrap();
            let b2 = bmd::read(&out, path).unwrap();
            let tris: usize = b2.shapes.iter().map(|s| s.tris.len()).sum();
            assert_eq!(tris, m.tris.len(), "{path}: triangle count after writing");
            assert!(m.tris.len() >= before, "{path}");
            println!("{path}: {} points, {} -> {} triangles, winding {}", m.points.len(), before, m.tris.len(), m.winding);
        }
    }
}

#[cfg(test)]
mod stress {
    use super::*;
    use cubify_formats::{bmd, bmdedit};

    #[test]
    fn every_tool_on_real_models() {
        let Ok(list) = std::env::var("CUBIFY_TEST_BMDS") else { return };
        let names = ["extrude", "inset", "subdivide", "merge", "mergedist", "fill", "flip", "smooth", "flatten", "mirror", "duplicate", "bisect", "dissolve", "bevelv", "bevele", "loopcut", "delv", "delf"];
        for path in list.split(',') {
            let d = cubify_formats::yaz0::decompress_if_needed(&std::fs::read(path).unwrap()).unwrap();
            let b = bmd::read(&d, path).unwrap();
            let e = bmdedit::EditModel::from_bmd(&b).unwrap();
            let base = Mesh::from_edit(&e);
            for (k, tool) in names.iter().enumerate() {
                for seed in 0..3usize {
                    let mut m = base.clone();
                    let t = (seed * 7919 + k * 104729) % m.tris.len().max(1);
                    let p = m.tri_points(&m.tris[t]);
                    match *tool {
                        "bevele" | "loopcut" => m.set_selection(&p[..2], false),
                        _ => {
                            m.set_selection(&p, false);
                            if seed > 0 {
                                m.select_grow();
                            }
                        }
                    }
                    let c = m.pivot();
                    match *tool {
                        "extrude" => drop(extrude_region(&mut m)),
                        "inset" => drop(inset(&mut m, 0.5)),
                        "subdivide" => drop(subdivide(&mut m)),
                        "merge" => drop(merge_at_center(&mut m)),
                        "mergedist" => drop(merge_by_distance(&mut m, 1.0)),
                        "fill" => drop(fill(&mut m)),
                        "flip" => drop(flip(&mut m)),
                        "smooth" => drop(smooth(&mut m, 0.5, 2)),
                        "flatten" => drop(flatten(&mut m)),
                        "mirror" => drop(mirror(&mut m, 0)),
                        "duplicate" => drop(duplicate(&mut m)),
                        "bisect" => drop(bisect(&mut m, c, [0.0, 1.0, 0.0])),
                        "dissolve" => drop(dissolve_vertices(&mut m)),
                        "bevelv" => drop(bevel_vertices(&mut m, 0.5)),
                        "bevele" => drop(bevel_edges(&mut m, 0.5)),
                        "loopcut" => drop(loop_cut(&mut m, 1, 0.5)),
                        "delv" => drop(delete_vertices(&mut m)),
                        _ => drop(delete_faces(&mut m)),
                    }
                    for tr in m.tris.iter() {
                        for &cc in &tr.c {
                            assert!((cc as usize) < m.corners.len(), "{path} {tool}: corner out of range");
                            assert!((m.corners[cc as usize].point as usize) < m.points.len(), "{path} {tool}: point out of range");
                        }
                    }
                    let out = bmdedit::write(&d, &b, &m.to_edit(&e)).unwrap_or_else(|er| panic!("{path} {tool}: write failed: {er}"));
                    let b2 = bmd::read(&out, path).unwrap_or_else(|er| panic!("{path} {tool}: read back failed: {er}"));
                    let tris: usize = b2.shapes.iter().map(|s| s.tris.len()).sum();
                    assert_eq!(tris, m.tris.len(), "{path} {tool}");
                }
            }
        }
    }
}

// ---- building from nothing: points, edge / point extrude, primitives ----

fn new_corner(shape: u32, point: u32, nrm: V3, uv: [f32; 2]) -> Corner {
    let mut uvs = [[0.0f32; 2]; 8];
    uvs[0] = uv;
    Corner { shape, point, nrm, c0: [1.0; 4], c1: [1.0; 4], uv: uvs, skin: cubify_formats::bmdedit::Skin::Rigid(0) }
}

/// A new point at `p`, added to the selection (so a few clicks and Fill make a face). Cubify keeps faces only: a
/// point that no face uses is dropped when the model is written.
pub fn add_point_at(m: &mut Mesh, p: V3, extend: bool) -> u32 {
    let k = m.add_point(p);
    m.set_selection(&[k], extend);
    k
}

/// The selected edges: both ends selected and a face runs along them (each once, as (a, b) in a face's order, with
/// the corners and shape of that face).
fn selected_edges(m: &Mesh) -> Vec<(u32, u32, u32, u32, u32)> {
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let mut count: HashMap<(u32, u32), usize> = HashMap::new();
    for t in m.tris.iter() {
        let p = m.tri_points(t);
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            *count.entry(if a < b { (a, b) } else { (b, a) }).or_default() += 1;
        }
    }
    let mut out = Vec::new();
    for t in m.tris.iter() {
        let p = m.tri_points(t);
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            let key = if a < b { (a, b) } else { (b, a) };
            if m.sel[a as usize] && m.sel[b as usize] && count[&key] == 1 && seen.insert(key) {
                out.push((a, b, t.c[k], t.c[(k + 1) % 3], t.shape));
            }
        }
    }
    out
}

/// Pulls the selected open edges out as a strip of new faces (Blender's edge extrude); the new edge is selected,
/// ready to move. Only open (border) edges: an edge inside the surface has nowhere to grow.
pub fn extrude_edges(m: &mut Mesh) -> Vec<u32> {
    let edges = selected_edges(m);
    if edges.is_empty() {
        return Vec::new();
    }
    let mut copy: HashMap<u32, u32> = HashMap::new();
    let mut new_tris = Vec::new();
    for (a, b, ca, cb, shape) in edges {
        let na = *copy.entry(a).or_insert_with(|| m.add_point(m.points[a as usize]));
        let nb = *copy.entry(b).or_insert_with(|| m.add_point(m.points[b as usize]));
        let (ca2, cb2) = (m.clone_corner(ca, na), m.clone_corner(cb, nb));
        let (ca1, cb1) = (m.clone_corner(ca, a), m.clone_corner(cb, b));
        // the face runs a -> b along this edge, so the new strip runs b -> a: the surface keeps facing one way
        new_tris.push(Tri { shape, c: [cb1, ca1, ca2] });
        new_tris.push(Tri { shape, c: [cb1, ca2, cb2] });
    }
    Arc::make_mut(&mut m.tris).extend(new_tris);
    let pts: Vec<u32> = copy.values().copied().collect();
    m.set_selection(&pts, false);
    m.mark_dirty(&pts);
    pts
}

/// Copies the selected points as new loose points, selected, ready to move (connect them with Fill). Blender makes
/// an edge here; Cubify keeps faces only.
pub fn extrude_points(m: &mut Mesh) -> Vec<u32> {
    let sel = m.selected();
    let pts: Vec<u32> = sel.iter().map(|&p| m.add_point(m.points[p as usize])).collect();
    m.set_selection(&pts, false);
    pts
}

/// Extrude as Blender does by what's selected: faces, else open edges, else points.
pub fn extrude(m: &mut Mesh) -> (&'static str, usize) {
    if !m.selected_faces().is_empty() {
        return ("faces", extrude_region(m).len());
    }
    let n = extrude_edges(m).len();
    if n > 0 {
        return ("edges", n);
    }
    ("points", extrude_points(m).len())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Primitive {
    Plane,
    Cube,
    Circle,
    UvSphere,
    Cylinder,
    Cone,
    Torus,
}

impl Primitive {
    pub const ALL: [Primitive; 7] = [Primitive::Plane, Primitive::Cube, Primitive::Circle, Primitive::UvSphere, Primitive::Cylinder, Primitive::Cone, Primitive::Torus];
    pub fn name(self) -> &'static str {
        match self {
            Primitive::Plane => "Plane",
            Primitive::Cube => "Cube",
            Primitive::Circle => "Circle",
            Primitive::UvSphere => "UV Sphere",
            Primitive::Cylinder => "Cylinder",
            Primitive::Cone => "Cone",
            Primitive::Torus => "Torus",
        }
    }
    pub fn parse(s: &str) -> Option<Primitive> {
        let k: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        Some(match k.as_str() {
            "plane" => Primitive::Plane,
            "cube" | "box" => Primitive::Cube,
            "circle" | "disc" | "disk" => Primitive::Circle,
            "uvsphere" | "sphere" => Primitive::UvSphere,
            "cylinder" => Primitive::Cylinder,
            "cone" => Primitive::Cone,
            "torus" | "donut" | "ring" => Primitive::Torus,
            _ => return None,
        })
    }
}

/// A primitive's points, faces (each facing out by the right-hand rule) and UVs, centred on the origin, Y up.
/// `size` is its width (Blender's size 2 = 2 units); `seg` the segments round (circle, sphere, cylinder, cone, torus).
pub fn primitive(kind: Primitive, size: f32, seg: usize) -> (Vec<V3>, Vec<[u32; 3]>, Vec<[f32; 2]>) {
    let h = size / 2.0;
    let seg = seg.clamp(3, 256);
    let (mut p, mut t, mut uv): (Vec<V3>, Vec<[u32; 3]>, Vec<[f32; 2]>) = (Vec::new(), Vec::new(), Vec::new());
    let quad = |t: &mut Vec<[u32; 3]>, a: u32, b: u32, c: u32, d: u32| {
        t.push([a, b, c]);
        t.push([a, c, d]);
    };
    use std::f32::consts::TAU;
    match kind {
        Primitive::Plane => {
            p = vec![[-h, 0.0, h], [h, 0.0, h], [h, 0.0, -h], [-h, 0.0, -h]];
            uv = vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
            quad(&mut t, 0, 1, 2, 3);
        }
        Primitive::Cube => {
            // each side its own four points so every side gets its own UVs and flat normals
            let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
                ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
                ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
                ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
                ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            ];
            for (n, u, v) in faces {
                let b = p.len() as u32;
                for (su, sv) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    p.push([0, 1, 2].map(|k| (n[k] + u[k] * su + v[k] * sv) * h));
                    uv.push([(su + 1.0) / 2.0, (1.0 - sv) / 2.0]);
                }
                quad(&mut t, b, b + 1, b + 2, b + 3);
            }
        }
        Primitive::Circle => {
            p.push([0.0; 3]);
            uv.push([0.5, 0.5]);
            for i in 0..seg {
                let a = i as f32 / seg as f32 * TAU;
                p.push([h * a.cos(), 0.0, -h * a.sin()]);
                uv.push([0.5 + 0.5 * a.cos(), 0.5 + 0.5 * a.sin()]);
            }
            for i in 0..seg as u32 {
                t.push([0, 1 + i, 1 + (i + 1) % seg as u32]);
            }
        }
        Primitive::UvSphere => {
            let rings = (seg / 2).max(2);
            for r in 0..=rings {
                let th = r as f32 / rings as f32 * std::f32::consts::PI;
                for i in 0..=seg {
                    let a = i as f32 / seg as f32 * TAU;
                    p.push([h * th.sin() * a.cos(), h * th.cos(), -h * th.sin() * a.sin()]);
                    uv.push([i as f32 / seg as f32, r as f32 / rings as f32]);
                }
            }
            let w = seg as u32 + 1;
            for r in 0..rings as u32 {
                for i in 0..seg as u32 {
                    let (a, b, c, d) = (r * w + i, (r + 1) * w + i, (r + 1) * w + i + 1, r * w + i + 1);
                    if r == 0 {
                        t.push([a, b, c]);
                    } else if r + 1 == rings as u32 {
                        t.push([a, b, d]);
                    } else {
                        quad(&mut t, a, b, c, d);
                    }
                }
            }
        }
        Primitive::Cylinder | Primitive::Cone => {
            let top_r = if kind == Primitive::Cone { 0.0 } else { h };
            for (y, r) in [(-h, h), (h, top_r)] {
                for i in 0..=seg {
                    let a = i as f32 / seg as f32 * TAU;
                    p.push([r * a.cos(), y, -r * a.sin()]);
                    uv.push([i as f32 / seg as f32, if y < 0.0 { 1.0 } else { 0.0 }]);
                }
            }
            let w = seg as u32 + 1;
            for i in 0..seg as u32 {
                let (a, b, c, d) = (i, i + 1, w + i + 1, w + i);
                if kind == Primitive::Cone {
                    t.push([a, b, c]);
                } else {
                    quad(&mut t, a, b, c, d);
                }
            }
            // caps (the cone only has a bottom)
            for (y, r, up) in [(-h, h, false), (h, top_r, true)] {
                if r <= 0.0 {
                    continue;
                }
                let c = p.len() as u32;
                p.push([0.0, y, 0.0]);
                uv.push([0.5, 0.5]);
                for i in 0..seg {
                    let a = i as f32 / seg as f32 * TAU;
                    p.push([r * a.cos(), y, -r * a.sin()]);
                    uv.push([0.5 + 0.5 * a.cos(), 0.5 + 0.5 * a.sin()]);
                }
                for i in 0..seg as u32 {
                    let (x, y2) = (c + 1 + i, c + 1 + (i + 1) % seg as u32);
                    t.push(if up { [c, x, y2] } else { [c, y2, x] });
                }
            }
        }
        Primitive::Torus => {
            let (big, small) = (h * 0.75, h * 0.25);
            let minor = (seg / 2).max(3);
            for i in 0..=seg {
                let a = i as f32 / seg as f32 * TAU;
                for j in 0..=minor {
                    let b = j as f32 / minor as f32 * TAU;
                    let r = big + small * b.cos();
                    p.push([r * a.cos(), small * b.sin(), -r * a.sin()]);
                    uv.push([i as f32 / seg as f32, j as f32 / minor as f32]);
                }
            }
            let w = minor as u32 + 1;
            for i in 0..seg as u32 {
                for j in 0..minor as u32 {
                    let (a, b, c, d) = (i * w + j, (i + 1) * w + j, (i + 1) * w + j + 1, i * w + j + 1);
                    quad(&mut t, a, b, c, d);
                }
            }
        }
    }
    // every face out by the right-hand rule: turn any that point in (checked against the centre, or up for flat ones)
    for f in t.iter_mut() {
        let [a, b, c] = f.map(|k| p[k as usize]);
        let n = cross(sub(b, a), sub(c, a));
        let mid = scale(add(add(a, b), c), 1.0 / 3.0);
        let out = if kind == Primitive::Torus {
            let ring = norm([mid[0], 0.0, mid[2]]);
            sub(mid, scale(ring, h * 0.75))
        } else if matches!(kind, Primitive::Plane | Primitive::Circle) {
            [0.0, 1.0, 0.0]
        } else {
            mid
        };
        if dot(n, out) < 0.0 {
            f.swap(1, 2);
        }
    }
    (p, t, uv)
}

/// Adds a primitive at `at` into the model, in `shape` (a part / material), with only its points selected.
pub fn add_primitive(m: &mut Mesh, kind: Primitive, at: V3, size: f32, seg: usize, shape: u32) -> usize {
    let (p, t, uv) = primitive(kind, size, seg);
    // one point per spot (a sphere's poles and seams, a cylinder's rim): UVs and normals stay per corner
    let mut at_spot: HashMap<[i64; 3], u32> = HashMap::new();
    let base: Vec<u32> = p
        .iter()
        .map(|&q| {
            let w = add(q, at);
            *at_spot.entry(w.map(|x| (x as f64 * 1e3).round() as i64)).or_insert_with(|| m.add_point(w))
        })
        .collect();
    let mut corners = Vec::with_capacity(p.len());
    for (k, &pi) in base.iter().enumerate() {
        let n = norm(sub(p[k], [0.0; 3]));
        let c = new_corner(shape, pi, if mesh_len(n) > 0.0 { n } else { [0.0, 1.0, 0.0] }, uv[k]);
        Arc::make_mut(&mut m.corners).push(c);
        corners.push((m.corners.len() - 1) as u32);
    }
    let flip = m.winding < 0.0;
    let tris: Vec<Tri> = t.iter().map(|f| {
        let mut c = f.map(|k| corners[k as usize]);
        if flip {
            c.swap(1, 2);
        }
        Tri { shape, c }
    }).collect();
    let n = tris.len();
    Arc::make_mut(&mut m.tris).extend(tris);
    let mut pts = base.clone();
    pts.sort_unstable();
    pts.dedup();
    m.set_selection(&pts, false);
    m.mark_dirty(&pts);
    n
}

fn mesh_len(a: V3) -> f32 {
    len(a)
}

#[cfg(test)]
mod build_tests {
    use super::*;

    #[test]
    fn primitives_face_out() {
        for k in Primitive::ALL {
            let (p, t, uv) = primitive(k, 100.0, 16);
            assert_eq!(p.len(), uv.len(), "{k:?}");
            assert!(!t.is_empty(), "{k:?}");
            assert!(t.iter().flatten().all(|&i| (i as usize) < p.len()), "{k:?}");
            if !matches!(k, Primitive::Plane | Primitive::Circle) {
                // a closed shape: its faces' areas point out in total (signed volume > 0)
                let vol: f32 = t.iter().map(|f| {
                    let [a, b, c] = f.map(|i| p[i as usize]);
                    dot(a, cross(b, c))
                }).sum();
                assert!(vol > 0.0, "{k:?} faces point in");
            }
        }
        assert_eq!(Primitive::parse("UV sphere"), Some(Primitive::UvSphere));
    }

    fn empty() -> Mesh {
        Mesh {
            points: Default::default(),
            corners: Default::default(),
            tris: Default::default(),
            sel: Default::default(),
            dirty: Default::default(),
            mode: SelMode::Vertex,
            winding: 1.0,
            shape_count: 1,
            seams: Default::default(),
        }
    }

    #[test]
    fn build_a_strip_from_a_plane_and_points() {
        let mut m = empty();
        assert_eq!(add_primitive(&mut m, Primitive::Plane, [0.0, 0.0, 0.0], 100.0, 8, 0), 2);
        assert_eq!(m.points.len(), 4);
        let sphere_pts = {
            let mut s = empty();
            add_primitive(&mut s, Primitive::UvSphere, [0.0; 3], 100.0, 8, 0);
            s.points.len()
        };
        assert_eq!(sphere_pts, 8 * 3 + 2, "poles and seam welded");
        // pick one side of the plane and pull it out as a strip
        let side: Vec<u32> = (0..4).filter(|&i| m.points[i as usize][0] > 0.0).collect();
        m.set_selection(&side, false);
        assert_eq!(extrude(&mut m), ("edges", 2));
        assert_eq!(m.tris.len(), 4);
        let new = m.selected();
        assert!(new.iter().all(|&p| p >= 4));
        // the strip faces the same way as the plane (up)
        for t in m.tris.iter() {
            assert!(m.tri_normal(t)[1] > 0.0 || mesh_len(m.tri_cross(t)) < 1e-3);
        }
        // three new points + Fill = a triangle
        m.select_none();
        for q in [[300.0, 0.0, 0.0], [400.0, 0.0, 0.0], [300.0, 0.0, -100.0]] {
            add_point_at(&mut m, q, true);
        }
        let before = m.tris.len();
        assert_eq!(fill(&mut m), 1);
        assert_eq!(m.tris.len(), before + 1);
    }
}

/// Moves the given faces into another part (shape): each face gets its own copies of its corners in that part, so
/// the points, normals, colours and uvs stay exactly as they are and no face is added or removed.
pub fn reassign_faces(m: &mut Mesh, faces: &[usize], shape: u32) -> usize {
    let mut n = 0;
    {
        let cs = Arc::make_mut(&mut m.corners);
        let ts = Arc::make_mut(&mut m.tris);
        for &f in faces {
            let Some(t) = ts.get_mut(f) else { continue };
            if t.shape == shape {
                continue;
            }
            for k in 0..3 {
                let mut c = cs[t.c[k] as usize].clone();
                c.shape = shape;
                cs.push(c);
                t.c[k] = (cs.len() - 1) as u32;
            }
            t.shape = shape;
            n += 1;
        }
    }
    if n > 0 {
        m.shape_count = m.shape_count.max(shape as usize + 1);
        m.compact();
    }
    n
}
