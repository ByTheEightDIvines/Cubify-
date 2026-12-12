use std::collections::HashMap;
use std::sync::Arc;

use crate::mesh::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Brush {
    #[default]
    Draw,
    Clay,
    ClayStrips,
    Inflate,
    Smooth,
    Flatten,
    Scrape,
    Fill,
    Crease,
    Pinch,
    Grab,
    SnakeHook,
    Layer,
    Mask,
}

impl Brush {
    pub const ALL: [Brush; 14] = [
        Brush::Draw,
        Brush::Clay,
        Brush::ClayStrips,
        Brush::Inflate,
        Brush::Smooth,
        Brush::Flatten,
        Brush::Scrape,
        Brush::Fill,
        Brush::Crease,
        Brush::Pinch,
        Brush::Grab,
        Brush::SnakeHook,
        Brush::Layer,
        Brush::Mask,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Brush::Draw => "Draw",
            Brush::Clay => "Clay",
            Brush::ClayStrips => "Clay strips",
            Brush::Inflate => "Inflate",
            Brush::Smooth => "Smooth",
            Brush::Flatten => "Flatten",
            Brush::Scrape => "Scrape",
            Brush::Fill => "Fill",
            Brush::Crease => "Crease",
            Brush::Pinch => "Pinch",
            Brush::Grab => "Grab",
            Brush::SnakeHook => "Snake hook",
            Brush::Layer => "Layer",
            Brush::Mask => "Mask",
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            Brush::Draw => "Raise the surface under the brush (Ctrl digs in)",
            Brush::Clay => "Build up like adding clay, filling dips first (Ctrl takes away)",
            Brush::ClayStrips => "Flat strips of clay, good for blocking out shapes",
            Brush::Inflate => "Puff the surface out along its own direction (Ctrl shrinks)",
            Brush::Smooth => "Even out bumps (hold Shift with any brush)",
            Brush::Flatten => "Press bumps and dips onto one flat level",
            Brush::Scrape => "Shave the high parts down flat",
            Brush::Fill => "Fill the low parts up flat",
            Brush::Crease => "Cut a sharp groove (Ctrl makes a ridge)",
            Brush::Pinch => "Pull the surface together towards the brush's middle",
            Brush::Grab => "Grab the surface and drag it",
            Brush::SnakeHook => "Pull the surface out like taffy as you drag",
            Brush::Layer => "Raise to one even height, however long you paint",
            Brush::Mask => "Paint where sculpting can't reach (Ctrl clears)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub brush: Brush,
    pub radius: f32,
    pub strength: f32,
    pub hardness: f32,
    pub invert: bool,
    pub symmetry_x: bool,
    pub layer_height: f32,
    pub front_only: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { brush: Brush::Draw, radius: 10.0, strength: 0.5, hardness: 0.3, invert: false, symmetry_x: false, layer_height: 0.3, front_only: true }
    }
}

fn falloff(t: f32, hardness: f32) -> f32 {
    if t >= 1.0 {
        return 0.0;
    }
    let h = hardness.clamp(0.0, 0.999);
    if t <= h {
        return 1.0;
    }
    let s = 1.0 - (t - h) / (1.0 - h);
    s * s * (3.0 - 2.0 * s)
}

pub fn point_normals(m: &Mesh) -> Vec<V3> {
    let mut n = vec![[0.0f32; 3]; m.points.len()];
    for t in m.tris.iter() {
        let c = scale(m.tri_cross(t), m.winding);
        for p in m.tri_points(t) {
            n[p as usize] = add(n[p as usize], c);
        }
    }
    n.into_iter().map(norm).collect()
}

pub struct Stroke {
    neighbours: Vec<Vec<u32>>,
    normals: Vec<V3>,
    layer: HashMap<u32, f32>,
    grab: Vec<(u32, f32, bool)>,
    grab_origin: Option<V3>,
}

impl Stroke {
    pub fn begin(m: &Mesh) -> Stroke {
        Stroke { neighbours: m.neighbours(), normals: point_normals(m), layer: HashMap::new(), grab: Vec::new(), grab_origin: None }
    }
}

fn mirror_x(v: V3) -> V3 {
    [-v[0], v[1], v[2]]
}

fn in_ball(m: &Mesh, st: &Stroke, mask: &[f32], c: V3, s: &Settings, view: V3) -> Vec<(u32, f32)> {
    let r = s.radius.max(1e-6);
    let mut out = Vec::new();
    for (i, &p) in m.points.iter().enumerate() {
        let d = len(sub(p, c));
        if d >= r {
            continue;
        }
        if s.front_only && dot(st.normals[i], view) > 0.2 {
            continue;
        }
        let w = falloff(d / r, s.hardness) * (1.0 - mask.get(i).copied().unwrap_or(0.0)).clamp(0.0, 1.0);
        if w > 0.0 {
            out.push((i as u32, w));
        }
    }
    out
}

pub fn dab(m: &mut Mesh, st: &mut Stroke, mask: &mut Vec<f32>, s: &Settings, center: V3, view: V3, drag: V3) -> usize {
    if mask.len() != m.points.len() {
        mask.resize(m.points.len(), 0.0);
    }
    let mut sides = vec![(center, view, drag, false)];
    if s.symmetry_x && center[0].abs() > s.radius * 0.05 {
        sides.push((mirror_x(center), mirror_x(view), mirror_x(drag), true));
    }
    let mut moved = Vec::new();
    for (c, v, dr, mirrored) in sides {
        moved.extend(one_side(m, st, mask, s, c, v, dr, mirrored));
    }
    moved.sort_unstable();
    moved.dedup();
    m.mark_dirty(&moved);
    moved.len()
}

#[allow(clippy::too_many_arguments)]
fn one_side(m: &mut Mesh, st: &mut Stroke, mask: &mut [f32], s: &Settings, c: V3, view: V3, drag: V3, mirrored: bool) -> Vec<u32> {
    let sign = if s.invert { -1.0 } else { 1.0 };
    let r = s.radius;
    let k = s.strength.clamp(0.0, 1.0);

    if s.brush == Brush::Grab {
        if st.grab_origin.is_none() {
            st.grab_origin = Some(c);
        }
        if !st.grab.iter().any(|g| g.2 == mirrored) {
            let caught = in_ball(m, st, mask, c, s, view);
            st.grab.extend(caught.into_iter().map(|(p, w)| (p, w, mirrored)));
        }
        let pts = Arc::make_mut(&mut m.points);
        let mut out = Vec::new();
        for &(p, w, _) in st.grab.iter().filter(|g| g.2 == mirrored) {
            pts[p as usize] = add(pts[p as usize], scale(drag, w));
            out.push(p);
        }
        return out;
    }

    let hits = in_ball(m, st, mask, c, s, view);
    if hits.is_empty() {
        return vec![];
    }
    let wsum: f32 = hits.iter().map(|h| h.1).sum::<f32>().max(1e-6);
    let centre = scale(hits.iter().fold([0.0; 3], |a, &(p, w)| add(a, scale(m.points[p as usize], w))), 1.0 / wsum);
    let mut an = hits.iter().fold([0.0; 3], |a, &(p, w)| add(a, scale(st.normals[p as usize], w)));
    if len(an) < 1e-9 {
        an = scale(view, -1.0);
    }
    let an = norm(an);

    if s.brush == Brush::Mask {
        for &(p, w) in &hits {
            let v = &mut mask[p as usize];
            *v = if s.invert { (*v - w * k).max(0.0) } else { (*v + w * k).min(1.0) };
        }
        return vec![];
    }

    let pts_before = m.points.clone();
    let pts = Arc::make_mut(&mut m.points);
    let mut out = Vec::with_capacity(hits.len());
    let step = r * 0.08 * k;
    for &(p, w) in &hits {
        let i = p as usize;
        let q = pts_before[i];
        let n = st.normals[i];
        let new = match s.brush {
            Brush::Draw => add(q, scale(an, step * w * sign)),
            Brush::Inflate => add(q, scale(n, step * w * sign)),
            Brush::Smooth => {
                let nb = &st.neighbours[i];
                if nb.is_empty() {
                    q
                } else {
                    let avg = scale(nb.iter().fold([0.0; 3], |a, &j| add(a, pts_before[j as usize])), 1.0 / nb.len() as f32);
                    lerp3(q, avg, (w * k).min(1.0))
                }
            }
            Brush::Flatten | Brush::Scrape | Brush::Fill => {
                let d = dot(sub(q, centre), an);
                let apply = match s.brush {
                    Brush::Scrape => d > 0.0,
                    Brush::Fill => d < 0.0,
                    _ => true,
                };
                if apply {
                    sub(q, scale(an, d * (w * k).min(1.0)))
                } else {
                    q
                }
            }
            Brush::Clay | Brush::ClayStrips => {
                let lift = if s.brush == Brush::ClayStrips { 0.06 } else { 0.1 } * r * k * sign;
                let plane = add(centre, scale(an, lift));
                let d = dot(sub(q, plane), an) * sign;
                if d < 0.0 {
                    let wt = if s.brush == Brush::ClayStrips { w.max(0.5).min(1.0) } else { w };
                    sub(q, scale(an, d * sign * (wt * k).min(1.0)))
                } else {
                    q
                }
            }
            Brush::Crease => {
                let dug = add(q, scale(an, -step * w * sign));
                let to_c = sub(c, dug);
                let side = sub(to_c, scale(an, dot(to_c, an)));
                add(dug, scale(side, 0.25 * w * k))
            }
            Brush::Pinch => {
                let to_c = sub(c, q);
                let side = sub(to_c, scale(an, dot(to_c, an)));
                add(q, scale(side, 0.3 * w * k * sign))
            }
            Brush::SnakeHook => add(q, scale(drag, w)),
            Brush::Layer => {
                let h = s.layer_height * r;
                let done = st.layer.entry(p).or_insert(0.0);
                let target = (*done + w * k * 0.25).min(w.max(*done));
                let add_now = (target - *done).max(0.0);
                *done = target;
                add(q, scale(n, add_now * h * sign))
            }
            Brush::Grab | Brush::Mask => q,
        };
        if new != q {
            pts[i] = new;
            out.push(p);
        }
    }
    out
}

pub fn relax_all(m: &mut Mesh, mask: &[f32], amount: f32) -> usize {
    let nb = m.neighbours();
    let before = m.points.clone();
    let pts = Arc::make_mut(&mut m.points);
    let mut out = Vec::new();
    for i in 0..pts.len() {
        let n = &nb[i];
        if n.is_empty() {
            continue;
        }
        let w = amount * (1.0 - mask.get(i).copied().unwrap_or(0.0));
        if w <= 0.0 {
            continue;
        }
        let avg = scale(n.iter().fold([0.0; 3], |a, &j| add(a, before[j as usize])), 1.0 / n.len() as f32);
        pts[i] = lerp3(before[i], avg, w);
        out.push(i as u32);
    }
    m.mark_dirty(&out);
    out.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cubify_formats::bmdedit::{EditModel, EditShape, EditVertex, Skin};

    fn grid(n: usize) -> Mesh {
        let mut s = EditShape { matrix_type: 0, has_normal: true, has_c0: false, has_c1: false, has_uv: [false; 8], verts: vec![], tris: vec![] };
        let h = n as f32 / 2.0;
        for j in 0..=n {
            for i in 0..=n {
                s.verts.push(EditVertex { pos: [i as f32 - h, 0.0, j as f32 - h], nrm: [0.0, 1.0, 0.0], c0: [1.0; 4], c1: [1.0; 4], uv: [[0.0; 2]; 8], skin: Skin::Rigid(0) });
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
        let mut m = Mesh::from_edit(&EditModel { shapes: vec![s] });
        let up = point_normals(&m)[0];
        if up[1] < 0.0 {
            m.winding = -m.winding;
        }
        m
    }

    fn at(m: &Mesh, x: f32, z: f32) -> V3 {
        *m.points.iter().find(|p| (p[0] - x).abs() < 1e-4 && (p[2] - z).abs() < 1e-4).unwrap()
    }

    const DOWN: V3 = [0.0, -1.0, 0.0];

    fn run(m: &mut Mesh, s: &Settings, c: V3, drag: V3) {
        let mut st = Stroke::begin(m);
        let mut mask = vec![];
        dab(m, &mut st, &mut mask, s, c, DOWN, drag);
    }

    #[test]
    fn draw_raises_and_ctrl_digs() {
        let mut m = grid(10);
        let s = Settings { radius: 3.0, strength: 1.0, ..Default::default() };
        run(&mut m, &s, [0.0, 0.0, 0.0], [0.0; 3]);
        assert!(at(&m, 0.0, 0.0)[1] > 0.1);
        assert_eq!(at(&m, 5.0, 5.0)[1], 0.0, "outside the ball nothing moves");
        let mut m = grid(10);
        run(&mut m, &Settings { invert: true, ..s }, [0.0; 3], [0.0; 3]);
        assert!(at(&m, 0.0, 0.0)[1] < -0.1);
    }

    #[test]
    fn symmetry_and_mask() {
        let mut m = grid(10);
        let s = Settings { radius: 1.5, strength: 1.0, symmetry_x: true, ..Default::default() };
        run(&mut m, &s, [3.0, 0.0, 0.0], [0.0; 3]);
        assert!(at(&m, 3.0, 0.0)[1] > 0.0);
        assert!((at(&m, -3.0, 0.0)[1] - at(&m, 3.0, 0.0)[1]).abs() < 1e-5, "mirrored the same");
        let mut m = grid(10);
        let mut st = Stroke::begin(&m);
        let i = m.points.iter().position(|p| p[0].abs() < 1e-4 && p[2].abs() < 1e-4).unwrap();
        let mut mask = vec![0.0; m.points.len()];
        mask[i] = 1.0;
        dab(&mut m, &mut st, &mut mask, &Settings { radius: 3.0, strength: 1.0, ..Default::default() }, [0.0; 3], DOWN, [0.0; 3]);
        assert_eq!(m.points[i][1], 0.0);
        let mut st = Stroke::begin(&m);
        let mut mask2 = vec![];
        dab(&mut m, &mut st, &mut mask2, &Settings { brush: Brush::Mask, radius: 2.0, strength: 1.0, ..Default::default() }, [0.0; 3], DOWN, [0.0; 3]);
        assert!(mask2[i] > 0.9);
    }

    #[test]
    fn smooth_and_flatten_even_a_bump() {
        let mut m = grid(10);
        run(&mut m, &Settings { radius: 2.0, strength: 1.0, hardness: 0.9, ..Default::default() }, [0.0; 3], [0.0; 3]);
        let bump = at(&m, 0.0, 0.0)[1];
        let mut sm = m.clone();
        for _ in 0..5 {
            run(&mut sm, &Settings { brush: Brush::Smooth, radius: 3.0, strength: 1.0, ..Default::default() }, [0.0; 3], [0.0; 3]);
        }
        assert!(at(&sm, 0.0, 0.0)[1] < bump);
        let mut fl = m.clone();
        run(&mut fl, &Settings { brush: Brush::Flatten, radius: 3.0, strength: 1.0, hardness: 1.0, ..Default::default() }, [0.0, bump, 0.0], [0.0; 3]);
        let spread: f32 = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)].iter().map(|&(x, z)| at(&fl, x, z)[1]).fold(f32::MIN, f32::max) - [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)].iter().map(|&(x, z)| at(&fl, x, z)[1]).fold(f32::MAX, f32::min);
        assert!(spread < 1e-4, "flattened to one level ({spread})");
    }

    #[test]
    fn grab_moves_what_it_caught() {
        let mut m = grid(10);
        let s = Settings { brush: Brush::Grab, radius: 2.0, strength: 1.0, hardness: 1.0, ..Default::default() };
        let mut st = Stroke::begin(&m);
        let mut mask = vec![];
        dab(&mut m, &mut st, &mut mask, &s, [0.0; 3], DOWN, [0.0, 1.0, 0.0]);
        dab(&mut m, &mut st, &mut mask, &s, [0.0, 1.0, 0.0], DOWN, [0.0, 1.0, 0.0]);
        assert!((at(&m, 0.0, 0.0)[1] - 2.0).abs() < 1e-4);
        assert_eq!(at(&m, 4.0, 4.0)[1], 0.0);
    }

    #[test]
    fn layer_stops_at_its_height() {
        let mut m = grid(10);
        let s = Settings { brush: Brush::Layer, radius: 3.0, strength: 1.0, hardness: 1.0, layer_height: 0.2, ..Default::default() };
        let mut st = Stroke::begin(&m);
        let mut mask = vec![];
        for _ in 0..30 {
            dab(&mut m, &mut st, &mut mask, &s, [0.0; 3], DOWN, [0.0; 3]);
        }
        assert!((at(&m, 0.0, 0.0)[1] - 0.6).abs() < 1e-3, "{}", at(&m, 0.0, 0.0)[1]);
    }

    #[test]
    fn back_faces_are_left_alone() {
        let mut m = grid(4);
        let s = Settings { radius: 3.0, strength: 1.0, ..Default::default() };
        let mut st = Stroke::begin(&m);
        let mut mask = vec![];
        assert_eq!(dab(&mut m, &mut st, &mut mask, &s, [0.0; 3], [0.0, 1.0, 0.0], [0.0; 3]), 0);
    }

    #[test]
    fn every_brush_runs_on_real_models() {
        use cubify_formats::{bmd, bmdedit};
        let Ok(list) = std::env::var("CUBIFY_TEST_BMDS") else { return };
        for path in list.split(',') {
            let d = cubify_formats::yaz0::decompress_if_needed(&std::fs::read(path).unwrap()).unwrap();
            let b = bmd::read(&d, path).unwrap();
            let e = bmdedit::EditModel::from_bmd(&b).unwrap();
            let base = Mesh::from_edit(&e);
            let normals = point_normals(&base);
            for brush in Brush::ALL {
                let mut m = base.clone();
                let i = m.points.len() / 3;
                let c = m.points[i];
                let view = scale(normals[i], -1.0);
                let (lo, hi) = m.points.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| (std::array::from_fn(|k| lo[k].min(p[k])), std::array::from_fn(|k| hi[k].max(p[k]))));
                let size = len(sub(hi, lo));
                let s = Settings { brush, radius: size * 0.1, strength: 0.7, symmetry_x: true, ..Default::default() };
                let mut st = Stroke::begin(&m);
                let mut mask = vec![];
                for k in 0..5 {
                    dab(&mut m, &mut st, &mut mask, &s, add(c, scale(view, -0.01 * k as f32)), view, scale(normals[i], size * 0.01));
                }
                assert!(m.points.iter().all(|p| p.iter().all(|x| x.is_finite())), "{path} {}: NaN", brush.name());
                let out = bmdedit::write(&d, &b, &m.to_edit(&e)).unwrap_or_else(|er| panic!("{path} {}: {er}", brush.name()));
                bmd::read(&out, path).unwrap();
            }
        }
    }
}
