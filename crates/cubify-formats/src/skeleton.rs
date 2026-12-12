use crate::bmd::Bmd;
use crate::bytes::{u16_at, u32_at, FormatError};

fn sec(d: &[u8], b: &Bmd, tag: &[u8; 4]) -> Result<(usize, usize), FormatError> {
    let o = b.section(tag).ok_or_else(|| FormatError(format!("no {} section", String::from_utf8_lossy(tag))))?;
    Ok((o, u32_at(d, o + 4)? as usize))
}

fn nodes(d: &[u8], o: usize) -> Result<Vec<(u16, u16)>, FormatError> {
    let mut p = o + u32_at(d, o + 0x14)? as usize;
    let mut out = Vec::new();
    for _ in 0..1_000_000 {
        let t = u16_at(d, p)?;
        let i = u16_at(d, p + 2)?;
        p += 4;
        if t == 0 {
            return Ok(out);
        }
        out.push((t, i));
    }
    Err(FormatError("INF1 never ends".into()))
}

struct Node {
    t: u16,
    i: u16,
    kids: Vec<Node>,
}

fn tree(n: &[(u16, u16)]) -> Vec<Node> {
    fn parse(n: &[(u16, u16)], at: &mut usize) -> Vec<Node> {
        let mut out: Vec<Node> = Vec::new();
        while *at < n.len() {
            let (t, i) = n[*at];
            *at += 1;
            match t {
                1 => {
                    let kids = parse(n, at);
                    match out.last_mut() {
                        Some(last) => last.kids.extend(kids),
                        None => out.extend(kids),
                    }
                }
                2 => return out,
                _ => out.push(Node { t, i, kids: Vec::new() }),
            }
        }
        out
    }
    let mut at = 0;
    parse(n, &mut at)
}

fn strip(nodes: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::new();
    for nd in nodes {
        let kids = strip(nd.kids);
        if nd.t == 0x10 {
            out.push(Node { t: nd.t, i: nd.i, kids });
        } else {
            out.extend(kids);
        }
    }
    out
}

fn emit(nodes: &[Node], out: &mut Vec<(u16, u16)>) {
    for nd in nodes {
        out.push((nd.t, nd.i));
        if !nd.kids.is_empty() {
            out.push((1, 0));
            emit(&nd.kids, out);
            out.push((2, 0));
        }
    }
}

#[cfg(test)]
fn joints_only(n: &[(u16, u16)]) -> Vec<(u16, u16)> {
    let mut out = Vec::new();
    emit(&strip(tree(n)), &mut out);
    out
}

fn draws(n: &[(u16, u16)]) -> Vec<(u16, u16)> {
    let mut cur = None;
    let mut out = Vec::new();
    for &(t, i) in n {
        match t {
            0x11 => cur = Some(i),
            0x12 => out.push((cur.unwrap_or(0), i)),
            _ => {}
        }
    }
    out
}

fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

pub fn with_skeleton(target: &[u8], tb: &Bmd, source: &[u8], sb: &Bmd) -> Result<Vec<u8>, FormatError> {
    let (so, sl) = sec(source, sb, b"JNT1")?;
    let jnt1 = source[so..so + sl].to_vec();
    let (sio, _) = sec(source, sb, b"INF1")?;
    let joints = strip(tree(&nodes(source, sio)?));
    assemble(target, tb, jnt1, joints)
}

pub fn new_skeleton(target: &[u8], tb: &Bmd, joints: &[(String, Option<usize>, [f32; 3])]) -> Result<Vec<u8>, FormatError> {
    let j: Vec<(String, Option<usize>, [f32; 3], [f32; 3])> = joints.iter().map(|(n, p, t)| (n.clone(), *p, [0.0; 3], *t)).collect();
    new_skeleton_srt(target, tb, &j)
}

pub fn new_skeleton_srt(target: &[u8], tb: &Bmd, joints: &[(String, Option<usize>, [f32; 3], [f32; 3])]) -> Result<Vec<u8>, FormatError> {
    let specs: Vec<JointSpec> = joints.iter().map(|(n, p, r, t)| JointSpec { name: n.clone(), parent: *p, kind: 0, compensate: 0, scale: [1.0; 3], rotation: *r, translation: *t }).collect();
    new_skeleton_full(target, tb, &specs)
}

#[derive(Debug, Clone, PartialEq)]
pub struct JointSpec {
    pub name: String,
    pub parent: Option<usize>,
    pub kind: u16,
    pub compensate: u8,
    pub scale: [f32; 3],
    pub rotation: [f32; 3],
    pub translation: [f32; 3],
}

pub fn joint_specs(d: &[u8], b: &Bmd) -> Result<Vec<JointSpec>, FormatError> {
    let (o, _) = sec(d, b, b"JNT1")?;
    let e = o + u32_at(d, o + 0x0C)? as usize;
    let idx = o + u32_at(d, o + 0x10)? as usize;
    let mut out = Vec::with_capacity(b.joints.len());
    for (i, j) in b.joints.iter().enumerate() {
        let k = u16::from_be_bytes([d[idx + 2 * i], d[idx + 2 * i + 1]]) as usize;
        let q = e + 0x40 * k;
        let raw = d.get(q..q + 4).ok_or_else(|| FormatError("JNT1 entry runs past the end".into()))?;
        out.push(JointSpec { name: j.name.clone(), parent: j.parent, kind: u16::from_be_bytes([raw[0], raw[1]]), compensate: raw[2], scale: j.scale, rotation: j.rotation, translation: j.translation });
    }
    Ok(out)
}

pub fn new_skeleton_full(target: &[u8], tb: &Bmd, joints: &[JointSpec]) -> Result<Vec<u8>, FormatError> {
    if joints.is_empty() || joints[0].parent.is_some() {
        return Err(FormatError("the first joint must be the root (no parent)".into()));
    }
    let n = joints.len();
    let mut j = b"JNT1".to_vec();
    j.extend_from_slice(&[0; 4]);
    j.extend_from_slice(&(n as u16).to_be_bytes());
    j.extend_from_slice(&[0xFF, 0xFF]);
    let entries_at = 0x18u32;
    let index_at = entries_at + 0x40 * n as u32;
    let names_at = (index_at + 2 * n as u32 + 3) & !3;
    for v in [entries_at, index_at, names_at] {
        j.extend_from_slice(&v.to_be_bytes());
    }
    let root_box = {
        let (mut lo, mut hi, mut far) = ([f32::MAX; 3], [f32::MIN; 3], 0f32);
        for g in tb.build_geometry() {
            for p in &g.positions {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
                far = far.max((p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt());
            }
        }
        if lo[0] > hi[0] {
            (0.0f32, [0.0f32; 6])
        } else {
            (far, [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]])
        }
    };
    for (ji, js) in joints.iter().enumerate() {
        let (r, t) = (&js.rotation, &js.translation);
        j.extend_from_slice(&js.kind.to_be_bytes());
        j.push(js.compensate);
        j.push(0xFF);
        for v in js.scale {
            j.extend_from_slice(&v.to_be_bytes());
        }
        for a in r {
            let v = (a / std::f32::consts::PI * 32768.0).round() as i64;
            j.extend_from_slice(&((((v + 32768).rem_euclid(65536)) - 32768) as i16).to_be_bytes());
        }
        j.extend_from_slice(&[0xFF, 0xFF]);
        for v in t {
            j.extend_from_slice(&v.to_be_bytes());
        }
        let (rad, bx) = if ji == 0 { root_box } else { (0.0, [0.0; 6]) };
        j.extend_from_slice(&rad.to_be_bytes());
        for v in bx {
            j.extend_from_slice(&v.to_be_bytes());
        }
    }
    for i in 0..n {
        j.extend_from_slice(&(i as u16).to_be_bytes());
    }
    while j.len() < names_at as usize {
        j.push(0);
    }
    j.extend_from_slice(&crate::bmdw::name_table(&joints.iter().map(|x| x.name.clone()).collect::<Vec<_>>()));
    while j.len() % 32 != 0 {
        j.push(0);
    }
    let len = j.len() as u32;
    put_u32(&mut j, 4, len);
    fn kids(joints: &[JointSpec], of: usize) -> Vec<Node> {
        (0..joints.len()).filter(|&k| joints[k].parent == Some(of) && k != of).map(|k| Node { t: 0x10, i: k as u16, kids: kids(joints, k) }).collect()
    }
    let tree = vec![Node { t: 0x10, i: 0, kids: kids(joints, 0) }];
    assemble(target, tb, j, tree)
}

fn assemble(target: &[u8], tb: &Bmd, jnt1: Vec<u8>, mut joints: Vec<Node>) -> Result<Vec<u8>, FormatError> {
    let (tio, tl) = sec(target, tb, b"INF1")?;
    let pairs = draws(&nodes(target, tio)?);
    if joints.first().map(|x| x.t) != Some(0x10) {
        return Err(FormatError("the skeleton's INF1 doesn't start with a joint".into()));
    }
    let draws_nodes: Vec<Node> = pairs.iter().map(|&(m, s)| Node { t: 0x11, i: m, kids: vec![Node { t: 0x12, i: s, kids: vec![] }] }).collect();
    let root = &mut joints[0];
    let rest = std::mem::take(&mut root.kids);
    root.kids = draws_nodes;
    root.kids.extend(rest);
    let mut stream = Vec::new();
    emit(&joints, &mut stream);
    stream.push((0, 0));
    let data_at = u32_at(target, tio + 0x14)? as usize;
    let mut inf1 = target[tio..tio + data_at].to_vec();
    for (t, i) in stream {
        inf1.extend_from_slice(&t.to_be_bytes());
        inf1.extend_from_slice(&i.to_be_bytes());
    }
    while inf1.len() % 32 != 0 {
        inf1.push(0);
    }
    let n = inf1.len() as u32;
    put_u32(&mut inf1, 4, n);
    let mut evp1 = b"EVP1".to_vec();
    evp1.extend_from_slice(&[0; 4]);
    evp1.extend_from_slice(&[0, 0, 0xFF, 0xFF]);
    evp1.extend_from_slice(&[0; 16]);
    while evp1.len() % 32 != 0 {
        evp1.push(0);
    }
    let n = evp1.len() as u32;
    put_u32(&mut evp1, 4, n);

    let _ = tl;
    let mut out = target[..0x20].to_vec();
    let mut count = 0u32;
    for (tag, o) in &tb.sections {
        let len = u32_at(target, o + 4)? as usize;
        let body: Vec<u8> = match tag {
            b"JNT1" => jnt1.clone(),
            b"INF1" => inf1.clone(),
            b"EVP1" => evp1.clone(),
            _ => target[*o..*o + len].to_vec(),
        };
        out.extend_from_slice(&body);
        count += 1;
    }
    let total = out.len() as u32;
    put_u32(&mut out, 8, total);
    put_u32(&mut out, 12, count);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joint_tree_strips_draws() {
        let n = vec![(0x10, 0), (1, 0), (0x11, 3), (1, 0), (0x12, 0), (2, 0), (0x10, 1), (1, 0), (0x11, 4), (1, 0), (0x12, 1), (2, 0), (2, 0), (2, 0)];
        assert_eq!(joints_only(&n), vec![(0x10, 0), (1, 0), (0x10, 1), (2, 0)]);
        let g = vec![(0x10, 0), (1, 0), (0x11, 0), (1, 0), (0x12, 5), (1, 0), (0x10, 1), (1, 0), (0x10, 2), (2, 0), (0x10, 3), (2, 0), (2, 0), (2, 0)];
        assert_eq!(joints_only(&g), vec![(0x10, 0), (1, 0), (0x10, 1), (1, 0), (0x10, 2), (2, 0), (0x10, 3), (2, 0)]);
        assert_eq!(draws(&n), vec![(3, 0), (4, 1)]);
    }

    #[test]
    fn a_new_skeleton_reads_back() {
        use crate::{bmd, bmdw};
        let mut m = bmdw::BuildModel::default();
        m.materials.push(bmdw::BuildMaterial { name: "m".into(), texture: None, cull: 2, alpha: bmdw::AlphaMode::Opaque });
        m.meshes.push(bmdw::BuildMesh { material: 0, positions: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]], normals: vec![[0.0, 0.0, 1.0]; 3], colors: vec![[255; 4]; 3], uvs: vec![[0.0; 2]; 3], tris: vec![[0, 1, 2]] });
        let d = bmdw::write(&m).unwrap();
        let b = bmd::read(&d, "t").unwrap();
        let j = vec![("root".to_string(), None, [0.0, 0.0, 0.0]), ("spine".to_string(), Some(0), [0.0, 5.0, 0.0]), ("head".to_string(), Some(1), [0.0, 5.0, 0.0]), ("armL".to_string(), Some(1), [3.0, 3.0, 0.0])];
        let h = new_skeleton(&d, &b, &j).unwrap();
        let hb = bmd::read(&h, "t").unwrap();
        assert_eq!(hb.joints.len(), 4);
        assert_eq!(hb.joints[2].parent, Some(1));
        assert_eq!(hb.joints[3].parent, Some(1));
        assert!((hb.world[2][7] - 10.0).abs() < 1e-6, "head at y 10");
        assert_eq!(hb.joints[3].name, "armL");
    }

    #[test]
    fn real_models_take_another_skeleton() {
        use crate::{bmd, bmdedit};
        let Ok(list) = std::env::var("CUBIFY_TEST_BMDS") else { return };
        let paths: Vec<&str> = list.split(',').collect();
        let body = paths.iter().find(|p| p.ends_with("vanilla_al.bmd")).or(paths.first()).unwrap();
        let sd = crate::yaz0::decompress_if_needed(&std::fs::read(body).unwrap()).unwrap();
        let sb = bmd::read(&sd, body).unwrap();
        for path in &paths {
            let d = crate::yaz0::decompress_if_needed(&std::fs::read(path).unwrap()).unwrap();
            let b = bmd::read(&d, path).unwrap();
            let h = with_skeleton(&d, &b, &sd, &sb).unwrap_or_else(|e| panic!("{path}: {e}"));
            let hb = bmd::read(&h, path).unwrap_or_else(|e| panic!("{path}: hybrid: {e}"));
            assert_eq!(hb.joints.len(), sb.joints.len(), "{path}");
            for (a, c) in hb.joints.iter().zip(&sb.joints) {
                assert_eq!((a.name.as_str(), a.parent), (c.name.as_str(), c.parent), "{path}");
            }
            assert_eq!(hb.shape_material, b.shape_material, "{path}: materials kept");
            let mut e = bmdedit::EditModel::from_bmd(&b).unwrap();
            for s in &mut e.shapes {
                for v in &mut s.verts {
                    v.skin = bmdedit::Skin::Rigid(0);
                }
            }
            let out = bmdedit::write(&h, &hb, &e).unwrap_or_else(|er| panic!("{path}: write: {er}"));
            let ob = bmd::read(&out, path).unwrap();
            assert_eq!(ob.joints.len(), sb.joints.len());
            let g0 = b.build_geometry();
            let g1 = ob.build_geometry();
            for (p0, p1) in g0.iter().zip(&g1) {
                for (a, c) in p0.positions.iter().zip(&p1.positions) {
                    assert!((0..3).all(|k| (a[k] - c[k]).abs() < 0.05), "{path}: {a:?} vs {c:?}");
                }
            }
        }
    }
}
