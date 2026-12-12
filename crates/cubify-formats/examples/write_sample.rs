use cubify_formats::bmdw::*;
fn main() {
    let out = std::env::args().nth(1).expect("output path");
    let mut m = BuildMesh::default();
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]), ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]), ([0.0, -1.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]), ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    for (n, u, v) in faces {
        let b = m.positions.len() as u32;
        for (s, t) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            m.positions.push([(n[0] + u[0] * s + v[0] * t) * 50.0, (n[1] + u[1] * s + v[1] * t) * 50.0 + 50.0, (n[2] + u[2] * s + v[2] * t) * 50.0]);
            m.normals.push(n); m.colors.push([255, 255, 255, 255]); m.uvs.push([(s + 1.0) / 2.0, (t + 1.0) / 2.0]);
        }
        m.tris.push([b, b + 1, b + 2]); m.tris.push([b, b + 2, b + 3]);
    }
    let model = BuildModel { meshes: vec![m], materials: vec![BuildMaterial { name: "box".into(), texture: None, cull: 0, alpha: AlphaMode::Opaque }], textures: vec![] };
    std::fs::write(&out, write(&model).unwrap()).unwrap();
}
