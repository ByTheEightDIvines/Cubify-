use super::{load_image, Decode, Load, Material, Mesh, Scene};
use crate::bytes::{err, FormatError};

#[derive(Clone)]
struct Prop {
    name: String,
    ty: String,
    list: Option<String>,
}

struct Element {
    name: String,
    count: usize,
    props: Vec<Prop>,
}

fn size(t: &str) -> usize {
    match t {
        "char" | "uchar" | "int8" | "uint8" => 1,
        "short" | "ushort" | "int16" | "uint16" => 2,
        "double" | "float64" => 8,
        _ => 4,
    }
}

fn read_num(d: &[u8], p: &mut usize, t: &str, big: bool) -> Result<f64, FormatError> {
    let n = size(t);
    let b = d.get(*p..*p + n).ok_or_else(|| FormatError("PLY: cut short".into()))?;
    *p += n;
    let mut a = [0u8; 8];
    a[..n].copy_from_slice(b);
    if big {
        a[..n].reverse();
    }
    Ok(match t {
        "char" | "int8" => a[0] as i8 as f64,
        "uchar" | "uint8" => a[0] as f64,
        "short" | "int16" => i16::from_le_bytes([a[0], a[1]]) as f64,
        "ushort" | "uint16" => u16::from_le_bytes([a[0], a[1]]) as f64,
        "int" | "int32" => i32::from_le_bytes([a[0], a[1], a[2], a[3]]) as f64,
        "uint" | "uint32" => u32::from_le_bytes([a[0], a[1], a[2], a[3]]) as f64,
        "double" | "float64" => f64::from_le_bytes(a),
        _ => f32::from_le_bytes([a[0], a[1], a[2], a[3]]) as f64,
    })
}

pub fn read(data: &[u8], load: Load, decode: Decode) -> Result<Scene, FormatError> {
    let end = data.windows(10).position(|w| w == b"end_header").ok_or_else(|| FormatError("PLY: no end_header".into()))?;
    let header = String::from_utf8_lossy(&data[..end]);
    let mut body = end + 10;
    while body < data.len() && (data[body] == b'\r' || data[body] == b'\n') {
        body += 1;
        if data[body - 1] == b'\n' {
            break;
        }
    }
    let (mut format, mut elements, mut texture) = (String::new(), Vec::<Element>::new(), None::<String>);
    let mut game_axes = false;
    for line in header.lines() {
        let w: Vec<&str> = line.split_ascii_whitespace().collect();
        match w.as_slice() {
            ["format", f, ..] => format = f.to_string(),
            ["comment", "TextureFile", rest @ ..] => texture = Some(rest.join(" ")),
            ["comment", "exported", "by", "Cubify"] => game_axes = true,
            ["element", n, c] => elements.push(Element { name: n.to_string(), count: c.parse().unwrap_or(0), props: Vec::new() }),
            ["property", "list", ct, it, name] => {
                if let Some(e) = elements.last_mut() {
                    e.props.push(Prop { name: name.to_string(), ty: it.to_string(), list: Some(ct.to_string()) });
                }
            }
            ["property", t, name] => {
                if let Some(e) = elements.last_mut() {
                    e.props.push(Prop { name: name.to_string(), ty: t.to_string(), list: None });
                }
            }
            _ => {}
        }
    }
    let ascii = format == "ascii";
    let big = format == "binary_big_endian";
    if !ascii && !big && format != "binary_little_endian" {
        return err(format!("PLY: format {format} isn't known"));
    }
    let text = if ascii { String::from_utf8_lossy(&data[body..]).into_owned() } else { String::new() };
    let mut words = text.split_ascii_whitespace();
    let mut p = body;
    let mut next = |t: &str| -> Result<f64, FormatError> {
        if ascii {
            words.next().and_then(|w| w.parse::<f64>().ok()).ok_or_else(|| FormatError("PLY: cut short".into()))
        } else {
            read_num(data, &mut p, t, big)
        }
    };
    let mut m = Mesh { name: "mesh".into(), ..Default::default() };
    let (mut has_n, mut has_uv, mut has_c) = (false, false, false);
    for e in &elements {
        for _ in 0..e.count {
            if e.name == "vertex" {
                let (mut pos, mut nrm, mut uv, mut col) = ([0f32; 3], [0f32; 3], [0f32; 2], [1f32; 4]);
                for pr in &e.props {
                    if let Some(ct) = &pr.list {
                        let n = next(ct)? as usize;
                        for _ in 0..n {
                            next(&pr.ty)?;
                        }
                        continue;
                    }
                    let x = next(&pr.ty)?;
                    let norm = if matches!(pr.ty.as_str(), "uchar" | "uint8") { x / 255.0 } else if matches!(pr.ty.as_str(), "ushort" | "uint16") { x / 65535.0 } else { x };
                    match pr.name.as_str() {
                        "x" => pos[0] = x as f32,
                        "y" => pos[1] = x as f32,
                        "z" => pos[2] = x as f32,
                        "nx" => (nrm[0], has_n) = (x as f32, true),
                        "ny" => nrm[1] = x as f32,
                        "nz" => nrm[2] = x as f32,
                        "s" | "u" | "texture_u" | "texture_s" => (uv[0], has_uv) = (x as f32, true),
                        "t" | "v" | "texture_v" | "texture_t" => uv[1] = 1.0 - x as f32,
                        "red" | "r" => (col[0], has_c) = (norm as f32, true),
                        "green" | "g" => col[1] = norm as f32,
                        "blue" | "b" => col[2] = norm as f32,
                        "alpha" | "a" => col[3] = norm as f32,
                        _ => {}
                    }
                }
                m.pos.push(pos);
                m.nrm.push(nrm);
                m.uv.push(uv);
                m.col.push(col);
            } else if e.name == "face" {
                let mut poly: Vec<u32> = Vec::new();
                for pr in &e.props {
                    if let Some(ct) = &pr.list {
                        let n = next(ct)? as usize;
                        for _ in 0..n {
                            let v = next(&pr.ty)?;
                            if pr.name == "vertex_indices" || pr.name == "vertex_index" {
                                poly.push(v as u32);
                            }
                        }
                    } else {
                        next(&pr.ty)?;
                    }
                }
                for j in 1..poly.len().saturating_sub(1) {
                    m.tris.push([poly[0], poly[j], poly[j + 1]]);
                }
            } else {
                for pr in &e.props {
                    if let Some(ct) = &pr.list {
                        let n = next(ct)? as usize;
                        for _ in 0..n {
                            next(&pr.ty)?;
                        }
                    } else {
                        next(&pr.ty)?;
                    }
                }
            }
        }
    }
    let nv = m.pos.len() as u32;
    m.tris.retain(|t| t.iter().all(|&k| k < nv));
    if !has_n {
        m.nrm.clear();
    }
    if !has_uv {
        m.uv.clear();
    }
    if !has_c {
        m.col.clear();
    }
    let mut scene = Scene { up_z: !game_axes, metres: 1.0, ..Default::default() };
    if let Some(t) = texture {
        if let Some(img) = load_image(&t, load, decode, &mut scene.warnings) {
            scene.images.push(img);
            scene.materials.push(Material { name: "ply".into(), image: Some(0), ..Default::default() });
            m.material = Some(0);
        }
    }
    scene.meshes.push(m);
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ascii_and_binary() {
        let a = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0 255 0 0\n1 0 0 0 255 0\n0 1 0 0 0 255\n3 0 1 2\n";
        let s = read(a, &|_| None, &|_| None).unwrap();
        assert_eq!(s.meshes[0].tris, vec![[0, 1, 2]]);
        assert_eq!(s.meshes[0].col[1], [0.0, 1.0, 0.0, 1.0]);
        let mut b = b"ply\nformat binary_little_endian 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar uint vertex_indices\nend_header\n".to_vec();
        for p in [[0f32, 0., 0.], [2., 0., 0.], [0., 2., 0.]] {
            for x in p {
                b.extend_from_slice(&x.to_le_bytes());
            }
        }
        b.push(3);
        for k in [0u32, 1, 2] {
            b.extend_from_slice(&k.to_le_bytes());
        }
        let s = read(&b, &|_| None, &|_| None).unwrap();
        assert_eq!(s.meshes[0].pos[1], [2.0, 0.0, 0.0]);
        assert!(s.up_z);
    }
}
