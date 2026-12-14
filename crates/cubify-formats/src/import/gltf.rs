use std::collections::HashMap;

use super::json::{self, Json};
use super::{from_cols, invert, load_image, mul, normal, point, trs, Alpha, Decode, Image, Joint, Load, Mat, Material, Mesh, Scene, IDENT};
use crate::bytes::{err, FormatError};

struct Doc<'a> {
    j: Json,
    buffers: Vec<Vec<u8>>,
    load: Load<'a>,
}

fn b64(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        })
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for &c in s.as_bytes() {
        let Some(v) = val(c) else { continue };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

fn uri_bytes(uri: &str, load: Load) -> Option<Vec<u8>> {
    if let Some(rest) = uri.strip_prefix("data:") {
        let (_, data) = rest.split_once(',')?;
        return Some(b64(data));
    }
    load(&uri.replace("%20", " "))
}

impl Doc<'_> {
    fn view(&self, i: usize) -> Option<(&[u8], usize)> {
        let v = self.j.get("bufferViews")?.at(i)?;
        let buf = self.buffers.get(v.u("buffer")?)?;
        let off = v.u("byteOffset").unwrap_or(0);
        let len = v.u("byteLength")?;
        Some((buf.get(off..off + len)?, v.u("byteStride").unwrap_or(0)))
    }

    fn floats(&self, i: usize) -> Result<(Vec<f32>, usize), FormatError> {
        let a = self.j.get("accessors").and_then(|x| x.at(i)).ok_or_else(|| FormatError(format!("glTF: no accessor {i}")))?;
        let count = a.u("count").unwrap_or(0);
        let comps = match a.get("type").and_then(|t| t.str()).unwrap_or("SCALAR") {
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            "MAT3" => 9,
            _ => 1,
        };
        let ct = a.u("componentType").unwrap_or(5126);
        let norm = a.get("normalized").and_then(|n| n.bool()).unwrap_or(false);
        let csize = match ct {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            _ => 4,
        };
        let mut out = vec![0f32; count * comps];
        if let Some(bv) = a.u("bufferView") {
            let (data, stride) = self.view(bv).ok_or_else(|| FormatError("glTF: a buffer view is missing".into()))?;
            let off = a.u("byteOffset").unwrap_or(0);
            let stride = if stride > 0 { stride } else { comps * csize };
            for e in 0..count {
                for c in 0..comps {
                    let p = off + e * stride + c * csize;
                    let b = data.get(p..p + csize).ok_or_else(|| FormatError("glTF: an accessor runs past its buffer".into()))?;
                    out[e * comps + c] = match ct {
                        5120 => b[0] as i8 as f32 / if norm { 127.0 } else { 1.0 },
                        5121 => b[0] as f32 / if norm { 255.0 } else { 1.0 },
                        5122 => i16::from_le_bytes([b[0], b[1]]) as f32 / if norm { 32767.0 } else { 1.0 },
                        5123 => u16::from_le_bytes([b[0], b[1]]) as f32 / if norm { 65535.0 } else { 1.0 },
                        5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32,
                        _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                    };
                }
            }
        }
        if let Some(sp) = a.get("sparse") {
            let n = sp.u("count").unwrap_or(0);
            if let (Some(ix), Some(vals)) = (sp.get("indices"), sp.get("values")) {
                let (idata, _) = self.view(ix.u("bufferView").unwrap_or(usize::MAX)).ok_or_else(|| FormatError("glTF: sparse indices missing".into()))?;
                let (vdata, _) = self.view(vals.u("bufferView").unwrap_or(usize::MAX)).ok_or_else(|| FormatError("glTF: sparse values missing".into()))?;
                let ict = ix.u("componentType").unwrap_or(5125);
                let (io, vo) = (ix.u("byteOffset").unwrap_or(0), vals.u("byteOffset").unwrap_or(0));
                for s in 0..n {
                    let at = match ict {
                        5121 => *idata.get(io + s).unwrap_or(&0) as usize,
                        5123 => idata.get(io + 2 * s..io + 2 * s + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).unwrap_or(0),
                        _ => idata.get(io + 4 * s..io + 4 * s + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).unwrap_or(0),
                    };
                    for c in 0..comps {
                        let q = vo + (s * comps + c) * 4;
                        if let (Some(b), true) = (vdata.get(q..q + 4), at < count) {
                            out[at * comps + c] = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                        }
                    }
                }
            }
        }
        Ok((out, comps))
    }

    fn node_local(n: &Json) -> Mat {
        let m = n.nums("matrix");
        if m.len() == 16 {
            return from_cols(&m);
        }
        let t = n.nums("translation");
        let r = n.nums("rotation");
        let s = n.nums("scale");
        trs(
            if t.len() == 3 { [t[0] as f32, t[1] as f32, t[2] as f32] } else { [0.0; 3] },
            if r.len() == 4 { [r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32] } else { [0.0, 0.0, 0.0, 1.0] },
            if s.len() == 3 { [s[0] as f32, s[1] as f32, s[2] as f32] } else { [1.0; 3] },
        )
    }
}

pub fn read(data: &[u8], load: Load, decode: Decode) -> Result<Scene, FormatError> {
    let (text, bin) = if data.starts_with(b"glTF") {
        let mut p = 12;
        let (mut text, mut bin) = (String::new(), None);
        while p + 8 <= data.len() {
            let len = u32::from_le_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]) as usize;
            let kind = &data[p + 4..p + 8];
            let chunk = data.get(p + 8..p + 8 + len).ok_or_else(|| FormatError("GLB: a chunk runs past the end".into()))?;
            if kind == b"JSON" {
                text = String::from_utf8_lossy(chunk).into_owned();
            } else if kind == b"BIN\0" {
                bin = Some(chunk.to_vec());
            }
            p += 8 + len;
        }
        (text, bin)
    } else {
        (String::from_utf8_lossy(data).into_owned(), None)
    };
    let j = json::parse(&text)?;
    let mut scene = Scene { metres: 1.0, ..Default::default() };
    let mut buffers = Vec::new();
    for (i, b) in j.get("buffers").map(|b| b.arr()).unwrap_or(&[]).iter().enumerate() {
        match b.get("uri").and_then(|u| u.str()) {
            Some(uri) => match uri_bytes(uri, load) {
                Some(bytes) => buffers.push(bytes),
                None => return err(format!("glTF: buffer {uri} not found next to the model")),
            },
            None if i == 0 => buffers.push(bin.clone().unwrap_or_default()),
            None => buffers.push(Vec::new()),
        }
    }
    let doc = Doc { j, buffers, load };

    let mut image_of: HashMap<usize, Option<usize>> = HashMap::new();
    let mut get_image = |scene: &mut Scene, ii: usize| -> Option<usize> {
        *image_of.entry(ii).or_insert_with(|| {
            let im = doc.j.get("images")?.at(ii)?;
            let name = im.get("name").and_then(|n| n.str()).map(|s| s.to_string()).unwrap_or_else(|| format!("image{ii}"));
            let bytes = match (im.get("uri").and_then(|u| u.str()), im.u("bufferView")) {
                (Some(uri), _) if !uri.starts_with("data:") => {
                    let img = load_image(uri, doc.load, decode, &mut scene.warnings)?;
                    scene.images.push(img);
                    return Some(scene.images.len() - 1);
                }
                (Some(uri), _) => uri_bytes(uri, doc.load),
                (None, Some(bv)) => doc.view(bv).map(|(b, _)| b.to_vec()),
                _ => None,
            }?;
            match decode(&bytes) {
                Some((w, h, rgba)) => {
                    scene.images.push(Image { name, width: w, height: h, rgba });
                    Some(scene.images.len() - 1)
                }
                None => {
                    scene.warnings.push(format!("texture {name} could not be read (PNG and JPEG work)"));
                    None
                }
            }
        })
    };
    let mats: Vec<Json> = doc.j.get("materials").map(|m| m.arr().to_vec()).unwrap_or_default();
    for (mi, m) in mats.iter().enumerate() {
        let pbr = m.get("pbrMetallicRoughness");
        let c = pbr.map(|p| p.nums("baseColorFactor")).unwrap_or_default();
        let mut mat = Material { name: m.get("name").and_then(|n| n.str()).map(|s| s.to_string()).unwrap_or_else(|| format!("material{mi}")), ..Default::default() };
        if c.len() == 4 {
            mat.color = [c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32];
        }
        mat.alpha = match m.get("alphaMode").and_then(|a| a.str()) {
            Some("MASK") => Alpha::Cutout,
            Some("BLEND") => Alpha::Blend,
            Some("OPAQUE") => Alpha::Opaque,
            _ => Alpha::Opaque,
        };
        if let Some(ti) = pbr.and_then(|p| p.get("baseColorTexture")).and_then(|t| t.u("index")) {
            if let Some(t) = doc.j.get("textures").and_then(|t| t.at(ti)) {
                if let Some(src) = t.u("source") {
                    mat.image = get_image(&mut scene, src);
                }
                if let Some(s) = t.u("sampler").and_then(|s| doc.j.get("samplers").and_then(|x| x.at(s))) {
                    mat.wrap = match s.u("wrapS").unwrap_or(10497) {
                        33071 => 0,
                        33648 => 2,
                        _ => 1,
                    };
                }
            }
        }
        scene.materials.push(mat);
    }

    let nodes: Vec<Json> = doc.j.get("nodes").map(|n| n.arr().to_vec()).unwrap_or_default();
    let mut parent: Vec<Option<usize>> = vec![None; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        for c in n.get("children").map(|c| c.arr()).unwrap_or(&[]) {
            if let Some(k) = c.num().map(|x| x as usize).filter(|&k| k < nodes.len()) {
                parent[k] = Some(i);
            }
        }
    }
    let mut world: Vec<Option<Mat>> = vec![None; nodes.len()];
    fn world_of(i: usize, nodes: &[Json], parent: &[Option<usize>], world: &mut Vec<Option<Mat>>, depth: usize) -> Mat {
        if let Some(w) = world[i] {
            return w;
        }
        let local = Doc::node_local(&nodes[i]);
        let w = match parent[i].filter(|_| depth < 256) {
            Some(p) => mul(&world_of(p, nodes, parent, world, depth + 1), &local),
            None => local,
        };
        world[i] = Some(w);
        w
    }
    let worlds: Vec<Mat> = (0..nodes.len()).map(|i| world_of(i, &nodes, &parent, &mut world, 0)).collect();

    let scene_nodes: Vec<usize> = {
        let si = doc.j.u("scene").unwrap_or(0);
        match doc.j.get("scenes").and_then(|s| s.at(si)) {
            Some(s) => s.nums("nodes").into_iter().map(|x| x as usize).collect(),
            None => (0..nodes.len()).filter(|&i| parent[i].is_none()).collect(),
        }
    };
    let mut shown = vec![false; nodes.len()];
    let mut stack = scene_nodes.clone();
    while let Some(i) = stack.pop() {
        if i < nodes.len() && !shown[i] {
            shown[i] = true;
            stack.extend(nodes[i].nums("children").into_iter().map(|x| x as usize));
        }
    }

    let skins: Vec<Json> = doc.j.get("skins").map(|s| s.arr().to_vec()).unwrap_or_default();
    let mut joint_of_node: HashMap<usize, usize> = HashMap::new();
    let mut bind_of_node: HashMap<usize, Mat> = HashMap::new();
    for s in &skins {
        let ibm = s.u("inverseBindMatrices").map(|a| doc.floats(a)).transpose()?.map(|(v, _)| v).unwrap_or_default();
        for (k, jn) in s.nums("joints").into_iter().map(|x| x as usize).enumerate() {
            if jn >= nodes.len() {
                continue;
            }
            if ibm.len() >= (k + 1) * 16 && !bind_of_node.contains_key(&jn) {
                if let Some(b) = invert(&from_cols(&ibm[k * 16..k * 16 + 16].iter().map(|&x| x as f64).collect::<Vec<_>>())) {
                    bind_of_node.insert(jn, b);
                }
            }
            if !joint_of_node.contains_key(&jn) {
                joint_of_node.insert(jn, scene.joints.len());
                scene.joints.push(Joint { name: nodes[jn].get("name").and_then(|n| n.str()).unwrap_or("joint").to_string(), parent: None, world: worlds[jn] });
            }
        }
    }
    let nearest_joint = |mut n: usize| -> Option<usize> {
        for _ in 0..256 {
            n = parent[n]?;
            if let Some(&j) = joint_of_node.get(&n) {
                return Some(j);
            }
        }
        None
    };
    let jnodes: Vec<(usize, usize)> = joint_of_node.iter().map(|(&n, &j)| (n, j)).collect();
    for &(n, j) in &jnodes {
        scene.joints[j].parent = nearest_joint(n);
    }
    let mut node_of_joint = vec![0usize; scene.joints.len()];
    for &(n, j) in &jnodes {
        node_of_joint[j] = n;
    }
    fn bind_world(j: usize, scene: &Scene, node_of_joint: &[usize], bind_of_node: &HashMap<usize, Mat>, worlds: &[Mat], depth: usize) -> Mat {
        let n = node_of_joint[j];
        if let Some(b) = bind_of_node.get(&n) {
            return *b;
        }
        match scene.joints[j].parent.filter(|_| depth < 256) {
            Some(p) => {
                let pb = bind_world(p, scene, node_of_joint, bind_of_node, worlds, depth + 1);
                let rel = mul(&invert(&worlds[node_of_joint[p]]).unwrap_or(IDENT), &worlds[n]);
                mul(&pb, &rel)
            }
            None => worlds[n],
        }
    }
    let binds: Vec<Mat> = (0..scene.joints.len()).map(|j| bind_world(j, &scene, &node_of_joint, &bind_of_node, &worlds, 0)).collect();
    for (j, b) in binds.into_iter().enumerate() {
        scene.joints[j].world = b;
    }

    for (ni, n) in nodes.iter().enumerate() {
        let Some(mi) = n.u("mesh") else { continue };
        if !shown[ni] {
            continue;
        }
        let Some(mesh) = doc.j.get("meshes").and_then(|m| m.at(mi)) else { continue };
        let skin = n.u("skin").and_then(|s| skins.get(s));
        let skin_mats: Vec<(usize, Mat)> = match skin {
            Some(s) => s.nums("joints").into_iter().map(|jn| (joint_of_node.get(&(jn as usize)).copied().unwrap_or(0), IDENT)).collect(),
            None => Vec::new(),
        };
        let rigid_joint = if skin.is_none() { nearest_joint(ni).or_else(|| joint_of_node.get(&ni).copied()) } else { None };
        for (pi, prim) in mesh.get("primitives").map(|p| p.arr()).unwrap_or(&[]).iter().enumerate() {
            let mode = prim.u("mode").unwrap_or(4);
            if !(4..=6).contains(&mode) {
                continue;
            }
            let at = prim.get("attributes");
            let Some(pa) = at.and_then(|a| a.u("POSITION")) else { continue };
            let (pos, _) = doc.floats(pa)?;
            let nv = pos.len() / 3;
            let get = |k: &str| -> Result<Option<(Vec<f32>, usize)>, FormatError> { at.and_then(|a| a.u(k)).map(|i| doc.floats(i)).transpose() };
            let nrm = get("NORMAL")?;
            let uv = get("TEXCOORD_0")?;
            let col = get("COLOR_0")?;
            let jts = get("JOINTS_0")?;
            let wts = get("WEIGHTS_0")?;
            let idx: Vec<u32> = match prim.u("indices") {
                Some(i) => doc.floats(i)?.0.into_iter().map(|x| x as u32).collect(),
                None => (0..nv as u32).collect(),
            };
            let object = n.get("name").and_then(|x| x.str()).or_else(|| mesh.get("name").and_then(|x| x.str())).map(|x| x.to_string()).unwrap_or_else(|| format!("mesh{ni}"));
            let _ = pi;
            let mut m = Mesh { name: object.clone(), object, material: prim.u("material"), ..Default::default() };
            let skinned = !skin_mats.is_empty() && jts.is_some() && wts.is_some();
            for v in 0..nv {
                let p = [pos[v * 3], pos[v * 3 + 1], pos[v * 3 + 2]];
                let nn = nrm.as_ref().filter(|(a, _)| a.len() >= nv * 3).map(|(a, _)| [a[v * 3], a[v * 3 + 1], a[v * 3 + 2]]);
                let (wp, wn, sk) = if skinned {
                    let (ja, jc) = jts.as_ref().expect("joints");
                    let (wa, wc) = wts.as_ref().expect("weights");
                    let mut wsum = [0f32; 16];
                    let mut ws: Vec<(usize, f32)> = Vec::new();
                    for c in 0..(*jc).min(*wc).min(4) {
                        let (k, w) = (ja[v * jc + c] as usize, wa[v * wc + c]);
                        if w <= 0.0 {
                            continue;
                        }
                        if let Some((jj, mm)) = skin_mats.get(k) {
                            for e in 0..16 {
                                wsum[e] += w * mm[e];
                            }
                            ws.push((*jj, w));
                        }
                    }
                    if ws.is_empty() {
                        (point(&worlds[ni], p), nn.map(|x| normal(&worlds[ni], x)), Vec::new())
                    } else {
                        let total: f32 = ws.iter().map(|x| x.1).sum();
                        let wm = wsum.map(|x| x / total);
                        (point(&wm, p), nn.map(|x| normal(&wm, x)), ws)
                    }
                } else {
                    (point(&worlds[ni], p), nn.map(|x| normal(&worlds[ni], x)), rigid_joint.map(|j| vec![(j, 1.0)]).unwrap_or_default())
                };
                m.pos.push(wp);
                if let Some(x) = wn {
                    m.nrm.push(x);
                }
                if let Some((a, c)) = &uv {
                    m.uv.push([a[v * c], a[v * c + 1]]);
                }
                if let Some((a, c)) = &col {
                    m.col.push(if *c >= 4 { [a[v * 4], a[v * 4 + 1], a[v * 4 + 2], a[v * 4 + 3]] } else { [a[v * c], a[v * c + 1], a[v * c + 2], 1.0] });
                }
                if !sk.is_empty() || !m.skin.is_empty() {
                    m.skin.resize(v, Vec::new());
                    m.skin.push(sk);
                }
            }
            if !m.skin.is_empty() {
                m.skin.resize(nv, Vec::new());
            }
            match mode {
                4 => {
                    for t in idx.chunks_exact(3) {
                        m.tris.push([t[0], t[1], t[2]]);
                    }
                }
                5 => {
                    for k in 0..idx.len().saturating_sub(2) {
                        m.tris.push(if k % 2 == 0 { [idx[k], idx[k + 1], idx[k + 2]] } else { [idx[k + 1], idx[k], idx[k + 2]] });
                    }
                }
                _ => {
                    for k in 1..idx.len().saturating_sub(1) {
                        m.tris.push([idx[0], idx[k], idx[k + 1]]);
                    }
                }
            }
            m.tris.retain(|t| t.iter().all(|&k| (k as usize) < nv));
            if skin.is_none() && det3(&worlds[ni]) < 0.0 {
                for t in &mut m.tris {
                    t.swap(1, 2);
                }
            }
            scene.meshes.push(m);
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
    fn reads_a_skinned_triangle() {
        let mut bin: Vec<u8> = Vec::new();
        for p in [[0f32, 0., 0.], [1., 0., 0.], [0., 1., 0.]] {
            for x in p {
                bin.extend_from_slice(&x.to_le_bytes());
            }
        }
        for j in [[0u8, 1, 0, 0], [0, 1, 0, 0], [1, 0, 0, 0]] {
            bin.extend_from_slice(&j);
        }
        for w in [[1f32, 0., 0., 0.], [0.5, 0.5, 0., 0.], [1., 0., 0., 0.]] {
            for x in w {
                bin.extend_from_slice(&x.to_le_bytes());
            }
        }
        for t in [[0f32, 0., 0.], [0., -2., 0.]] {
            let m = [1f32, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., t[0], t[1], t[2], 1.];
            for x in m {
                bin.extend_from_slice(&x.to_le_bytes());
            }
        }
        let enc = {
            const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut s = String::new();
            for c in bin.chunks(3) {
                let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
                for k in 0..4 {
                    if k <= c.len() {
                        s.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
                    } else {
                        s.push('=');
                    }
                }
            }
            s
        };
        let gltf = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0,1]}}],
            "nodes":[{{"name":"root","children":[2]}},{{"mesh":0,"skin":0}},{{"name":"arm","translation":[0,2,0]}}],
            "skins":[{{"joints":[0,2],"inverseBindMatrices":3}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}}}]}}],
            "buffers":[{{"byteLength":{},"uri":"data:application/octet-stream;base64,{enc}"}}],
            "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":12}},{{"buffer":0,"byteOffset":48,"byteLength":48}},{{"buffer":0,"byteOffset":96,"byteLength":128}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},{{"bufferView":1,"componentType":5121,"count":3,"type":"VEC4"}},{{"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"}},{{"bufferView":3,"componentType":5126,"count":2,"type":"MAT4"}}]}}"#,
            bin.len()
        );
        let s = read(gltf.as_bytes(), &|_| None, &|_| None).unwrap();
        assert_eq!(s.joints.len(), 2);
        assert_eq!(s.joints[1].parent, Some(0));
        assert_eq!(s.joints[1].world[7], 2.0);
        let m = &s.meshes[0];
        assert_eq!(m.tris, vec![[0, 1, 2]]);
        assert_eq!(m.pos[1], [1.0, 0.0, 0.0]);
        assert_eq!(m.skin[1].len(), 2);
        let (d, _) = crate::import::to_bmd(&s, crate::import::Place { scale: 10.0, up_z: false, align: crate::import::IDENT }).unwrap();
        let b = crate::bmd::read(&d, "t").unwrap();
        assert_eq!(b.joints.len(), 2);
        assert_eq!(b.joints[1].name, "arm");
        assert!((b.joints[1].translation[1] - 20.0).abs() < 1e-3, "{:?}", b.joints[1].translation);
        assert!(!b.envelopes.is_empty());
        assert_eq!(crate::check::problems(&d).unwrap(), Vec::<String>::new());
        let geo = b.build_geometry();
        let mut xs: Vec<f32> = geo[0].positions.iter().map(|p| p[0]).collect();
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!((xs[xs.len() - 1] - 10.0).abs() < 1e-3, "the vertex at x = 1 (x10) stays put: {xs:?}");
    }
}
