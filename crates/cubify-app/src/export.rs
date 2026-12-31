use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use cubify_formats::bmd::Bmd;

pub struct ExTex {
    pub name: String,
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub wrap: u8,
}

pub struct ExMat {
    pub name: String,
    pub tex: Option<usize>,
    pub alpha: u8,
}

pub struct ExPart {
    pub name: String,
    pub mat: usize,
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub col: Vec<[f32; 4]>,
    pub tris: Vec<[u32; 3]>,
}

#[derive(Default)]
pub struct Scene {
    pub parts: Vec<ExPart>,
    pub mats: Vec<ExMat>,
    pub texs: Vec<ExTex>,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt();
    if l > 1e-12 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 1.0, 0.0]
    }
}

pub fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' { c } else { '_' }).collect();
    if t.is_empty() {
        "unnamed".into()
    } else {
        t
    }
}

pub fn add_model(scene: &mut Scene, name: &str, bmd: &Bmd, file: &[u8]) {
    let short = safe_name(name.rsplit(['/', ':']).next().unwrap_or(name).trim_end_matches(".bmd").trim_end_matches(".bdl"));
    let decoded = bmd.decode_textures(file);
    let mut tex_map: HashMap<usize, Option<usize>> = HashMap::new();
    let mut mat_map: HashMap<usize, usize> = HashMap::new();
    for part in bmd.build_geometry() {
        let mi = part.material.unwrap_or(0);
        let ex_mat = *mat_map.entry(mi).or_insert_with(|| {
            let m = bmd.materials.get(mi);
            let ti = m.and_then(|m| m.tex_no[0]).map(|t| t as usize);
            let tex = ti.and_then(|ti| {
                *tex_map.entry(ti).or_insert_with(|| {
                    let t = decoded.get(ti)?.as_ref().ok()?;
                    let l = t.levels.first()?;
                    scene.texs.push(ExTex {
                        name: format!("{short}_{}", safe_name(bmd.texture_names.get(ti).map(|s| s.as_str()).unwrap_or("tex"))),
                        w: l.width,
                        h: l.height,
                        rgba: l.rgba.clone(),
                        wrap: t.header.wrap_s,
                    });
                    Some(scene.texs.len() - 1)
                })
            });
            let alpha = match m {
                Some(m) if m.flag == 4 || m.blend[0] == 1 => 2,
                Some(m) if !(m.alpha_compare.0 == 7 && m.alpha_compare.3 == 7) => 1,
                _ => 0,
            };
            scene.mats.push(ExMat { name: format!("{short}_{}", safe_name(m.map(|m| m.name.as_str()).unwrap_or("mat"))), tex, alpha });
            scene.mats.len() - 1
        });
        let n = part.positions.len();
        if n < 3 {
            continue;
        }
        let uv0 = part.uvs.first().and_then(|u| u.as_ref());
        let mut ex = ExPart { name: format!("{short}_shape{}", part.shape), mat: ex_mat, pos: vec![], nrm: vec![], uv: vec![], col: vec![], tris: vec![] };
        let mut seen: HashMap<[u32; 12], u32> = HashMap::new();
        for t in 0..n / 3 {
            let c = [3 * t, 3 * t + 1, 3 * t + 2];
            let fnrm = cross(sub(part.positions[c[1]], part.positions[c[0]]), sub(part.positions[c[2]], part.positions[c[0]]));
            let has_n = part.normals.len() == n;
            let vn = if has_n { part.normals[c[0]] } else { [0.0; 3] };
            let vn = if has_n { [vn[0] + part.normals[c[1]][0] + part.normals[c[2]][0], vn[1] + part.normals[c[1]][1] + part.normals[c[2]][1], vn[2] + part.normals[c[1]][2] + part.normals[c[2]][2]] } else { vn };
            let flip = if has_n { dot(fnrm, vn) < 0.0 } else { true };
            let order = if flip { [c[0], c[2], c[1]] } else { c };
            let face_n = unit(if flip { [-fnrm[0], -fnrm[1], -fnrm[2]] } else { fnrm });
            let mut tri = [0u32; 3];
            for (k, &i) in order.iter().enumerate() {
                let p = part.positions[i];
                let nn = if has_n { unit(part.normals[i]) } else { face_n };
                let uv = uv0.and_then(|u| u.get(i)).copied().unwrap_or([0.0, 0.0]);
                let col = part.color0.get(i).copied().unwrap_or([1.0; 4]);
                let key = [p[0].to_bits(), p[1].to_bits(), p[2].to_bits(), nn[0].to_bits(), nn[1].to_bits(), nn[2].to_bits(), uv[0].to_bits(), uv[1].to_bits(), col[0].to_bits(), col[1].to_bits(), col[2].to_bits(), col[3].to_bits()];
                tri[k] = *seen.entry(key).or_insert_with(|| {
                    ex.pos.push(p);
                    ex.nrm.push(nn);
                    ex.uv.push(uv);
                    ex.col.push(col);
                    (ex.pos.len() - 1) as u32
                });
            }
            ex.tris.push(tri);
        }
        scene.parts.push(ex);
    }
}

pub fn png_bytes(t: &ExTex) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, t.w, t.h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&t.rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

pub fn write(scene: &Scene, path: &Path) -> Result<Vec<PathBuf>, String> {
    if scene.parts.is_empty() {
        return Err("nothing to export".into());
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "obj" => write_obj(scene, path),
        "gltf" => write_gltf(scene, path, false),
        "glb" => write_gltf(scene, path, true),
        "stl" => write_stl(scene, path),
        "ply" => write_ply(scene, path),
        "dae" => write_dae(scene, path),
        other => Err(format!("unknown export format \".{other}\" (obj, gltf, glb, stl, ply, dae)")),
    }
}

pub const FORMATS: [(&str, &str); 6] =
    [("Wavefront OBJ", "obj"), ("glTF binary", "glb"), ("glTF", "gltf"), ("Collada", "dae"), ("Stanford PLY", "ply"), ("STL", "stl")];

fn wfile(path: &Path, data: &[u8], out: &mut Vec<PathBuf>) -> Result<(), String> {
    std::fs::write(path, data).map_err(|e| format!("{}: {e}", path.display()))?;
    out.push(path.to_path_buf());
    Ok(())
}

fn write_pngs(scene: &Scene, path: &Path, out: &mut Vec<PathBuf>) -> Result<Vec<String>, String> {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut names = Vec::new();
    for t in &scene.texs {
        let n = format!("{stem}_{}.png", t.name);
        wfile(&dir.join(&n), &png_bytes(t)?, out)?;
        names.push(n);
    }
    Ok(names)
}

fn write_obj(scene: &Scene, path: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let pngs = write_pngs(scene, path, &mut out)?;
    let mtl_name = format!("{}.mtl", path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let mut mtl = String::from("# exported by Cubify\n");
    for m in &scene.mats {
        let _ = writeln!(mtl, "\nnewmtl {}\nKa 0 0 0\nKd 1 1 1\nKs 0 0 0\nd 1\nillum 1", m.name);
        if let Some(t) = m.tex {
            let _ = writeln!(mtl, "map_Kd {}", pngs[t]);
            if m.alpha != 0 {
                let _ = writeln!(mtl, "map_d {}", pngs[t]);
            }
        }
    }
    let mut obj = format!("# exported by Cubify\nmtllib {mtl_name}\n");
    let mut base = 1u32;
    for p in &scene.parts {
        let _ = writeln!(obj, "o {}\nusemtl {}", p.name, scene.mats[p.mat].name);
        for v in &p.pos {
            let _ = writeln!(obj, "v {} {} {}", v[0], v[1], v[2]);
        }
        for v in &p.uv {
            let _ = writeln!(obj, "vt {} {}", v[0], 1.0 - v[1]);
        }
        for v in &p.nrm {
            let _ = writeln!(obj, "vn {} {} {}", v[0], v[1], v[2]);
        }
        for t in &p.tris {
            let [a, b, c] = t.map(|i| i + base);
            let _ = writeln!(obj, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}");
        }
        base += p.pos.len() as u32;
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    wfile(&dir.join(&mtl_name), mtl.as_bytes(), &mut out)?;
    wfile(path, obj.as_bytes(), &mut out)?;
    Ok(out)
}

fn write_stl(scene: &Scene, path: &Path) -> Result<Vec<PathBuf>, String> {
    let n: usize = scene.parts.iter().map(|p| p.tris.len()).sum();
    let mut b = Vec::with_capacity(84 + n * 50);
    let mut head = b"Exported by Cubify".to_vec();
    head.resize(80, b' ');
    b.extend_from_slice(&head);
    b.extend_from_slice(&(n as u32).to_le_bytes());
    for p in &scene.parts {
        for t in &p.tris {
            let [a, bb, c] = t.map(|i| p.pos[i as usize]);
            let nn = unit(cross(sub(bb, a), sub(c, a)));
            for v in [nn, a, bb, c] {
                for x in v {
                    b.extend_from_slice(&x.to_le_bytes());
                }
            }
            b.extend_from_slice(&[0, 0]);
        }
    }
    let mut out = Vec::new();
    wfile(path, &b, &mut out)?;
    Ok(out)
}

fn write_ply(scene: &Scene, path: &Path) -> Result<Vec<PathBuf>, String> {
    let nv: usize = scene.parts.iter().map(|p| p.pos.len()).sum();
    let nf: usize = scene.parts.iter().map(|p| p.tris.len()).sum();
    let mut b = format!(
        "ply\nformat binary_little_endian 1.0\ncomment exported by Cubify\nelement vertex {nv}\nproperty float x\nproperty float y\nproperty float z\nproperty float nx\nproperty float ny\nproperty float nz\nproperty float s\nproperty float t\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nproperty uchar alpha\nelement face {nf}\nproperty list uchar uint vertex_indices\nend_header\n"
    )
    .into_bytes();
    for p in &scene.parts {
        for i in 0..p.pos.len() {
            for x in p.pos[i].iter().chain(p.nrm[i].iter()) {
                b.extend_from_slice(&x.to_le_bytes());
            }
            b.extend_from_slice(&p.uv[i][0].to_le_bytes());
            b.extend_from_slice(&(1.0 - p.uv[i][1]).to_le_bytes());
            for c in p.col[i] {
                b.push((c.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
    }
    let mut base = 0u32;
    for p in &scene.parts {
        for t in &p.tris {
            b.push(3);
            for i in t {
                b.extend_from_slice(&(i + base).to_le_bytes());
            }
        }
        base += p.pos.len() as u32;
    }
    let mut out = Vec::new();
    wfile(path, &b, &mut out)?;
    Ok(out)
}

fn write_gltf(scene: &Scene, path: &Path, glb: bool) -> Result<Vec<PathBuf>, String> {
    use serde_json::{json, Value};
    let mut bin: Vec<u8> = Vec::new();
    let mut views: Vec<Value> = Vec::new();
    let mut accessors: Vec<Value> = Vec::new();
    let mut push_view = |bin: &mut Vec<u8>, data: &[u8], target: Option<u32>| -> usize {
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let off = bin.len();
        bin.extend_from_slice(data);
        let mut v = json!({ "buffer": 0, "byteOffset": off, "byteLength": data.len() });
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        views.push(v);
        views.len() - 1
    };
    let mut out = Vec::new();
    let mut images: Vec<Value> = Vec::new();
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    for t in &scene.texs {
        let png = png_bytes(t)?;
        if glb {
            let v = push_view(&mut bin, &png, None);
            images.push(json!({ "bufferView": v, "mimeType": "image/png", "name": t.name }));
        } else {
            let n = format!("{stem}_{}.png", t.name);
            wfile(&dir.join(&n), &png, &mut out)?;
            images.push(json!({ "uri": n, "name": t.name }));
        }
    }
    let wrap = |w: u8| match w {
        0 => 33071,
        2 => 33648,
        _ => 10497,
    };
    let samplers: Vec<Value> = scene.texs.iter().map(|t| json!({ "magFilter": 9729, "minFilter": 9987, "wrapS": wrap(t.wrap), "wrapT": wrap(t.wrap) })).collect();
    let textures: Vec<Value> = (0..scene.texs.len()).map(|i| json!({ "source": i, "sampler": i })).collect();
    let materials: Vec<Value> = scene
        .mats
        .iter()
        .map(|m| {
            let mut v = json!({ "name": m.name, "doubleSided": true, "pbrMetallicRoughness": { "metallicFactor": 0.0, "roughnessFactor": 1.0 } });
            if let Some(t) = m.tex {
                v["pbrMetallicRoughness"]["baseColorTexture"] = json!({ "index": t });
            }
            match m.alpha {
                1 => {
                    v["alphaMode"] = json!("MASK");
                    v["alphaCutoff"] = json!(0.5);
                }
                2 => v["alphaMode"] = json!("BLEND"),
                _ => {}
            }
            v
        })
        .collect();
    let mut meshes: Vec<Value> = Vec::new();
    for p in &scene.parts {
        let f32s = |v: &[[f32; 3]]| v.iter().flat_map(|x| x.iter().flat_map(|f| f.to_le_bytes())).collect::<Vec<u8>>();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in &p.pos {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        let pv = push_view(&mut bin, &f32s(&p.pos), Some(34962));
        accessors.push(json!({ "bufferView": pv, "componentType": 5126, "count": p.pos.len(), "type": "VEC3", "min": lo, "max": hi }));
        let pa = accessors.len() - 1;
        let nv = push_view(&mut bin, &f32s(&p.nrm), Some(34962));
        accessors.push(json!({ "bufferView": nv, "componentType": 5126, "count": p.nrm.len(), "type": "VEC3" }));
        let na = accessors.len() - 1;
        let uvb: Vec<u8> = p.uv.iter().flat_map(|x| x.iter().flat_map(|f| f.to_le_bytes())).collect();
        let uv = push_view(&mut bin, &uvb, Some(34962));
        accessors.push(json!({ "bufferView": uv, "componentType": 5126, "count": p.uv.len(), "type": "VEC2" }));

let ua = accessors.len() - 1;

// Export vertex colors as glTF COLOR_0.
let mut attributes = json!({
    "POSITION": pa,
    "NORMAL": na,
    "TEXCOORD_0": ua
});

if !p.col.is_empty() && p.col.len() == p.pos.len() {
    let cb: Vec<u8> = p.col
        .iter()
        .flat_map(|rgba| rgba.iter().flat_map(|f| f.to_le_bytes()))
        .collect();

    let cv = push_view(&mut bin, &cb, Some(34962));

    accessors.push(json!({
        "bufferView": cv,
        "componentType": 5126,
        "count": p.col.len(),
        "type": "VEC4"
    }));

    let ca = accessors.len() - 1;
    attributes["COLOR_0"] = json!(ca);
}

let ib: Vec<u8> = p.tris.iter()
    .flat_map(|t| t.iter().flat_map(|i| i.to_le_bytes()))
    .collect();

let iv = push_view(&mut bin, &ib, Some(34963));

accessors.push(json!({
    "bufferView": iv,
    "componentType": 5125,
    "count": p.tris.len() * 3,
    "type": "SCALAR"
}));

let ia = accessors.len() - 1;

meshes.push(json!({
    "name": p.name,
    "primitives": [{
        "attributes": attributes,
        "indices": ia,
        "material": p.mat
    }]
}));

}

    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let nodes: Vec<Value> = meshes.iter().enumerate().map(|(i, m)| json!({ "name": m["name"], "mesh": i })).collect();
    let mut doc = json!({
        "asset": { "version": "2.0", "generator": "Cubify" },
        "scene": 0, "scenes": [{ "nodes": (0..nodes.len()).collect::<Vec<_>>() }],
        "nodes": nodes, "meshes": meshes, "materials": materials, "accessors": accessors, "bufferViews": views,
        "buffers": [{ "byteLength": bin.len() }],
    });
    if !images.is_empty() {
        doc["images"] = json!(images);
        doc["samplers"] = json!(samplers);
        doc["textures"] = json!(textures);
    }
    if glb {
        let mut js = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
        while js.len() % 4 != 0 {
            js.push(b' ');
        }
        let total = 12 + 8 + js.len() + 8 + bin.len();
        let mut g = Vec::with_capacity(total);
        g.extend_from_slice(b"glTF");
        g.extend_from_slice(&2u32.to_le_bytes());
        g.extend_from_slice(&(total as u32).to_le_bytes());
        g.extend_from_slice(&(js.len() as u32).to_le_bytes());
        g.extend_from_slice(b"JSON");
        g.extend_from_slice(&js);
        g.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        g.extend_from_slice(b"BIN\0");
        g.extend_from_slice(&bin);
        wfile(path, &g, &mut out)?;
    } else {
        let bin_name = format!("{stem}.bin");
        doc["buffers"][0]["uri"] = json!(bin_name);
        wfile(&dir.join(&bin_name), &bin, &mut out)?;
        wfile(path, &serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?, &mut out)?;
    }
    Ok(out)
}

fn write_dae(scene: &Scene, path: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let pngs = write_pngs(scene, path, &mut out)?;
    let x = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut d = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<COLLADA xmlns=\"http://www.collada.org/2005/11/COLLADASchema\" version=\"1.4.1\">\n<asset><contributor><authoring_tool>Cubify</authoring_tool></contributor><unit name=\"meter\" meter=\"1\"/><up_axis>Y_UP</up_axis></asset>\n",
    );
    d.push_str("<library_images>\n");
    for (i, n) in pngs.iter().enumerate() {
        let _ = writeln!(d, "<image id=\"img{i}\" name=\"{}\"><init_from>{}</init_from></image>", x(&scene.texs[i].name), x(n));
    }
    d.push_str("</library_images>\n<library_effects>\n");
    for (i, m) in scene.mats.iter().enumerate() {
        let _ = write!(d, "<effect id=\"fx{i}\"><profile_COMMON>");
        if let Some(t) = m.tex {
            let _ = write!(d, "<newparam sid=\"surf{i}\"><surface type=\"2D\"><init_from>img{t}</init_from></surface></newparam><newparam sid=\"samp{i}\"><sampler2D><source>surf{i}</source></sampler2D></newparam>");
        }
        let _ = write!(d, "<technique sid=\"common\"><lambert><diffuse>");
        if m.tex.is_some() {
            let _ = write!(d, "<texture texture=\"samp{i}\" texcoord=\"UVMap\"/>");
        } else {
            d.push_str("<color>1 1 1 1</color>");
        }
        d.push_str("</diffuse>");
        if m.alpha != 0 && m.tex.is_some() {
            let _ = write!(d, "<transparent opaque=\"A_ONE\"><texture texture=\"samp{i}\" texcoord=\"UVMap\"/></transparent>");
        }
        d.push_str("</lambert></technique></profile_COMMON></effect>\n");
    }
    d.push_str("</library_effects>\n<library_materials>\n");
    for (i, m) in scene.mats.iter().enumerate() {
        let _ = writeln!(d, "<material id=\"mat{i}\" name=\"{}\"><instance_effect url=\"#fx{i}\"/></material>", x(&m.name));
    }
    d.push_str("</library_materials>\n<library_geometries>\n");
    for (pi, p) in scene.parts.iter().enumerate() {
        let floats = |v: Vec<f32>| v.iter().map(|f| f.to_string()).collect::<Vec<_>>().join(" ");
        let pos = floats(p.pos.iter().flatten().copied().collect());
        let nrm = floats(p.nrm.iter().flatten().copied().collect());
        let uv = floats(p.uv.iter().flat_map(|u| [u[0], 1.0 - u[1]]).collect());
        let idx: Vec<String> = p.tris.iter().flatten().map(|i| i.to_string()).collect();
        let _ = writeln!(
            d,
            "<geometry id=\"g{pi}\" name=\"{n}\"><mesh>\
<source id=\"g{pi}p\"><float_array id=\"g{pi}pa\" count=\"{pc}\">{pos}</float_array><technique_common><accessor source=\"#g{pi}pa\" count=\"{vc}\" stride=\"3\"><param name=\"X\" type=\"float\"/><param name=\"Y\" type=\"float\"/><param name=\"Z\" type=\"float\"/></accessor></technique_common></source>\
<source id=\"g{pi}n\"><float_array id=\"g{pi}na\" count=\"{pc}\">{nrm}</float_array><technique_common><accessor source=\"#g{pi}na\" count=\"{vc}\" stride=\"3\"><param name=\"X\" type=\"float\"/><param name=\"Y\" type=\"float\"/><param name=\"Z\" type=\"float\"/></accessor></technique_common></source>\
<source id=\"g{pi}t\"><float_array id=\"g{pi}ta\" count=\"{tc}\">{uv}</float_array><technique_common><accessor source=\"#g{pi}ta\" count=\"{vc}\" stride=\"2\"><param name=\"S\" type=\"float\"/><param name=\"T\" type=\"float\"/></accessor></technique_common></source>\
<vertices id=\"g{pi}v\"><input semantic=\"POSITION\" source=\"#g{pi}p\"/><input semantic=\"NORMAL\" source=\"#g{pi}n\"/><input semantic=\"TEXCOORD\" source=\"#g{pi}t\"/></vertices>\
<triangles material=\"m\" count=\"{tn}\"><input semantic=\"VERTEX\" source=\"#g{pi}v\" offset=\"0\"/><p>{idx}</p></triangles>\
</mesh></geometry>",
            n = x(&p.name),
            pc = p.pos.len() * 3,
            vc = p.pos.len(),
            tc = p.uv.len() * 2,
            tn = p.tris.len(),
            idx = idx.join(" ")
        );
    }
    d.push_str("</library_geometries>\n<library_visual_scenes><visual_scene id=\"scene\" name=\"scene\">\n");
    for (pi, p) in scene.parts.iter().enumerate() {
        let _ = writeln!(
            d,
            "<node id=\"n{pi}\" name=\"{}\"><instance_geometry url=\"#g{pi}\"><bind_material><technique_common><instance_material symbol=\"m\" target=\"#mat{}\"><bind_vertex_input semantic=\"UVMap\" input_semantic=\"TEXCOORD\" input_set=\"0\"/></instance_material></technique_common></bind_material></instance_geometry></node>",
            x(&p.name),
            p.mat
        );
    }
    d.push_str("</visual_scene></library_visual_scenes>\n<scene><instance_visual_scene url=\"#scene\"/></scene>\n</COLLADA>\n");
    wfile(path, d.as_bytes(), &mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cubify_formats::workshop::{part, Shape, Workshop};

    fn scene() -> Scene {
        let mut w = Workshop::new("t");
        let mut b = part(Shape::Box { size: [10.0, 10.0, 10.0] });
        b.texture = Some("wood".into());
        w.add(b);
        let bytes = cubify_formats::bmdw::write(&w.to_model()).unwrap();
        let bmd = cubify_formats::bmd::read(&bytes, "t.bmd").unwrap();
        let mut s = Scene::default();
        add_model(&mut s, "build/t.bmd", &bmd, &bytes);
        s
    }

    #[test]
    fn triangles_face_out_after_export() {
        let s = scene();
        assert_eq!(s.parts.len(), 1);
        assert_eq!(s.texs.len(), 1);
        let p = &s.parts[0];
        assert_eq!(p.tris.len(), 12);
        for t in &p.tris {
            let [a, b, c] = t.map(|i| p.pos[i as usize]);
            let n = cross(sub(b, a), sub(c, a));
            let centre = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0];
            assert!(dot(n, centre) > 0.0, "a box triangle faces inward");
        }
    }

    #[test]
    fn writes_every_format() {
        let s = scene();
        let dir = std::env::temp_dir().join("cubify_export_test");
        let _ = std::fs::create_dir_all(&dir);
        for (_, ext) in FORMATS {
            let files = write(&s, &dir.join(format!("box.{ext}"))).unwrap();
            assert!(files.iter().all(|f| f.exists()), "{ext}");
        }
        let glb = std::fs::read(dir.join("box.glb")).unwrap();
        assert_eq!(&glb[..4], b"glTF");
        assert_eq!(u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize, glb.len());
        let stl = std::fs::read(dir.join("box.stl")).unwrap();
        assert_eq!(stl.len(), 84 + 12 * 50);
        let obj = std::fs::read_to_string(dir.join("box.obj")).unwrap();
        assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 12);
        assert!(std::fs::read_to_string(dir.join("box.mtl")).unwrap().contains("map_Kd box_t_cubify_wood.png"));
        assert!(write(&s, &dir.join("box.xyz")).is_err());
    }
}
