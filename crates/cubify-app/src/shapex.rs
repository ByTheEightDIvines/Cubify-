//! Exact selection and exact moves in the Shape tab, without the mouse: select by box, radius, polygon area,
//! material, shape, triangle numbers or facing (replace / add / remove), see what is selected, and move, turn,
//! scale or level the selection by numbers. Coordinates are the model's own (for a room, the world's).

use cubify_mesh::mesh::{self, Mesh, Xform, V3};
use serde_json::{json, Value};

use crate::App;

type Res = Result<Value, String>;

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

/// Material name of each shape of the model being edited.
fn shape_materials(app: &App) -> Vec<String> {
    let Some(s) = app.shape.session.as_ref() else { return vec![] };
    let b = &s.bmd;
    (0..s.mesh.shape_count.max(b.shape_material.len()))
        .map(|si| b.shape_material.get(&si).and_then(|&m| b.materials.get(m)).map(|m| m.name.clone()).unwrap_or_default())
        .collect()
}

pub fn summary(app: &App) -> Value {
    let Some(s) = app.shape.session.as_ref() else { return Value::Null };
    let m = &s.mesh;
    let pts = m.selected();
    let faces = m.selected_faces();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for &p in &pts {
        let q = m.points[p as usize];
        for a in 0..3 {
            lo[a] = lo[a].min(q[a]);
            hi[a] = hi[a].max(q[a]);
        }
    }
    let mats = shape_materials(app);
    let mut per: std::collections::BTreeMap<String, usize> = Default::default();
    for &f in &faces {
        let sh = m.tris[f].shape as usize;
        *per.entry(format!("shape {sh} ({})", mats.get(sh).cloned().unwrap_or_default())).or_default() += 1;
    }
    json!({
        "points": pts.len(), "faces": faces.len(),
        "bounds": if pts.is_empty() { Value::Null } else { json!([lo.map(r1), hi.map(r1)]) },
        "centre": if pts.is_empty() { Value::Null } else { json!(m.pivot().map(r1)) },
        "faces_by_shape": per,
    })
}

fn centroid(m: &Mesh, f: usize) -> V3 {
    let p = m.tri_points(&m.tris[f]).map(|i| m.points[i as usize]);
    [(p[0][0] + p[1][0] + p[2][0]) / 3.0, (p[0][1] + p[1][1] + p[2][1]) / 3.0, (p[0][2] + p[1][2] + p[2][2]) / 3.0]
}

/// `shape {select: {...}}`. Picks FACES when a face test is given (material, shape, triangles, facing, or
/// "faces": true with a box/sphere/area: whole faces whose middle is inside), otherwise POINTS inside the region.
pub fn select(app: &mut App, spec: &Value) -> Res {
    let mats = shape_materials(app);
    let s = app.shape.session.as_mut().ok_or("edit a model first")?;
    let mode = spec.get("mode").and_then(|v| v.as_str()).unwrap_or("replace");
    if !matches!(mode, "replace" | "add" | "remove") {
        return Err(format!("mode \"{mode}\": use replace, add or remove"));
    }
    let bx: Option<(V3, V3)> = spec.get("box").and_then(|v| v.as_array()).and_then(|a| {
        let (p, q) = (v3(a.first())?, v3(a.get(1))?);
        Some(([p[0].min(q[0]), p[1].min(q[1]), p[2].min(q[2])], [p[0].max(q[0]), p[1].max(q[1]), p[2].max(q[2])]))
    });
    let sphere: Option<(V3, f32)> = spec.get("sphere").and_then(|v| Some((v3(v.get("at"))?, num(v, "r")?)));
    let area = list2(spec.get("area"));
    let ylim = spec.get("y").and_then(|v| v.as_array()).and_then(|a| Some((a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32)));
    let material: Option<Vec<String>> = spec.get("material").map(|v| match v {
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(|s| s.to_ascii_lowercase())).collect(),
        v => v.as_str().map(|s| vec![s.to_ascii_lowercase()]).unwrap_or_default(),
    });
    let shapes: Option<Vec<u32>> = spec.get("shape").map(|v| match v {
        Value::Array(a) => a.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect(),
        v => v.as_u64().map(|x| vec![x as u32]).unwrap_or_default(),
    });
    let tris: Option<Vec<usize>> = spec.get("triangles").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).collect());
    let facing = spec.get("facing").and_then(|v| v.as_str());
    let dir = v3(spec.get("facing_dir"));
    let min_dot = num(spec, "min_dot").unwrap_or(0.7);
    let face_test = material.is_some() || shapes.is_some() || tris.is_some() || facing.is_some() || dir.is_some() || spec.get("faces").and_then(|v| v.as_bool()) == Some(true);
    let region = bx.is_some() || sphere.is_some() || area.len() >= 3 || ylim.is_some();
    if !face_test && !region && spec.get("all").is_none() && spec.get("none").is_none() {
        return Err("say what to select: box, sphere, area (+ y), material, shape, triangles, facing, all or none".into());
    }
    let inside = |p: V3| -> bool {
        bx.is_none_or(|(lo, hi)| (0..3).all(|a| p[a] >= lo[a] && p[a] <= hi[a]))
            && sphere.is_none_or(|(c, r)| mesh::len(mesh::sub(p, c)) <= r)
            && (area.len() < 3 || cubify_formats::scenery::in_polygon(&area, p[0], p[2]))
            && ylim.is_none_or(|(a, b)| p[1] >= a.min(b) && p[1] <= a.max(b))
    };
    crate::shape::record(s, "Select (exact)");
    let m = &mut s.mesh;
    let mut pts: Vec<u32> = Vec::new();
    if spec.get("none").and_then(|v| v.as_bool()) == Some(true) {
        m.select_none();
        s.changed();
        return Ok(json!({ "selection": summary(app) }));
    }
    if spec.get("all").and_then(|v| v.as_bool()) == Some(true) && !face_test && !region {
        m.select_all();
        s.changed();
        return Ok(json!({ "selection": summary(app) }));
    }
    if face_test {
        for f in 0..m.tris.len() {
            let t = m.tris[f];
            if let Some(ms) = &material {
                let name = mats.get(t.shape as usize).map(|n| n.to_ascii_lowercase()).unwrap_or_default();
                if !ms.iter().any(|x| *x == name) {
                    continue;
                }
            }
            if shapes.as_ref().is_some_and(|l| !l.contains(&t.shape)) || tris.as_ref().is_some_and(|l| !l.contains(&f)) {
                continue;
            }
            let n = m.tri_normal(&t);
            let want = match facing {
                Some("up") => Some([0.0, 1.0, 0.0]),
                Some("down") => Some([0.0, -1.0, 0.0]),
                Some("wall") | Some("side") => None,
                _ => dir.map(mesh::norm),
            };
            if let Some(w) = want {
                if mesh::dot(n, w) < min_dot {
                    continue;
                }
            }
            if matches!(facing, Some("wall") | Some("side")) && n[1].abs() > 1.0 - min_dot.min(0.99) {
                continue;
            }
            if region && !inside(centroid(m, f)) {
                continue;
            }
            pts.extend(m.tri_points(&t));
        }
        m.mode = mesh::SelMode::Face;
    } else {
        for (i, p) in m.points.iter().enumerate() {
            if inside(*p) {
                pts.push(i as u32);
            }
        }
    }
    match mode {
        "remove" => m.deselect(&pts),
        "add" => m.set_selection(&pts, true),
        _ => m.set_selection(&pts, false),
    }
    s.changed();
    Ok(json!({ "selection": summary(app) }))
}

/// `shape {move | rotate | scale | set}`: exact changes to the selection.
pub fn transform(app: &mut App, b: &Value) -> Res {
    let s = app.shape.session.as_mut().ok_or("edit a model first")?;
    if s.mesh.selected_count() == 0 {
        return Err("nothing is selected".into());
    }
    let mut did = Vec::new();
    if let Some(d) = v3(b.get("move")) {
        crate::shape::record(s, "Move (exact)");
        let t = s.mesh.begin_transform(&Default::default(), false, None);
        s.mesh.preview(&t, Xform::Move(d));
        did.push(format!("moved by {:?}", d));
    }
    if let Some(r) = b.get("rotate") {
        let axis = v3(r.get("axis")).ok_or("rotate needs \"axis\" [x,y,z] and \"degrees\"")?;
        let deg = num(r, "degrees").ok_or("rotate needs \"degrees\"")?;
        let about = v3(r.get("about"));
        crate::shape::record(s, "Turn (exact)");
        let t = s.mesh.begin_transform(&Default::default(), false, about);
        s.mesh.preview(&t, Xform::Rotate(mesh::norm(axis), deg.to_radians()));
        did.push(format!("turned {deg}° about {:?}", axis));
    }
    if let Some(sc) = b.get("scale") {
        let k: V3 = match sc {
            Value::Number(n) => [n.as_f64().unwrap_or(1.0) as f32; 3],
            v => v3(v.get("by")).or_else(|| num(v, "by").map(|x| [x; 3])).or_else(|| v3(Some(v))).ok_or("scale needs a number, [x,y,z], or {by, about}")?,
        };
        let about = v3(sc.get("about"));
        crate::shape::record(s, "Scale (exact)");
        let t = s.mesh.begin_transform(&Default::default(), false, about);
        s.mesh.preview(&t, Xform::Scale(k));
        did.push(format!("scaled by {:?}", k));
    }
    if let Some(set) = b.get("set") {
        crate::shape::record(s, "Set (exact)");
        let pts = s.mesh.selected();
        let points = std::sync::Arc::make_mut(&mut s.mesh.points);
        for (a, k) in ["x", "y", "z"].iter().enumerate() {
            if let Some(v) = num(set, k) {
                for &p in &pts {
                    points[p as usize][a] = v;
                }
                did.push(format!("{k} = {v}"));
            }
        }
        s.mesh.mark_dirty(&pts);
    }
    if did.is_empty() {
        return Err("nothing to do: give move, rotate, scale or set".into());
    }
    s.changed();
    Ok(json!({ "done": did, "selection": summary(app) }))
}
