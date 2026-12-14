//! Collision editing: select collision triangles (box, radius, clicks, surface type, facing, numbers), delete them,
//! lay new floor (flat, or following the drawn ground), set the surface type, and check where Link can stand.
//! Changes are saved with the archive (`save`), and every file is checked against the game's limit first.

use std::collections::HashMap;

use cubify_formats::kcl::{self, Kcl, Plc, V3};
use cubify_formats::scenery::{self as sc, Ground};
use cubify_formats::yaz0;
use serde_json::{json, Value};

use crate::App;

type Res = Result<Value, String>;

pub const COMMANDS: [&str; 7] = ["col_files", "col_select", "col_delete", "col_floor", "col_type", "col_stand", "col_wall"];

pub struct ColFile {
    /// "R02_00.arc:dzb/room.kcl" style name, as Cubify shows it.
    pub name: String,
    pub archive: String,
    pub path: String,
    pub kcl: Kcl,
    pub plc_path: Option<String>,
    pub plc: Plc,
    pub sel: Vec<bool>,
    pub dirty: bool,
    pub plc_dirty: bool,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    Click,
    Area,
}

#[derive(Default)]
pub struct ColEdit {
    pub files: Vec<ColFile>,
    pub mode: Mode,
    pub corners: Vec<V3>,
    pub file: usize,
    pub attr: u16,
    pub floor_y: f32,
    pub follow: bool,
    pub cell: f32,
    pub msg: String,
    pub pending: Option<Value>,
}

fn num(b: &Value, k: &str) -> Option<f32> {
    b.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))).map(|v| v as f32)
}

fn v3(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
}

fn list2(v: Option<&Value>) -> Vec<[f32; 2]> {
    v.and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|p| p.as_array()).filter_map(|p| Some([p.first()?.as_f64()? as f32, p.get(1)?.as_f64()? as f32])).collect())
        .unwrap_or_default()
}

fn r1(x: f32) -> f64 {
    (x as f64 * 10.0).round() / 10.0
}

/// Reads every .kcl (with the .plc next to it) from the opened archives that isn't loaded yet.
pub fn load(app: &mut App) {
    let mut files = Vec::new();
    for (an, arc) in &app.archives {
        for f in &arc.files {
            let low = f.path.to_ascii_lowercase();
            if !low.ends_with(".kcl") || app.coledit.files.iter().any(|c| c.name == format!("{an}:{}", f.path)) {
                continue;
            }
            let Ok(d) = yaz0::decompress_if_needed(&f.data) else { continue };
            let Ok(k) = kcl::read(&d) else { continue };
            let stem = &f.path[..f.path.len() - 4];
            let dir = f.path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
            let plc_file = arc
                .files
                .iter()
                .find(|g| g.path.eq_ignore_ascii_case(&format!("{stem}.plc")))
                .or_else(|| arc.files.iter().find(|g| g.path.to_ascii_lowercase().ends_with(".plc") && g.path.rsplit_once('/').map(|(d, _)| d).unwrap_or("") == dir))
                .or_else(|| arc.files.iter().find(|g| g.path.to_ascii_lowercase().ends_with(".plc")));
            let plc = plc_file.and_then(|g| yaz0::decompress_if_needed(&g.data).ok()).and_then(|d| kcl::read_plc(&d).ok());
            let n = k.prisms.len();
            files.push(ColFile {
                name: format!("{an}:{}", f.path),
                archive: an.clone(),
                path: f.path.clone(),
                kcl: k,
                plc_path: plc_file.map(|g| g.path.clone()),
                plc: plc.unwrap_or(Plc { magic: *b"SPLC", entries: vec![[0; 5]] }),
                sel: vec![false; n],
                dirty: false,
                plc_dirty: false,
            });
        }
    }
    app.coledit.files.extend(files);
}

/// Saved bytes for the edited collision files of one archive (path in the archive -> bytes).
pub fn changed_files(app: &App, archive: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::new();
    for f in app.coledit.files.iter().filter(|f| f.archive == archive) {
        if f.dirty {
            out.push((f.path.clone(), f.kcl.write().map_err(|e| format!("{}: {e}", f.name))?));
        }
        if f.plc_dirty {
            if let Some(p) = &f.plc_path {
                out.push((p.clone(), f.plc.write()));
            }
        }
    }
    Ok(out)
}

/// Redraws the collision overlay: edited files from their current data, selected triangles in yellow.
pub fn refresh_overlay(app: &mut App) {
    let (show, alpha) = (app.env.collision.show, app.env.collision.alpha);
    let mut st = crate::colview::ColState { show, alpha, ..Default::default() };
    for c in &app.cols {
        if let Some(f) = app.coledit.files.iter().find(|f| f.name == c.name) {
            st.add_kcl(&f.kcl, &f.sel);
        } else {
            st.add(c);
        }
    }
    st.version = app.env.collision.version + 1;
    app.env.collision = st;
}

fn file_index(app: &App, b: &Value) -> Result<usize, String> {
    let ce = &app.coledit;
    if ce.files.is_empty() {
        return Err("no collision (.kcl) in the opened archives".into());
    }
    match b.get("file").and_then(|v| v.as_str()) {
        Some(w) => {
            let lw = w.to_ascii_lowercase();
            ce.files.iter().position(|f| f.name == w || f.name.to_ascii_lowercase().contains(&lw)).ok_or_else(|| format!("no collision file matching \"{w}\" (have: {})", ce.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", ")))
        }
        None => Ok(ce.file.min(ce.files.len() - 1)),
    }
}

/// Which files a command works on: the one named, or every file.
fn targets(app: &App, b: &Value) -> Result<Vec<usize>, String> {
    if b.get("file").is_some() {
        Ok(vec![file_index(app, b)?])
    } else {
        Ok((0..app.coledit.files.len()).collect())
    }
}

fn centroid(t: &[V3; 3]) -> V3 {
    [(t[0][0] + t[1][0] + t[2][0]) / 3.0, (t[0][1] + t[1][1] + t[2][1]) / 3.0, (t[0][2] + t[1][2] + t[2][2]) / 3.0]
}

fn sel_summary(app: &App) -> Value {
    let mut per = Vec::new();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut total = 0;
    let mut types: HashMap<u16, usize> = HashMap::new();
    for f in &app.coledit.files {
        let n = f.sel.iter().filter(|&&s| s).count();
        if n == 0 {
            continue;
        }
        total += n;
        per.push(json!({ "file": f.name, "selected": n }));
        for (i, s) in f.sel.iter().enumerate() {
            if !s {
                continue;
            }
            *types.entry(f.kcl.prisms[i].attr).or_default() += 1;
            if let Some(t) = f.kcl.tri(i) {
                for p in t {
                    for a in 0..3 {
                        lo[a] = lo[a].min(p[a]);
                        hi[a] = hi[a].max(p[a]);
                    }
                }
            }
        }
    }
    let mut tv: Vec<(u16, usize)> = types.into_iter().collect();
    tv.sort();
    json!({
        "selected": total, "files": per,
        "bounds": if total > 0 { json!([lo.map(r1), hi.map(r1)]) } else { Value::Null },
        "surface_types": tv.iter().map(|(a, n)| json!({ "type": a, "count": n })).collect::<Vec<_>>(),
    })
}

fn facing_ok(n: Option<V3>, facing: Option<&str>) -> bool {
    let Some(f) = facing else { return true };
    let Some(n) = n else { return false };
    match f {
        "up" | "floor" => n[1] > 0.7,
        "down" | "ceiling" => n[1] < -0.7,
        "wall" | "side" => n[1].abs() <= 0.7,
        _ => true,
    }
}

fn ray_tri(o: V3, d: V3, t: &[V3; 3]) -> Option<f32> {
    let e1 = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
    let e2 = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
    let p = [d[1] * e2[2] - d[2] * e2[1], d[2] * e2[0] - d[0] * e2[2], d[0] * e2[1] - d[1] * e2[0]];
    let det = e1[0] * p[0] + e1[1] * p[1] + e1[2] * p[2];
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let s = [o[0] - t[0][0], o[1] - t[0][1], o[2] - t[0][2]];
    let u = (s[0] * p[0] + s[1] * p[1] + s[2] * p[2]) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = [s[1] * e1[2] - s[2] * e1[1], s[2] * e1[0] - s[0] * e1[2], s[0] * e1[1] - s[1] * e1[0]];
    let v = (d[0] * q[0] + d[1] * q[1] + d[2] * q[2]) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let tt = (e2[0] * q[0] + e2[1] * q[1] + e2[2] * q[2]) * inv;
    (tt > 0.0).then_some(tt)
}

/// The collision triangle under a ray: (file, prism, distance).
pub fn pick_ray(app: &App, o: V3, d: V3) -> Option<(usize, usize, f32)> {
    let mut best: Option<(usize, usize, f32)> = None;
    for (fi, f) in app.coledit.files.iter().enumerate() {
        for i in 0..f.kcl.prisms.len() {
            if let Some(t) = f.kcl.tri(i) {
                if let Some(dist) = ray_tri(o, d, &t) {
                    if best.is_none_or(|b| dist < b.2) {
                        best = Some((fi, i, dist));
                    }
                }
            }
        }
    }
    best
}

fn select(app: &mut App, b: &Value) -> Res {
    load(app);
    let mode = b.get("mode").and_then(|v| v.as_str()).unwrap_or("replace");
    let (add, remove) = match mode {
        "add" => (true, false),
        "remove" => (false, true),
        "replace" => (false, false),
        m => return Err(format!("mode \"{m}\": use replace, add or remove")),
    };
    let files = targets(app, b)?;
    let touch = b.get("touch").and_then(|v| v.as_str()).unwrap_or("centre");
    let facing = b.get("facing").and_then(|v| v.as_str());
    let types: Option<Vec<u16>> = b.get("type").map(|v| match v {
        Value::Array(a) => a.iter().filter_map(|x| x.as_u64()).map(|x| x as u16).collect(),
        v => v.as_u64().map(|x| vec![x as u16]).unwrap_or_default(),
    });
    let bx: Option<(V3, V3)> = b.get("box").and_then(|v| v.as_array()).and_then(|a| {
        let (p, q) = (v3(a.first())?, v3(a.get(1))?);
        Some(([p[0].min(q[0]), p[1].min(q[1]), p[2].min(q[2])], [p[0].max(q[0]), p[1].max(q[1]), p[2].max(q[2])]))
    });
    let sphere: Option<(V3, f32)> = b.get("sphere").and_then(|s| Some((v3(s.get("at"))?, num(s, "r")?)));
    let area = list2(b.get("area"));
    let ylim = b.get("y").and_then(|v| v.as_array()).and_then(|a| Some((a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32)));
    let list: Option<Vec<usize>> = b.get("triangles").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).collect());
    let mut picked: Option<(usize, usize)> = None;
    if let Some(p) = b.get("pixel") {
        let (x, y) = (num(p, "x").ok_or("pixel needs x and y")?, num(p, "y").ok_or("pixel needs x and y")?);
        let [w, h] = app.last_snapshot.unwrap_or([1024, 768]);
        let (o, d) = app.camera.ray(x, y, w as f32, h as f32);
        picked = pick_ray(app, o, d).map(|(f, i, _)| (f, i));
        if picked.is_none() {
            return Err("no collision under that pixel".into());
        }
    }
    if let Some(at) = v3(b.get("at")) {
        // the triangle right under (or over) the point
        let o = [at[0], at[1] + 5000.0, at[2]];
        picked = pick_ray(app, o, [0.0, -1.0, 0.0]).map(|(f, i, _)| (f, i));
        if picked.is_none() {
            return Err("no collision above or below that point".into());
        }
    }
    let all = b.get("all").and_then(|v| v.as_bool()) == Some(true);
    let none = b.get("none").and_then(|v| v.as_bool()) == Some(true);
    let any_filter = bx.is_some() || sphere.is_some() || !area.is_empty() || list.is_some() || types.is_some() || facing.is_some() || all;
    if !any_filter && picked.is_none() && !none {
        return Err("say what to select: box, sphere, area (+ y), at, pixel, triangles, type, facing, all or none".into());
    }
    for fi in files {
        let f = &mut app.coledit.files[fi];
        if !add && !remove {
            f.sel.iter_mut().for_each(|s| *s = false);
        }
        if none {
            continue;
        }
        for i in 0..f.kcl.prisms.len() {
            let hit = if let Some((pf, pi)) = picked {
                pf == fi && pi == i
            } else {
                let Some(t) = f.kcl.tri(i) else { continue };
                let c = centroid(&t);
                let pts: Vec<V3> = match touch {
                    "all" => t.to_vec(),
                    "any" => t.to_vec(),
                    _ => vec![c],
                };
                let test = |p: &V3| -> bool {
                    bx.is_none_or(|(lo, hi)| (0..3).all(|a| p[a] >= lo[a] && p[a] <= hi[a]))
                        && sphere.is_none_or(|(at, r)| ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2) + (p[2] - at[2]).powi(2)).sqrt() <= r)
                        && (area.len() < 3 || sc::in_polygon(&area, p[0], p[2]))
                        && ylim.is_none_or(|(a, b2)| p[1] >= a.min(b2) && p[1] <= a.max(b2))
                };
                let inside = if touch == "any" { pts.iter().any(test) } else { pts.iter().all(test) };
                inside
                    && list.as_ref().is_none_or(|l| l.contains(&i))
                    && types.as_ref().is_none_or(|ts| ts.contains(&f.kcl.prisms[i].attr))
                    && facing_ok(f.kcl.normal(i), facing)
            };
            if hit {
                f.sel[i] = !remove;
            }
        }
    }
    refresh_overlay(app);
    Ok(sel_summary(app))
}

fn delete(app: &mut App) -> Res {
    load(app);
    let mut gone = 0;
    for f in &mut app.coledit.files {
        let idx: Vec<usize> = f.sel.iter().enumerate().filter(|(_, s)| **s).map(|(i, _)| i).collect();
        if idx.is_empty() {
            continue;
        }
        gone += f.kcl.remove(&idx);
        f.sel = vec![false; f.kcl.prisms.len()];
        f.dirty = true;
    }
    refresh_overlay(app);
    Ok(json!({ "deleted": gone, "files": counts(app) }))
}

fn counts(app: &App) -> Value {
    json!(app.coledit.files.iter().map(|f| json!({ "file": f.name, "triangles": f.kcl.prisms.len(), "limit": kcl::MAX_PRISMS - 1, "changed": f.dirty })).collect::<Vec<_>>())
}

fn set_type(app: &mut App, b: &Value) -> Res {
    load(app);
    let t = b.get("type").and_then(|v| v.as_u64()).ok_or("col_type needs \"type\" (a surface type number from col_files)")? as u16;
    let mut n = 0;
    for f in &mut app.coledit.files {
        if (t as usize) >= f.plc.entries.len() && f.sel.iter().any(|&s| s) {
            return Err(format!("{} has surface types 0..{}", f.name, f.plc.entries.len().saturating_sub(1)));
        }
        for (i, s) in f.sel.iter().enumerate() {
            if *s {
                f.kcl.prisms[i].attr = t;
                n += 1;
                f.dirty = true;
            }
        }
    }
    Ok(json!({ "changed": n, "type": t }))
}

fn shown_ground(app: &App, only: Option<&[String]>) -> Result<Ground, String> {
    let v = app.view.as_ref().ok_or("nothing is open")?;
    let mut tris = Vec::new();
    for m in &v.models {
        if m.sky || !m.visible {
            continue;
        }
        if let Some(list) = only {
            let low = m.name.to_ascii_lowercase();
            if !list.iter().any(|x| m.name == *x || low.ends_with(&x.to_ascii_lowercase())) {
                continue;
            }
        }
        let t = sc::triangles(&m.bmd).map_err(|e| e.to_string())?;
        for x in &t {
            if m.bmd.materials.get(x.material).is_some_and(sc::is_cutout) {
                continue;
            }
            let p = x.p;
            let e1 = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let e2 = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
            let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if l > 1e-6 && (n[1] / l).abs() > 0.05 {
                tris.push(p);
            }
        }
    }
    Ok(Ground::new(tris, 200.0))
}

/// Ear clipping of a simple polygon (x, z), either winding.
fn triangulate(poly: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let n = poly.len();
    if n < 3 {
        return vec![];
    }
    let area: f32 = (0..n).map(|i| {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        a[0] * b[1] - b[0] * a[1]
    }).sum();
    let ccw = area > 0.0;
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::new();
    let cross = |o: [f32; 2], a: [f32; 2], b: [f32; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut guard = 0;
    while idx.len() > 3 && guard < 10_000 {
        guard += 1;
        let m = idx.len();
        let mut cut = false;
        for k in 0..m {
            let (i0, i1, i2) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let c = cross(poly[i0], poly[i1], poly[i2]);
            if (c > 0.0) != ccw || c.abs() < 1e-9 {
                continue;
            }
            let inside = idx.iter().any(|&j| {
                if j == i0 || j == i1 || j == i2 {
                    return false;
                }
                let p = poly[j];
                let (d1, d2, d3) = (cross(poly[i0], poly[i1], p), cross(poly[i1], poly[i2], p), cross(poly[i2], poly[i0], p));
                if ccw { d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0 } else { d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0 }
            });
            if inside {
                continue;
            }
            out.push([i0, i1, i2]);
            idx.remove(k);
            cut = true;
            break;
        }
        if !cut {
            break;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

fn area_of(b: &Value, ce: &ColEdit) -> Result<Vec<[f32; 2]>, String> {
    let mut area = list2(b.get("area"));
    if area.is_empty() {
        {
            let p = list2(b.get("box"));
            if p.len() == 2 {
                let (x0, x1) = (p[0][0].min(p[1][0]), p[0][0].max(p[1][0]));
                let (z0, z1) = (p[0][1].min(p[1][1]), p[0][1].max(p[1][1]));
                area = vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]];
            }
        }
    }
    if area.is_empty() && ce.corners.len() >= 3 {
        area = ce.corners.iter().map(|c| [c[0], c[2]]).collect();
    }
    if area.len() < 3 {
        return Err("give an area: \"area\" [[x,z]..] (3+ corners) or \"box\" [[x,z],[x,z]]".into());
    }
    Ok(area)
}

/// Adds a face so its front faces up (y) / outward: winding fixed by the wanted normal.
fn push_tri(k: &mut Kcl, a: V3, b: V3, c: V3, attr: u16, want_up: bool) -> bool {
    let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let ny = e1[2] * e2[0] - e1[0] * e2[2];
    if (ny > 0.0) == want_up {
        k.add_tri(a, b, c, attr)
    } else {
        k.add_tri(a, c, b, attr)
    }
}

fn floor(app: &mut App, b: &Value) -> Res {
    load(app);
    let fi = file_index(app, b)?;
    let area = area_of(b, &app.coledit)?;
    let attr = b.get("type").and_then(|v| v.as_u64()).map(|v| v as u16).unwrap_or(app.coledit.attr);
    if (attr as usize) >= app.coledit.files[fi].plc.entries.len() {
        return Err(format!("surface type {attr} isn't in {} (0..{})", app.coledit.files[fi].name, app.coledit.files[fi].plc.entries.len().saturating_sub(1)));
    }
    let follow = b.get("follow").map(|v| !matches!(v, Value::Bool(false) | Value::Null)).unwrap_or(false);
    let before = app.coledit.files[fi].kcl.prisms.len();
    let mut added = 0usize;
    let mut skipped = 0usize;
    if follow {
        let only: Option<Vec<String>> = match b.get("follow") {
            Some(Value::String(s)) => Some(vec![s.clone()]),
            Some(Value::Array(a)) => Some(a.iter().filter_map(|x| x.as_str().map(String::from)).collect()),
            _ => None,
        };
        let g = shown_ground(app, only.as_deref())?;
        let cell = num(b, "cell").unwrap_or(200.0).max(10.0);
        let lift = num(b, "lift").unwrap_or(0.0);
        let (mut x0, mut x1, mut z0, mut z1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in &area {
            x0 = x0.min(p[0]);
            x1 = x1.max(p[0]);
            z0 = z0.min(p[1]);
            z1 = z1.max(p[1]);
        }
        let h = |x: f32, z: f32| g.top(x, z).map(|y| y + lift);
        let k = &mut app.coledit.files[fi].kcl;
        let mut x = x0;
        while x < x1 {
            let xb = (x + cell).min(x1);
            let mut z = z0;
            while z < z1 {
                let zb = (z + cell).min(z1);
                if sc::in_polygon(&area, (x + xb) / 2.0, (z + zb) / 2.0) {
                    match (h(x, z), h(xb, z), h(xb, zb), h(x, zb)) {
                        (Some(a), Some(bb), Some(c), Some(d)) => {
                            added += push_tri(k, [x, a, z], [xb, bb, z], [xb, c, zb], attr, true) as usize;
                            added += push_tri(k, [x, a, z], [xb, c, zb], [x, d, zb], attr, true) as usize;
                        }
                        _ => skipped += 1,
                    }
                }
                z = zb;
            }
            x = xb;
        }
    } else {
        let y = num(b, "y").ok_or("col_floor needs \"y\" (the floor's height) or \"follow\": true to follow the drawn ground")?;
        let k = &mut app.coledit.files[fi].kcl;
        for t in triangulate(&area) {
            let p = t.map(|i| [area[i][0], y, area[i][1]]);
            added += push_tri(k, p[0], p[1], p[2], attr, true) as usize;
        }
    }
    let f = &mut app.coledit.files[fi];
    let new: Vec<usize> = (before..f.kcl.prisms.len()).collect();
    f.sel = vec![false; f.kcl.prisms.len()];
    for i in new {
        f.sel[i] = true;
    }
    f.dirty = true;
    let name = f.name.clone();
    let total = f.kcl.prisms.len();
    app.coledit.corners.clear();
    app.env.extras.trace.clear();
    refresh_overlay(app);
    Ok(json!({ "file": name, "added": added, "cells_without_ground": skipped, "triangles": total, "limit": kcl::MAX_PRISMS - 1, "type": attr, "note": "the new floor is selected" }))
}

/// Upright walls along a path: each stretch a quad from `bottom` to `top` (absolute heights, or relative to the
/// drawn ground with "follow").
fn wall(app: &mut App, b: &Value) -> Res {
    load(app);
    let fi = file_index(app, b)?;
    let path = list2(b.get("path"));
    if path.len() < 2 {
        return Err("col_wall needs \"path\" [[x,z]..] (2+ points)".into());
    }
    let attr = b.get("type").and_then(|v| v.as_u64()).map(|v| v as u16).unwrap_or(app.coledit.attr);
    let (bot, top) = (num(b, "bottom").ok_or("col_wall needs \"bottom\" and \"top\" heights")?, num(b, "top").ok_or("col_wall needs \"bottom\" and \"top\" heights")?);
    let closed = b.get("closed").and_then(|v| v.as_bool()).unwrap_or(false);
    let outside: Option<[f32; 2]> = b.get("face_away_from").and_then(|v| v.as_array()).and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32]));
    let k = &mut app.coledit.files[fi].kcl;
    let before = k.prisms.len();
    let n = if closed { path.len() } else { path.len() - 1 };
    for s in 0..n {
        let (p, q) = (path[s], path[(s + 1) % path.len()]);
        let a = [p[0], bot, p[1]];
        let bq = [q[0], bot, q[1]];
        let c = [q[0], top, q[1]];
        let d = [p[0], top, p[1]];
        // face normal of (a, b, c)
        let e1 = [bq[0] - a[0], 0.0, bq[2] - a[2]];
        let nrm = [-(e1[2]) * (top - bot), 0.0, e1[0] * (top - bot)];
        let flip = match outside {
            Some(o) => {
                let m = [(p[0] + q[0]) / 2.0 - o[0], (p[1] + q[1]) / 2.0 - o[1]];
                nrm[0] * m[0] + nrm[2] * m[1] < 0.0
            }
            None => false,
        };
        if flip {
            k.add_tri(a, c, bq, attr);
            k.add_tri(a, d, c, attr);
        } else {
            k.add_tri(a, bq, c, attr);
            k.add_tri(a, c, d, attr);
        }
    }
    let f = &mut app.coledit.files[fi];
    let added = f.kcl.prisms.len() - before;
    f.sel = vec![false; f.kcl.prisms.len()];
    for i in before..f.kcl.prisms.len() {
        f.sel[i] = true;
    }
    f.dirty = true;
    let name = f.name.clone();
    refresh_overlay(app);
    Ok(json!({ "file": name, "added": added }))
}

/// "Can Link stand here?" for given points, plus every player start/exit point (PLYR) of the stage.
fn stand(app: &mut App, b: &Value) -> Res {
    load(app);
    let mut pts: Vec<(String, V3)> = b
        .get("points")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().enumerate().filter_map(|(i, p)| v3(Some(p)).map(|v| (format!("point {}", i + 1), v))).collect())
        .unwrap_or_default();
    if b.get("spawns").and_then(|v| v.as_bool()) != Some(false) {
        for p in &app.env.place {
            if p.tag.starts_with("PLYR") {
                pts.push((format!("start/exit point {} ({} #{})", p.params & 0xFF, p.tag, p.i), p.pos));
            }
        }
    }
    if pts.is_empty() {
        return Err("no points: give \"points\" [[x,y,z]..] (the stage has no player start points open)".into());
    }
    let built: Vec<(String, Vec<u8>, &Plc)> = app.coledit.files.iter().filter_map(|f| f.kcl.write().ok().map(|d| (f.name.clone(), d, &f.plc))).collect();
    let mut out = Vec::new();
    let mut bad = 0;
    for (label, p) in &pts {
        let mut best: Option<(f32, String, u16, usize)> = None;
        for (name, d, plc) in &built {
            if let Some((h, i, at)) = kcl::ground(d, plc, p[0], p[1] + 100.0, p[2]) {
                if best.as_ref().is_none_or(|bb| h > bb.0) {
                    best = Some((h, name.clone(), at, i));
                }
            }
        }
        let ok = best.as_ref().is_some_and(|bb| (bb.0 - p[1]).abs() < 60.0);
        if !ok {
            bad += 1;
        }
        out.push(match best {
            Some((h, f, at, i)) => json!({ "where": label, "at": p.map(r1), "ground": r1(h), "gap": r1(p[1] - h), "file": f, "triangle": i, "type": at, "ok": ok }),
            None => json!({ "where": label, "at": p.map(r1), "ground": Value::Null, "ok": false, "note": "no ground under it: Link can't land here" }),
        });
    }
    Ok(json!({ "checked": out.len(), "problems": bad, "points": out }))
}

fn files(app: &mut App) -> Res {
    load(app);
    Ok(json!(app
        .coledit
        .files
        .iter()
        .map(|f| json!({
            "file": f.name, "triangles": f.kcl.prisms.len(), "limit": kcl::MAX_PRISMS - 1, "changed": f.dirty || f.plc_dirty,
            "surface_types": (0..f.plc.entries.len()).map(|a| f.plc.describe(a as u16)).collect::<Vec<_>>(),
        }))
        .collect::<Vec<_>>()))
}

pub fn run(app: &mut App, cmd: &str, b: &Value) -> Res {
    match cmd {
        "col_files" => files(app),
        "col_select" => select(app, b),
        "col_delete" => delete(app),
        "col_floor" => floor(app, b),
        "col_wall" => wall(app, b),
        "col_type" => set_type(app, b),
        "col_stand" => stand(app, b),
        _ => Err(format!("unknown collision command {cmd}")),
    }
}

/// A click in the view while a Collision tool is on. Returns true when the click was used.
pub fn click(app: &mut App, x: f32, y: f32, w: f32, h: f32, shift: bool, ctrl: bool) -> bool {
    match app.coledit.mode {
        Mode::Off => false,
        Mode::Click => {
            let (o, d) = app.camera.ray(x, y, w, h);
            let mode = if ctrl { "remove" } else if shift { "add" } else { "replace" };
            match pick_ray(app, o, d) {
                Some((f, i, _)) => {
                    let name = app.coledit.files[f].name.clone();
                    app.coledit.pending = Some(json!({ "cmd": "col_select", "file": name, "triangles": [i], "mode": mode }));
                }
                None => app.coledit.msg = "No collision there".into(),
            }
            true
        }
        Mode::Area => {
            let (o, d) = app.camera.ray(x, y, w, h);
            let hit = app.view.as_ref().and_then(|v| v.pick(o, d)).map(|(_, _, _, dist)| dist).or_else(|| pick_ray(app, o, d).map(|p| p.2));
            match hit {
                Some(dist) => {
                    let at = [o[0] + d[0] * dist, o[1] + d[1] * dist, o[2] + d[2] * dist];
                    app.coledit.corners.push(at);
                    app.env.extras.trace = app.coledit.corners.clone();
                    app.coledit.msg = format!("{} corner(s)", app.coledit.corners.len());
                }
                None => app.coledit.msg = "Click on the ground".into(),
            }
            true
        }
    }
}

pub fn run_pending(app: &mut App) {
    let Some(v) = app.coledit.pending.take() else { return };
    let cmd = v.get("cmd").and_then(|c| c.as_str()).unwrap_or("").to_string();
    app.coledit.msg = match run(app, &cmd, &v) {
        Ok(r) => match cmd.as_str() {
            "col_select" => format!("{} selected", r["selected"]),
            "col_delete" => format!("Deleted {}", r["deleted"]),
            "col_floor" => format!("Added {} floor triangles ({} cells had no ground)", r["added"], r["cells_without_ground"]),
            "col_type" => format!("Set {} to type {}", r["changed"], r["type"]),
            "col_stand" => format!("Checked {} points: {} problem(s)", r["checked"], r["problems"]),
            _ => "Done".into(),
        },
        Err(e) => e,
    };
}

pub fn panel(app: &mut App, ui: &mut eframe::egui::Ui) {
    use eframe::egui;
    let th = app.themes.theme().clone();
    if !app.archives.iter().any(|(_, a)| a.files.iter().any(|f| f.path.to_ascii_lowercase().ends_with(".kcl"))) {
        return;
    }
    crate::theme::section(ui, &th, "Collision editing", "Select, delete and add collision (where Link walks), set surface types, check where Link can stand", false, |ui| {
        load(app);
        let ce = &mut app.coledit;
        if ce.files.is_empty() {
            ui.colored_label(th.text_dim, "No readable collision in the opened archives");
            return;
        }
        let names: Vec<String> = ce.files.iter().map(|f| format!("{}  ({} / {})", f.name, f.kcl.prisms.len(), kcl::MAX_PRISMS - 1)).collect();
        ce.file = ce.file.min(ce.files.len() - 1);
        egui::ComboBox::from_label("file").selected_text(names[ce.file].clone()).show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() {
                ui.selectable_value(&mut ce.file, i, n);
            }
        });
        let types: Vec<String> = (0..ce.files[ce.file].plc.entries.len()).map(|a| ce.files[ce.file].plc.describe(a as u16)).collect();
        ce.attr = ce.attr.min(types.len().saturating_sub(1) as u16);
        egui::ComboBox::from_label("surface type").selected_text(types.get(ce.attr as usize).cloned().unwrap_or_default()).show_ui(ui, |ui| {
            for (i, n) in types.iter().enumerate() {
                ui.selectable_value(&mut ce.attr, i as u16, n);
            }
        });
        let file = ce.files[ce.file].name.clone();
        ui.horizontal(|ui| {
            if crate::theme::button(ui, &th, "Click to select", "Click collision triangles in the view (Shift adds, Ctrl removes)", ce.mode == Mode::Click, true).clicked() {
                ce.mode = if ce.mode == Mode::Click { Mode::Off } else { Mode::Click };
                ce.corners.clear();
            }
            if crate::theme::button(ui, &th, "Draw area", "Click the corners of an area on the ground, then select in it or lay floor", ce.mode == Mode::Area, true).clicked() {
                ce.mode = if ce.mode == Mode::Area { Mode::Off } else { Mode::Area };
                ce.corners.clear();
                app.env.extras.trace.clear();
            }
        });
        let ce = &mut app.coledit;
        let ready = ce.corners.len() >= 3;
        let area: Vec<[f32; 2]> = ce.corners.iter().map(|c| [c[0], c[2]]).collect();
        ui.horizontal(|ui| {
            if crate::theme::button(ui, &th, "Select in area", "Every collision triangle whose middle is inside the drawn area", false, ready).clicked() {
                ce.pending = Some(json!({ "cmd": "col_select", "file": file, "area": area }));
            }
            if crate::theme::button(ui, &th, "Select none", "Clear the selection", false, true).clicked() {
                ce.pending = Some(json!({ "cmd": "col_select", "none": true }));
            }
            if crate::theme::button(ui, &th, "Delete selected", "Remove the selected collision triangles", false, true).clicked() {
                ce.pending = Some(json!({ "cmd": "col_delete" }));
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut ce.follow, "Follow the drawn ground").on_hover_text("The new floor takes the shown models' ground height; off = flat at the height given");
            if !ce.follow {
                ui.label("at height");
                ui.add(egui::DragValue::new(&mut ce.floor_y).speed(1.0));
            } else {
                ui.label("grid");
                if ce.cell <= 0.0 {
                    ce.cell = 200.0;
                }
                ui.add(egui::DragValue::new(&mut ce.cell).speed(5.0).range(10.0..=5000.0));
            }
        });
        ui.horizontal(|ui| {
            if crate::theme::button(ui, &th, "Lay floor in area", "New floor of the chosen surface type over the drawn area", false, ready).clicked() {
                let mut v = json!({ "cmd": "col_floor", "file": file, "area": area, "type": ce.attr });
                if ce.follow {
                    v["follow"] = json!(true);
                    v["cell"] = json!(ce.cell);
                } else {
                    v["y"] = json!(ce.floor_y);
                }
                ce.pending = Some(v);
            }
            if crate::theme::button(ui, &th, "Set type", "Give the selected triangles the chosen surface type", false, true).clicked() {
                ce.pending = Some(json!({ "cmd": "col_type", "type": ce.attr }));
            }
            if crate::theme::button(ui, &th, "Can Link stand?", "Check every start/exit point of the stage (and any you clicked) with the game's own ground check", false, true).clicked() {
                let pts: Vec<V3> = ce.corners.clone();
                ce.pending = Some(json!({ "cmd": "col_stand", "points": pts }));
            }
        });
        match ce.mode {
            Mode::Click => {
                ui.colored_label(th.accent, "Click collision triangles (Shift adds, Ctrl removes)");
            }
            Mode::Area => {
                ui.colored_label(th.accent, "Click the area's corners on the ground");
            }
            Mode::Off => {}
        }
        ui.colored_label(th.text_dim, "Turn on View → Collision to see it. Changes are saved with the archive (Save).");
        if !ce.msg.is_empty() {
            ui.label(&ce.msg);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_triangulates_into_two() {
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert_eq!(triangulate(&sq).len(), 2);
        let l = [[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [10.0, 10.0], [10.0, 20.0], [0.0, 20.0]];
        assert_eq!(triangulate(&l).len(), 4);
    }

    #[test]
    fn flat_floor_faces_up() {
        let mut k = Kcl { positions: vec![], normals: vec![], prisms: vec![], thickness: 1.0 };
        for t in triangulate(&[[0.0, 0.0], [0.0, 10.0], [10.0, 10.0], [10.0, 0.0]]) {
            let p = t.map(|i| [[0.0, 0.0], [0.0, 10.0], [10.0, 10.0], [10.0, 0.0]][i]).map(|q: [f32; 2]| [q[0], 5.0, q[1]]);
            assert!(push_tri(&mut k, p[0], p[1], p[2], 0, true));
        }
        for i in 0..k.prisms.len() {
            assert!(k.normal(i).unwrap()[1] > 0.99);
        }
    }
}
