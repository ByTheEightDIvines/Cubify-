use std::path::PathBuf;
use std::time::Instant;

use eframe::egui_wgpu::RenderState;
use serde_json::{json, Value};

use crate::camera::Camera;
use crate::image::Image;
use crate::link::{self, Command, Link};
use crate::App;

type Res = Result<Value, String>;

pub fn run(app: &mut App, rs: &RenderState, link: &Link, cmd: &Command) -> Value {
    let t0 = Instant::now();
    let b = &cmd.body;
    let name = b.get("cmd").and_then(|c| c.as_str()).unwrap_or("");
    let mut images = Vec::new();
    let result: Res = match name {
        "hello" => Ok(json!({ "app": "cubify", "version": env!("CARGO_PKG_VERSION"), "link": link.dir.display().to_string() })),
        "open" => open(app, rs, b),
        "close_all" => {
            app.close_all();
            Ok(json!({}))
        }
        "camera" => camera(app, b),
        "frame" => frame(app, b),
        "set" => set(app, b),
        "visible" => visible(app, b),
        "highlight" => highlight(app, b),
        "highlight_clear" => {
            if let Some(v) = app.view.as_mut() {
                for m in &mut v.models {
                    for p in m.parts_mut() {
                        p.highlight = [0.0; 4];
                    }
                }
            }
            Ok(json!({}))
        }
        "snapshot" => snapshot(app, rs, link, &cmd.id, b, &mut images),
        "sheet" => sheet(app, rs, link, &cmd.id, b, &mut images),
        "pick" => pick(app, b),
        "env" => set_env(app, b),
        "anim" => anim_cmd(app, b),
        "place" => place_cmd(app, b),
        "extras" => extras_cmd(app, b),
        "save" => save_cmd(app, b),
        "export" => (|| -> Res {
            let path = b.get("path").and_then(|v| v.as_str()).ok_or("export needs a path (.obj, .glb, .gltf, .dae, .ply, .stl)")?;
            let files = app.export_to(std::path::Path::new(path), b.get("model").and_then(|v| v.as_str()))?;
            Ok(json!({ "files": files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>() }))
        })(),
        "report" => report(app, b),
        "measure" => measure(b),
        "project" => project_cmd(app, b),
        "tab" => tab_cmd(app, b),
        "edit" => edit_cmd(app, b),
        "shape" => shape_cmd(app, b),
        "uv" => uv_cmd(app, b),
        "paint" => paint_cmd(app, b),
        "sculpt" => sculpt_cmd(app, b),
        "rig" => rig_cmd(app, b),
        "stand" => stand_cmd(app, b),
        "help" => help_cmd(app, b),
        "check" => check_cmd(app, b),
        "collision" => collision_cmd(app, b),
        "cull" => cull_cmd(app, b),
        "import" => crate::importer::import_cmd(app, b),
        "log" => {
            let n = b.get("last").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
            let start = app.log.len().saturating_sub(n);
            Ok(json!({ "lines": app.log[start..] }))
        }
        n if crate::create::COMMANDS.contains(&n) => crate::create::run(app, n, b),
        n if n.starts_with("build_") => crate::build::run(app, rs, n, b),
        n if crate::scenery::COMMANDS.contains(&n) => crate::scenery::run(app, rs, n, b),
        n if crate::coledit::COMMANDS.contains(&n) => crate::coledit::run(app, n, b),
        n if crate::dzexport::COMMANDS.contains(&n) => crate::dzexport::run(app, n, b),
        n if crate::replace::COMMANDS.contains(&n) => crate::replace::run(app, n, b),
        n if crate::uictl::COMMANDS.contains(&n) => Err(format!("{n} works through the AI link only (it answers after the window has seen the input)")),
        "__bad_json" => Err(format!("the command file is not valid JSON: {}", b["error"].as_str().unwrap_or(""))),
        "" => Err("no \"cmd\" in the command".into()),
        other => Err(format!("unknown command \"{other}\"")),
    };
    crate::shape::refresh(app, rs);
    let ms = t0.elapsed().as_millis() as u64;
    match result {
        Ok(r) => json!({ "id": cmd.id, "cmd": name, "ok": true, "result": r, "images": images, "ms": ms }),
        Err(e) => json!({ "id": cmd.id, "cmd": name, "ok": false, "error": e, "images": images, "ms": ms }),
    }
}

fn f32s<const N: usize>(v: Option<&Value>) -> Option<[f32; N]> {
    let a = v?.as_array()?;
    if a.len() != N {
        return None;
    }
    let mut out = [0.0; N];
    for (o, x) in out.iter_mut().zip(a) {
        *o = x.as_f64()? as f32;
    }
    Some(out)
}

fn num(b: &Value, k: &str) -> Option<f32> {
    b.get(k).and_then(|v| v.as_f64()).map(|v| v as f32)
}

fn r1(x: f32) -> f64 {
    (x as f64 * 10.0).round() / 10.0
}

fn v3(p: [f32; 3]) -> Value {
    json!([r1(p[0]), r1(p[1]), r1(p[2])])
}

fn camera_json(c: &Camera) -> Value {
    json!({
        "eye": v3(c.eye()), "look_at": v3(c.target),
        "yaw": r1(c.yaw.to_degrees()), "pitch": r1(c.pitch.to_degrees()), "distance": r1(c.distance), "fov": r1(c.fovy.to_degrees()), "ortho": c.ortho, "fly_speed": r1(c.fly_speed),
    })
}

fn apply_camera(c: &mut Camera, b: &Value) -> Result<(), String> {
    let eye = f32s::<3>(b.get("eye"));
    let at = f32s::<3>(b.get("look_at")).or_else(|| f32s::<3>(b.get("at")));
    match (eye, at) {
        (Some(e), Some(a)) => c.look(e, a),
        (Some(_), None) | (None, Some(_)) if b.get("target").is_none() => return Err("give both eye and look_at".into()),
        _ => {}
    }
    if let Some(t) = f32s::<3>(b.get("target")) {
        c.target = t;
    }
    if let Some(y) = num(b, "yaw") {
        c.yaw = y.to_radians();
    }
    if let Some(p) = num(b, "pitch") {
        c.pitch = p.to_radians().clamp(-1.55, 1.55);
    }
    if let Some(d) = num(b, "distance") {
        c.distance = d.max(0.01);
    }
    if let Some(f) = num(b, "fov") {
        c.fovy = f.clamp(5.0, 150.0).to_radians();
    }
    if let Some(v) = num(b, "fly_speed") {
        c.fly_speed = v.clamp(crate::camera::FLY_SPEED_RANGE.0, crate::camera::FLY_SPEED_RANGE.1);
    }
    Ok(())
}

fn find(app: &App, name: &str) -> Result<usize, String> {
    let v = app.view.as_ref().ok_or("nothing is open")?;
    let low = name.to_ascii_lowercase();
    v.models
        .iter()
        .position(|m| m.name == name)
        .or_else(|| v.models.iter().position(|m| m.name.to_ascii_lowercase().ends_with(&low)))
        .ok_or_else(|| format!("no model named \"{name}\""))
}

fn open(app: &mut App, rs: &RenderState, b: &Value) -> Res {
    let paths: Vec<PathBuf> = match b.get("paths") {
        Some(Value::Array(a)) => a.iter().filter_map(|p| p.as_str()).map(PathBuf::from).collect(),
        Some(Value::String(s)) => vec![PathBuf::from(s)],
        _ => return Err("open needs \"paths\": a list of files or folders".into()),
    };
    let missing: Vec<String> = paths.iter().filter(|p| !p.exists()).map(|p| p.display().to_string()).collect();
    if !missing.is_empty() {
        return Err(format!("not found: {}", missing.join(", ")));
    }
    let log0 = app.log.len();
    let models0 = app.view.as_ref().map_or(0, |v| v.models.len());
    app.open_paths(&paths);
    if b.get("frame").and_then(|v| v.as_bool()) == Some(true) {
        app.frame_next = true;
    }
    app.flush(rs);
    let v = app.view.as_ref().ok_or("no view")?;
    let added: Vec<Value> = v.models[models0..].iter().map(|m| json!({ "name": m.name, "triangles": m.triangles, "sky": m.sky })).collect();
    Ok(json!({ "models": added, "stage_textures": app.texc.len(), "messages": app.log[log0..], "camera": camera_json(&app.camera) }))
}

fn camera(app: &mut App, b: &Value) -> Res {
    apply_camera(&mut app.camera, b)?;
    Ok(camera_json(&app.camera))
}

fn frame(app: &mut App, b: &Value) -> Res {
    let bounds = match b.get("model").and_then(|m| m.as_str()) {
        Some(n) => {
            let i = find(app, n)?;
            let m = &app.view.as_ref().ok_or("nothing is open")?.models[i];
            Some((m.min, m.max))
        }
        None => app.view.as_ref().and_then(|v| v.bounds()),
    };
    let (min, max) = bounds.ok_or("nothing to frame")?;
    app.camera.frame(min, max);
    Ok(camera_json(&app.camera))
}

fn set(app: &mut App, b: &Value) -> Res {
    let v = app.view.as_mut().ok_or("nothing is open")?;
    if let Some(a) = num(b, "ambient") {
        v.ambient = a.clamp(0.0, 1.0);
    }
    if let Some(s) = b.get("shade").and_then(|s| s.as_bool()) {
        v.shade = s;
    }
    if let Some(c) = f32s::<3>(b.get("background")) {
        let k = if c.iter().any(|&x| x > 1.0) { 255.0 } else { 1.0 };
        v.background = [(c[0] / k) as f64, (c[1] / k) as f64, (c[2] / k) as f64];
    }
    Ok(json!({ "ambient": v.ambient, "shade": v.shade, "background": v.background }))
}

fn visible(app: &mut App, b: &Value) -> Res {
    let name = b.get("model").and_then(|m| m.as_str()).ok_or("visible needs \"model\"")?;
    let on = b.get("on").and_then(|o| o.as_bool()).unwrap_or(true);
    let i = find(app, name)?;
    let m = &mut app.view.as_mut().ok_or("nothing is open")?.models[i];
    m.visible = on;
    Ok(json!({ "model": m.name, "visible": on, "sky": m.sky }))
}

fn highlight(app: &mut App, b: &Value) -> Res {
    let name = b.get("model").and_then(|m| m.as_str()).ok_or("highlight needs \"model\"")?;
    let i = find(app, name)?;
    let col = f32s::<3>(b.get("color")).unwrap_or([1.0, 0.2, 0.8]);
    let k = if col.iter().any(|&x| x > 1.0) { 255.0 } else { 1.0 };
    let strength = num(b, "strength").unwrap_or(0.6).clamp(0.0, 1.0);
    let material = b.get("material").and_then(|m| m.as_str()).map(|s| s.to_string());
    let shape = b.get("shape").and_then(|s| s.as_u64()).map(|s| s as usize);
    let m = &mut app.view.as_mut().ok_or("nothing is open")?.models[i];
    let mat_names: Vec<String> = m.bmd.materials.iter().map(|x| x.name.clone()).collect();
    let mut hit = Vec::new();
    for p in m.parts_mut() {
        let ok = match (&material, shape) {
            (Some(n), _) => mat_names.get(p.material).is_some_and(|x| x == n),
            (None, Some(s)) => p.shape == s,
            (None, None) => true,
        };
        if ok {
            p.highlight = [col[0] / k, col[1] / k, col[2] / k, strength];
            hit.push(p.shape);
        }
    }
    if hit.is_empty() {
        return Err("no shape of that model matches".into());
    }
    Ok(json!({ "model": m.name, "shapes": hit }))
}

fn view_report(app: &App, w: u32, h: u32, tags: &[(String, [f32; 3])]) -> Value {
    let (wf, hf) = (w as f32, h as f32);
    let cam = &app.camera;
    let mut shown = Vec::new();
    if let Some(v) = app.view.as_ref() {
        for m in v.models.iter().filter(|m| m.drawn() && m.triangles > 0) {
            let mut any = false;
            for k in 0..8 {
                let c = [if k & 1 == 0 { m.min[0] } else { m.max[0] }, if k & 2 == 0 { m.min[1] } else { m.max[1] }, if k & 4 == 0 { m.min[2] } else { m.max[2] }];
                let (px, front) = cam.project(c, wf, hf);
                any |= front && px[0] > -wf && px[0] < 2.0 * wf && px[1] > -hf && px[1] < 2.0 * hf;
            }
            if any {
                shown.push(json!(m.name));
            }
        }
    }
    let tags: Vec<Value> = tags
        .iter()
        .enumerate()
        .map(|(i, (text, p))| {
            let (px, front) = cam.project(*p, wf, hf);
            let in_view = front && (0.0..wf).contains(&px[0]) && (0.0..hf).contains(&px[1]);
            json!({ "n": i + 1, "text": text, "pos": v3(*p), "pixel": [px[0].round(), px[1].round()], "in_view": in_view })
        })
        .collect();
    json!({ "camera": camera_json(cam), "size": [w, h], "models_in_view": shown, "tags": tags })
}

fn size_of(b: &Value, key: &str, default: [u32; 2]) -> [u32; 2] {
    let w = b.get(key).and_then(|s| s.get(0)).and_then(|x| x.as_u64());
    let h = b.get(key).and_then(|s| s.get(1)).and_then(|x| x.as_u64());
    match (w, h) {
        (Some(w), Some(h)) => [(w as u32).clamp(16, 4096), (h as u32).clamp(16, 4096)],
        _ => default,
    }
}

fn snapshot(app: &mut App, rs: &RenderState, link: &Link, id: &str, b: &Value, images: &mut Vec<String>) -> Res {
    if let Some(c) = b.get("camera") {
        apply_camera(&mut app.camera, c)?;
    }
    let w = b.get("width").and_then(|x| x.as_u64()).unwrap_or(1024).clamp(16, 4096) as u32;
    let h = b.get("height").and_then(|x| x.as_u64()).unwrap_or(768).clamp(16, 4096) as u32;
    let tags: Vec<(String, [f32; 3])> = b
        .get("tags")
        .and_then(|t| t.as_array())
        .map(|a| a.iter().filter_map(|t| Some((t.get("text").and_then(|s| s.as_str()).unwrap_or("").to_string(), f32s::<3>(t.get("pos"))?))).collect())
        .unwrap_or_default();
    let fe = crate::frame_env_full(&app.env, &app.cols, &mut app.wsim, app.view.as_ref(), &app.camera, [w, h]);
    let mut look = fe.look(&app.env, &app.camera, !app.hide_sky, !app.no_bloom, &app.btis, app.player.cloud, app.player.kumo);
    look.grid = (!app.create.hide_grid).then(|| crate::create::grid_lines(&app.camera));
    let view = app.view.as_mut().ok_or("nothing is open")?;
    let px = view.render_image(rs, [w, h], &look);
    let mut img = Image { w, h, px };
    for (i, (_, p)) in tags.iter().enumerate() {
        let (q, front) = app.camera.project(*p, w as f32, h as f32);
        if front {
            img.marker(i + 1, q[0], q[1]);
        }
    }
    let path = link.image_path(id, 1);
    link::write_image(&img, &path)?;
    images.push(file_name_of(&path));
    app.last_snapshot = Some([w, h]);
    Ok(view_report(app, w, h, &tags))
}

fn file_name_of(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn sheet(app: &mut App, rs: &RenderState, link: &Link, id: &str, b: &Value, images: &mut Vec<String>) -> Res {
    let views = b.get("views").and_then(|v| v.as_array()).ok_or("sheet needs \"views\": a list of cameras")?;
    if views.is_empty() || views.len() > 64 {
        return Err("sheet takes 1 to 64 views".into());
    }
    let [cw, ch] = size_of(b, "size", [480, 360]);
    let cols = b.get("cols").and_then(|c| c.as_u64()).map(|c| c as usize).unwrap_or_else(|| (views.len() as f32).sqrt().ceil() as usize).clamp(1, views.len());
    let rows = views.len().div_ceil(cols);
    let gap = 4;
    let mut out = Image::new(cols as u32 * (cw + gap) + gap, rows as u32 * (ch + gap) + gap, [20, 20, 20]);
    let keep = app.camera.clone();
    let mut cells = Vec::new();
    for (i, v) in views.iter().enumerate() {
        let mut cam = keep.clone();
        if let Err(e) = apply_camera(&mut cam, v) {
            app.camera = keep;
            return Err(format!("view {}: {e}", i + 1));
        }
        let fe = crate::frame_env_full(&app.env, &app.cols, &mut app.wsim, app.view.as_ref(), &cam, [cw, ch]);
        let mut look = fe.look(&app.env, &cam, !app.hide_sky, !app.no_bloom, &app.btis, app.player.cloud, app.player.kumo);
        look.grid = (!app.create.hide_grid).then(|| crate::create::grid_lines(&cam));
        let view = app.view.as_mut().ok_or("nothing is open")?;
        let px = view.render_image(rs, [cw, ch], &look);
        let cell = Image { w: cw, h: ch, px };
        let (x, y) = ((i % cols) as u32 * (cw + gap) + gap, (i / cols) as u32 * (ch + gap) + gap);
        out.paste(&cell, x as i32, y as i32);
        let (tw, th) = Image::number_size(i + 1, 3);
        out.rect(x as i32, y as i32, tw + 10, th + 10, [0, 0, 0]);
        out.number(i + 1, x as i32 + 5, y as i32 + 5, 3, [255, 220, 40]);
        cells.push(json!({ "n": i + 1, "label": v.get("label").cloned().unwrap_or(Value::Null), "camera": camera_json(&cam) }));
    }
    app.camera = keep;
    let path = link.image_path(id, 1);
    link::write_image(&out, &path)?;
    images.push(file_name_of(&path));
    Ok(json!({ "cells": cells, "cols": cols, "cell_size": [cw, ch] }))
}

fn pick(app: &App, b: &Value) -> Res {
    let x = num(b, "x").ok_or("pick needs \"x\" and \"y\" (pixels)")?;
    let y = num(b, "y").ok_or("pick needs \"x\" and \"y\" (pixels)")?;
    let [w, h] = size_of(b, "size", app.last_snapshot.unwrap_or([1024, 768]));
    let w = num(b, "width").map(|v| v as u32).unwrap_or(w);
    let h = num(b, "height").map(|v| v as u32).unwrap_or(h);
    let view = app.view.as_ref().ok_or("nothing is open")?;
    let (o, d) = app.camera.ray(x, y, w as f32, h as f32);
    let Some((mi, pi, ti, dist)) = view.pick(o, d) else {
        return Ok(json!({ "hit": false, "size": [w, h] }));
    };
    let m = &view.models[mi];
    let p = &m.parts()[pi];
    let pos = [o[0] + d[0] * dist, o[1] + d[1] * dist, o[2] + d[2] * dist];
    let t = &p.triangles()[ti * 3..ti * 3 + 3];
    let mat = &m.bmd.materials[p.material];
    let textures: Vec<&str> = mat.tex_no.iter().flatten().filter_map(|&t| m.bmd.texture_names.get(t as usize)).map(|s| s.as_str()).collect();
    Ok(json!({
        "hit": true, "size": [w, h], "model": m.name, "shape": p.shape, "material": mat.name, "textures": textures,
        "triangle": ti, "corners": [v3(t[0]), v3(t[1]), v3(t[2])], "position": v3(pos), "distance": r1(dist),
    }))
}

fn report(app: &App, b: &Value) -> Res {
    let with_mats = b.get("materials").and_then(|m| m.as_bool()).unwrap_or(false);
    let only = b.get("model").and_then(|m| m.as_str());
    let view = app.view.as_ref().ok_or("nothing is open")?;
    let pick_one = match only {
        Some(n) => Some(find(app, n)?),
        None => None,
    };
    let models: Vec<Value> = view
        .models
        .iter()
        .enumerate()
        .filter(|(i, _)| pick_one.is_none_or(|p| p == *i))
        .map(|(_, m)| {
            let mut o = json!({
                "name": m.name, "visible": m.visible, "sky": m.sky, "drawn": m.drawn(), "triangles": m.triangles,
                "shapes": m.bmd.shapes.len(), "materials": m.bmd.materials.len(), "textures": m.bmd.texture_names.len(),
                "joints": m.bmd.joints.len(), "min": v3(m.min), "max": v3(m.max),
            });
            if with_mats {
                let mats: Vec<Value> = m
                    .bmd
                    .materials
                    .iter()
                    .enumerate()
                    .map(|(i, mat)| {
                        let tex: Vec<Value> = mat
                            .tex_no
                            .iter()
                            .flatten()
                            .filter_map(|&t| m.bmd.texture_names.get(t as usize))
                            .map(|n| json!({ "name": n, "stage_copy": app.texc.contains_key(&n.to_ascii_lowercase()) }))
                            .collect();
                        let shapes: Vec<usize> = m.parts().iter().filter(|p| p.material == i).map(|p| p.shape).collect();
                        let translucent = m.parts().iter().any(|p| p.material == i && p.translucent);
                        json!({ "index": i, "name": mat.name, "textures": tex, "shapes": shapes, "translucent": translucent })
                    })
                    .collect();
                o["material_list"] = json!(mats);
            }
            o
        })
        .collect();
    Ok(json!({ "models": models, "stage_textures": app.texc.len(), "camera": camera_json(&app.camera) }))
}

fn measure(b: &Value) -> Res {
    let a = f32s::<3>(b.get("a")).ok_or("measure needs \"a\" and \"b\" as [x, y, z]")?;
    let c = f32s::<3>(b.get("b")).ok_or("measure needs \"a\" and \"b\" as [x, y, z]")?;
    let d = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    Ok(json!({ "distance": r1(len), "delta": v3(d), "horizontal": r1((d[0] * d[0] + d[2] * d[2]).sqrt()) }))
}

fn set_env(app: &mut App, b: &Value) -> Res {
    let e = &mut app.env;
    if let Some(h) = num(b, "hour") {
        e.hour = h;
    }
    let int = |k: &str| b.get(k).and_then(|v| v.as_u64()).map(|v| v as usize);
    let flag = |k: &str| b.get(k).and_then(|v| v.as_bool());
    if let Some(v) = int("pat") {
        e.pat = v;
    }
    if let Some(v) = int("layer") {
        e.layer = v.min(14);
        e.read_placements();
    }
    if let Some(v) = int("room") {
        e.room = v;
    }
    if let Some(v) = int("date") {
        e.date = v as u32;
    }
    if let Some(v) = int("season") {
        e.season = v as u32;
    }
    if let Some(v) = flag("fog") {
        e.fog = v;
    }
    let fog_start = num(b, "fog_start");
    let fog_end = num(b, "fog_end");
    let mut fog_changed = None;
    if fog_start.is_some() || fog_end.is_some() {
        if let (Some(a), Some(z)) = (fog_start, fog_end) {
            if z <= a {
                return Err("fog_end must be further than fog_start".into());
            }
        }
        let only: Option<Vec<usize>> = b.get("palettes").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as usize)).collect());
        let n = e.set_fog(fog_start, fog_end, only.as_deref());
        if n == 0 {
            return Err("no stage file with palettes is open (open the STG_00.arc)".into());
        }
        fog_changed = Some(n);
    }
    if let Some(v) = flag("sunmoon") {
        e.sunmoon = v;
    }
    if let Some(v) = flag("on") {
        e.on = v;
    }
    let w = &mut e.weather;
    if let Some(v) = b.get("rain").and_then(|v| v.as_u64()) {
        w.rain = v as u32;
    }
    if let Some(v) = b.get("snow").and_then(|v| v.as_u64()) {
        w.snow = v as u32;
    }
    if let Some(v) = flag("blizzard") {
        w.blizzard = v;
    }
    if let Some(v) = flag("splash") {
        w.no_splash = !v;
    }
    if let Some(h) = b.get("rain_holes").and_then(|v| v.as_array()) {
        w.rain_holes = h.iter().filter_map(|x| Some([x.get("x")?.as_f64()?, x.get("z")?.as_f64()?, x.get("r")?.as_f64()?])).collect();
    }
    if let Some(v) = flag("lens") {
        e.lens = v;
    }
    if let Some(v) = flag("actor_light") {
        e.actor_light = v;
    }
    if let Some(v) = flag("skyfx") {
        e.skyfx = v;
    }
    if let Some(v) = flag("senses") {
        e.senses = v;
    }
    if let Some(v) = flag("lantern") {
        e.lantern = v;
    }
    if let Some(v) = flag("lake_dry") {
        e.lake_dry = v;
    }
    if let Some(t) = flag("twilight") {
        if b.get("layer").is_none() && t != e.twilight {
            e.layer = if t { 14 } else { 0 };
        }
        e.twilight = t;
    }
    if let Some(n) = b.get("stage_name").and_then(|v| v.as_str()) {
        e.stage_name = n.to_ascii_uppercase();
    }
    if let Some(v) = flag("sky") {
        app.hide_sky = !v;
    }
    if let Some(v) = flag("bloom") {
        app.no_bloom = !v;
    }
    let e = &app.env;
    let st = e.state();
    Ok(json!({
        "stage": e.stage.as_ref().map(|s| s.name.clone()), "stage_name": e.stage_name, "rooms": e.rooms.keys().collect::<Vec<_>>(),
        "hour": e.hour, "pat": e.pat, "layer": e.layer, "room": e.room, "fog": e.fog, "sunmoon": e.sunmoon, "twilight": e.twilight,
        "has_sun": e.has_sun, "sky": !app.hide_sky, "bloom": !app.no_bloom,
        "fog_changed_palettes": fog_changed,
        "fog_table": e.fog_table().iter().map(|(t, i, a, z)| json!({"chunk": t, "palette": i, "start": a, "end": z})).collect::<Vec<_>>(),
        "state": st.map(|s| json!({ "palettes": s.pids, "ratio": s.ratio, "psel": s.psel, "fog": [s.p.fog_start_z, s.p.fog_end_z],
            "fog_col": s.p.fog_col, "actor_amb": s.p.actor_amb_col, "bg_amb0": s.p.bg_amb_col[0], "sun_light": s.p.plight[0],
            "sky_col": s.s.as_ref().map(|v| v.sky_col) })),
    }))
}

fn anim_cmd(app: &mut App, b: &Value) -> Res {
    if let (Some(model), Some(an)) = (b.get("model").and_then(|v| v.as_str()), b.get("play_anim").and_then(|v| v.as_str())) {
        let mi = find(app, model)?;
        let ai = app.player.list.iter().position(|a| a.name == an || a.name.ends_with(an)).ok_or_else(|| format!("no animation \"{an}\" loaded"))?;
        let f = app.player.frame;
        let v = app.view.as_mut().ok_or("nothing is open")?;
        let m = &mut v.models[mi];
        let kind = std::mem::discriminant(&app.player.list[ai].kind);
        let list = &app.player.list;
        m.playing.retain(|&o| std::mem::discriminant(&list[o].kind) != kind);
        m.playing.push(ai);
        crate::anim::apply(&mut m.bmd, &mut m.anim, &app.player.list[ai], f);
    }
    if let Some(s) = num(b, "speed") {
        app.player.speed = s;
    }
    if let Some(p) = b.get("play").and_then(|v| v.as_bool()) {
        app.player.playing = p;
        if p && app.player.speed == 0.0 {
            app.player.speed = 1.0;
        }
    }
    if let Some(f) = num(b, "frame") {
        app.set_frame(f);
    }
    let bound: Vec<Value> = app
        .view
        .as_ref()
        .map(|v| v.models.iter().filter(|m| !m.playing.is_empty()).map(|m| json!({ "model": m.name, "anims": m.playing.iter().map(|&i| app.player.list[i].name.clone()).collect::<Vec<_>>() })).collect())
        .unwrap_or_default();
    Ok(json!({ "playing": app.player.playing, "frame": app.player.frame, "speed": app.player.speed, "loaded": app.player.list.iter().map(|a| a.name.clone()).collect::<Vec<_>>(), "bound": bound }))
}

fn place_json(env: &crate::env::Env, k: usize) -> Value {
    let p = &env.place[k];
    let dzs = env.all_dz();
    let a = crate::place::actor_entry(&p.name);
    json!({
        "index": k, "file": dzs.get(p.dz).map(|d| d.name.clone()), "list": p.tag, "entry": p.i, "name": p.name,
        "params": format!("0x{:08x}", p.params), "pos": v3(p.pos),
        "angle": p.rot.iter().map(|&v| r1(v as f32 * 180.0 / 32768.0)).collect::<Vec<_>>(),
        "set_id": p.set_id, "scale": p.scale,
        "actor": a.map(|a| json!({ "code": a.file, "proc": a.proc, "archives": crate::place::actor_arcs(&p.name), "models": a.bmds })),
    })
}

fn place_cmd(app: &mut App, b: &Value) -> Res {
    if let Some(v) = b.get("show").and_then(|v| v.as_bool()) {
        app.env.place_show = v;
    }
    if b.get("clear_selection").and_then(|v| v.as_bool()) == Some(true) {
        app.env.place_sel = None;
    }
    if let Some(sv) = b.get("select") {
        let env = &app.env;
        let k = if let Some(i) = sv.as_u64() {
            Some(i as usize)
        } else if let Some(n) = sv.get("name").and_then(|v| v.as_str()) {
            env.place.iter().position(|p| p.name == n)
        } else {
            let file = sv.get("file").and_then(|v| v.as_str()).unwrap_or("");
            let tag = sv.get("list").and_then(|v| v.as_str()).unwrap_or("");
            let i = sv.get("entry").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let dzs = env.all_dz();
            env.place.iter().position(|p| p.tag == tag && p.i == i && dzs.get(p.dz).is_some_and(|d| d.name.ends_with(file)))
        };
        let k = k.filter(|&k| k < env.place.len()).ok_or("no such placement")?;
        let p = &env.place[k];
        app.env.place_sel = Some((p.dz, p.tag.clone(), p.i));
    }
    if let Some(a) = b.get("add") {
        let tag = a.get("list").and_then(|v| v.as_str()).ok_or("add needs a list (e.g. ACTR)")?.to_string();
        let name = a.get("name").and_then(|v| v.as_str()).ok_or("add needs a name")?.to_string();
        let names: Vec<String> = app.env.all_dz().iter().map(|d| d.name.clone()).collect();
        let di = match a.get("file") {
            Some(Value::Number(n)) => n.as_u64().map(|v| v as usize),
            Some(Value::String(f)) => names.iter().position(|n| n.ends_with(f.as_str())),
            _ => names.iter().position(|_| true),
        }
        .filter(|&i| i < names.len())
        .ok_or("no such stage/room file")?;
        let pos = f32s::<3>(a.get("pos")).unwrap_or(app.camera.target);
        let params = match a.get("params") {
            Some(Value::String(h)) => u32::from_str_radix(h.trim_start_matches("0x"), 16).map_err(|e| e.to_string())?,
            Some(Value::Number(n)) => n.as_u64().unwrap_or(0xFFFF_FFFF) as u32,
            _ => 0xFFFF_FFFF,
        };
        let dz = app.env.dz_mut(di).ok_or("no such file")?;
        crate::place::add(dz, &tag, &name, pos, params)?;
        let n = dz.chunks[&tag].count;
        app.env.read_placements();
        app.env.place_sel = Some((di, tag, n - 1));
    }
    let sel = app.env.selected();
    if let Some(sv) = b.get("set") {
        let k = sel.ok_or("nothing is selected")?;
        let mut p = app.env.place[k].clone();
        if let Some(n) = sv.get("name").and_then(|v| v.as_str()) {
            p.name = n.chars().take(8).collect();
        }
        match sv.get("params") {
            Some(Value::String(h)) => p.params = u32::from_str_radix(h.trim_start_matches("0x"), 16).map_err(|e| e.to_string())?,
            Some(Value::Number(n)) => p.params = n.as_u64().unwrap_or(0) as u32,
            _ => {}
        }
        if let Some(v) = f32s::<3>(sv.get("pos")) {
            p.pos = v;
        }
        if let Some(v) = f32s::<3>(sv.get("angle")) {
            p.rot = v.map(|d| (d * 32768.0 / 180.0).round() as i32 as i16);
        }
        if let (Some(v), true) = (f32s::<3>(sv.get("scale")), p.scale.is_some()) {
            p.scale = Some(v.map(|x| x.clamp(0.0, 255.0) as u8));
        }
        if let Some(v) = sv.get("set_id").and_then(|v| v.as_u64()) {
            p.set_id = (v & 0xFFFF) as u16;
        }
        let dz = app.env.dz_mut(p.dz).ok_or("no such file")?;
        crate::place::write(dz, &p);
        app.env.place[k] = p;
    }
    if b.get("duplicate").and_then(|v| v.as_bool()) == Some(true) {
        let k = sel.ok_or("nothing is selected")?;
        let p = app.env.place[k].clone();
        let dz = app.env.dz_mut(p.dz).ok_or("no such file")?;
        crate::place::duplicate(dz, &p);
        let n = dz.chunks[&p.tag].count;
        app.env.read_placements();
        app.env.place_sel = Some((p.dz, p.tag, n - 1));
    }
    if b.get("delete").and_then(|v| v.as_bool()) == Some(true) {
        let k = sel.ok_or("nothing is selected")?;
        let p = app.env.place[k].clone();
        let dz = app.env.dz_mut(p.dz).ok_or("no such file")?;
        crate::place::delete(dz, &p);
        app.env.place_sel = None;
        app.env.read_placements();
    }
    if b.get("look").and_then(|v| v.as_bool()) == Some(true) {
        let k = app.env.selected().ok_or("nothing is selected")?;
        app.camera.target = app.env.place[k].pos;
        app.camera.distance = 600.0;
    }
    let env = &app.env;
    let sel = env.selected();
    let list = b.get("list").and_then(|v| v.as_bool()).unwrap_or(false);
    let mut inst: Vec<Value> = Vec::new();
    if let Some(v) = app.view.as_ref() {
        for (mi, ins) in v.inst.iter().enumerate() {
            if ins.iter().any(|i| i.xf.is_some()) {
                inst.push(json!({ "model": v.models[mi].name, "drawn": ins.len() }));
            }
        }
    }
    Ok(json!({
        "show": env.place_show, "layer": env.layer, "count": env.place.len(),
        "selected": sel.map(|k| place_json(env, k)),
        "changed_files": env.all_dz().iter().filter(|d| d.dirty).map(|d| d.name.clone()).collect::<Vec<_>>(),
        "placed_models": inst,
        "list": if list { Value::Array((0..env.place.len()).map(|k| place_json(env, k)).collect()) } else { Value::Null },
    }))
}

fn extras_cmd(app: &mut App, b: &Value) -> Res {
    let x = &mut app.env.extras;
    match b.get("link") {
        Some(Value::Null) => x.link = None,
        Some(l) => {
            let pos = f32s::<3>(l.get("pos")).ok_or("link needs pos")?;
            x.link = Some((pos, l.get("yaw").and_then(|v| v.as_i64()).unwrap_or(0) as i16));
        }
        None => {}
    }
    if let Some(Value::Array(a)) = b.get("mods") {
        x.mods = a
            .iter()
            .filter_map(|m| {
                Some(crate::place::ModActor {
                    arc: m.get("arc")?.as_str()?.to_string(),
                    pos: f32s::<3>(m.get("pos"))?,
                    yaw: m.get("yaw").and_then(|v| v.as_i64()).unwrap_or(0) as i16,
                    scale: m.get("scale").and_then(|v| v.as_f64()).map(|v| v as f32),
                    light_from: f32s::<3>(m.get("light_from")),
                })
            })
            .collect();
    }
    if let Some(Value::Array(a)) = b.get("lights") {
        x.lights = a
            .iter()
            .filter_map(|l| {
                Some(crate::place::ModLight {
                    name: l.get("name").and_then(|v| v.as_str()).unwrap_or("light").to_string(),
                    pos: f32s::<3>(l.get("pos"))?,
                    pl_pow: l.get("pl_pow").and_then(|v| v.as_f64()).map(|v| v as f32),
                    col: f32s::<3>(l.get("col")),
                })
            })
            .collect();
    }
    if let Some(v) = b.get("light_check").and_then(|v| v.as_bool()) {
        x.light_check = v;
    }
    if let Some(v) = b.get("wall_slots").and_then(|v| v.as_u64()) {
        x.wall_slots = v as usize;
    }
    match b.get("game_cam") {
        Some(Value::Null) => x.game_cam = None,
        Some(v) => x.game_cam = f32s::<3>(Some(v)),
        None => {}
    }
    if let Some(f) = b.get("follow_link") {
        let (pos, yaw) = x.link.ok_or("no link set")?;
        let dist = f.get("dist").and_then(|v| v.as_f64()).unwrap_or(450.0) as f32;
        let up = f.get("up").and_then(|v| v.as_f64()).unwrap_or(200.0) as f32;
        let a = yaw as f32 * std::f32::consts::PI / 32768.0;
        let eye = [pos[0] - a.sin() * dist, pos[1] + up, pos[2] - a.cos() * dist];
        app.camera.look(eye, [pos[0], pos[1] + 100.0, pos[2]]);
    }
    let x = &app.env.extras;
    let ge = x.game_cam.unwrap_or_else(|| app.camera.eye());
    let picks = crate::place::wall_light_picks(x, ge);
    Ok(json!({
        "link": x.link.map(|(p, y)| json!({ "pos": v3(p), "yaw": y })),
        "mods": x.mods.len(),
        "lights": x.lights.iter().enumerate().map(|(i, l)| json!({
            "name": l.name, "pos": v3(l.pos), "on": picks.contains(&i),
            "camera": r1(crate::place::dist(l.pos, ge)),
            "link": x.link.map(|(p, _)| r1(crate::place::dist(l.pos, p))),
        })).collect::<Vec<_>>(),
        "walls_lit_by": picks.iter().map(|&i| x.lights[i].name.clone()).collect::<Vec<_>>(),
        "camera_to_link": x.link.map(|(p, _)| r1(crate::place::dist(p, ge))),
        "light_check": x.light_check,
    }))
}

fn save_cmd(app: &mut App, b: &Value) -> Res {
    let want = b.get("archive").and_then(|v| v.as_str()).ok_or("save needs an archive (its name or ending)")?;
    let out = b.get("path").and_then(|v| v.as_str()).ok_or("save needs a path to write to")?;
    let name = app.archives.iter().map(|(n, _)| n.clone()).find(|n| n.ends_with(want)).ok_or_else(|| format!("no archive ending in {want}"))?;
    let (changed, checklist) = app.save_archive(&name, std::path::Path::new(out))?;
    Ok(json!({ "archive": name, "path": out, "changed_files": changed, "checklist": checklist }))
}

fn project_cmd(app: &mut App, b: &Value) -> Res {
    if let Some(m) = b.get("model").and_then(|m| m.as_str()) {
        if app.shape.session.as_ref().map(|s| s.model.as_str()) != Some(m) {
            crate::shape::begin(app, m)?;
        }
    }
    if let Some(p) = b.get("picture").and_then(|p| p.as_str()) {
        crate::projtab::load_picture(app, std::path::Path::new(p))?;
    }
    if let Some(s) = app.project.stencil.as_mut() {
        if let Some(c) = f32s::<2>(b.get("center")) {
            s.center = c;
        }
        if let Some(v) = num(b, "size") {
            s.size = v.clamp(0.001, 50.0);
        }
        if let Some(v) = num(b, "angle") {
            s.angle = v.to_radians();
        }
        if let Some(v) = num(b, "aspect") {
            s.aspect = v.clamp(0.01, 100.0);
        }
        if let Some(v) = num(b, "opacity") {
            s.opacity = v.clamp(0.0, 1.0);
        }
        if let Some(v) = b.get("flip_x").and_then(|v| v.as_bool()) {
            s.flip_x = v;
        }
        if let Some(v) = b.get("flip_y").and_then(|v| v.as_bool()) {
            s.flip_y = v;
        }
    }
    let o = &mut app.project.opts;
    if let Some(v) = num(b, "max_angle") {
        o.max_angle = v.clamp(1.0, 89.9);
    }
    if let Some(v) = b.get("fade").and_then(|v| v.as_bool()) {
        o.fade = v;
    }
    if let Some(v) = num(b, "padding") {
        o.padding = v.clamp(0.0, 32.0) as u32;
    }
    if let Some(v) = b.get("only_picked").and_then(|v| v.as_bool()) {
        app.project.only_picked = v;
    }
    if let Some(v) = b.get("protect_picked").and_then(|v| v.as_bool()) {
        app.project.protect_picked = v;
    }
    let stamped = if b.get("stamp").and_then(|v| v.as_bool()) == Some(true) {
        let w = num(b, "width").unwrap_or(app.project.view_size[0]);
        let h = num(b, "height").unwrap_or(app.project.view_size[1]);
        Some(crate::projtab::stamp(app, w, h)?)
    } else {
        None
    };
    let st = app.project.stencil.as_ref().map(|s| json!({
        "picture": app.project.name, "size_px": [s.width, s.height], "center": s.center, "size": s.size,
        "angle": r1(s.angle.to_degrees()), "aspect": s.aspect, "opacity": s.opacity, "flip_x": s.flip_x, "flip_y": s.flip_y,
    }));
    Ok(json!({
        "model": app.shape.session.as_ref().map(|s| s.model.clone()),
        "stencil": st,
        "options": { "max_angle": app.project.opts.max_angle, "fade": app.project.opts.fade, "padding": app.project.opts.padding, "only_picked": app.project.only_picked, "protect_picked": app.project.protect_picked },
        "camera": camera_json(&app.camera),
        "stamped": stamped,
    }))
}

fn session_json(app: &App) -> Value {
    match app.shape.session.as_ref() {
        Some(s) => json!({ "model": s.model, "points": s.mesh.points.len(), "faces": s.mesh.tris.len(), "picked_points": s.mesh.selected_count(), "picked_faces": s.mesh.selected_faces().len(), "seams": s.mesh.seams.len(), "undo": s.history.can_undo(), "joints": s.bmd.joints.len(), "select_mode": format!("{:?}", s.mesh.mode) }),
        None => Value::Null,
    }
}

fn v3s(b: &Value, k: &str) -> Vec<[f32; 3]> {
    b.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| f32s::<3>(Some(x))).collect()).unwrap_or_default()
}

fn tab_cmd(app: &mut App, b: &Value) -> Res {
    let n = b.get("name").and_then(|v| v.as_str()).ok_or("tab needs a name")?;
    let t = crate::Tab::ALL.into_iter().find(|t| t.label().eq_ignore_ascii_case(n)).ok_or_else(|| format!("no tab {n}"))?;
    app.tab = t;
    Ok(json!({ "tab": t.label() }))
}

fn check_cmd(app: &mut App, b: &Value) -> Res {
    let m = b.get("model").and_then(|v| v.as_str()).ok_or("check needs a model (see report)")?;
    let bytes = match app.shape.session.as_ref().filter(|s| s.model == m) {
        Some(s) => s.bytes()?,
        None => {
            let i = find(app, m)?;
            app.view.as_ref().map(|v| v.models[i].file.as_ref().clone()).ok_or("nothing is open")?
        }
    };
    let problems = cubify_formats::check::problems(&bytes).map_err(|e| e.to_string())?;
    let (_, rep) = cubify_formats::check::failsafe(&bytes, None).map_err(|e| e.to_string())?;
    Ok(json!({ "model": m, "problems": problems, "would_fix": rep.fixed, "left": rep.left, "notes": rep.notes }))
}

fn help_cmd(app: &mut App, b: &Value) -> Res {
    if let Some(o) = b.get("open").and_then(|v| v.as_bool()) {
        app.help.open = o;
    }
    match b.get("page").and_then(|v| v.as_str()) {
        Some(p) if p.eq_ignore_ascii_case("icons") => app.help.page = crate::help::Page::Icons,
        Some(p) if p.eq_ignore_ascii_case("hotkeys") => app.help.page = crate::help::Page::Hotkeys,
        Some(p) if p.eq_ignore_ascii_case("guide") => app.help.page = crate::help::Page::Guide,
        Some(p) => return Err(format!("no help page {p} (guide, hotkeys, icons)")),
        None => {}
    }
    if let Some(n) = b.get("guide_page").and_then(|v| v.as_u64()) {
        let n = n as usize;
        if n == 0 || n > crate::guide::PAGES.len() {
            return Err(format!("the guide has pages 1 to {}", crate::guide::PAGES.len()));
        }
        app.help.guide = n - 1;
        app.help.contents = false;
    }
    let g = app.help.guide.min(crate::guide::PAGES.len() - 1);
    Ok(json!({ "open": app.help.open, "guide_page": g + 1, "guide_pages": crate::guide::PAGES.len(), "guide_title": crate::guide::PAGES[g].title }))
}

fn edit_cmd(app: &mut App, b: &Value) -> Res {
    if b.get("stop").and_then(|v| v.as_bool()) == Some(true) {
        app.shape.session = None;
        return Ok(json!({ "editing": null }));
    }
    let m = b.get("model").and_then(|v| v.as_str()).ok_or("edit needs a model (see report)")?;
    crate::shape::begin(app, m)?;
    Ok(session_json(app))
}

fn shape_cmd(app: &mut App, b: &Value) -> Res {
    if app.shape.session.is_none() {
        return Err("edit a model first".into());
    }
    let mut extra = Value::Null;
    match b.get("select") {
        Some(Value::String(op)) => crate::shape::select_op(app, op),
        Some(spec @ Value::Object(_)) => extra = crate::shapex::select(app, spec)?,
        _ => {}
    }
    if ["move", "rotate", "scale", "set"].iter().any(|k| b.get(*k).is_some()) {
        extra = crate::shapex::transform(app, b)?;
    }
    match (b.get("tool").and_then(|v| v.as_str()), b.get("fill_shape").and_then(|v| v.as_u64())) {
        (Some("Fill"), Some(sh)) => {
            let s = app.shape.session.as_mut().expect("session");
            crate::shape::record(s, "Fill");
            let (n, followed) = cubify_mesh::tools::fill_report(&mut s.mesh, Some(sh as u32));
            s.changed();
            app.shape.msg = format!("Fill: {n} faces made in shape {sh} ({})", if followed { "along the hole's own edge" } else { "the points don't make one open edge of that shape: sorted round their middle" });
        }
        (Some("Assign material"), _) => {
            let mat = b.get("material").and_then(|v| v.as_str()).ok_or("Assign material needs material (its name in the model; material_import brings one in)")?;
            let from: Option<Vec<String>> = b.get("from").map(|v| match v {
                Value::String(s) => vec![s.clone()],
                Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
                _ => Vec::new(),
            });
            app.shape.msg = format!("Assign material: {}", crate::shape::assign_material(app, mat, from.as_deref())?);
        }
        (Some(t), _) => crate::shape::run_tool(app, t),
        _ => {}
    }
    if b.get("undo").and_then(|v| v.as_bool()) == Some(true) {
        crate::shape::undo(app);
    }
    if b.get("redo").and_then(|v| v.as_bool()) == Some(true) {
        crate::shape::redo(app);
    }
    Ok(json!({ "session": session_json(app), "message": app.shape.msg, "selection": crate::shapex::summary(app), "done": extra.get("done").cloned().unwrap_or(Value::Null) }))
}

fn uv_cmd(app: &mut App, b: &Value) -> Res {
    let op = b.get("op").and_then(|v| v.as_str()).ok_or("uv needs an op")?;
    if app.shape.session.is_none() {
        return Err("edit a model first".into());
    }
    crate::uvtab::run(app, op);
    Ok(json!({ "session": session_json(app), "message": app.shape.msg }))
}

fn paint_cmd(app: &mut App, b: &Value) -> Res {
    use cubify_paint::brush::{self, Tool};
    crate::painttab::sync_model(app);
    let s = app.shape.session.as_ref().ok_or("edit a model first")?;
    let ti = match num(b, "texture") {
        Some(t) => t as usize,
        None => app.paint.tex.or_else(|| (0..s.mesh.tris.len()).find_map(|f| crate::painttab::face_texture(s, f))).ok_or("the model has no textures")?,
    };
    if !crate::painttab::ensure_doc(app, ti) {
        return Err(format!("can't read texture {ti}"));
    }
    app.paint.tex = Some(ti);
    if let Some(t) = b.get("tool").and_then(|v| v.as_str()) {
        app.paint.brush.tool = Tool::ALL.into_iter().find(|x| x.name().eq_ignore_ascii_case(t)).ok_or_else(|| format!("no tool {t}"))?;
    }
    if let Some(c) = f32s::<4>(b.get("color")) {
        app.paint.brush.color = c;
    }
    if let Some(v) = num(b, "opacity") {
        app.paint.brush.opacity = v.clamp(0.0, 1.0);
    }
    if let Some(v) = num(b, "strength") {
        app.paint.brush.strength = v.clamp(0.0, 1.0);
    }
    if let Some(v) = num(b, "hardness") {
        app.paint.hardness = v.clamp(0.0, 1.0);
    }
    crate::painttab::record(app, ti, "Paint (link)");
    if let Some(n) = b.get("new_layer").and_then(|v| v.as_str()) {
        if let Some(d) = app.paint.docs.get_mut(&ti) {
            d.add_layer(n);
        }
    }
    if let Some(p) = b.get("picture").and_then(|v| v.as_str()) {
        let (w, h, rgba) = crate::painttab::decode_picture(std::path::Path::new(p))?;
        if let Some(d) = app.paint.docs.get_mut(&ti) {
            d.add_image(p, w, h, &rgba);
        }
    }
    let brush_s = app.paint.brush.clone();
    let hard = app.paint.hardness;
    let uvs: Vec<[f32; 2]> = b.get("uv").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| f32s::<2>(Some(x))).collect()).unwrap_or_default();
    let world = v3s(b, "world");
    let tris: Vec<brush::SurfaceTri> = if world.is_empty() {
        vec![]
    } else {
        let s = app.shape.session.as_ref().expect("session");
        s.mesh.tris.iter().enumerate().filter(|(f, _)| crate::painttab::face_texture(s, *f) == Some(ti)).map(|(_, t)| brush::SurfaceTri { uv: t.c.map(|c| s.mesh.corners[c as usize].uv[0]), pos: s.mesh.tri_points(t).map(|p| s.mesh.points[p as usize]) }).collect()
    };
    let d = app.paint.docs.get_mut(&ti).expect("doc");
    let mut dabs = 0;
    if !uvs.is_empty() || !world.is_empty() {
        let mut st = brush::Stroke::begin(d, &brush_s, [0.0, 0.0]);
        let r = num(b, "radius").unwrap_or(8.0);
        let mut last: Option<[f32; 2]> = None;
        for u in &uvs {
            let p = [u[0] * d.width as f32, u[1] * d.height as f32];
            let pts = match last {
                Some(l) => brush::stroke_points(l, p, (r * 0.2).max(0.5)),
                None => vec![p],
            };
            for q in pts {
                let w = brush::flat_weights(d.width, d.height, q[0], q[1], r, hard, true);
                st.dab(d, &brush_s, &w, [0.0, 0.0]);
                dabs += 1;
            }
            last = Some(p);
        }
        let r3 = num(b, "radius_3d").unwrap_or(5.0);
        for c in &world {
            let w = brush::surface_weights(d.width, d.height, &tris, *c, r3, hard);
            st.dab(d, &brush_s, &w, [0.0, 0.0]);
            dabs += 1;
        }
    }
    let layers = d.layers.len();
    crate::painttab::bump(app);
    crate::painttab::push(app, true);
    Ok(json!({ "texture": ti, "dabs": dabs, "layers": layers }))
}

fn sculpt_cmd(app: &mut App, b: &Value) -> Res {
    use cubify_mesh::sculpt::{self, Brush};
    let mut set = app.sculpt.settings.clone();
    if let Some(n) = b.get("brush").and_then(|v| v.as_str()) {
        set.brush = Brush::ALL.into_iter().find(|x| x.name().eq_ignore_ascii_case(n)).ok_or_else(|| format!("no brush {n}"))?;
    }
    if let Some(v) = num(b, "radius") {
        set.radius = v.max(1e-4);
    }
    if let Some(v) = num(b, "strength") {
        set.strength = v.clamp(0.0, 1.0);
    }
    if let Some(v) = num(b, "hardness") {
        set.hardness = v.clamp(0.0, 1.0);
    }
    set.invert = b.get("invert").and_then(|v| v.as_bool()).unwrap_or(false);
    if let Some(v) = b.get("symmetry_x").and_then(|v| v.as_bool()) {
        set.symmetry_x = v;
    }
    let view = f32s::<3>(b.get("view")).unwrap_or(app.camera.basis().0);
    let pts = v3s(b, "world");
    let s = app.shape.session.as_mut().ok_or("edit a model first")?;
    crate::shape::record(s, &format!("Sculpt {} (link)", set.brush.name()));
    let mut st = sculpt::Stroke::begin(&s.mesh);
    let mut mask = std::mem::take(&mut app.sculpt.mask);
    let mut moved = 0;
    let mut last: Option<[f32; 3]> = None;
    for c in pts {
        let drag = last.map(|l| [c[0] - l[0], c[1] - l[1], c[2] - l[2]]).unwrap_or([0.0; 3]);
        moved += sculpt::dab(&mut s.mesh, &mut st, &mut mask, &set, c, view, drag);
        last = Some(c);
    }
    app.sculpt.mask = mask;
    s.changed();
    Ok(json!({ "moved": moved, "session": session_json(app) }))
}

fn rig_cmd(app: &mut App, b: &Value) -> Res {
    let mut out = serde_json::Map::new();
    let joint_of = |app: &App, v: &Value| -> Option<usize> {
        let s = app.shape.session.as_ref()?;
        match v {
            Value::String(n) => s.bmd.joints.iter().position(|j| &j.name == n),
            v => v.as_u64().map(|x| x as usize).filter(|&x| x < s.bmd.joints.len()),
        }
    };
    if let Some(l) = b.get("link_whole").and_then(|v| v.as_bool()) {
        app.linkrig.whole = l;
        crate::linkrig::apply(app);
    }
    if let Some(p) = b.get("import_skeleton").and_then(|v| v.as_str()) {
        out.insert("import".into(), json!(crate::rigtab::import_skeleton(app, std::path::Path::new(p))?));
    }
    if b.get("auto").and_then(|v| v.as_bool()) == Some(true) {
        let only = b.get("picked_only").and_then(|v| v.as_bool()).unwrap_or(false);
        out.insert("auto".into(), json!(crate::rigtab::auto(app, only)?));
    }
    if b.get("link_autorig").and_then(|v| v.as_bool()) == Some(true) {
        out.insert("link_autorig".into(), json!(crate::linkrig::auto_rig(app)?));
    }
    if let Some(j) = b.get("joint").and_then(|v| joint_of(app, v)) {
        app.rig.joint = j;
    }
    if b.get("clear_pose").and_then(|v| v.as_bool()) == Some(true) {
        app.rig.pose.clear();
    }
    if let Some(p) = b.get("pose") {
        let j = p.get("joint").and_then(|v| joint_of(app, v)).ok_or("pose needs a joint that exists")?;
        let r = f32s::<3>(p.get("rot")).unwrap_or([0.0; 3]).map(|d| d.to_radians());
        app.rig.pose.insert(j, r);
        app.rig.joint = j;
        app.rig.mode = crate::rigtab::Mode::Pose;
    }
    out.insert("session".into(), session_json(app));
    Ok(Value::Object(out))
}

fn stand_cmd(app: &mut App, b: &Value) -> Res {
    if b.get("off").and_then(|v| v.as_bool()) == Some(true) {
        app.stand.actor = None;
        app.stand.with.clear();
        crate::stand::apply(app);
    }
    if let (Some(m), Some(at)) = (b.get("model").and_then(|v| v.as_str()), f32s::<3>(b.get("at"))) {
        app.stand.choice = Some(m.to_string());
        crate::stand::stand_at(app, m, at)?;
    }
    if let Some(y) = num(b, "yaw") {
        app.stand.yaw = y.to_radians();
    }
    if let Some(v) = b.get("big_view").and_then(|v| v.as_bool()) {
        app.hide_panels = v;
    }
    if let Some(v) = b.get("actor_camera").and_then(|v| v.as_bool()) {
        app.stand.actor_cam = v;
        if v {
            crate::stand::frame_actor(app);
        }
    }
    crate::stand::apply(app);
    Ok(json!({ "actor": app.stand.actor, "with": app.stand.with, "at": app.stand.pos, "yaw": r1(app.stand.yaw.to_degrees()), "actor_camera": app.stand.actor_cam, "camera": camera_json(&app.camera) }))
}

fn collision_cmd(app: &mut App, b: &Value) -> Res {
    let c = &mut app.env.collision;
    if let Some(v) = b.get("show").and_then(|v| v.as_bool()) {
        c.show = v;
    }
    if let Some(v) = b.get("alpha").and_then(|v| v.as_f64()) {
        c.alpha = (v as f32).clamp(0.0, 1.0);
    }
    Ok(json!({ "show": c.show, "alpha": c.alpha, "files": c.files, "triangles": c.triangles() }))
}

fn cull_cmd(app: &mut App, b: &Value) -> Res {
    let model = b.get("model").and_then(|v| v.as_str()).ok_or("cull needs a model name")?;
    let v = app.view.as_ref().ok_or("nothing is open")?;
    let mi = v.models.iter().position(|m| m.name == model).or_else(|| v.models.iter().position(|m| m.name.ends_with(&format!("/{model}")))).ok_or_else(|| format!("no model {model}"))?;
    let mats: Vec<Value> = v.models[mi].bmd.materials.iter().enumerate().map(|(i, m)| json!({ "index": i, "name": m.name, "backface_culling": m.cull == cubify_formats::check::CULL_BACK, "cull": m.cull })).collect();
    let Some(on) = b.get("backface").and_then(|v| v.as_bool()) else {
        return Ok(json!({ "model": model, "materials": mats }));
    };
    let material = match b.get("material") {
        Some(Value::Number(n)) => n.as_u64().ok_or("material: a number or a name")? as usize,
        Some(Value::String(s)) => v.models[mi].bmd.materials.iter().position(|m| &m.name == s).ok_or_else(|| format!("no material {s}"))?,
        _ => return Err("cull needs the material (number or name) and backface: true / false".into()),
    };
    let msg = crate::gui::set_backface(app, mi, material, on)?;
    Ok(json!({ "model": model, "material": material, "backface": on, "message": msg }))
}
