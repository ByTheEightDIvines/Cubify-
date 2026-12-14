use std::collections::HashMap;

use super::{load_image, Alpha, Decode, Image, Load, Material, Mesh, Scene};
use crate::bytes::FormatError;

pub fn read(data: &[u8], load: Load, decode: Decode) -> Result<Scene, FormatError> {
    let text = String::from_utf8_lossy(data);
    let mut scene = Scene { metres: 1.0, ..Default::default() };
    let (mut v, mut vc, mut vt, mut vn): (Vec<[f32; 3]>, Vec<[f32; 4]>, Vec<[f32; 2]>, Vec<[f32; 3]>) = Default::default();
    let mut mats: HashMap<String, usize> = HashMap::new();
    let mut cur: Option<usize> = None;
    let mut meshes: Vec<Mesh> = Vec::new();
    let mut mesh_of: HashMap<(String, Option<usize>), usize> = HashMap::new();
    let mut object = String::new();
    let mut vmap: Vec<HashMap<(i64, i64, i64), u32>> = Vec::new();
    let mut images: HashMap<String, Option<usize>> = HashMap::new();
    let idx = |s: &str, n: usize| -> Option<i64> {
        let i: i64 = s.parse().ok()?;
        Some(if i < 0 { n as i64 + i } else { i - 1 })
    };
    for line in text.lines() {
        let mut it = line.split_ascii_whitespace();
        let Some(tag) = it.next() else { continue };
        let f: Vec<f32> = it.clone().filter_map(|x| x.parse().ok()).collect();
        match tag {
            "v" if f.len() >= 3 => {
                v.push([f[0], f[1], f[2]]);
                vc.push(if f.len() >= 6 { [f[3], f[4], f[5], 1.0] } else { [1.0; 4] });
            }
            "vt" if f.len() >= 2 => vt.push([f[0], 1.0 - f[1]]),
            "vn" if f.len() >= 3 => vn.push([f[0], f[1], f[2]]),
            "mtllib" => {
                let name = line[tag.len()..].trim();
                if let Some(bytes) = load(name) {
                    read_mtl(&String::from_utf8_lossy(&bytes), &mut scene, &mut mats, &mut images, load, decode);
                } else {
                    scene.warnings.push(format!("{name} (the materials) not found next to the model"));
                }
            }
            "o" => object = line[tag.len()..].trim().to_string(),
            "g" if object.is_empty() => object = line[tag.len()..].trim().to_string(),
            "usemtl" => {
                let name = line[tag.len()..].trim().to_string();
                cur = Some(*mats.entry(name.clone()).or_insert_with(|| {
                    scene.materials.push(Material { name, ..Default::default() });
                    scene.materials.len() - 1
                }));
            }
            "f" => {
                let mi = *mesh_of.entry((object.clone(), cur)).or_insert_with(|| {
                    let name = if object.is_empty() { cur.map(|c| scene.materials[c].name.clone()).unwrap_or_else(|| "mesh".into()) } else { object.clone() };
                    meshes.push(Mesh { name, object: object.clone(), material: cur, ..Default::default() });
                    vmap.push(HashMap::new());
                    meshes.len() - 1
                });
                let mut poly: Vec<u32> = Vec::new();
                for corner in line[1..].split_ascii_whitespace() {
                    let mut p = corner.split('/');
                    let Some(pi) = p.next().and_then(|s| idx(s, v.len())).filter(|&i| i >= 0 && (i as usize) < v.len()) else { continue };
                    let ti = p.next().and_then(|s| idx(s, vt.len())).filter(|&i| i >= 0 && (i as usize) < vt.len()).unwrap_or(-1);
                    let ni = p.next().and_then(|s| idx(s, vn.len())).filter(|&i| i >= 0 && (i as usize) < vn.len()).unwrap_or(-1);
                    let m = &mut meshes[mi];
                    let k = *vmap[mi].entry((pi, ti, ni)).or_insert_with(|| {
                        m.pos.push(v[pi as usize]);
                        m.col.push(vc[pi as usize]);
                        m.uv.push(if ti >= 0 { vt[ti as usize] } else { [0.0, 0.0] });
                        if ni >= 0 {
                            m.nrm.push(vn[ni as usize]);
                        }
                        (m.pos.len() - 1) as u32
                    });
                    poly.push(k);
                }
                for j in 1..poly.len().saturating_sub(1) {
                    meshes[mi].tris.push([poly[0], poly[j], poly[j + 1]]);
                }
            }
            _ => {}
        }
    }
    for m in &mut meshes {
        if m.nrm.len() != m.pos.len() {
            m.nrm.clear();
        }
        if m.col.iter().all(|c| *c == [1.0; 4]) {
            m.col.clear();
        }
    }
    scene.meshes = meshes;
    Ok(scene)
}

fn read_mtl(text: &str, scene: &mut Scene, mats: &mut HashMap<String, usize>, images: &mut HashMap<String, Option<usize>>, load: Load, decode: Decode) {
    let mut cur: Option<usize> = None;
    for line in text.lines() {
        let mut it = line.split_ascii_whitespace();
        let Some(tag) = it.next() else { continue };
        let f: Vec<f32> = it.clone().filter_map(|x| x.parse().ok()).collect();
        match tag {
            "newmtl" => {
                let name = line[tag.len()..].trim().to_string();
                let i = *mats.entry(name.clone()).or_insert_with(|| {
                    scene.materials.push(Material { name, ..Default::default() });
                    scene.materials.len() - 1
                });
                cur = Some(i);
            }
            "Kd" if f.len() >= 3 => {
                if let Some(c) = cur {
                    let a = scene.materials[c].color[3];
                    scene.materials[c].color = [f[0], f[1], f[2], a];
                }
            }
            "d" if !f.is_empty() => {
                if let Some(c) = cur {
                    scene.materials[c].color[3] = f[0];
                }
            }
            "Tr" if !f.is_empty() => {
                if let Some(c) = cur {
                    scene.materials[c].color[3] = 1.0 - f[0];
                }
            }
            "map_Kd" => {
                let path = line[tag.len()..].split_ascii_whitespace().last().unwrap_or("").to_string();
                if let (Some(c), false) = (cur, path.is_empty()) {
                    let ii = *images.entry(path.clone()).or_insert_with(|| {
                        load_image(&path, load, decode, &mut scene.warnings).map(|img: Image| {
                            scene.images.push(img);
                            scene.images.len() - 1
                        })
                    });
                    scene.materials[c].image = ii;
                    scene.materials[c].color = [1.0, 1.0, 1.0, scene.materials[c].color[3]];
                }
            }
            "map_d" => {
                if let Some(c) = cur {
                    scene.materials[c].alpha = Alpha::Auto;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_quad_with_a_material() {
        let obj = b"mtllib m.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nvn 0 0 1\nusemtl red\nf 1/1/1 2/2/1 3/3/1 4/4/1\n";
        let mtl = b"newmtl red\nKd 1 0 0\nd 1\n";
        let load = |n: &str| if n == "m.mtl" { Some(mtl.to_vec()) } else { None };
        let s = read(obj, &load, &|_| None).unwrap();
        assert_eq!(s.meshes.len(), 1);
        assert_eq!(s.meshes[0].tris, vec![[0, 1, 2], [0, 2, 3]]);
        assert_eq!(s.meshes[0].uv[2], [1.0, 0.0]);
        assert_eq!(s.materials[0].color, [1.0, 0.0, 0.0, 1.0]);
    }
}
