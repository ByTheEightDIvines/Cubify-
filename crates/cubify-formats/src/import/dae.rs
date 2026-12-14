use std::collections::HashMap;

use super::xml::{self, Node};
use super::{axis_angle, invert, load_image, mul, normal, point, scale, translate, Decode, Joint, Load, Mat, Material, Mesh, Scene, IDENT};
use crate::bytes::FormatError;

fn idref(s: &str) -> &str {
    s.trim_start_matches('#')
}

fn ids<'a>(n: &'a Node, out: &mut HashMap<String, &'a Node>) {
    if let Some(id) = n.attr("id") {
        out.insert(id.to_string(), n);
    }
    for c in &n.children {
        ids(c, out);
    }
}

struct Source {
    floats: Vec<f32>,
    names: Vec<String>,
    stride: usize,
}

fn source(n: &Node) -> Source {
    let floats = n.child("float_array").map(|f| f.floats()).unwrap_or_default();
    let names = n.child("Name_array").or_else(|| n.child("IDREF_array")).map(|a| a.text.split_ascii_whitespace().map(|s| s.to_string()).collect()).unwrap_or_default();
    let stride = n.path(&["technique_common", "accessor"]).and_then(|a| a.attr("stride")).and_then(|s| s.parse().ok()).unwrap_or(1);
    Source { floats, names, stride: stride.max(1) }
}

fn node_matrix(n: &Node) -> Mat {
    let mut m = IDENT;
    for c in &n.children {
        let f = c.floats();
        let t = match c.name.as_str() {
            "matrix" if f.len() >= 16 => {
                let mut x = [0f32; 16];
                x.copy_from_slice(&f[..16]);
                x
            }
            "translate" if f.len() >= 3 => translate([f[0], f[1], f[2]]),
            "rotate" if f.len() >= 4 => axis_angle([f[0], f[1], f[2]], f[3]),
            "scale" if f.len() >= 3 => scale([f[0], f[1], f[2]]),
            _ => continue,
        };
        m = mul(&m, &t);
    }
    m
}

struct Ctx<'a> {
    by_id: HashMap<String, &'a Node>,
    load: Load<'a>,
    decode: Decode<'a>,
    mats: HashMap<String, usize>,
    images: HashMap<String, Option<usize>>,
}

impl Ctx<'_> {
    fn material(&mut self, scene: &mut Scene, id: &str) -> Option<usize> {
        if let Some(&i) = self.mats.get(id) {
            return Some(i);
        }
        let m = *self.by_id.get(id)?;
        let mut mat = Material { name: m.attr("name").unwrap_or(id).to_string(), ..Default::default() };
        let eff = m.child("instance_effect").and_then(|e| e.attr("url")).and_then(|u| self.by_id.get(idref(u)).copied());
        if let Some(eff) = eff {
            let mut diffuse = Vec::new();
            eff.find_all("diffuse", &mut diffuse);
            if let Some(d) = diffuse.first() {
                if let Some(c) = d.child("color") {
                    let f = c.floats();
                    if f.len() >= 3 {
                        mat.color = [f[0], f[1], f[2], *f.get(3).unwrap_or(&1.0)];
                    }
                }
                if let Some(t) = d.child("texture").and_then(|t| t.attr("texture")) {
                    let mut params = Vec::new();
                    eff.find_all("newparam", &mut params);
                    let by_sid = |sid: &str| params.iter().find(|p| p.attr("sid") == Some(sid)).copied();
                    let mut image_id = t.to_string();
                    if let Some(sampler) = by_sid(t) {
                        if let Some(src) = sampler.path(&["sampler2D", "source"]) {
                            if let Some(surf) = by_sid(src.text.trim()) {
                                if let Some(init) = surf.path(&["surface", "init_from"]) {
                                    image_id = init.text.trim().to_string();
                                }
                            }
                        } else if let Some(inst) = sampler.path(&["sampler2D", "instance_image"]).and_then(|i| i.attr("url")) {
                            image_id = idref(inst).to_string();
                        }
                    }
                    mat.image = self.image(scene, &image_id);
                    if mat.image.is_some() {
                        mat.color = [1.0, 1.0, 1.0, mat.color[3]];
                    }
                }
            }
            let mut transp = Vec::new();
            eff.find_all("transparency", &mut transp);
            if let Some(v) = transp.first().and_then(|t| t.child("float")).and_then(|f| f.floats().first().copied()) {
                if v < 0.999 && v > 0.0 {
                    mat.color[3] *= v;
                }
            }
        }
        scene.materials.push(mat);
        let i = scene.materials.len() - 1;
        self.mats.insert(id.to_string(), i);
        Some(i)
    }

    fn image(&mut self, scene: &mut Scene, id: &str) -> Option<usize> {
        if let Some(&i) = self.images.get(id) {
            return i;
        }
        let path = self.by_id.get(id).and_then(|im| im.child("init_from")).map(|i| i.child("ref").map(|r| r.text.trim().to_string()).unwrap_or_else(|| i.text.trim().to_string()));
        let r = path.and_then(|p| load_image(&p, self.load, self.decode, &mut scene.warnings)).map(|img| {
            scene.images.push(img);
            scene.images.len() - 1
        });
        self.images.insert(id.to_string(), r);
        r
    }
}

fn geometry(ctx: &mut Ctx, scene: &mut Scene, geom: &Node, bind: &HashMap<String, String>) -> Vec<(Mesh, Vec<usize>)> {
    let Some(mesh) = geom.child("mesh") else { return Vec::new() };
    let mut sources: HashMap<String, Source> = HashMap::new();
    for s in mesh.kids("source") {
        if let Some(id) = s.attr("id") {
            sources.insert(id.to_string(), source(s));
        }
    }
    let mut vert_inputs: Vec<(String, String)> = Vec::new();
    let vid = mesh.child("vertices").and_then(|v| v.attr("id")).unwrap_or("").to_string();
    if let Some(v) = mesh.child("vertices") {
        for i in v.kids("input") {
            vert_inputs.push((i.attr("semantic").unwrap_or("").to_string(), idref(i.attr("source").unwrap_or("")).to_string()));
        }
    }
    let mut out = Vec::new();
    for prim in mesh.children.iter().filter(|c| matches!(c.name.as_str(), "triangles" | "polylist" | "polygons" | "trifans" | "tristrips")) {
        let inputs: Vec<(String, String, usize, u32)> = prim
            .kids("input")
            .map(|i| (i.attr("semantic").unwrap_or("").to_string(), idref(i.attr("source").unwrap_or("")).to_string(), i.attr("offset").and_then(|o| o.parse().ok()).unwrap_or(0), i.attr("set").and_then(|o| o.parse().ok()).unwrap_or(0)))
            .collect();
        let stride = inputs.iter().map(|i| i.2 + 1).max().unwrap_or(1);
        let (counts, idx): (Vec<usize>, Vec<i64>) = match prim.name.as_str() {
            "triangles" => {
                let p = prim.child("p").map(|p| p.ints()).unwrap_or_default();
                let n = p.len() / stride / 3;
                (vec![3; n], p)
            }
            "polylist" => {
                let vc: Vec<usize> = prim.child("vcount").map(|v| v.ints().into_iter().map(|x| x.max(0) as usize).collect()).unwrap_or_default();
                (vc, prim.child("p").map(|p| p.ints()).unwrap_or_default())
            }
            _ => {
                let mut c = Vec::new();
                let mut all = Vec::new();
                for p in prim.kids("p") {
                    let v = p.ints();
                    c.push(v.len() / stride);
                    all.extend(v);
                }
                (c, all)
            }
        };
        let mat_symbol = prim.attr("material").unwrap_or("");
        let material = bind.get(mat_symbol).cloned().and_then(|id| ctx.material(scene, &id));
        let mut m = Mesh { name: geom.attr("name").unwrap_or("mesh").to_string(), material, ..Default::default() };
        let mut pos_index: Vec<usize> = Vec::new();
        let mut map: HashMap<Vec<i64>, u32> = HashMap::new();
        let (mut has_n, mut has_uv, mut has_c) = (false, false, false);
        let min_set = inputs.iter().filter(|i| i.0 == "TEXCOORD").map(|i| i.3).min().unwrap_or(0);
        let mut cursor = 0usize;
        for &cnt in &counts {
            let mut poly = Vec::with_capacity(cnt);
            for k in 0..cnt {
                let base = (cursor + k) * stride;
                let Some(key) = idx.get(base..base + stride).map(|x| x.to_vec()) else { break };
                let vi = *map.entry(key.clone()).or_insert_with(|| {
                    let (mut p, mut n, mut uv, mut col, mut pi) = ([0f32; 3], None, None, None, 0usize);
                    for (sem, src, off, set) in &inputs {
                        let i = key[*off].max(0) as usize;
                        let mut take = |sem: &str, src: &str| {
                            let Some(s) = sources.get(src) else { return };
                            let f = |c: usize| *s.floats.get(i * s.stride + c).unwrap_or(&0.0);
                            match sem {
                                "POSITION" => {
                                    p = [f(0), f(1), f(2)];
                                    pi = i;
                                }
                                "NORMAL" => n = Some([f(0), f(1), f(2)]),
                                "TEXCOORD" if *set == min_set => uv = Some([f(0), 1.0 - f(1)]),
                                "COLOR" => col = Some([f(0), f(1), f(2), if s.stride >= 4 { f(3) } else { 1.0 }]),
                                _ => {}
                            }
                        };
                        if sem == "VERTEX" && src == &vid {
                            for (vs, vsrc) in &vert_inputs {
                                take(vs, vsrc);
                            }
                        } else {
                            take(sem, src);
                        }
                    }
                    m.pos.push(p);
                    pos_index.push(pi);
                    if let Some(n) = n {
                        has_n = true;
                        m.nrm.push(n);
                    } else {
                        m.nrm.push([0.0, 1.0, 0.0]);
                    }
                    m.uv.push(uv.inspect(|_| has_uv = true).unwrap_or([0.0, 0.0]));
                    m.col.push(col.inspect(|_| has_c = true).unwrap_or([1.0; 4]));
                    (m.pos.len() - 1) as u32
                });
                poly.push(vi);
            }
            cursor += cnt;
            for j in 1..poly.len().saturating_sub(1) {
                m.tris.push([poly[0], poly[j], poly[j + 1]]);
            }
        }
        if !has_n {
            m.nrm.clear();
        }
        if !has_uv {
            m.uv.clear();
        }
        if !has_c {
            m.col.clear();
        }
        out.push((m, pos_index));
    }
    out
}

fn bindings(inst: &Node) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut v = Vec::new();
    inst.find_all("instance_material", &mut v);
    for im in v {
        if let (Some(s), Some(t)) = (im.attr("symbol"), im.attr("target")) {
            out.insert(s.to_string(), idref(t).to_string());
        }
    }
    out
}

pub fn read(data: &[u8], load: Load, decode: Decode) -> Result<Scene, FormatError> {
    let text = String::from_utf8_lossy(data);
    let doc = xml::parse(&text)?;
    let root = doc.child("COLLADA").ok_or_else(|| FormatError("DAE: no <COLLADA>".into()))?;
    let mut by_id = HashMap::new();
    ids(root, &mut by_id);
    let up = root.path(&["asset", "up_axis"]).map(|u| u.text.trim().to_string()).unwrap_or_else(|| "Y_UP".into());
    let metres = root.path(&["asset", "unit"]).and_then(|u| u.attr("meter")).and_then(|m| m.parse::<f32>().ok()).unwrap_or(1.0);
    let mut scene = Scene { up_z: up == "Z_UP", metres, ..Default::default() };
    if up == "X_UP" {
        scene.warnings.push("the file says X is up: check the model's orientation".into());
    }
    let mut ctx = Ctx { by_id, load, decode, mats: HashMap::new(), images: HashMap::new() };

    let vs_url = root.path(&["scene", "instance_visual_scene"]).and_then(|i| i.attr("url")).map(|u| idref(u).to_string());
    let vs = vs_url.and_then(|u| ctx.by_id.get(&u).copied()).or_else(|| root.path(&["library_visual_scenes", "visual_scene"]));
    let Some(vs) = vs else { return Ok(scene) };

    struct N<'a> {
        node: &'a Node,
        parent: Option<usize>,
        world: Mat,
    }
    let mut nodes: Vec<N> = Vec::new();
    fn walk<'a>(n: &'a Node, parent: Option<usize>, pw: &Mat, out: &mut Vec<N<'a>>) {
        let world = mul(pw, &node_matrix(n));
        let me = out.len();
        out.push(N { node: n, parent, world });
        for c in n.kids("node") {
            walk(c, Some(me), &world, out);
        }
    }
    for n in vs.kids("node") {
        walk(n, None, &IDENT, &mut nodes);
    }
    let mut joint_of: HashMap<usize, usize> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if n.node.attr("type") == Some("JOINT") {
            joint_of.insert(i, scene.joints.len());
            scene.joints.push(Joint { name: n.node.attr("name").or(n.node.attr("sid")).or(n.node.attr("id")).unwrap_or("joint").to_string(), parent: None, world: n.world });
        }
    }
    let nearest = |mut i: usize| -> Option<usize> {
        for _ in 0..256 {
            i = nodes[i].parent?;
            if let Some(&j) = joint_of.get(&i) {
                return Some(j);
            }
        }
        None
    };
    let jl: Vec<(usize, usize)> = joint_of.iter().map(|(&n, &j)| (n, j)).collect();
    for (n, j) in jl {
        scene.joints[j].parent = nearest(n);
    }
    let find_joint = |name: &str| -> Option<usize> {
        nodes.iter().enumerate().filter(|(i, _)| joint_of.contains_key(i)).find(|(_, n)| n.node.attr("sid") == Some(name)).or_else(|| nodes.iter().enumerate().filter(|(i, _)| joint_of.contains_key(i)).find(|(_, n)| n.node.attr("id") == Some(name) || n.node.attr("name") == Some(name))).map(|(i, _)| joint_of[&i])
    };
    let mut bind: HashMap<usize, Mat> = HashMap::new();
    let mut ctrls = Vec::new();
    root.find_all("controller", &mut ctrls);
    for c in &ctrls {
        let Some(skin) = c.child("skin") else { continue };
        let mut srcs: HashMap<String, Source> = HashMap::new();
        for s in skin.kids("source") {
            if let Some(id) = s.attr("id") {
                srcs.insert(id.to_string(), source(s));
            }
        }
        let (mut names, mut ibms) = (Vec::new(), Vec::new());
        for i in skin.child("joints").map(|j| j.kids("input").collect::<Vec<_>>()).unwrap_or_default() {
            let src = srcs.get(idref(i.attr("source").unwrap_or("")));
            match i.attr("semantic") {
                Some("JOINT") => names = src.map(|s| s.names.clone()).unwrap_or_default(),
                Some("INV_BIND_MATRIX") => ibms = src.map(|s| s.floats.clone()).unwrap_or_default(),
                _ => {}
            }
        }
        for (k, name) in names.iter().enumerate() {
            if let (Some(j), true) = (find_joint(name), ibms.len() >= (k + 1) * 16) {
                let mut x = [0f32; 16];
                x.copy_from_slice(&ibms[k * 16..k * 16 + 16]);
                if let (Some(b), false) = (invert(&x), bind.contains_key(&j)) {
                    bind.insert(j, b);
                }
            }
        }
    }
    let mut node_of_joint = vec![0usize; scene.joints.len()];
    for (&n, &j) in &joint_of {
        node_of_joint[j] = n;
    }
    fn bind_world(j: usize, scene: &Scene, node_of_joint: &[usize], bind: &HashMap<usize, Mat>, worlds: &[Mat], depth: usize) -> Mat {
        if let Some(b) = bind.get(&j) {
            return *b;
        }
        let n = node_of_joint[j];
        match scene.joints[j].parent.filter(|_| depth < 256) {
            Some(p) => {
                let pb = bind_world(p, scene, node_of_joint, bind, worlds, depth + 1);
                mul(&pb, &mul(&invert(&worlds[node_of_joint[p]]).unwrap_or(IDENT), &worlds[n]))
            }
            None => worlds[n],
        }
    }
    let worlds: Vec<Mat> = nodes.iter().map(|n| n.world).collect();
    let binds: Vec<Mat> = (0..scene.joints.len()).map(|j| bind_world(j, &scene, &node_of_joint, &bind, &worlds, 0)).collect();
    for (j, b) in binds.into_iter().enumerate() {
        scene.joints[j].world = b;
    }

    for (ni, n) in nodes.iter().enumerate() {
        for ig in n.node.kids("instance_geometry") {
            let Some(g) = ig.attr("url").and_then(|u| ctx.by_id.get(idref(u)).copied()) else { continue };
            let rigid = nearest(ni).map(|j| vec![(j, 1.0f32)]);
            let det = det3(&n.world);
            for (mut m, _) in geometry(&mut ctx, &mut scene, g, &bindings(ig)) {
                m.object = n.node.attr("name").or(n.node.attr("id")).map(|x| x.to_string()).unwrap_or_else(|| m.name.clone());
                for p in &mut m.pos {
                    *p = point(&n.world, *p);
                }
                for q in &mut m.nrm {
                    *q = normal(&n.world, *q);
                }
                if det < 0.0 {
                    for t in &mut m.tris {
                        t.swap(1, 2);
                    }
                }
                if let Some(r) = &rigid {
                    m.skin = vec![r.clone(); m.pos.len()];
                }
                scene.meshes.push(m);
            }
        }
        for ic in n.node.kids("instance_controller") {
            let Some(ctrl) = ic.attr("url").and_then(|u| ctx.by_id.get(idref(u)).copied()) else { continue };
            let Some(skin) = ctrl.child("skin") else { continue };
            let Some(g) = skin.attr("source").and_then(|u| ctx.by_id.get(idref(u)).copied()) else { continue };
            let bsm: Mat = skin.child("bind_shape_matrix").map(|b| b.floats()).filter(|f| f.len() >= 16).map(|f| {
                let mut x = [0f32; 16];
                x.copy_from_slice(&f[..16]);
                x
            }).unwrap_or(IDENT);
            let mut srcs: HashMap<String, Source> = HashMap::new();
            for s in skin.kids("source") {
                if let Some(id) = s.attr("id") {
                    srcs.insert(id.to_string(), source(s));
                }
            }
            let (mut jnames, mut ibms) = (Vec::new(), Vec::new());
            if let Some(j) = skin.child("joints") {
                for i in j.kids("input") {
                    let src = srcs.get(idref(i.attr("source").unwrap_or("")));
                    match i.attr("semantic") {
                        Some("JOINT") => jnames = src.map(|s| s.names.clone()).unwrap_or_default(),
                        Some("INV_BIND_MATRIX") => ibms = src.map(|s| s.floats.clone()).unwrap_or_default(),
                        _ => {}
                    }
                }
            }
            let _ = &ibms;
            let skin_mats: Vec<(Option<usize>, Mat)> = jnames.iter().map(|name| (find_joint(name), bsm)).collect();
            let mut per_pos: Vec<Vec<(usize, f32)>> = Vec::new();
            if let Some(vw) = skin.child("vertex_weights") {
                let (mut joff, mut woff, mut wsrc) = (0usize, 1usize, None);
                let mut stride = 1;
                for i in vw.kids("input") {
                    let off: usize = i.attr("offset").and_then(|o| o.parse().ok()).unwrap_or(0);
                    stride = stride.max(off + 1);
                    match i.attr("semantic") {
                        Some("JOINT") => joff = off,
                        Some("WEIGHT") => {
                            woff = off;
                            wsrc = srcs.get(idref(i.attr("source").unwrap_or("")));
                        }
                        _ => {}
                    }
                }
                let vc: Vec<usize> = vw.child("vcount").map(|v| v.ints().into_iter().map(|x| x.max(0) as usize).collect()).unwrap_or_default();
                let v = vw.child("v").map(|v| v.ints()).unwrap_or_default();
                let mut p = 0;
                for &c in &vc {
                    let mut ws = Vec::new();
                    for _ in 0..c {
                        let ji = *v.get(p + joff).unwrap_or(&-1);
                        let wi = *v.get(p + woff).unwrap_or(&0) as usize;
                        let w = wsrc.and_then(|s| s.floats.get(wi).copied()).unwrap_or(0.0);
                        if ji >= 0 && w > 0.0 {
                            ws.push((ji as usize, w));
                        }
                        p += stride;
                    }
                    per_pos.push(ws);
                }
            }
            for (mut m, pos_index) in geometry(&mut ctx, &mut scene, g, &bindings(ic)) {
                m.object = n.node.attr("name").or(n.node.attr("id")).map(|x| x.to_string()).unwrap_or_else(|| m.name.clone());
                let mut skin_out = Vec::with_capacity(m.pos.len());
                for (k, p) in m.pos.iter_mut().enumerate() {
                    let ws = per_pos.get(pos_index[k]).cloned().unwrap_or_default();
                    let mut sum = [0f32; 16];
                    let mut total = 0.0;
                    let mut ours = Vec::new();
                    for (ji, w) in ws {
                        if let Some((Some(j), mm)) = skin_mats.get(ji) {
                            for e in 0..16 {
                                sum[e] += w * mm[e];
                            }
                            total += w;
                            ours.push((*j, w));
                        }
                    }
                    let mm = if total > 1e-6 { sum.map(|x| x / total) } else { mul(&n.world, &bsm) };
                    *p = point(&mm, *p);
                    if let Some(q) = m.nrm.get_mut(k) {
                        *q = normal(&mm, *q);
                    }
                    skin_out.push(ours);
                }
                m.skin = skin_out;
                scene.meshes.push(m);
            }
        }
    }
    let _ = invert(&IDENT);
    Ok(scene)
}

fn det3(m: &Mat) -> f32 {
    m[0] * (m[5] * m[10] - m[6] * m[9]) - m[1] * (m[4] * m[10] - m[6] * m[8]) + m[2] * (m[4] * m[9] - m[5] * m[8])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_triangle_with_a_material_and_up_axis() {
        let dae = br##"<?xml version="1.0"?><COLLADA><asset><unit meter="0.01"/><up_axis>Z_UP</up_axis></asset>
        <library_effects><effect id="e"><profile_COMMON><technique><lambert><diffuse><color>1 0 0 1</color></diffuse></lambert></technique></profile_COMMON></effect></library_effects>
        <library_materials><material id="m" name="red"><instance_effect url="#e"/></material></library_materials>
        <library_geometries><geometry id="g" name="tri"><mesh>
          <source id="p"><float_array count="9">0 0 0 1 0 0 0 1 0</float_array><technique_common><accessor stride="3"/></technique_common></source>
          <vertices id="v"><input semantic="POSITION" source="#p"/></vertices>
          <triangles material="sym" count="1"><input semantic="VERTEX" source="#v" offset="0"/><p>0 1 2</p></triangles>
        </mesh></geometry></library_geometries>
        <library_visual_scenes><visual_scene id="s"><node><translate>5 0 0</translate><instance_geometry url="#g"><bind_material><technique_common><instance_material symbol="sym" target="#m"/></technique_common></bind_material></instance_geometry></node></visual_scene></library_visual_scenes>
        <scene><instance_visual_scene url="#s"/></scene></COLLADA>"##;
        let s = read(dae, &|_| None, &|_| None).unwrap();
        assert!(s.up_z);
        assert_eq!(s.metres, 0.01);
        assert_eq!(s.meshes.len(), 1);
        assert_eq!(s.meshes[0].pos[1], [6.0, 0.0, 0.0]);
        assert_eq!(s.materials[s.meshes[0].material.unwrap()].color, [1.0, 0.0, 0.0, 1.0]);
    }
}
