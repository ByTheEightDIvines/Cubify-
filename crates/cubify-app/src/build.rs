use std::path::Path;

use cubify_formats::bmdw::{self, BuildTexture};
use cubify_formats::workshop::{self, part, Part, Shape, Workshop};
use eframe::egui_wgpu::RenderState;
use serde_json::{json, Value};

use crate::App;

type Res = Result<Value, String>;

pub fn model_name(w: &Workshop) -> String {
    format!("build/{}.bmd", w.name)
}

fn f3(v: Option<&Value>) -> Option<[f32; 3]> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32, a[2].as_f64()? as f32])
}

fn num(b: &Value, k: &str) -> Option<f32> {
    b.get(k).and_then(|v| v.as_f64()).map(|v| v as f32)
}

fn color(v: &Value) -> Option<[u8; 4]> {
    if let Some(s) = v.as_str() {
        let s = s.trim().to_ascii_lowercase();
        if let Some(h) = s.strip_prefix('#') {
            let p = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
            return Some([p(0)?, p(2)?, p(4)?, if h.len() >= 8 { p(6)? } else { 255 }]);
        }
        return Some(match s.as_str() {
            "white" => [255, 255, 255, 255],
            "black" => [25, 25, 25, 255],
            "grey" | "gray" => [128, 128, 128, 255],
            "red" => [200, 40, 35, 255],
            "green" => [60, 150, 50, 255],
            "blue" => [45, 80, 190, 255],
            "yellow" => [230, 200, 50, 255],
            "orange" => [230, 120, 30, 255],
            "brown" => [110, 70, 40, 255],
            "dark brown" => [70, 45, 25, 255],
            "tan" => [200, 170, 120, 255],
            "purple" => [120, 60, 160, 255],
            "pink" => [230, 130, 170, 255],
            "gold" => [210, 170, 60, 255],
            "silver" => [190, 190, 200, 255],
            _ => return None,
        });
    }
    let a = v.as_array()?;
    let f: Vec<f64> = a.iter().filter_map(|x| x.as_f64()).collect();
    if f.len() < 3 || f.len() > 4 || f.len() != a.len() {
        return None;
    }
    let k = if f.iter().all(|&x| x <= 1.0) { 255.0 } else { 1.0 };
    let c = |i: usize| (f.get(i).copied().unwrap_or(if k == 255.0 { 1.0 } else { 255.0 }) * k).round().clamp(0.0, 255.0) as u8;
    Some([c(0), c(1), c(2), c(3)])
}

fn shape_of(b: &Value, old: Option<&Shape>) -> Result<Option<Shape>, String> {
    let kind = match b.get("shape").and_then(|s| s.as_str()) {
        Some(k) => k.to_ascii_lowercase(),
        None => match old {
            Some(o) => o.kind().to_string(),
            None => return Ok(None),
        },
    };
    let segs = |k: &str, d: u32| b.get(k).and_then(|v| v.as_u64()).map(|v| v as u32).unwrap_or(d);
    let same = old.filter(|o| o.kind() == kind);
    let size3 = |d: [f32; 3]| -> [f32; 3] {
        f3(b.get("size")).unwrap_or(match same {
            Some(Shape::Box { size }) | Some(Shape::Wedge { size }) => *size,
            _ => d,
        })
    };
    let (or, oh, os) = match same {
        Some(Shape::Cylinder { radius, height, segments }) | Some(Shape::Cone { radius, height, segments }) => (*radius, *height, *segments),
        Some(Shape::Sphere { radius, segments, .. }) => (*radius, 0.0, *segments),
        _ => (25.0, 50.0, 16),
    };
    let s = match kind.as_str() {
        "box" | "cube" => Shape::Box { size: size3([50.0, 50.0, 50.0]) },
        "wedge" | "ramp" => Shape::Wedge { size: size3([50.0, 50.0, 50.0]) },
        "plane" => Shape::Plane {
            size: b.get("size").and_then(|v| v.as_array()).and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])).unwrap_or(match same {
                Some(Shape::Plane { size }) => *size,
                _ => [100.0, 100.0],
            }),
        },
        "cylinder" => Shape::Cylinder { radius: num(b, "radius").unwrap_or(or), height: num(b, "height").unwrap_or(oh), segments: segs("segments", os) },
        "cone" => Shape::Cone { radius: num(b, "radius").unwrap_or(or), height: num(b, "height").unwrap_or(oh), segments: segs("segments", os) },
        "sphere" | "ball" => {
            let rings = match same {
                Some(Shape::Sphere { rings, .. }) => *rings,
                _ => 12,
            };
            Shape::Sphere { radius: num(b, "radius").unwrap_or(or), segments: segs("segments", os), rings: segs("rings", rings) }
        }
        "torus" | "ring" => {
            let (r, t, s, d) = match same {
                Some(Shape::Torus { radius, tube, segments, sides }) => (*radius, *tube, *segments, *sides),
                _ => (30.0, 5.0, 24, 10),
            };
            Shape::Torus { radius: num(b, "radius").unwrap_or(r), tube: num(b, "tube").unwrap_or(t), segments: segs("segments", s), sides: segs("sides", d) }
        }
        other => return Err(format!("unknown shape \"{other}\" (box, cylinder, cone, sphere, plane, wedge, torus)")),
    };
    Ok(Some(s))
}

fn apply(p: &mut Part, b: &Value, shop: &Workshop) -> Result<(), String> {
    if let Some(s) = shape_of(b, Some(&p.shape))? {
        p.shape = s;
    }
    if let Some(v) = f3(b.get("pos")) {
        p.pos = v;
    }
    if let Some(v) = f3(b.get("move")) {
        for k in 0..3 {
            p.pos[k] += v[k];
        }
    }
    if let Some(v) = f3(b.get("rot")) {
        p.rot = v;
    }
    match b.get("scale") {
        Some(Value::Number(n)) => p.scale = [n.as_f64().unwrap_or(1.0) as f32; 3],
        Some(v) => {
            if let Some(s) = f3(Some(v)) {
                p.scale = s;
            }
        }
        None => {}
    }
    if let Some(c) = b.get("color") {
        p.color = color(c).ok_or("color: give [r, g, b], [r, g, b, a], \"#rrggbb\" or a colour name")?;
    }
    match b.get("texture") {
        Some(Value::Null) => p.texture = None,
        Some(Value::String(t)) if t.is_empty() || t == "none" => p.texture = None,
        Some(Value::String(t)) => {
            let known = workshop::BUILTIN.contains(&t.to_ascii_lowercase().as_str()) || shop.textures.iter().any(|x| x.name.eq_ignore_ascii_case(t));
            if !known {
                return Err(format!("no texture \"{t}\": built in are {}; add others with build_texture", workshop::BUILTIN.join(", ")));
            }
            p.texture = Some(t.clone());
        }
        _ => {}
    }
    if let Some(t) = num(b, "tile") {
        p.tile = t;
    }
    if let Some(n) = b.get("name").and_then(|v| v.as_str()) {
        p.name = n.to_string();
    }
    if let Some(h) = b.get("hidden").and_then(|v| v.as_bool()) {
        p.hidden = h;
    }
    Ok(())
}

fn part_json(p: &Part) -> Value {
    let r1 = |x: f32| (x as f64 * 100.0).round() / 100.0;
    let shape = match &p.shape {
        Shape::Box { size } | Shape::Wedge { size } => json!({ "size": size.map(r1) }),
        Shape::Plane { size } => json!({ "size": size.map(r1) }),
        Shape::Cylinder { radius, height, segments } | Shape::Cone { radius, height, segments } => json!({ "radius": r1(*radius), "height": r1(*height), "segments": segments }),
        Shape::Sphere { radius, segments, rings } => json!({ "radius": r1(*radius), "segments": segments, "rings": rings }),
        Shape::Torus { radius, tube, segments, sides } => json!({ "radius": r1(*radius), "tube": r1(*tube), "segments": segments, "sides": sides }),
    };
    json!({
        "id": p.id, "name": p.name, "shape": p.shape.kind(), "dims": shape, "pos": p.pos.map(r1), "rot": p.rot.map(r1),
        "scale": p.scale.map(r1), "color": p.color, "texture": p.texture, "tile": r1(p.tile), "hidden": p.hidden,
    })
}

fn summary(w: &Workshop) -> Value {
    let m = w.to_model();
    let tris: usize = m.meshes.iter().map(|m| m.tris.len()).sum();
    let (u, r) = w.can_undo();
    let b = w.bounds().map(|(lo, hi)| json!({ "min": lo.map(|x| (x * 10.0).round() / 10.0), "max": hi.map(|x| (x * 10.0).round() / 10.0) }));
    json!({ "model": w.name, "parts": w.parts.len(), "triangles": tris, "materials": m.materials.len(), "bounds": b, "undo": u, "redo": r })
}

pub fn refresh(app: &mut App, rs: &RenderState) -> Result<(), String> {
    let Some(w) = app.shop.as_ref() else { return Ok(()) };
    let name = model_name(w);
    if let Some(v) = app.view.as_mut() {
        v.models.retain(|m| !m.name.starts_with("build/"));
    }
    if w.parts.iter().all(|p| p.hidden) {
        return Ok(());
    }
    let bytes = bmdw::write(&w.to_model()).map_err(|e| e.to_string())?;
    app.read_model(name, bytes);
    app.flush(rs);
    Ok(())
}

pub fn load_png(path: &Path, name: &str, max: u32) -> Result<BuildTexture, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(f));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size().ok_or("png too large")?];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width, info.height);
    let ch = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        _ => return Err("unsupported png colour type".into()),
    };
    let pw = |v: u32| v.next_power_of_two().min(max).max(8);
    let (tw, th) = (pw(w), pw(h));
    let mut rgba = vec![0u8; (tw * th * 4) as usize];
    for y in 0..th {
        for x in 0..tw {
            let (sx, sy) = ((x * w / tw).min(w - 1), (y * h / th).min(h - 1));
            let s = ((sy * w + sx) * ch) as usize;
            let px = match ch {
                4 => [buf[s], buf[s + 1], buf[s + 2], buf[s + 3]],
                3 => [buf[s], buf[s + 1], buf[s + 2], 255],
                2 => [buf[s], buf[s], buf[s], buf[s + 1]],
                _ => [buf[s], buf[s], buf[s], 255],
            };
            let d = ((y * tw + x) * 4) as usize;
            rgba[d..d + 4].copy_from_slice(&px);
        }
    }
    Ok(BuildTexture { name: name.to_string(), width: tw as u16, height: th as u16, rgba, wrap: 1 })
}

const HELP: &str = "Build a static model from parts, live in the window. Y is up, units are game units (Link ~160 tall, \
a door ~250), a part's pos is its shape's centre, rot is degrees applied X then Y then Z. build_new {name, cull?: \
none|back}. build_add {shape: box|cylinder|cone|sphere|plane|wedge|torus, size [x,y,z] (box/wedge) or [x,z] (plane), \
radius, height, segments, rings, tube, sides, pos, rot, scale (number or [x,y,z]), color ([r,g,b(,a)] 0-255, \
#rrggbb or a name), texture (wood, planks, stone, brick, metal, fabric, grass, white, or one added with \
build_texture; the colour tints it), tile (units per texture repeat, default 100), name}. build_set {part: id or \
name, any build_add field, move [dx,dy,dz]}. build_delete {part}. build_duplicate {part, pos?/move?/...}. \
build_mirror {part, axis: x|y|z} (a mirrored copy across the model's centre plane). build_list. build_undo / \
build_redo. build_texture {name, path: png}. build_save {path: .bmd} writes the model (checks run first); {path: .arc, \
folder?: bmdr, into?: existing.arc} puts it in a new archive or adds it to a copy of an existing one. \
build_close. Look at it with snapshot / sheet / pick as usual; frame {model: \"build/NAME.bmd\"} frames it.";

pub fn run(app: &mut App, rs: &RenderState, cmd: &str, b: &Value) -> Res {
    if cmd == "build_help" {
        return Ok(json!({ "help": HELP }));
    }
    if cmd == "build_new" {
        let name = b.get("name").and_then(|v| v.as_str()).unwrap_or("model");
        let clean: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        let mut w = Workshop::new(&clean);
        if let Some(c) = b.get("cull").and_then(|v| v.as_str()) {
            w.cull = if c == "back" { 2 } else { 0 };
        }
        app.shop = Some(w);
        refresh(app, rs)?;
        return Ok(json!({ "model": clean, "view_name": format!("build/{clean}.bmd"), "help": HELP }));
    }
    let shop = app.shop.as_mut().ok_or("no model being built: start one with build_new {name}")?;
    let part_key = |b: &Value| -> Option<String> {
        match b.get("part").or_else(|| b.get("id")) {
            Some(Value::Number(n)) => Some(n.to_string()),
            Some(Value::String(s)) => Some(s.clone()),
            _ => None,
        }
    };
    let out = match cmd {
        "build_add" => {
            let s = shape_of(b, None)?.ok_or("build_add needs a shape")?;
            let mut p = part(s);
            apply(&mut p, b, shop)?;
            let id = shop.add(p);
            let k = shop.find(id).expect("just added");
            json!({ "added": part_json(&shop.parts[k]), "total": summary(shop) })
        }
        "build_set" => {
            let key = part_key(b).ok_or("build_set needs part (id or name)")?;
            let k = shop.find_any(&key).ok_or_else(|| format!("no part {key}"))?;
            let mut p = shop.parts[k].clone();
            apply(&mut p, b, shop)?;
            shop.checkpoint();
            shop.parts[k] = p;
            json!({ "part": part_json(&shop.parts[k]), "total": summary(shop) })
        }
        "build_delete" => {
            let key = part_key(b).ok_or("build_delete needs part (id or name)")?;
            let k = shop.find_any(&key).ok_or_else(|| format!("no part {key}"))?;
            shop.checkpoint();
            let p = shop.parts.remove(k);
            json!({ "deleted": p.id, "total": summary(shop) })
        }
        "build_duplicate" => {
            let key = part_key(b).ok_or("build_duplicate needs part (id or name)")?;
            let k = shop.find_any(&key).ok_or_else(|| format!("no part {key}"))?;
            let mut p = shop.parts[k].clone();
            p.name = String::new();
            let mut b2 = b.clone();
            if let Some(o) = b2.as_object_mut() {
                o.remove("part");
                o.remove("id");
            }
            apply(&mut p, &b2, shop)?;
            let id = shop.add(p);
            let k = shop.find(id).expect("just added");
            json!({ "added": part_json(&shop.parts[k]), "total": summary(shop) })
        }
        "build_mirror" => {
            let key = part_key(b).ok_or("build_mirror needs part (id or name)")?;
            let k = shop.find_any(&key).ok_or_else(|| format!("no part {key}"))?;
            let axis = match b.get("axis").and_then(|v| v.as_str()).unwrap_or("x") {
                "x" => 0,
                "y" => 1,
                "z" => 2,
                other => return Err(format!("axis must be x, y or z, not {other}")),
            };
            let mut p = shop.parts[k].clone();
            p.name = String::new();
            p.pos[axis] = -p.pos[axis];
            for a in 0..3 {
                if a != axis {
                    p.rot[a] = -p.rot[a];
                }
            }
            let id = shop.add(p);
            let k = shop.find(id).expect("just added");
            json!({ "added": part_json(&shop.parts[k]), "total": summary(shop) })
        }
        "build_list" => json!({ "parts": shop.parts.iter().map(part_json).collect::<Vec<_>>(), "total": summary(shop) }),
        "build_undo" => {
            let ok = shop.undo();
            json!({ "undone": ok, "total": summary(shop) })
        }
        "build_redo" => {
            let ok = shop.redo();
            json!({ "redone": ok, "total": summary(shop) })
        }
        "build_texture" => {
            let name = b.get("name").and_then(|v| v.as_str()).ok_or("build_texture needs a name")?;
            let path = b.get("path").and_then(|v| v.as_str()).ok_or("build_texture needs a path to a .png")?;
            let max = b.get("max").and_then(|v| v.as_u64()).unwrap_or(256).clamp(8, 1024) as u32;
            let t = load_png(Path::new(path), name, max)?;
            let (w, h) = (t.width, t.height);
            shop.textures.retain(|x| !x.name.eq_ignore_ascii_case(name));
            shop.textures.push(t);
            json!({ "texture": name, "size": [w, h] })
        }
        "build_save" => {
            let path = b.get("path").and_then(|v| v.as_str()).ok_or("build_save needs a path (.bmd)")?;
            let model = shop.to_model();
            let bytes = bmdw::write(&model).map_err(|e| e.to_string())?;
            let (bytes, checklist) = crate::shape::ship(bytes, None)?;
            let back = cubify_formats::bmd::read(&bytes, path).map_err(|e| format!("the written file does not read back: {e}"))?;
            let unbound = back.materials.iter().filter(|m| m.tex_no[0].is_none()).count();
            if unbound > 0 || back.indirect_table_on || back.draw_matrices.len() != 1 {
                return Err("the written file failed its checks; nothing saved".into());
            }
            let tris: usize = model.meshes.iter().map(|m| m.tris.len()).sum();
            let file_name = format!("{}.bmd", shop.name.to_ascii_lowercase());
            if path.to_ascii_lowercase().ends_with(".arc") {
                let folder = b.get("folder").and_then(|v| v.as_str()).unwrap_or("bmdr").trim_matches('/').to_ascii_lowercase();
                let inner = format!("{folder}/{file_name}");
                let out = match b.get("into").and_then(|v| v.as_str()) {
                    Some(src) => {
                        let raw = std::fs::read(src).map_err(|e| format!("{src}: {e}"))?;
                        let arc = cubify_formats::rarc::read(&raw).map_err(|e| format!("{src}: {e}"))?;
                        cubify_formats::rarc::with_files(&arc, &cubify_formats::rarc::root_name(&arc), &[(inner.clone(), bytes.clone())]).map_err(|e| e.to_string())?
                    }
                    None => cubify_formats::rarc::build(&shop.name, &[(inner.clone(), bytes.clone())]).map_err(|e| e.to_string())?,
                };
                std::fs::write(path, &out).map_err(|e| format!("{path}: {e}"))?;
                json!({ "saved": path, "archive_bytes": out.len(), "model_in_archive": inner, "triangles": tris, "materials": model.materials.len(), "textures": back.texture_names, "checklist": checklist })
            } else {
                std::fs::write(path, &bytes).map_err(|e| format!("{path}: {e}"))?;
                json!({ "saved": path, "bytes": bytes.len(), "triangles": tris, "materials": model.materials.len(), "textures": back.texture_names, "checklist": checklist })
            }
        }
        "build_close" => {
            app.shop = None;
            if let Some(v) = app.view.as_mut() {
                v.models.retain(|m| !m.name.starts_with("build/"));
            }
            return Ok(json!({ "closed": true }));
        }
        other => return Err(format!("unknown build command \"{other}\"")),
    };
    refresh(app, rs)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours() {
        assert_eq!(color(&json!([1.0, 0.5, 0.0])), Some([255, 128, 0, 255]));
        assert_eq!(color(&json!([200, 100, 50])), Some([200, 100, 50, 255]));
        assert_eq!(color(&json!([200, 100, 50, 128])), Some([200, 100, 50, 128]));
        assert_eq!(color(&json!("#ff8000")), Some([255, 128, 0, 255]));
        assert_eq!(color(&json!("brown")), Some([110, 70, 40, 255]));
        assert_eq!(color(&json!("nope")), None);
    }

    #[test]
    fn shapes_from_commands() {
        let s = shape_of(&json!({"shape": "box", "size": [1, 2, 3]}), None).unwrap().unwrap();
        assert_eq!(s, Shape::Box { size: [1.0, 2.0, 3.0] });
        let old = Shape::Cylinder { radius: 4.0, height: 9.0, segments: 7 };
        let s = shape_of(&json!({"height": 20}), Some(&old)).unwrap().unwrap();
        assert_eq!(s, Shape::Cylinder { radius: 4.0, height: 20.0, segments: 7 });
        assert!(shape_of(&json!({"shape": "blob"}), None).is_err());
    }
}
