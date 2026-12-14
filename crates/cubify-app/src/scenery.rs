//! Scenery commands: bring in a material from another game file, cut a piece out of a model, place pieces on the
//! ground, place along a ledge edge, the no-floating check and the soft-shadow bake.

use cubify_formats::scenery::{self as sc, Ground, Piece, Tri};
use cubify_formats::{bmd, matmerge, rarc, yaz0};
use eframe::egui_wgpu::RenderState;
use serde_json::{json, Value};

use crate::App;

type Res = Result<Value, String>;

pub const COMMANDS: [&str; 11] = ["backdrop", "quads", "material_import", "piece_cut", "piece_save", "piece_load", "piece_list", "scatter", "edge", "float_check", "shadow_bake"];

fn num(b: &Value, k: &str) -> Option<f32> {
    b.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))).map(|v| v as f32)
}

fn s<'a>(b: &'a Value, k: &str) -> Option<&'a str> {
    b.get(k).and_then(|v| v.as_str())
}

fn pair(b: &Value, k: &str) -> Option<(f32, f32)> {
    let a = b.get(k)?.as_array()?;
    Some((a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32))
}

fn list2(v: Option<&Value>) -> Vec<[f32; 2]> {
    v.and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|p| p.as_array()).filter_map(|p| Some([p.first()?.as_f64()? as f32, p.get(1)?.as_f64()? as f32])).collect())
        .unwrap_or_default()
}

fn v3(v: Option<&Value>) -> Option<[f32; 3]> {
    let a = v?.as_array()?;
    Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
}

fn names(v: Option<&Value>) -> Option<Vec<String>> {
    match v? {
        Value::String(s) => Some(vec![s.clone()]),
        Value::Array(a) => Some(a.iter().filter_map(|x| x.as_str().map(String::from)).collect()),
        _ => None,
    }
}

/// A shown model by name (or the end of its name).
fn model_index(app: &App, name: &str) -> Result<usize, String> {
    let v = app.view.as_ref().ok_or("nothing is open")?;
    let low = name.to_ascii_lowercase();
    v.models
        .iter()
        .position(|m| m.name == name)
        .or_else(|| v.models.iter().position(|m| m.name.to_ascii_lowercase().ends_with(&low)))
        .ok_or_else(|| format!("no model named \"{name}\""))
}

/// Model bytes from a shown model's name, or from a file: a .bmd/.bdl, or an archive ("path.arc" takes its model.bmd,
/// "path.arc:bmdr/other.bmd" a given one).
pub fn model_bytes(app: &App, spec: &str) -> Result<(Vec<u8>, String), String> {
    if let Ok(i) = model_index(app, spec) {
        let m = &app.view.as_ref().ok_or("nothing is open")?.models[i];
        return Ok((m.file.as_ref().clone(), m.name.clone()));
    }
    let (path, inner) = match spec.rsplit_once(':') {
        Some((p, i)) if p.len() > 2 && std::path::Path::new(p).exists() => (p, Some(i)),
        _ => (spec, None),
    };
    let raw = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let d = yaz0::decompress_if_needed(&raw).map_err(|e| e.to_string())?;
    if !rarc::is_rarc(&d) {
        return Ok((d, path.to_string()));
    }
    let arc = rarc::read(&d).map_err(|e| e.to_string())?;
    let ends = |f: &str| f.to_ascii_lowercase().ends_with(".bmd") || f.to_ascii_lowercase().ends_with(".bdl");
    let f = match inner {
        Some(i) => arc.files.iter().find(|f| f.path == i || f.path.ends_with(i)),
        None => arc.files.iter().find(|f| f.path.ends_with("model.bmd")).or_else(|| arc.files.iter().find(|f| ends(&f.path))),
    }
    .ok_or_else(|| format!("{path} has no such model"))?;
    let m = yaz0::decompress_if_needed(&f.data).map_err(|e| e.to_string())?;
    Ok((m, format!("{path}:{}", f.path)))
}

/// Puts new bytes in for a shown model (it shows straight away and is saved with its archive).
fn replace(app: &mut App, rs: &RenderState, name: &str, bytes: Vec<u8>) -> Result<(), String> {
    if app.shape.session.as_ref().is_some_and(|s| s.model == name) {
        return Err(format!("{name} is being edited: stop editing it first (edit {{stop: true}})"));
    }
    bmd::read(&bytes, name).map_err(|e| format!("the new model doesn't read back: {e}"))?;
    app.edited_models.insert(name.to_string(), bytes.clone());
    if let Some(v) = app.view.as_mut() {
        v.models.retain(|m| m.name != name);
    }
    app.read_model(name.to_string(), bytes);
    app.flush(rs);
    Ok(())
}

/// The rooms shown (sky boxes and hidden models left out), for the ground and the checks.
fn shown_models(app: &App, only: Option<&[String]>) -> Result<Vec<(String, bmd::Bmd)>, String> {
    let v = app.view.as_ref().ok_or("nothing is open")?;
    let mut out = Vec::new();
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
        out.push((m.name.clone(), m.bmd.clone()));
    }
    if out.is_empty() {
        return Err("no models to work on".into());
    }
    Ok(out)
}

fn ground_of(models: &[(String, bmd::Bmd)], skip: &[String]) -> Result<Ground, String> {
    let mut tris = Vec::new();
    for (_, b) in models {
        let t = sc::triangles(b).map_err(|e| e.to_string())?;
        for x in &t {
            let Some(m) = b.materials.get(x.material) else { continue };
            if sc::is_cutout(m) || skip.contains(&m.name) {
                continue;
            }
            tris.push(x.p);
        }
    }
    let up: Vec<[[f32; 3]; 3]> = tris
        .into_iter()
        .filter(|p| {
            let e1 = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let e2 = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
            let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            l > 1e-6 && (n[1] / l).abs() > 0.05
        })
        .collect();
    Ok(Ground::new(up, 200.0))
}

fn piece_index(app: &App, name: &str) -> Result<usize, String> {
    app.pieces.iter().position(|p| p.name == name).ok_or_else(|| {
        let have: Vec<&str> = app.pieces.iter().map(|p| p.name.as_str()).collect();
        format!("no piece \"{name}\" (have: {})", if have.is_empty() { "none - cut or load one first".to_string() } else { have.join(", ") })
    })
}

fn piece_json(p: &Piece) -> Value {
    json!({ "name": p.name, "source": p.source, "materials": p.materials, "triangles": p.tris.len(), "radius": p.radius().round(), "height": p.height().round() })
}

pub fn piece_to_json(p: &Piece) -> Value {
    let tris: Vec<Value> = p.tris.iter().map(|t| json!({ "m": t.material, "p": t.p, "n": t.n, "c": t.c, "uv": t.uv })).collect();
    json!({ "cubify_piece": 1, "name": p.name, "source": p.source, "materials": p.materials, "tris": tris })
}

pub fn piece_from_json(v: &Value) -> Result<Piece, String> {
    let bad = || "not a Cubify piece file".to_string();
    if v.get("cubify_piece").is_none() {
        return Err(bad());
    }
    let materials: Vec<String> = v.get("materials").and_then(|x| x.as_array()).ok_or_else(bad)?.iter().filter_map(|x| x.as_str().map(String::from)).collect();
    let flat = |x: Option<&Value>| -> Vec<f32> {
        fn walk(v: &Value, out: &mut Vec<f32>) {
            match v {
                Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
                Value::Number(n) => out.push(n.as_f64().unwrap_or(0.0) as f32),
                _ => {}
            }
        }
        let mut out = Vec::new();
        if let Some(x) = x {
            walk(x, &mut out);
        }
        out
    };
    let mut tris = Vec::new();
    for t in v.get("tris").and_then(|x| x.as_array()).ok_or_else(bad)? {
        let (p, n, c, uv) = (flat(t.get("p")), flat(t.get("n")), flat(t.get("c")), flat(t.get("uv")));
        if p.len() != 9 || n.len() != 9 || c.len() != 12 || uv.len() != 6 {
            return Err(bad());
        }
        let m = t.get("m").and_then(|x| x.as_u64()).ok_or_else(bad)? as usize;
        if m >= materials.len() {
            return Err(bad());
        }
        tris.push(Tri {
            material: m,
            p: std::array::from_fn(|k| [p[3 * k], p[3 * k + 1], p[3 * k + 2]]),
            n: std::array::from_fn(|k| [n[3 * k], n[3 * k + 1], n[3 * k + 2]]),
            c: std::array::from_fn(|k| [c[4 * k], c[4 * k + 1], c[4 * k + 2], c[4 * k + 3]]),
            uv: std::array::from_fn(|k| [uv[2 * k], uv[2 * k + 1]]),
        });
    }
    Ok(Piece {
        name: v.get("name").and_then(|x| x.as_str()).ok_or_else(bad)?.to_string(),
        source: v.get("source").and_then(|x| x.as_str()).ok_or_else(bad)?.to_string(),
        materials,
        tris,
    })
}

/// Adds triangles to a shown model, copying in the piece's materials from where the piece came from.
fn add_to(app: &mut App, rs: &RenderState, target: &str, source: &str, mats: &[String], tris: &[Tri]) -> Result<Vec<String>, String> {
    let ti = model_index(app, target)?;
    let tname = app.view.as_ref().ok_or("nothing is open")?.models[ti].name.clone();
    let tbytes = app.view.as_ref().ok_or("nothing is open")?.models[ti].file.as_ref().clone();
    let (donor, _) = model_bytes(app, source)?;
    let ms: Vec<sc::MatSource> = mats.iter().map(|m| sc::MatSource { name: m.clone(), donor: &donor }).collect();
    let (out, used) = sc::add_triangles(&tbytes, &tname, &ms, tris).map_err(|e| e.to_string())?;
    replace(app, rs, &tname, out)?;
    Ok(used)
}

pub fn run(app: &mut App, rs: &RenderState, cmd: &str, b: &Value) -> Res {
    match cmd {
        "backdrop" => {
            let target = s(b, "model").ok_or("backdrop needs model (the shown model the hillside goes into)")?;
            let from = s(b, "from").ok_or("backdrop needs from (where the two materials come from)")?;
            let flat = s(b, "flat").ok_or("backdrop needs flat (the grass material's name in from)")?;
            let cliff = s(b, "cliff").ok_or("backdrop needs cliff (the rock material's name in from)")?;
            let ground_list = names(b.get("ground"));
            let models = shown_models(app, ground_list.as_deref())?;
            let g = ground_of(&models, &[])?;
            let o = sc::BackdropOptions {
                area: list2(b.get("area")),
                cell: num(b, "cell").unwrap_or(1200.0),
                tiers: num(b, "tiers").unwrap_or(3.0) as usize,
                tier_height: num(b, "tier_height").unwrap_or(1800.0),
                tier_width: num(b, "tier_width").unwrap_or(3500.0),
                wander: num(b, "wander").unwrap_or(0.45),
                ridge: num(b, "ridge").unwrap_or(4000.0),
                depth: num(b, "depth").unwrap_or(18000.0),
                sink: num(b, "sink").unwrap_or(60.0),
                uv: num(b, "uv").unwrap_or(1500.0),
                slope: num(b, "slope").unwrap_or(0.6),
                seed: num(b, "seed").unwrap_or(1.0) as u64,
            };
            if o.area.len() < 3 {
                return Err("backdrop needs area: [[x, z], ...] (3+ corners; leave the sea out)".into());
            }
            let tris = sc::backdrop(&g, &o);
            if tris.is_empty() {
                return Err("nothing to build: no empty ground inside the area".into());
            }
            if b.get("dry_run").and_then(|v| v.as_bool()) == Some(true) {
                return Ok(json!({ "triangles": tris.len(), "dry_run": true }));
            }
            let flat_n = tris.iter().filter(|t| t.material == 0).count();
            let used = add_to(app, rs, target, from, &[flat.to_string(), cliff.to_string()], &tris)?;
            Ok(json!({ "model": target, "triangles": tris.len(), "flat": flat_n, "cliff": tris.len() - flat_n, "materials": used }))
        }
        "quads" => {
            let target = s(b, "model").ok_or("quads needs model (the shown model the cards go into)")?;
            let from = s(b, "from").ok_or("quads needs from (where the material comes from: a shown model, .bmd, or .arc / .arc:inner path)")?;
            let mat = s(b, "material").ok_or("quads needs material (its name in from)")?;
            let rep = pair(b, "repeat").unwrap_or((1.0, 1.0));
            let col = b.get("color").and_then(|c| c.as_array()).map(|a| {
                let g = |i: usize, d: f32| a.get(i).and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or(d);
                [g(0, 1.0), g(1, 1.0), g(2, 1.0), g(3, 1.0)]
            }).unwrap_or([1.0; 4]);
            let list = b.get("quads").and_then(|q| q.as_array()).ok_or("quads needs quads: [[bottom-left, bottom-right, top-right, top-left], ...] (each [x, y, z])")?;
            let mut tris = Vec::new();
            for q in list {
                let c: Vec<[f32; 3]> = q.as_array().map(|a| a.iter().filter_map(|p| v3(Some(p))).collect()).unwrap_or_default();
                if c.len() != 4 {
                    return Err("each quad needs 4 corners: bottom-left, bottom-right, top-right, top-left".into());
                }
                let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
                let (e1, e2) = (sub(c[1], c[0]), sub(c[3], c[0]));
                let mut n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
                n = [n[0] / l, n[1] / l, n[2] / l];
                // v = 0 is the top of the picture
                let uv = [[0.0, rep.1], [rep.0, rep.1], [rep.0, 0.0], [0.0, 0.0]];
                for t in [[0usize, 1, 2], [0, 2, 3]] {
                    tris.push(sc::Tri { material: 0, p: [c[t[0]], c[t[1]], c[t[2]]], n: [n; 3], c: [col; 3], uv: [uv[t[0]], uv[t[1]], uv[t[2]]] });
                }
            }
            let used = add_to(app, rs, target, from, &[mat.to_string()], &tris)?;
            Ok(json!({ "model": target, "cards": list.len(), "triangles": tris.len(), "material": used }))
        }
        "material_import" => {
            let target = s(b, "model").ok_or("material_import needs model (the shown model to add it to)")?;
            let from = s(b, "from").ok_or("material_import needs from (a shown model, or a file: .bmd, or .arc / .arc:inner path)")?;
            let mat = s(b, "material").ok_or("material_import needs material (its name in the donor)")?;
            let new_name = s(b, "name").unwrap_or(mat);
            let ti = model_index(app, target)?;
            let tname = app.view.as_ref().ok_or("nothing is open")?.models[ti].name.clone();
            let tbytes = app.view.as_ref().ok_or("nothing is open")?.models[ti].file.as_ref().clone();
            let (donor, dname) = model_bytes(app, from)?;
            let (out, idx, added) = matmerge::add_material(&tbytes, &donor, mat, new_name).map_err(|e| e.to_string())?;
            if added {
                replace(app, rs, &tname, out)?;
            }
            Ok(json!({ "model": tname, "from": dname, "material": new_name, "index": idx, "added": added, "note": if added { "copied with its textures; it shows once triangles use it (scatter / edge)" } else { "the model already has a material with that name: nothing copied" } }))
        }
        "piece_cut" => {
            let from = s(b, "model").ok_or("piece_cut needs model (a shown model, or a file)")?;
            let name = s(b, "name").ok_or("piece_cut needs a name for the piece")?;
            let at = v3(b.get("at")).ok_or("piece_cut needs at [x, y, z]: a point on the thing (pick gives world positions)")?;
            let (bytes, src) = model_bytes(app, from)?;
            let m = bmd::read(&bytes, &src).map_err(|e| e.to_string())?;
            let mats = names(b.get("materials"));
            let link = num(b, "link").unwrap_or(30.0);
            let whole = b.get("whole_tree").and_then(|v| v.as_bool()).unwrap_or(true);
            let p = sc::cut_piece(&m, &src, name, at, mats.as_deref(), link, whole).map_err(|e| e.to_string())?;
            let info = piece_json(&p);
            app.pieces.retain(|x| x.name != name);
            app.pieces.push(p);
            if let Some(path) = s(b, "save") {
                let p = app.pieces.last().ok_or("no piece")?;
                std::fs::write(path, serde_json::to_vec(&piece_to_json(p)).map_err(|e| e.to_string())?).map_err(|e| format!("{path}: {e}"))?;
            }
            Ok(info)
        }
        "piece_save" => {
            let name = s(b, "name").ok_or("piece_save needs name")?;
            let path = s(b, "path").ok_or("piece_save needs path (.json)")?;
            let p = &app.pieces[piece_index(app, name)?];
            std::fs::write(path, serde_json::to_vec(&piece_to_json(p)).map_err(|e| e.to_string())?).map_err(|e| format!("{path}: {e}"))?;
            Ok(json!({ "saved": path }))
        }
        "piece_load" => {
            let path = s(b, "path").ok_or("piece_load needs path")?;
            let v: Value = serde_json::from_slice(&std::fs::read(path).map_err(|e| format!("{path}: {e}"))?).map_err(|e| e.to_string())?;
            let p = piece_from_json(&v)?;
            let info = piece_json(&p);
            app.pieces.retain(|x| x.name != p.name);
            app.pieces.push(p);
            Ok(info)
        }
        "piece_list" => Ok(json!({ "pieces": app.pieces.iter().map(piece_json).collect::<Vec<_>>() })),
        "scatter" => {
            let target = s(b, "model").ok_or("scatter needs model (the shown model the copies go into)")?;
            let piece = app.pieces[piece_index(app, s(b, "piece").ok_or("scatter needs piece")?)?].clone();
            let ground_list = names(b.get("ground"));
            let skip = names(b.get("ground_skip")).unwrap_or_default();
            let models = shown_models(app, ground_list.as_deref())?;
            let g = ground_of(&models, &skip)?;
            let d = sc::ScatterOptions::default();
            let o = sc::ScatterOptions {
                points: list2(b.get("points")),
                area: list2(b.get("area")),
                spacing: num(b, "spacing").unwrap_or(d.spacing),
                count: num(b, "count").unwrap_or(0.0) as usize,
                clump: b.get("clump").and_then(|c| c.as_array()).and_then(|c| Some((c.first()?.as_u64()? as usize, c.get(1)?.as_u64()? as usize, c.get(2)?.as_f64()? as f32))),
                yaw: pair(b, "yaw").unwrap_or(d.yaw),
                scale: pair(b, "scale").unwrap_or(d.scale),
                sink: num(b, "sink").unwrap_or(d.sink),
                max_drop: num(b, "max_drop").unwrap_or(d.max_drop),
                min_height: num(b, "min_height"),
                max_height: num(b, "max_height"),
                seed: num(b, "seed").unwrap_or(1.0) as u64,
                avoid: b.get("avoid").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| v3(Some(x))).collect()).unwrap_or_default(),
            };
            if o.points.is_empty() && o.area.len() < 3 {
                return Err("scatter needs points [[x, z], ...] or an area [[x, z], ...] (3+ corners)".into());
            }
            let (placed, skipped) = sc::scatter(&piece, &g, &o);
            if b.get("dry_run").and_then(|v| v.as_bool()) == Some(true) {
                return Ok(json!({ "would_place": placed.len(), "skipped": skipped, "spots": placed.iter().map(|p| [p.at[0].round(), p.at[1].round(), p.at[2].round()]).collect::<Vec<_>>() }));
            }
            let mut tris = Vec::new();
            for p in &placed {
                tris.extend(piece.placed(p.at, p.yaw, p.scale));
            }
            if tris.is_empty() {
                return Ok(json!({ "placed": 0, "skipped": skipped, "note": "nothing fitted: every spot would hang off a slope or the map edge" }));
            }
            let used = add_to(app, rs, target, &piece.source, &piece.materials, &tris)?;
            Ok(json!({ "placed": placed.len(), "skipped": skipped, "triangles_added": tris.len(), "materials": used }))
        }
        "edge" => {
            let target = s(b, "model").ok_or("edge needs model (the shown model the strip or pieces go into)")?;
            let path = list2(b.get("path"));
            if path.len() < 2 {
                return Err("edge needs path [[x, z], ...] along the ledge (2+ points)".into());
            }
            let ground_list = names(b.get("ground"));
            let models = shown_models(app, ground_list.as_deref())?;
            let g = ground_of(&models, &names(b.get("ground_skip")).unwrap_or_default())?;
            if let Some(pn) = s(b, "piece") {
                let piece = app.pieces[piece_index(app, pn)?].clone();
                let spots = sc::along(&path, &g, num(b, "spacing").unwrap_or(420.0), num(b, "out").unwrap_or(60.0));
                let mut rng = sc::Rng::new(num(b, "seed").unwrap_or(1.0) as u64);
                let (s0, s1) = pair(b, "scale").unwrap_or((0.8, 1.0));
                let sink = num(b, "sink").unwrap_or(30.0);
                let mut tris = Vec::new();
                let mut n = 0;
                for sp in &spots {
                    let Some(h) = g.top(sp[0], sp[1]) else { continue };
                    tris.extend(piece.placed([sp[0], h - sink, sp[1]], sp[2], rng.range(s0, s1)));
                    n += 1;
                }
                if tris.is_empty() {
                    return Ok(json!({ "placed": 0, "note": "no ground along that path" }));
                }
                let used = add_to(app, rs, target, &piece.source, &piece.materials, &tris)?;
                return Ok(json!({ "placed": n, "triangles_added": tris.len(), "materials": used }));
            }
            let from = s(b, "from").ok_or("edge needs piece (pieces along it) or from + material (a standing strip, e.g. Ordon's treeline card)")?;
            let mat = s(b, "material").ok_or("edge needs material for the strip")?;
            let d = sc::StripOptions::default();
            let v = pair(b, "v").unwrap_or((d.v_top, d.v_bottom));
            let col = |k: &str, def: [f32; 4]| -> [f32; 4] {
                b.get(k).and_then(|c| c.as_array()).map(|c| {
                    let f: Vec<f32> = c.iter().filter_map(|x| x.as_f64()).map(|x| x as f32 / 255.0).collect();
                    [f.first().copied().unwrap_or(1.0), f.get(1).copied().unwrap_or(1.0), f.get(2).copied().unwrap_or(1.0), f.get(3).copied().unwrap_or(1.0)]
                }).unwrap_or(def)
            };
            let o = sc::StripOptions {
                height: num(b, "height").unwrap_or(d.height),
                repeat: num(b, "repeat").unwrap_or(d.repeat),
                v_top: v.0,
                v_bottom: v.1,
                segment: num(b, "segment").unwrap_or(d.segment),
                sink: num(b, "sink").unwrap_or(d.sink),
                top_colour: col("top_colour", d.top_colour),
                bottom_colour: col("bottom_colour", d.bottom_colour),
            };
            let (tris, left) = sc::strip(&path, &g, &o);
            if tris.is_empty() {
                return Ok(json!({ "triangles_added": 0, "left_out": left, "note": "every stretch would hang over a dip or off the map" }));
            }
            let used = add_to(app, rs, target, from, &[mat.to_string()], &tris)?;
            Ok(json!({ "triangles_added": tris.len(), "stretches_left_out": left, "materials": used }))
        }
        "float_check" => {
            let only = names(b.get("models"));
            let models = shown_models(app, only.as_deref())?;
            let tol = num(b, "tolerance").unwrap_or(60.0);
            let tris: Vec<Vec<Tri>> = models.iter().map(|(_, m)| sc::triangles(m).map_err(|e| e.to_string())).collect::<Result<_, _>>()?;
            let pairs: Vec<(&bmd::Bmd, Vec<Tri>)> = models.iter().zip(tris).map(|((_, m), t)| (m, t)).collect();
            let f = sc::floating(&pairs, tol);
            let mark = b.get("mark").and_then(|v| v.as_bool()).unwrap_or(true);
            app.env.extras.flags = if mark { f.iter().map(|x| x.at).collect() } else { Vec::new() };
            let n = num(b, "limit").unwrap_or(50.0) as usize;
            Ok(json!({
                "floating": f.len(),
                "models": models.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
                "marked": if mark { "red markers at each one (float_check {mark: false} clears them)" } else { "no markers" },
                "list": f.iter().take(n).map(|x| json!({ "at": [x.at[0].round(), x.at[1].round(), x.at[2].round()], "gap": x.gap.map(|g| g.round()), "no_ground_under": x.gap.is_none(), "material": x.material, "triangles": x.triangles })).collect::<Vec<_>>(),
            }))
        }
        "shadow_bake" => {
            let target = s(b, "model").ok_or("shadow_bake needs model")?;
            let ti = model_index(app, target)?;
            let tname = app.view.as_ref().ok_or("nothing is open")?.models[ti].name.clone();
            let tbytes = app.view.as_ref().ok_or("nothing is open")?.models[ti].file.as_ref().clone();
            let mut blockers = Vec::new();
            if let Some(list) = names(b.get("blockers")) {
                for (n, m) in shown_models(app, Some(&list))? {
                    if n == tname {
                        continue;
                    }
                    let t = sc::triangles(&m).map_err(|e| e.to_string())?;
                    blockers.push(t.iter().filter(|x| m.materials.get(x.material).is_some_and(|mm| !sc::is_cutout(mm))).map(|x| x.p).collect());
                }
            }
            let d = sc::BakeOptions::default();
            let o = sc::BakeOptions {
                distance: num(b, "distance").unwrap_or(d.distance),
                rays: num(b, "rays").unwrap_or(d.rays as f32).clamp(1.0, 256.0) as usize,
                strength: num(b, "strength").unwrap_or(d.strength).clamp(0.0, 1.0),
                materials: names(b.get("materials")).unwrap_or_default(),
            };
            let (out, n) = sc::bake_shadow(&tbytes, &tname, &blockers, &o).map_err(|e| e.to_string())?;
            replace(app, rs, &tname, out)?;
            Ok(json!({ "model": tname, "corners_darkened": n }))
        }
        _ => Err(format!("unknown scenery command {cmd}")),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The Scenery section of the View tab

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Off,
    Cut,
    Spots,
    Area,
    Ledge,
}

pub struct ScenUi {
    pub mode: Mode,
    pub cut_name: String,
    pub piece: usize,
    pub target: String,
    pub spacing: f32,
    pub clump: bool,
    pub clump_min: usize,
    pub clump_max: usize,
    pub clump_spread: f32,
    pub scale: (f32, f32),
    pub sink: f32,
    pub max_drop: f32,
    pub seed: u64,
    pub corners: Vec<[f32; 3]>,
    pub strip_from: String,
    pub strip_material: String,
    pub strip_height: f32,
    pub bake_strength: f32,
    pub msg: String,
    pub pending: Option<Value>,
}

impl Default for ScenUi {
    fn default() -> Self {
        ScenUi {
            mode: Mode::Off,
            cut_name: "piece1".into(),
            piece: 0,
            target: String::new(),
            spacing: 1500.0,
            clump: true,
            clump_min: 2,
            clump_max: 6,
            clump_spread: 200.0,
            scale: (0.8, 1.2),
            sink: 10.0,
            max_drop: 120.0,
            seed: 1,
            corners: Vec::new(),
            strip_from: String::new(),
            strip_material: "bb_MA00_KusanukiSet2_v".into(),
            strip_height: 1300.0,
            bake_strength: 0.45,
            msg: String::new(),
            pending: None,
        }
    }
}

fn scatter_json(u: &ScenUi, piece: &str) -> Value {
    let mut v = json!({
        "cmd": "scatter", "model": u.target, "piece": piece, "spacing": u.spacing, "scale": [u.scale.0, u.scale.1],
        "sink": u.sink, "max_drop": u.max_drop, "seed": u.seed,
    });
    if u.clump {
        v["clump"] = json!([u.clump_min, u.clump_max.max(u.clump_min), u.clump_spread]);
    }
    v
}

/// A click in the view while a Scenery tool is on. Returns true when the click was used.
pub fn click(app: &mut App, x: f32, y: f32, w: f32, h: f32) -> bool {
    let mode = app.scen.mode;
    if mode == Mode::Off {
        return false;
    }
    let (o, d) = app.camera.ray(x, y, w, h);
    let Some((mi, _, _, dist)) = app.view.as_ref().and_then(|v| v.pick(o, d)) else {
        app.scen.msg = "Nothing there: click on the model".into();
        return true;
    };
    let at = [o[0] + d[0] * dist, o[1] + d[1] * dist, o[2] + d[2] * dist];
    let model = app.view.as_ref().map(|v| v.models[mi].name.clone()).unwrap_or_default();
    let piece = app.pieces.get(app.scen.piece).map(|p| p.name.clone());
    match mode {
        Mode::Cut => {
            app.scen.pending = Some(json!({ "cmd": "piece_cut", "model": model, "at": at, "name": app.scen.cut_name }));
            app.scen.mode = Mode::Off;
        }
        Mode::Spots => {
            let Some(p) = piece else {
                app.scen.msg = "Cut or load a piece first".into();
                return true;
            };
            if app.scen.target.is_empty() {
                app.scen.target = model;
            }
            let mut v = scatter_json(&app.scen, &p);
            v["points"] = json!([[at[0], at[2]]]);
            app.scen.seed += 1;
            app.scen.pending = Some(v);
        }
        Mode::Area | Mode::Ledge => {
            if app.scen.target.is_empty() {
                app.scen.target = model;
            }
            app.scen.corners.push(at);
            app.env.extras.trace = app.scen.corners.clone();
            app.scen.msg = format!("{} point(s)", app.scen.corners.len());
        }
        Mode::Off => {}
    }
    true
}

pub fn panel(app: &mut App, ui: &mut eframe::egui::Ui) {
    use eframe::egui;
    let th = app.themes.theme().clone();
    if app.view.as_ref().is_none_or(|v| v.models.is_empty()) {
        return;
    }
    crate::theme::section(ui, &th, "Scenery", "Cut trees and bushes out of game rooms, place them on the ground, line ledges, check nothing floats, bake soft shadow", false, |ui| {
        let shown: Vec<String> = app.view.as_ref().map(|v| v.models.iter().filter(|m| !m.sky).map(|m| m.name.clone()).collect()).unwrap_or_default();
        let mut set_mode = |app: &mut App, m: Mode| {
            app.scen.mode = if app.scen.mode == m { Mode::Off } else { m };
            app.scen.corners.clear();
            app.env.extras.trace.clear();
        };
        // pieces
        ui.label(egui::RichText::new("Pieces").strong());
        if app.pieces.is_empty() {
            ui.colored_label(th.text_dim, "None yet: cut one from a room, or load one");
        }
        for (i, p) in app.pieces.iter().enumerate() {
            ui.radio_value(&mut app.scen.piece, i, format!("{}  ({} triangles, {:.0} wide, {:.0} tall)", p.name, p.tris.len(), 2.0 * p.radius(), p.height()));
        }
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut app.scen.cut_name).desired_width(90.0));
            if crate::theme::button(ui, &th, "Cut: click a thing", "Click a tree, bush or fern bunch in the view: it becomes a piece with its own materials and textures (loose leaves of a tree come too)", app.scen.mode == Mode::Cut, true).clicked() {
                set_mode(app, Mode::Cut);
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Load…").on_hover_text("Open a saved piece (.json)").clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Cubify piece", &["json"]).pick_file() {
                    app.scen.pending = Some(json!({ "cmd": "piece_load", "path": path.display().to_string() }));
                }
            }
            let has = app.pieces.get(app.scen.piece).map(|p| p.name.clone());
            if ui.add_enabled(has.is_some(), egui::Button::new("Save…")).on_hover_text("Save the chosen piece to reuse it later").clicked() {
                let n = has.unwrap_or_default();
                if let Some(path) = rfd::FileDialog::new().set_file_name(format!("{n}.json")).add_filter("Cubify piece", &["json"]).save_file() {
                    app.scen.pending = Some(json!({ "cmd": "piece_save", "name": n, "path": path.display().to_string() }));
                }
            }
        });
        ui.separator();
        // placing
        ui.label(egui::RichText::new("Place on the ground").strong());
        egui::ComboBox::from_label("into").selected_text(if app.scen.target.is_empty() { "(the model you click)".to_string() } else { app.scen.target.clone() }).show_ui(ui, |ui| {
            for n in &shown {
                ui.selectable_value(&mut app.scen.target, n.clone(), n);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Spacing");
            ui.add(egui::DragValue::new(&mut app.scen.spacing).speed(10.0).range(50.0..=20000.0));
            ui.label("Size");
            ui.add(egui::DragValue::new(&mut app.scen.scale.0).speed(0.01).range(0.05..=10.0));
            ui.label("to");
            ui.add(egui::DragValue::new(&mut app.scen.scale.1).speed(0.01).range(0.05..=10.0));
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut app.scen.clump, "Clumps of").on_hover_text("Several copies bunched round each spot, gaps between clumps");
            ui.add(egui::DragValue::new(&mut app.scen.clump_min).range(1..=50));
            ui.label("to");
            ui.add(egui::DragValue::new(&mut app.scen.clump_max).range(1..=50));
            ui.label("spread");
            ui.add(egui::DragValue::new(&mut app.scen.clump_spread).speed(5.0).range(0.0..=5000.0));
        });
        ui.horizontal(|ui| {
            ui.label("Sink");
            ui.add(egui::DragValue::new(&mut app.scen.sink).speed(1.0).range(0.0..=500.0)).on_hover_text("How far into the ground the base goes");
            ui.label("Skip if the ground drops more than");
            ui.add(egui::DragValue::new(&mut app.scen.max_drop).speed(1.0).range(0.0..=2000.0));
        });
        ui.horizontal(|ui| {
            if crate::theme::button(ui, &th, "Click spots", "Each click puts a copy (or a clump) there", app.scen.mode == Mode::Spots, !app.pieces.is_empty()).clicked() {
                set_mode(app, Mode::Spots);
            }
            if crate::theme::button(ui, &th, "Draw area", "Click the corners of an area, then Fill area", app.scen.mode == Mode::Area, !app.pieces.is_empty()).clicked() {
                set_mode(app, Mode::Area);
            }
            let ready = app.scen.mode == Mode::Area && app.scen.corners.len() >= 3;
            if crate::theme::button(ui, &th, "Fill area", "Spread copies over the area at the spacing", false, ready).clicked() {
                if let Some(p) = app.pieces.get(app.scen.piece).map(|p| p.name.clone()) {
                    let mut v = scatter_json(&app.scen, &p);
                    v["area"] = json!(app.scen.corners.iter().map(|c| [c[0], c[2]]).collect::<Vec<_>>());
                    app.scen.pending = Some(v);
                    app.scen.seed += 1;
                    set_mode(app, Mode::Off);
                }
            }
        });
        ui.separator();
        // ledges
        ui.label(egui::RichText::new("Along a ledge").strong());
        ui.horizontal(|ui| {
            if crate::theme::button(ui, &th, "Trace ledge", "Click along a cliff top, then add a strip or pieces", app.scen.mode == Mode::Ledge, true).clicked() {
                set_mode(app, Mode::Ledge);
            }
            ui.label("Strip from");
            ui.add(egui::TextEdit::singleline(&mut app.scen.strip_from).desired_width(110.0).hint_text("model or file"));
        });
        ui.horizontal(|ui| {
            ui.label("Material");
            ui.add(egui::TextEdit::singleline(&mut app.scen.strip_material).desired_width(150.0));
            ui.label("Height");
            ui.add(egui::DragValue::new(&mut app.scen.strip_height).speed(10.0).range(50.0..=10000.0));
        });
        ui.horizontal(|ui| {
            let ready = app.scen.mode == Mode::Ledge && app.scen.corners.len() >= 2;
            let path: Vec<[f32; 2]> = app.scen.corners.iter().map(|c| [c[0], c[2]]).collect();
            if crate::theme::button(ui, &th, "Add strip", "A standing treeline strip along the traced line; stretches that would hang over a dip are left out", false, ready && !app.scen.strip_from.is_empty()).clicked() {
                app.scen.pending = Some(json!({ "cmd": "edge", "model": app.scen.target, "path": path, "from": app.scen.strip_from, "material": app.scen.strip_material, "height": app.scen.strip_height }));
                set_mode(app, Mode::Off);
            }
            let piece = app.pieces.get(app.scen.piece).map(|p| p.name.clone());
            if crate::theme::button(ui, &th, "Add pieces along", "The chosen piece along the traced line, facing out over the drop (ivy)", false, ready && piece.is_some()).clicked() {
                app.scen.pending = Some(json!({ "cmd": "edge", "model": app.scen.target, "path": path, "piece": piece, "spacing": app.scen.spacing.min(2000.0) }));
                set_mode(app, Mode::Off);
            }
        });
        ui.separator();
        // checks
        ui.horizontal(|ui| {
            if crate::theme::button(ui, &th, "Check for floating", "Mark in red anything that isn't touching the ground", false, true).clicked() {
                app.scen.pending = Some(json!({ "cmd": "float_check" }));
            }
            if ui.button("Clear marks").clicked() {
                app.env.extras.flags.clear();
                app.env.extras.trace.clear();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Shade");
            ui.add(egui::Slider::new(&mut app.scen.bake_strength, 0.0..=1.0));
            let ok = !app.scen.target.is_empty();
            if crate::theme::button(ui, &th, "Bake soft shadow", "Darken the chosen model's nooks, wall feet and the ground under overhangs (its vertex colours)", false, ok).clicked() {
                app.scen.pending = Some(json!({ "cmd": "shadow_bake", "model": app.scen.target, "strength": app.scen.bake_strength }));
            }
        });
        if app.scen.mode != Mode::Off {
            ui.colored_label(th.accent, match app.scen.mode {
                Mode::Cut => "Click the thing to cut out",
                Mode::Spots => "Click where copies go",
                Mode::Area => "Click the area's corners",
                Mode::Ledge => "Click along the ledge",
                Mode::Off => "",
            });
        }
        if !app.scen.msg.is_empty() {
            ui.label(&app.scen.msg);
        }
    });
}

/// Runs what the Scenery section asked for (it needs the GPU to show changed models).
pub fn run_pending(app: &mut App, rs: &RenderState) {
    let Some(v) = app.scen.pending.take() else { return };
    let cmd = v.get("cmd").and_then(|c| c.as_str()).unwrap_or("").to_string();
    app.scen.msg = match run(app, rs, &cmd, &v) {
        Ok(r) => match cmd.as_str() {
            "piece_cut" | "piece_load" => {
                app.scen.piece = app.pieces.len().saturating_sub(1);
                format!("Piece {}: {} triangles", r["name"].as_str().unwrap_or(""), r["triangles"])
            }
            "scatter" => format!("Placed {}, skipped {} (they'd hang)", r["placed"], r["skipped"]),
            "edge" => format!("Added {} triangles", r["triangles_added"]),
            "float_check" => format!("{} floating (marked red)", r["floating"]),
            "shadow_bake" => format!("{} corners shaded", r["corners_darkened"]),
            _ => "Done".into(),
        },
        Err(e) => e,
    };
}
